//! Durability through the saves: wear is written by the save, never per hit, and a repair is saved
//! only once the database committed it.

use super::*;

/// K171 (1), final review B I-2: durability wear lives in memory. Five worn-down hits write nothing
/// (the stored duration stays), every save carries the worn duration, and the final save on the
/// leave writes it, so the next login loads it.
#[tokio::test(start_paused = true)]
async fn wear_is_written_by_the_save_never_per_hit() {
    let content = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(item(SWORD, 0, 30))
        .build()
        .unwrap();
    let f = fixture(content);
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let start = StartGrant {
        items: vec![StartItem {
            serial: 7001,
            item_id: SWORD,
            container: EQUIPMENT,
            slot_number: WEAPON_RIGHT,
            amount: 1,
            duration: 100,
            item_flag: 0,
            expiration_hours: None,
        }],
        ..StartGrant::default()
    };
    let (account, character) = f.account_with("Ali", start).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let sword =
        ro_game::item::SlotRef::new(Container::Equipment, u16::try_from(WEAPON_RIGHT).unwrap())
            .unwrap();
    for _ in 0..5 {
        let player = instance.player(id).unwrap().player.clone();
        let limits = instance.txn_limits(id).unwrap();
        let wear = ro_game::equipment::wear_effect(
            &player,
            id,
            &f.content.items,
            &limits,
            ro_game::equipment::WearKind::Dealt,
            80,
        )
        .expect("vacuum guard: the hit wears the sword");
        instance.apply(&mut vec![wear]);
        instance.tick(f.clock.now());
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let worn = 100 - 5 * ro_game::equipment::wear_amount(80);
    let held = &instance.player(id).unwrap().player;
    assert_eq!(held.inventory.get(sword).unwrap().duration, worn);
    // No write per hit: the stored sword keeps its duration until a save.
    let stored = |f: &Fixture| {
        f.characters
            .inner
            .held_items(character)
            .iter()
            .find(|i| i.serial == 7001)
            .map(|i| i.duration)
    };
    assert_eq!(stored(&f), Some(100));
    // Every save carries the worn duration.
    assert_eq!(
        held.snapshot().item_durations,
        vec![ro_db::ItemDuration {
            serial: 7001,
            duration: worn
        }]
    );
    // The final save on the leave writes it; the next login loads it.
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());
    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    assert_eq!(stored(&f), Some(worn));
    let loaded = again.items.iter().find(|i| i.serial == 7001).unwrap();
    assert_eq!(loaded.duration, worn);
}

/// The repair tests' sword (final re-review N-2): stored at [`REPAIR_STORED`] of
/// [`REPAIR_MAXIMUM`], with a price to repair.
const REPAIR_STORED: i32 = 50;
const REPAIR_MAXIMUM: i32 = 100;
const REPAIR_SERIAL: i64 = 7001;
/// The damage of the tests' wearing hit.
const REPAIR_HIT: i32 = 80;

/// One player of the repair tests (final re-review N-2): the sword equipped at [`REPAIR_STORED`],
/// `stored_gold` stored, logged in with the real writer, and the sword worn once, so that the saves
/// carry its duration (K171 (1)).
struct RepairCase {
    f: Fixture,
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    account: AccountRow,
    character: CharacterId,
    admitted: AdmissionId,
    id: PlayerId,
    _writer: JoinHandle<()>,
}

impl RepairCase {
    async fn new(stored_gold: i64) -> Self {
        let mut sword = ro_content::ItemDef::from_item(item(SWORD, 0, 30));
        sword.buy_price = ro_util::Gold(38_400);
        assert_eq!(sword.item.duration, REPAIR_MAXIMUM);
        let content = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
            .zone(common::dorion())
            .class_coefficient(common::coefficient(
                ro_content::PlayerClass::Warlord,
                0.0026,
                0.0,
                0.003,
            ))
            .item_def(sword)
            .build()
            .unwrap();
        let f = fixture(content);
        let (persist, writer) = f.writer();
        let (mut instance, tx) = f.instance(persist).await;
        let start = StartGrant {
            gold: stored_gold,
            items: vec![StartItem {
                serial: REPAIR_SERIAL,
                item_id: SWORD,
                container: EQUIPMENT,
                slot_number: WEAPON_RIGHT,
                amount: 1,
                duration: REPAIR_STORED,
                item_flag: 0,
                expiration_hours: None,
            }],
            ..StartGrant::default()
        };
        let (account, character) = f.account_with("Ali", start).await;
        let key = f.session(&account).await;
        let admission = f.admit(&account, &key, character).await;
        let admitted = admission.admission;
        let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
        let mut case = Self {
            f,
            instance,
            tx,
            account,
            character,
            admitted,
            id,
            _writer: writer,
        };
        case.wear();
        assert!(
            case.saved_duration().is_some(),
            "vacuum guard: the wear noted the sword for the saves"
        );
        case
    }

    fn sword_at() -> ro_game::item::SlotRef {
        ro_game::item::SlotRef::new(Container::Equipment, u16::try_from(WEAPON_RIGHT).unwrap())
            .unwrap()
    }

    /// A hit that wears the sword, carried out in memory (K171 (1)).
    fn wear(&mut self) {
        let player = self.instance.player(self.id).unwrap().player.clone();
        let limits = self.instance.txn_limits(self.id).unwrap();
        let wear = ro_game::equipment::wear_effect(
            &player,
            self.id,
            &self.f.content.items,
            &limits,
            ro_game::equipment::WearKind::Dealt,
            REPAIR_HIT,
        )
        .expect("vacuum guard: the hit wears the sword");
        self.instance.apply(&mut vec![wear]);
        self.instance.tick(self.f.clock.now());
    }

    /// The repair of the sword, planned and applied: a write-behind Consume, carried out in memory
    /// when it is queued.
    fn repair(&mut self) {
        let player = self.instance.player(self.id).unwrap().player.clone();
        let limits = self.instance.txn_limits(self.id).unwrap();
        let mut repair = ro_game::equipment::repair(
            &player,
            self.id,
            Self::sword_at(),
            &self.f.content,
            &limits,
            ro_util::Gold(2_100_000_000),
        );
        assert_eq!(repair.len(), 1, "vacuum guard: the repair is planned");
        self.instance.apply(&mut repair);
        assert_eq!(
            self.held_duration(),
            REPAIR_MAXIMUM,
            "vacuum guard: repaired in memory"
        );
    }

    /// The sword's duration in memory.
    fn held_duration(&self) -> i32 {
        let player = &self.instance.player(self.id).unwrap().player;
        player.inventory.get(Self::sword_at()).unwrap().duration
    }

    /// The sword's duration a save would write now; `None`: none.
    fn saved_duration(&self) -> Option<i32> {
        let player = &self.instance.player(self.id).unwrap().player;
        player
            .snapshot()
            .item_durations
            .iter()
            .find(|d| d.serial == REPAIR_SERIAL)
            .map(|d| d.duration)
    }

    /// The sword's duration in the repository.
    fn stored_duration(&self) -> Option<i32> {
        self.f
            .characters
            .inner
            .held_items(self.character)
            .iter()
            .find(|i| i.serial == REPAIR_SERIAL)
            .map(|i| i.duration)
    }

    /// Ticks once, at the clock `later` on.
    fn tick_after(&mut self, later: Duration) {
        self.f.clock.advance(later);
        self.instance.tick(self.f.clock.now());
    }

    /// The sword's duration the next entry loads (it waits for the final save).
    async fn entered_duration(&self) -> i32 {
        let key = self.f.session(&self.account).await;
        let again = self.f.admit(&self.account, &key, self.character).await;
        again
            .items
            .iter()
            .find(|i| i.serial == REPAIR_SERIAL)
            .unwrap()
            .duration
    }
}

/// The stored gold of a repair that does not commit: the lost answer's repair fails its own check
/// in the database (the stored gold cannot pay it), so nothing commits; the refusal's is refused
/// before the commit.
fn uncommitted_gold(fault: ro_db::TxnFault) -> i64 {
    match fault {
        ro_db::TxnFault::Refuse => 1_000_000,
        ro_db::TxnFault::LoseAnswer => 0,
    }
}

/// Final re-review N-2 (K145, K171 (1)): a repair is a write-behind Consume, carried out in memory
/// when it is queued. When the database refuses it, or its outcome is unknown and it did not
/// commit, the player is disconnected and its final save must not write the repaired durability
/// from memory: the gold was never charged. The stored durability stands (the wear since the last
/// save is lost with it), and the stored gold is untouched.
#[tokio::test(start_paused = true)]
async fn a_repair_the_database_did_not_commit_is_not_saved_from_memory() {
    for fault in [ro_db::TxnFault::Refuse, ro_db::TxnFault::LoseAnswer] {
        let stored_gold = uncommitted_gold(fault);
        let mut c = RepairCase::new(stored_gold).await;
        c.instance.player_mut(c.id).unwrap().gold = ro_util::Gold(1_000_000);
        // The repair, which the database does not commit.
        c.f.characters.inner.inject_txn_fault(fault);
        c.repair();
        // The writer answers; the instance disconnects the player (K145), its final save follows.
        tokio::time::sleep(Duration::from_secs(1)).await;
        c.instance.tick(c.f.clock.now());
        assert!(
            c.instance.player_id(c.character).is_none(),
            "{fault:?}: vacuum guard: disconnected"
        );
        assert_eq!(
            c.entered_duration().await,
            REPAIR_STORED,
            "{fault:?}: no repair for free"
        );
        assert_eq!(
            c.f.characters.inner.gold(c.character),
            Some(stored_gold),
            "{fault:?}"
        );
    }
}

/// Final re-review N-2 follow-up (controller ruling: the durations of items with an uncommitted
/// repair are held back): while a repair waits for its answer, no save writes the repaired
/// durability. A periodic save that falls due then is written after the repair (the writer keeps
/// a character's jobs in order), before the instance hears the answer. When the database refuses
/// the repair, or its outcome is unknown and it did not commit, that save must not carry the
/// repair whose gold was never charged: the next entry loads the stored durability and gold.
#[tokio::test(start_paused = true)]
async fn a_save_while_a_repair_waits_writes_no_repaired_durability() {
    for fault in [ro_db::TxnFault::Refuse, ro_db::TxnFault::LoseAnswer] {
        let stored_gold = uncommitted_gold(fault);
        let mut c = RepairCase::new(stored_gold).await;
        c.instance.player_mut(c.id).unwrap().gold = ro_util::Gold(1_000_000);
        // A slow database: the repair waits in the writer, and it does not commit.
        c.f.characters.set_items_open(false);
        c.f.characters.inner.inject_txn_fault(fault);
        c.repair();
        // The periodic save falls due while the repair waits: it is queued behind it.
        c.tick_after(SAVE_INTERVAL);
        assert!(
            c.instance.player_id(c.character).is_some(),
            "{fault:?}: vacuum guard: no answer yet"
        );
        c.f.characters.set_items_open(true);
        tokio::time::sleep(Duration::from_secs(1)).await;
        let row = c.f.characters.load(c.character).await.unwrap().unwrap();
        assert_eq!(
            row.game_total_seconds,
            i32::try_from(SAVE_INTERVAL.as_secs()).unwrap(),
            "{fault:?}: vacuum guard: the periodic save was written after the repair"
        );
        assert_eq!(
            c.stored_duration(),
            Some(REPAIR_STORED),
            "{fault:?}: the save wrote no repair"
        );
        // The answer arrives: disconnected (K145); the next entry loads the stored state.
        c.instance.tick(c.f.clock.now());
        assert!(
            c.instance.player_id(c.character).is_none(),
            "{fault:?}: vacuum guard: disconnected"
        );
        assert_eq!(
            c.entered_duration().await,
            REPAIR_STORED,
            "{fault:?}: no repair for free"
        );
        assert_eq!(
            c.f.characters.inner.gold(c.character),
            Some(stored_gold),
            "{fault:?}"
        );
    }
}

/// Final re-review N-2 follow-up: the hold ends with the repair's commit. The wear while the repair
/// waited is held back with it, and the next save writes the durability memory holds then; the
/// next entry loads it and the paid gold.
#[tokio::test(start_paused = true)]
async fn a_committed_repair_is_written_by_the_next_save() {
    const STORED_GOLD: i64 = 1_000_000;
    let mut c = RepairCase::new(STORED_GOLD).await;
    c.f.characters.set_items_open(false);
    c.repair();
    let paid = c.instance.player(c.id).unwrap().player.gold.0;
    assert!(paid < STORED_GOLD, "vacuum guard: the repair has a price");
    c.wear();
    let worn = REPAIR_MAXIMUM - ro_game::equipment::wear_amount(REPAIR_HIT);
    assert_eq!(c.held_duration(), worn, "vacuum guard: worn while it waits");
    assert_eq!(c.saved_duration(), None, "held back while the repair waits");
    // The repair commits; the instance hears it, and the hold ends.
    c.f.characters.set_items_open(true);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        c.stored_duration(),
        Some(REPAIR_MAXIMUM),
        "the repair committed"
    );
    c.instance.tick(c.f.clock.now());
    assert!(c.instance.player_id(c.character).is_some());
    assert_eq!(c.saved_duration(), Some(worn));
    // The next save writes it.
    c.tick_after(SAVE_INTERVAL);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(c.stored_duration(), Some(worn), "the next save writes it");
    c.tx.send(leave(c.character, c.admitted, LeaveReason::Logout))
        .await
        .unwrap();
    c.instance.tick(c.f.clock.now());
    assert_eq!(c.entered_duration().await, worn);
    assert_eq!(c.f.characters.inner.gold(c.character), Some(paid));
}
