//! An instance that panics while others go on, a character that breaks its instance again, a stored
//! item the content does not know, and the database failing under the writer: a lost answer and an
//! outage (Phase 8 Task 11, `docs/phase-8/crash-safety.md`).

use super::*;
use ro_content::{AwakeBonus, AwakeBonusList, AwakeRequirement, AwakeRow};
use ro_game::character_service::CharacterRequest;
use ro_game::instance::Handling;
use ro_game::item::service::ServiceRpc;
use ro_protocol::enums::ERuinType;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::Exp;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

/// No character: ids start at 1.
const NOBODY: i64 = 0;

/// A system that panics while it handles the character it is told to, as a request or a stored row of
/// that character would; it waits until the character is in the instance.
struct PanicOver(Arc<AtomicI64>);

impl System for PanicOver {
    fn name(&self) -> &'static str {
        "panic_over"
    }

    fn run(&self, instance: &Instance, _: std::time::Instant, _: &mut Vec<Effect>) {
        let character = CharacterId(self.0.load(Ordering::SeqCst));
        if instance.player_id(character).is_some() {
            let _handling = Handling::of(character);
            panic!("test: the character breaks its instance");
        }
    }
}

/// A running instance on channel `channel` of Dorion, registered with World.
async fn channel(
    f: &Fixture,
    persist: &PersistHandle,
    channel: u16,
    systems: Vec<Box<dyn System>>,
) -> InstanceHandle {
    let deps = f.deps(
        persist.clone(),
        systems,
        WorldNotifier::new(f.closed.clone()),
    );
    let def = InstanceDef { channel, ..def() };
    let handle = spawn_instance(InstanceId(u32::from(channel)), def, deps);
    f.world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::new(channel).unwrap()),
                "Dorion",
                ENDPOINT,
                handle.clone(),
            )
            .unwrap(),
        )
        .await
        .unwrap();
    handle
}

/// `character` enters the channel World picks; the instance has taken it when this returns.
async fn enter(f: &Fixture, account: &AccountRow, character: CharacterId) -> InstanceId {
    let key = f.session(account).await;
    let admission = f.admit(account, &key, character).await;
    let instance = admission.instance.clone();
    let (tcp_out, client) = common::connection(f.clock.clone()).await;
    f.clients.lock().unwrap().push(client);
    instance
        .tx
        .send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key,
            tcp_out,
        })))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    instance.id
}

async fn stored(f: &Fixture, character: CharacterId) -> CharacterRow {
    f.characters.load(character).await.unwrap().unwrap()
}

/// R-ARCH-10: the panic ends one instance. Its player falls back to the last committed save and may
/// enter another channel; the player of the other instance stays in and is saved on time.
#[tokio::test(start_paused = true)]
async fn a_panicking_instance_leaves_the_others_running() {
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let second = channel(&f, &persist, 2, Vec::new()).await;
    let (kaan, kaan_char) = f.account("Kaan").await;
    assert_eq!(enter(&f, &kaan, kaan_char).await, InstanceId(2));
    let armed = Arc::new(AtomicBool::new(false));
    let system: Box<dyn System> = Box::new(PanicWhenArmed(armed.clone()));
    let first = channel(&f, &persist, 1, vec![system]).await;
    let (ali, ali_char) = f.account("Ali").await;
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(1));

    // Half an interval after the entry: Ali's play since then is what the panic costs.
    f.clock.advance(SAVE_INTERVAL / 2);
    tokio::time::sleep(Duration::from_secs(1)).await;
    armed.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(first.tx.is_closed(), "vacuum guard: the instance ended");
    assert!(!second.tx.is_closed(), "the other instance runs on");
    let row = stored(&f, ali_char).await;
    assert_eq!((row.game_total_seconds, row.logged_out_at), (0, None));

    let overview = f.world.overview().await.unwrap();
    let channels: Vec<_> = overview
        .instances
        .iter()
        .map(|i| (i.instance_id, i.players))
        .collect();
    assert_eq!(channels, [(2, 1)], "Kaan plays, Ali does not");

    f.clock.advance(SAVE_INTERVAL / 2);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(stored(&f, kaan_char).await.game_total_seconds, 60);
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(2));
}

/// The whole chain: the instance's panic names the character it was handling, the supervisor reports it,
/// and World refuses that character after the second time, and nobody else.
#[tokio::test(start_paused = true)]
async fn a_character_that_panics_its_instance_twice_is_refused() {
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let breaks = Arc::new(AtomicI64::new(NOBODY));
    for number in 1..=3 {
        let system: Box<dyn System> = Box::new(PanicOver(breaks.clone()));
        channel(&f, &persist, number, vec![system]).await;
    }
    let (ali, ali_char) = f.account("Ali").await;
    let (kaan, kaan_char) = f.account("Kaan").await;
    breaks.store(ali_char.0, Ordering::SeqCst);
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(1));
    assert!(f.world.held_characters().await.unwrap().is_empty());
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(2));
    assert_eq!(f.world.held_characters().await.unwrap(), [ali_char]);

    let key = f.session(&ali).await;
    let refused = f.world.select(ali.id, &key, ali_char).await;
    assert!(
        matches!(refused, Err(WorldError::HeldBack(c)) if c == ali_char),
        "{refused:?}"
    );
    assert_eq!(
        enter(&f, &kaan, kaan_char).await,
        InstanceId(3),
        "the third channel lives"
    );

    // Released (its row was repaired): it enters again.
    breaks.store(NOBODY, Ordering::SeqCst);
    assert!(f.world.release_character(ali_char).await.unwrap());
    assert!(!f.world.release_character(ali_char).await.unwrap());
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(3));
}

/// A panic outside the work for one character (here a system that names nobody) holds nobody back.
#[tokio::test(start_paused = true)]
async fn a_panic_over_nobody_holds_nobody_back() {
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let (ali, ali_char) = f.account("Ali").await;
    for number in 1..=3 {
        let armed = Arc::new(AtomicBool::new(false));
        let system: Box<dyn System> = Box::new(PanicWhenArmed(armed.clone()));
        let handle = channel(&f, &persist, number, vec![system]).await;
        assert_eq!(
            enter(&f, &ali, ali_char).await,
            InstanceId(u32::from(number))
        );
        armed.store(true, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(handle.tx.is_closed(), "vacuum guard: panic {number}");
    }
    assert!(f.world.held_characters().await.unwrap().is_empty());
}

/// G-P4-16: a stored item the content does not know is kept aside: its owner enters, plays with the
/// rest, and the item's row is still there after the final save.
#[tokio::test(start_paused = true)]
async fn an_unknown_stored_item_does_not_shut_its_owner_out() {
    let content = common::content_builder(common::dorion())
        .item(item(POTION, 1, 2))
        .build()
        .unwrap();
    let f = fixture(content);
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let row = |serial, item_id, slot_number, amount| StartItem {
        serial,
        item_id,
        container: INVENTORY,
        slot_number,
        amount,
        duration: 0,
        item_flag: 0,
        expiration_hours: None,
    };
    let start = StartGrant {
        items: vec![row(7003, UNKNOWN_ITEM, 0, 1), row(7004, POTION, 1, 5)],
        ..StartGrant::default()
    };
    let (account, character) = f.account_with("Ali", start).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f
        .join(&mut instance, &tx, admission, &key)
        .await
        .expect("the owner enters");
    let held: Vec<i64> = instance
        .player(id)
        .unwrap()
        .player
        .inventory
        .all()
        .map(|entry| entry.item.serial.0)
        .collect();
    assert_eq!(held, [7004]);

    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());
    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    let mut serials: Vec<i64> = again.items.iter().map(|i| i.serial).collect();
    serials.sort_unstable();
    assert_eq!(serials, [7003, 7004], "the item is kept, not deleted");
}

// ------------------------------------------------------------------------------------------------
// G-P8-30: a panic while an effect is applied names the character it is about. The seam is the log:
// a line the path writes after its mark panics, as a bug there would.
// ------------------------------------------------------------------------------------------------

/// What the supervisor writes when an instance panics.
const PANIC_LINE: &str = "instance panicked; closing it and disconnecting its players";
/// What World writes about the character a panic named (`world/hold.rs`).
const CULPRIT_LINE: &str = "an instance panicked while handling this character";

/// One log line: its message and the character it names.
#[derive(Debug, Default)]
struct Line {
    message: String,
    character_id: Option<i64>,
}

impl tracing::field::Visit for Line {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        }
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        if field.name() == "character_id" {
            self.character_id = Some(value);
        }
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        if field.name() == "character_id" {
            self.character_id = i64::try_from(value).ok();
        }
    }
}

/// The log of the test's thread (the runtime of these tests is that one thread): the line that holds
/// `trigger` panics where it is written; every other line is kept.
#[derive(Clone)]
struct Trap {
    trigger: &'static str,
    lines: Arc<std::sync::Mutex<Vec<Line>>>,
}

impl Trap {
    fn install(trigger: &'static str) -> (Self, tracing::subscriber::DefaultGuard) {
        use tracing_subscriber::layer::SubscriberExt;
        let trap = Self {
            trigger,
            lines: Arc::default(),
        };
        let subscriber = tracing_subscriber::registry().with(trap.clone());
        (trap, tracing::subscriber::set_default(subscriber))
    }

    /// The characters the lines with `message` name, in order.
    fn named(&self, message: &str) -> Vec<Option<i64>> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.message == message)
            .map(|line| line.character_id)
            .collect()
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Trap {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let mut line = Line::default();
        event.record(&mut line);
        assert!(
            !line.message.contains(self.trigger),
            "test: the work that writes {:?} breaks",
            self.trigger
        );
        self.lines.lock().unwrap().push(line);
    }
}

/// A system that asks for one effect for the character it is told to, every tick it is in the
/// instance.
struct Asks(CharacterId, fn(PlayerId) -> Effect);

impl System for Asks {
    fn name(&self) -> &'static str {
        "asks"
    }

    fn run(&self, instance: &Instance, _: std::time::Instant, out: &mut Vec<Effect>) {
        if let Some(id) = instance.player_id(self.0) {
            out.push((self.1)(id));
        }
    }
}

/// Asserts that the instance ended by a panic named `character` in the supervisor's line and in
/// World's.
fn assert_named(trap: &Trap, handle: &InstanceHandle, character: CharacterId) {
    assert!(handle.tx.is_closed(), "vacuum guard: the instance panicked");
    assert_eq!(
        trap.named(PANIC_LINE),
        [Some(character.0)],
        "the supervisor"
    );
    assert_eq!(trap.named(CULPRIT_LINE), [Some(character.0)], "World");
}

/// The join is applied (`admit`): its panic names the character that joins.
#[tokio::test(start_paused = true)]
async fn a_panic_while_a_join_is_applied_names_the_character() {
    let (trap, _log) = Trap::install("player entered the instance");
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let handle = channel(&f, &persist, 1, Vec::new()).await;
    let (ali, ali_char) = f.account("Ali").await;
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(1));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_named(&trap, &handle, ali_char);
}

/// An effect about one player is applied (the loop of `apply`): its panic names that player's
/// character, though no handler of its requests runs.
#[tokio::test(start_paused = true)]
async fn a_panic_while_an_effect_is_applied_names_its_character() {
    let (trap, _log) = Trap::install("skill bar replaced");
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let (ali, ali_char) = f.account("Ali").await;
    let asks: Box<dyn System> = Box::new(Asks(ali_char, |player| Effect::SetShortcuts {
        player,
        shortcuts: Vec::new(),
    }));
    let handle = channel(&f, &persist, 1, vec![asks]).await;
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(1));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_named(&trap, &handle, ali_char);
}

/// The answer of an item transaction is applied (`settle_item_txn`): its panic names the character
/// of the transaction. A refused answer of a transaction the player does not wait for is one of a
/// write-behind transaction: the settle logs it at `error`.
#[tokio::test(start_paused = true)]
async fn a_panic_while_an_item_answer_is_applied_names_the_character() {
    let (trap, _log) = Trap::install("a write-behind item transaction was not written");
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let handle = channel(&f, &persist, 1, Vec::new()).await;
    let (ali, ali_char) = f.account("Ali").await;
    assert_eq!(enter(&f, &ali, ali_char).await, InstanceId(1));
    assert!(
        !handle.tx.is_closed(),
        "vacuum guard: the join went through"
    );
    handle
        .tx
        .send(InstanceInput::ItemTxnDone {
            character: ali_char,
            txn: ro_game::item::TxnId(u64::MAX),
            result: Err(ro_game::item::ItemTxnFailure::Conflict),
        })
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_named(&trap, &handle, ali_char);
}

// ------------------------------------------------------------------------------------------------
// The database fails under the writer: an answer that is lost after the commit (K145) and an outage
// (spec 11.4). The real writer, the real instance and the in-memory database; `Faulty` stands between
// the writer and the fixture's repository.
// ------------------------------------------------------------------------------------------------

/// Elite Premium's coupon (`IsPremiumCoupon`, `character_service::plan`): 720 hours of its premium.
const ELITE: i32 = 810_410_100;
/// `EPremiumType::ElitePremium`.
const ELITE_KIND: i16 = 1;
/// The coupon's `Duration`, hours (K199).
const COUPON_HOURS: i32 = 720;
/// The skill book the awakening asks for (the rows of `item_services/awake.rs`).
const SKILL_BOOK: i32 = 389_044_000;
/// `RequiredItemList`'s gold, Action Point and "Level Up" lines (`ro_game::awake`).
const GOLD_LINE: i32 = 900_000_000;
const ACTION_POINT_LINE: i32 = 900_004_000;
const FULL_BAR_LINE: i32 = 900_010_000;
/// Awake level 1: character level 85 with a full bar of 1,000, 400,000 gold, 250 Action Points and three
/// books.
const MAIN_LEVEL: i32 = 85;
const LEVEL_MAXIMUM: i64 = 1_000;
const AWAKE_GOLD: i64 = 400_000;
const AWAKE_POINTS: i32 = 250;
const AWAKE_BOOKS: i64 = 3;
/// The Action Points the awakening's character starts with.
const START_POINTS: i32 = 300;

/// The coupon and the awakening on top of Dorion with the premiums.
fn failing_content() -> Content {
    let required = [
        (GOLD_LINE, AWAKE_GOLD),
        (ACTION_POINT_LINE, i64::from(AWAKE_POINTS)),
        (SKILL_BOOK, AWAKE_BOOKS),
        (FULL_BAR_LINE, 1),
    ];
    let row = AwakeRow {
        main_character_level: MAIN_LEVEL,
        is_active: true,
        required: required
            .into_iter()
            .map(|(item, amount)| AwakeRequirement {
                item: ItemId(item),
                amount,
            })
            .collect(),
        bonuses: BTreeMap::from([(
            AwakeBonusList::Every,
            vec![AwakeBonus {
                kind: ERuinType::Acbonus,
                value: 5,
            }],
        )]),
    };
    common::content_builder(common::dorion())
        .with_premiums()
        .item(Item {
            duration: COUPON_HOURS,
            ..item(ELITE, 0, 0)
        })
        .item(item(SKILL_BOOK, 1, 1))
        .level(MAIN_LEVEL - 1, Exp(LEVEL_MAXIMUM))
        .level(MAIN_LEVEL, Exp(LEVEL_MAXIMUM))
        .awake_level(1, MAIN_LEVEL, Exp(2_000))
        .awake_row(1, row)
        .build()
        .unwrap()
}

/// A start item of the inventory.
fn start_item(serial: i64, item_id: i32, slot_number: i32, amount: i32) -> StartItem {
    StartItem {
        serial,
        item_id,
        container: INVENTORY,
        slot_number,
        amount,
        duration: 0,
        item_flag: 0,
        expiration_hours: None,
    }
}

/// What the writer sees of the fixture's repository: while `down` is set every save and item
/// transaction fails as an unreachable database; `lose_next` lets the next item transaction commit and
/// loses its answer (an unknown outcome). Loads always go through.
struct Faulty {
    inner: Arc<Gated>,
    down: AtomicBool,
    lose_next: AtomicBool,
}

impl Faulty {
    fn on(f: &Fixture) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::clone(&f.characters),
            down: AtomicBool::new(false),
            lose_next: AtomicBool::new(false),
        })
    }

    /// The real writer on this repository.
    fn writer(self: &Arc<Self>, f: &Fixture) -> (PersistHandle, JoinHandle<()>) {
        spawn_writer(
            Arc::clone(self),
            Arc::clone(self),
            persist_config(),
            f.clock.clone() as Arc<dyn Clock>,
        )
    }
}

fn unreachable_database() -> DbError {
    DbError::Connect("test outage".to_owned())
}

impl ro_db::ItemRepo for Faulty {
    fn apply_txn(
        &self,
        txn: &ro_db::ItemTxnRecord,
    ) -> impl Future<Output = Result<(), ro_db::ItemRepoError>> + Send {
        let down = self.down.load(Ordering::SeqCst);
        let lose = !down && self.lose_next.swap(false, Ordering::SeqCst);
        let inner = Arc::clone(&self.inner);
        let txn = txn.clone();
        async move {
            if down {
                return Err(ro_db::ItemRepoError::Db(unreachable_database()));
            }
            ro_db::ItemRepo::apply_txn(&inner.inner, &txn).await?;
            if lose {
                // Committed; the answer never arrives.
                return Err(ro_db::ItemRepoError::OutcomeUnknown(unreachable_database()));
            }
            Ok(())
        }
    }
}

impl CharacterRepo for Faulty {
    fn add_points(
        &self,
        character: CharacterId,
        points: &ro_db::PointDelta,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        self.inner.add_points(character, points)
    }

    fn end_detached_stay(
        &self,
        character: CharacterId,
        points: &ro_db::PointDelta,
        exit: Option<&ro_db::StayExit>,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        self.inner.end_detached_stay(character, points, exit)
    }

    fn list(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<CharacterRow>, DbError>> + Send {
        self.inner.list(account)
    }

    fn equipped_items(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<ro_db::EquippedItemRow>, DbError>> + Send {
        self.inner.equipped_items(account)
    }

    fn create(
        &self,
        new: &NewCharacter,
    ) -> impl Future<Output = Result<CharacterRow, CreateCharacterError>> + Send {
        self.inner.create(new)
    }

    fn load(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterRow>, DbError>> + Send {
        self.inner.load(id)
    }

    fn run_quest_job(
        &self,
        job: &ro_db::QuestJobRecord,
    ) -> impl Future<Output = Result<(), ro_db::QuestJobError>> + Send {
        self.inner.run_quest_job(job)
    }

    fn save_snapshot(
        &self,
        snapshot: &CharacterSnapshot,
    ) -> impl Future<Output = Result<ro_db::SaveReport, DbError>> + Send {
        let down = self.down.load(Ordering::SeqCst);
        let inner = Arc::clone(&self.inner);
        let snapshot = snapshot.clone();
        async move {
            if down {
                return Err(unreachable_database());
            }
            inner.save_snapshot(&snapshot).await
        }
    }

    fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> impl Future<Output = Result<Vec<ro_db::moderation::PunishmentRow>, DbError>> + Send {
        self.inner.punishments(account, character)
    }

    fn load_entry(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterEntry>, DbError>> + Send {
        self.inner.load_entry(id)
    }

    fn world_route(
        &self,
        id: CharacterId,
        fresh: &str,
    ) -> impl Future<Output = Result<String, DbError>> + Send {
        self.inner.world_route(id, fresh)
    }

    fn change_identity(
        &self,
        change: &ro_db::IdentityChange,
    ) -> impl Future<Output = Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>> + Send
    {
        self.inner.change_identity(change)
    }
}

/// `character` of `account` joins the hand-ticked `instance`.
async fn join_ticked(
    f: &Fixture,
    instance: &mut Instance,
    tx: &mpsc::Sender<InstanceInput>,
    account: &AccountRow,
    character: CharacterId,
) -> PlayerId {
    let key = f.session(account).await;
    let admission = f.admit(account, &key, character).await;
    f.join(instance, tx, admission, &key)
        .await
        .expect("the player enters")
}

/// The exchanges of `id` that wait for their commit.
fn pending(instance: &Instance, id: PlayerId) -> usize {
    instance
        .player(id)
        .map_or(0, |p| p.player.pending_txns().len())
}

/// `Server_ExchangePremiumCoupon` of `id` for the coupon in slot 3.
fn use_coupon(instance: &mut Instance, id: PlayerId) {
    let params = pc::ServerExchangePremiumCouponParams {
        item_id: Some(ELITE),
        itemslot: Some(3),
    };
    instance.service_request(id, ServiceRpc::Character(CharacterRequest::Coupon(params)));
}

/// The pieces of `item_id` the database holds for `character`.
fn stored_pieces(f: &Fixture, character: CharacterId, item_id: i32) -> i64 {
    f.characters
        .inner
        .held_items(character)
        .iter()
        .filter(|held| held.item_id == item_id)
        .map(|held| i64::from(held.amount))
        .sum()
}

/// The stored premiums of `character`'s account: kind, end (second), mark.
async fn stored_premiums(f: &Fixture, character: CharacterId) -> Vec<(i16, i64, bool)> {
    let entry = f.characters.load_entry(character).await.unwrap().unwrap();
    entry
        .premiums
        .iter()
        .map(|p| (p.premium_type, p.expires_at.as_second(), p.is_active))
        .collect()
}

/// Ticks until the instance sent `character` away, then waits for its final save; the stored row.
async fn sent_away_and_saved(
    f: &Fixture,
    instance: &mut Instance,
    character: CharacterId,
) -> CharacterRow {
    tick_until(instance, &f.clock, |i| i.player_id(character).is_none()).await;
    for _ in 0..1000 {
        let row = stored(f, character).await;
        if row.logged_out_at.is_some() {
            return row;
        }
        tokio::task::yield_now().await;
    }
    panic!("the final save was never written");
}

/// K145, spec 11.4: an exchange commits and its answer is lost, so memory can follow neither way; the
/// player is sent away and its final save is written after the transaction. That save must not undo
/// what the transaction committed: the coupon's item and premium hours, the awakening's items, gold,
/// Action Points, awake level and experience. (Rise Cash lives on the account and no character save
/// writes it; the battle points of a payment are `social::clan`'s
/// `a_donation_of_battle_points_moves_them_once_however_it_ends`.)
#[tokio::test(start_paused = true)]
async fn an_unknown_outcome_followed_by_the_final_save_keeps_the_committed_state() {
    let f = fixture(failing_content());
    let repo = Faulty::on(&f);
    let (persist, _writer) = repo.writer(&f);
    let (mut instance, tx) = f.instance(persist).await;

    // The coupon: an item and premium hours.
    let start = StartGrant {
        items: vec![start_item(7101, ELITE, 3, 1)],
        ..StartGrant::default()
    };
    let (ali, ali_char) = f.account_with("Ali", start).await;
    let id = join_ticked(&f, &mut instance, &tx, &ali, ali_char).await;
    assert!(stored_premiums(&f, ali_char).await.is_empty());
    let now_s = f.clock.unix_millis() / 1000;
    repo.lose_next.store(true, Ordering::SeqCst);
    use_coupon(&mut instance, id);
    assert_eq!(pending(&instance, id), 1, "vacuum guard: the coupon waits");
    let row = sent_away_and_saved(&f, &mut instance, ali_char).await;
    assert!(
        !repo.lose_next.load(Ordering::SeqCst),
        "vacuum guard: the answer was lost"
    );
    assert!(row.logged_out_at.is_some());
    assert_eq!(stored_pieces(&f, ali_char, ELITE), 0, "the coupon is used");
    let hours = i64::from(COUPON_HOURS) * 3600;
    assert_eq!(
        stored_premiums(&f, ali_char).await,
        [(ELITE_KIND, now_s + hours, true)],
        "the final save left the premium hours"
    );

    // The awakening: items, gold, Action Points, awake level and experience.
    let start = StartGrant {
        gold: AWAKE_GOLD,
        action_points: START_POINTS,
        items: vec![
            start_item(7201, SKILL_BOOK, 0, 2),
            start_item(7202, SKILL_BOOK, 1, 2),
        ],
        ..StartGrant::default()
    };
    let (kaan, kaan_char) = f.account_with("Kaan", start).await;
    let id = join_ticked(&f, &mut instance, &tx, &kaan, kaan_char).await;
    let player = instance.player_mut(id).unwrap();
    player.level = MAIN_LEVEL;
    player.exp = Exp(LEVEL_MAXIMUM + 7);
    repo.lose_next.store(true, Ordering::SeqCst);
    instance.service_request(id, ServiceRpc::AwakeUpgrade);
    assert_eq!(
        pending(&instance, id),
        1,
        "vacuum guard: the awakening waits"
    );
    let row = sent_away_and_saved(&f, &mut instance, kaan_char).await;
    assert!(
        !repo.lose_next.load(Ordering::SeqCst),
        "vacuum guard: the answer was lost"
    );
    assert_eq!(
        (row.awake_level, row.experience),
        (1, 7),
        "the final save left the awakening's level and counter"
    );
    assert_eq!(
        (row.gold, row.action_points),
        (0, START_POINTS - AWAKE_POINTS),
        "paid once"
    );
    assert_eq!(stored_pieces(&f, kaan_char, SKILL_BOOK), 4 - AWAKE_BOOKS);
}

/// Spec 11.4: the first failed write of the database refuses every new exchange at once (here a coupon:
/// nothing is queued, nothing changes in memory), while play goes on and its saves wait; when the
/// database answers again the waiting save is written and the same exchange goes through.
#[tokio::test(start_paused = true)]
async fn a_database_outage_refuses_exchanges_and_saves_later() {
    let f = fixture(failing_content());
    let repo = Faulty::on(&f);
    let (persist, _writer) = repo.writer(&f);
    let (mut instance, tx) = f.instance(persist.clone()).await;
    let start = StartGrant {
        items: vec![start_item(7301, ELITE, 3, 1)],
        ..StartGrant::default()
    };
    let (ali, ali_char) = f.account_with("Ali", start).await;
    let id = join_ticked(&f, &mut instance, &tx, &ali, ali_char).await;
    assert!(!persist.is_degraded());

    // The database goes; the next save finds it gone.
    repo.down.store(true, Ordering::SeqCst);
    let moved_to = IVec3::new(1, 2, 3);
    move_to(&mut instance, id, Vec3::new(1.0, 2.0, 3.0), 0.0);
    assert!(instance.queue_save(id));
    tick_until(&mut instance, &f.clock, |_| persist.is_degraded()).await;

    use_coupon(&mut instance, id);
    assert_eq!(pending(&instance, id), 0, "the exchange is refused");
    let player = &instance.player(id).unwrap().player;
    assert!(player.premiums.active().is_none(), "no premium in memory");
    assert!(
        player
            .inventory
            .all()
            .any(|entry| entry.item.item == ItemId(ELITE)),
        "the coupon stays"
    );
    assert_ne!(
        stored(&f, ali_char).await.position,
        moved_to,
        "the save waits"
    );
    assert!(instance.player_id(ali_char).is_some(), "play goes on");

    // The database is back: the save is written, the outage ends.
    repo.down.store(false, Ordering::SeqCst);
    for _ in 0..1000 {
        if !persist.is_degraded() && stored(&f, ali_char).await.position == moved_to {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(stored(&f, ali_char).await.position, moved_to);
    assert!(!persist.is_degraded());

    // The least time between two services passes; the coupon goes through now.
    f.clock.advance(Duration::from_secs(5));
    instance.tick(f.clock.now());
    let now_s = f.clock.unix_millis() / 1000;
    use_coupon(&mut instance, id);
    assert_eq!(pending(&instance, id), 1);
    tick_until(&mut instance, &f.clock, |i| pending(i, id) == 0).await;
    let hours = i64::from(COUPON_HOURS) * 3600;
    assert_eq!(
        stored_premiums(&f, ali_char).await,
        [(ELITE_KIND, now_s + hours, true)]
    );
    assert_eq!(stored_pieces(&f, ali_char, ELITE), 0);
}
