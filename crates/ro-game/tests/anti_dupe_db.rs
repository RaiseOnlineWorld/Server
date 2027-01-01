//! The anti-dupe rules against PostgreSQL (plan Phase 3 Task 33 Step 1; spec §11.4, K145, D-2,
//! D-8; `docs/data/tables/item_instance.md` §4; rule → test map `docs/phase-3/anti-dupe.md`).
//!
//! Two instances, each with its own persistence writer (`persist::spawn_writer` over
//! `PgCharacterRepo` and `PgItemRepo`), on one pooled test database (`TestDb::pooled`: real commits
//! from several connections, so the two writers race at the database as two servers would). The
//! instances are ticked by hand on an injected clock while the writers run on the runtime; the
//! transactions are planned by the item core and handed to the instances' apply phase
//! (`Effect::ItemTxn`), as every system does. `RO_TEST_DB_URL` is mandatory (db category, never
//! skipped).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use rand::SeedableRng;
use ro_content::{Content, Item, ItemBase, ItemDef};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, EconomyLogRow, MORPH_ARRAY_LEN,
    NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, PgEconomyLog, PgItemRepo, PgPool,
    StartGrant, StartItem,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    ItemDeps, WorldNotifier,
};
use ro_game::item::{
    Container, Counterpart, CountingSerials, EconomyReason, Exchange, Give, Inventory, NewItem,
    Receive, SlotRef, TxnAction, TxnId, TxnRequest, plan,
};
use ro_game::persist::{PersistConfig, spawn_writer};
use ro_game::player::AbnormalType;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{ActorId, PlayerId};
use ro_game::world::AdmissionId;
use ro_game::zone::TcpSessionDeps;
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, EconomyCounterpartKind,
};
use ro_util::{CharacterId, Clock, Gold, ItemId, ManualClock, NpcId, ZoneId};
use sqlx::AssertSqlSafe;
use tokio::sync::mpsc;

/// Test content rows (not the real tables).
/// The other side of the exchanges below: no character of the test (the log keeps its id without a
/// foreign key).
const CARA: CharacterId = CharacterId(99_999);
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
/// A stack at 200 and a single item at 600.
const POTION: ItemId = ItemId(930_021_000);
const SWORD: ItemId = ItemId(930_022_000);
const MERCHANT: NpcId = NpcId(7111);
const CAP: Gold = Gold(2_100_000_000);
/// How long a condition may take on the writers' runtime.
const GUARD: Duration = Duration::from_secs(20);

/// `economy_log.kind`.
const KIND_ITEM: i16 = 1;
const KIND_GOLD: i16 = 2;

async fn seed(pool: &PgPool) {
    let statements = [
        format!(
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO content.class_start VALUES ({RACE}, {KARUS}, 0, {CLASS}, 100, 60, 60, 40, 40, \
             0, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING"
        ),
        "INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned(),
        format!(
            "INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
             100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING"
        ),
    ];
    for sql in statements {
        sqlx::raw_sql(AssertSqlSafe(sql.clone()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    for item in [POTION, SWORD] {
        let item = item.0;
        // Every NOT NULL column of content.item with its zero value, the key set.
        sqlx::raw_sql(AssertSqlSafe(format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{item}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = 'item' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
             END $$"
        )))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("item {item}: {e}"));
    }
}

/// A stored character named `name` that carries `gold` and `items` (inventory slot, item, pieces,
/// serial).
async fn character(
    pool: &PgPool,
    name: &str,
    gold: i64,
    items: &[(i32, ItemId, i32, i64)],
) -> CharacterRow {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(pool.clone())
        .create(&format!("{name}Acc"), &hash)
        .await
        .unwrap();
    PgCharacterRepo::new(pool.clone())
        .create(&NewCharacter {
            account: account.id,
            name: name.to_owned(),
            nation: KARUS,
            race: RACE,
            class: CLASS,
            level: 1,
            experience: 0,
            health: 41,
            mana: 21,
            strength: 100,
            stamina: 60,
            dexterity: 60,
            intelligence: 40,
            charisma: 40,
            stat_points: 0,
            skill_points: [0; 11],
            zone_id: ZONE,
            position: Vec3::new(1.0, 2.0, 3.0),
            rotation_yaw: 0.0,
            appearance: Appearance {
                skin_color_index: 0,
                eye_index: 0,
                hair_index: 0,
                hair_color: 0,
                eye_color: 0,
                lip_edge_color: 0,
                lip_center_color: 0,
                eye_shadow_color: 0,
                eyelash_color: 0,
                head_tattoo_image_index: 0,
                tattoo_color: 0,
                mask_scalar: 0,
                fade_distance: 0,
                morph_array: vec![0; MORPH_ARRAY_LEN],
            },
            start: StartGrant {
                gold,
                items: items
                    .iter()
                    .map(|(slot, item, amount, serial)| StartItem {
                        serial: *serial,
                        item_id: item.0,
                        container: 2,
                        slot_number: *slot,
                        amount: *amount,
                        duration: 0,
                        item_flag: 0,
                        expiration_hours: None,
                    })
                    .collect(),
                ..StartGrant::default()
            },
            guessed_fields: vec![],
        })
        .await
        .unwrap()
}

fn row(id: ItemId, countable: i32, price: i64) -> ItemDef {
    ItemDef {
        buy_price: Gold(price),
        ..ItemDef::from_item(Item {
            item_id: id,
            extension_number: 0,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 1,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 0,
            countable,
        })
    }
}

fn content() -> Content {
    let mut builder = common::content_builder(common::dorion());
    for def in [row(POTION, 1, 200), row(SWORD, 0, 600)] {
        let id = def.item.item_id;
        builder = builder
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(def);
    }
    builder.build().unwrap()
}

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// One server: an instance whose persistence writer commits into the test database.
struct Server {
    instance: Instance,
    _inbound: mpsc::Sender<InstanceInput>,
    _writer: tokio::task::JoinHandle<()>,
}

fn server(pool: &PgPool, n: u32, content: &Arc<Content>, clock: &Arc<ManualClock>) -> Server {
    let (persist, writer) = spawn_writer(
        Arc::new(PgCharacterRepo::new(pool.clone())),
        Arc::new(PgItemRepo::new(pool.clone())),
        PersistConfig::default(),
        clock.clone() as Arc<dyn Clock>,
    );
    let (inbound, rx) = mpsc::channel(64);
    let (notifier, _) = mpsc::channel(1);
    let instance = Instance::new(
        InstanceId(n),
        InstanceDef {
            name: format!("Dorion {n}"),
            zone: ZoneId(ZONE),
            channel: u16::try_from(n).unwrap(),
        },
        InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: NonZeroUsize::new(64).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: 9000,
                    last: 9999,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(ro_game::nav::AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(notifier),
            session: TcpSessionDeps {
                content: content.clone(),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: ro_game::movement::SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: Arc::new(ro_game::world::NoTransfers),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist,
            save_interval: Duration::from_secs(3600),
            rng: Box::new(rand::rngs::StdRng::seed_from_u64(u64::from(n))),
            items: ItemDeps {
                serials: Some(Box::new(CountingSerials::starting_at(
                    1_000_000 * i64::from(n),
                ))),
                gold_carry_cap: CAP,
                pending_deadline: Duration::from_secs(30),
                test_shop_open: true,
                helper_every_channel: false,
                permissive_equip: false,
                seal_desk: None,
                shop_key: None,
                rewards: None,
                broken_pool: None,
            },
        },
        rx,
    );
    Server {
        instance,
        _inbound: inbound,
        _writer: writer,
    }
}

/// The stored character `id` enters `server` with what the database holds.
async fn enter(pool: &PgPool, server: &mut Server, id: CharacterId, content: &Content) -> PlayerId {
    let entry = PgCharacterRepo::new(pool.clone())
        .load_entry(id)
        .await
        .unwrap()
        .unwrap();
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = id;
    player.actor_id = ActorId::new(9000 + u64::try_from(id.0).unwrap()).unwrap();
    player.gold = Gold(entry.row.gold);
    player.inventory = Inventory::from_stored(&entry.items, &content.items).unwrap();
    player.weight.maximum = 5000;
    player.abnormal_type = AbnormalType::Normal;
    server
        .instance
        .add_player(player, AdmissionId::new(u64::try_from(id.0).unwrap()))
        .unwrap()
}

/// Plans `action` for `player` and hands it to the instance's apply phase.
fn propose(server: &mut Server, player: PlayerId, action: TxnAction, content: &Content) {
    let limits = server.instance.txn_limits(player).unwrap();
    let p = &server.instance.player(player).unwrap().player;
    let txn = plan(
        &p.inventory,
        p.gold,
        &content.items,
        &limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character: p.character,
            action,
        },
    )
    .unwrap();
    server
        .instance
        .apply(&mut vec![Effect::ItemTxn { player, txn }]);
}

/// Ticks every server (33 ms apart) until no player of them waits for an exchange or a
/// write-behind answer (`done` names what else must hold), within [`GUARD`].
async fn run_until(
    servers: &mut [&mut Server],
    clock: &Arc<ManualClock>,
    done: impl Fn(&[&mut Server]) -> bool,
) {
    let deadline = tokio::time::Instant::now() + GUARD;
    loop {
        clock.advance(Duration::from_millis(33));
        for s in servers.iter_mut() {
            s.instance.tick(clock.now());
        }
        if done(servers) {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "never happened");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

fn idle(servers: &[&mut Server]) -> bool {
    servers.iter().all(|s| {
        s.instance
            .players()
            .all(|(_, p)| !p.player.has_pending_txn())
    })
}

async fn stored_gold(pool: &PgPool, id: CharacterId) -> i64 {
    sqlx::query_scalar("SELECT gold FROM game.character WHERE character_id = $1")
        .bind(id.0)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// (slot, item, pieces, serial) of a character, by slot.
async fn stored_items(pool: &PgPool, id: CharacterId) -> Vec<(i32, i32, i32, i64)> {
    sqlx::query_as(
        "SELECT s.slot_number, i.item_id, i.amount, i.item_serial
         FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
         WHERE s.character_id = $1 ORDER BY s.container, s.slot_number",
    )
    .bind(id.0)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// How many rows and slots hold `serial`.
async fn copies(pool: &PgPool, serial: i64) -> (i64, i64) {
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM game.item_instance WHERE item_serial = $1")
            .bind(serial)
            .fetch_one(pool)
            .await
            .unwrap();
    let slots: i64 =
        sqlx::query_scalar("SELECT count(*) FROM game.inventory_slot WHERE item_serial = $1")
            .bind(serial)
            .fetch_one(pool)
            .await
            .unwrap();
    (rows, slots)
}

async fn log_rows(pool: &PgPool, id: CharacterId) -> Vec<EconomyLogRow> {
    PgEconomyLog::new(pool.clone()).rows_of(id).await.unwrap()
}

/// What a log row records, without its ids and time: kind, reason, item, amount, gold, counterpart
/// kind and id.
type Logged = (
    i16,
    i16,
    Option<i32>,
    Option<i32>,
    Option<i64>,
    Option<i16>,
    Option<i64>,
);

fn logged(rows: &[EconomyLogRow]) -> Vec<Logged> {
    rows.iter()
        .map(|r| {
            (
                r.kind,
                r.reason,
                r.item_id,
                r.amount,
                r.gold_delta,
                r.counterpart_kind,
                r.counterpart_id,
            )
        })
        .collect()
}

/// Gold and an inventory as (slot, item, pieces, serial), by slot.
type Held = (i64, Vec<(u16, i32, u32, i64)>);

fn held(server: &Server, player: PlayerId) -> Held {
    let p = &server.instance.player(player).unwrap().player;
    (
        p.gold.0,
        p.inventory
            .iter(Container::Inventory)
            .map(|(at, i)| (at.index(), i.item.0, i.amount, i.serial.0))
            .collect(),
    )
}

fn sale(at: SlotRef, count: u32, price: i64) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: vec![],
        give: vec![Give { at, count }],
        gold_delta: price,
        reason: EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationNpcSelling),
        counterpart: Counterpart::Npc(MERCHANT),
    })
}

/// The in-memory registry is per instance (spec 11.4 "registry scope"); the database is the one
/// place two instances share. One character loaded into both instances at once (a handover
/// barrier broken on purpose) sells its one sword in both: the conditional delete lets one sale
/// through, the sword is gone once and paid once. A ground item (D-2) picked up in both instances
/// in the same tick: the primary key stores its serial once and the other instance's insert is
/// refused as a dupe attempt.
#[tokio::test]
async fn two_instances_cannot_hold_one_serial() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    seed(pool).await;
    let content = Arc::new(content());
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    const SWORD_SERIAL: i64 = 77_001;
    let ann = character(pool, "SerialAnn", 0, &[(0, SWORD, 1, SWORD_SERIAL)]).await;
    let bob = character(pool, "SerialBob", 0, &[]).await;
    let mut a = server(pool, 1, &content, &clock);
    let mut b = server(pool, 2, &content, &clock);

    // One character in two instances: both sell the sword.
    let in_a = enter(pool, &mut a, ann.id, &content).await;
    let in_b = enter(pool, &mut b, ann.id, &content).await;
    propose(&mut a, in_a, sale(inv(0), 1, 120), &content);
    propose(&mut b, in_b, sale(inv(0), 1, 120), &content);
    assert!(a.instance.player(in_a).unwrap().player.has_pending_txn());
    assert!(b.instance.player(in_b).unwrap().player.has_pending_txn());
    run_until(&mut [&mut a, &mut b], &clock, idle).await;
    assert_eq!(
        copies(pool, SWORD_SERIAL).await,
        (0, 0),
        "the sword is gone"
    );
    assert_eq!(stored_gold(pool, ann.id).await, 120, "paid once");
    assert_eq!(
        logged(&log_rows(pool, ann.id).await),
        [
            (
                KIND_ITEM,
                i16::from(u8::from(
                    EItemDeleteOperationType::DeleteOperationNpcSelling
                )),
                Some(SWORD.0),
                Some(-1),
                None,
                Some(i16::from(u8::from(EconomyCounterpartKind::Npc))),
                Some(i64::from(MERCHANT.0)),
            ),
            (
                KIND_GOLD,
                i16::from(u8::from(EGoldLossType::NpcSell)),
                None,
                None,
                Some(120),
                Some(i16::from(u8::from(EconomyCounterpartKind::Npc))),
                Some(i64::from(MERCHANT.0)),
            ),
        ],
        "one sale's rows"
    );
    // Exactly one instance applied it; the other kept its stale copy in memory, which no write
    // can ever store again.
    let sold: Vec<bool> = [held(&a, in_a), held(&b, in_b)]
        .iter()
        .map(|(gold, items)| *gold == 120 && items.is_empty())
        .collect();
    assert_eq!(
        sold.iter().filter(|s| **s).count(),
        1,
        "one instance sold: {sold:?}"
    );
    let (stale, stale_player) = if sold[0] {
        (&mut b, in_b)
    } else {
        (&mut a, in_a)
    };
    assert_eq!(held(stale, stale_player).1.len(), 1, "the stale copy");
    propose(stale, stale_player, sale(inv(0), 1, 120), &content);
    let mut servers = [stale];
    run_until(&mut servers, &clock, idle).await;
    assert_eq!(copies(pool, SWORD_SERIAL).await, (0, 0));
    assert_eq!(stored_gold(pool, ann.id).await, 120, "never paid twice");
    assert_eq!(log_rows(pool, ann.id).await.len(), 2);

    // A ground item picked up in both instances in one tick (D-2): Bob's sword is dropped in A,
    // then Ann (in B, entered again from the database) and Bob (in A) insert it with its serial.
    let mut a = server(pool, 3, &content, &clock);
    let mut b = server(pool, 4, &content, &clock);
    let bob_in_a = enter(pool, &mut a, bob.id, &content).await;
    // Bob gets a sword first (a GM give), then gives it away.
    propose(
        &mut a,
        bob_in_a,
        TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(NewItem::plain(SWORD, 1, 0))],
            give: vec![],
            gold_delta: 0,
            reason: EconomyReason::ItemGain(EGiveItemType::GmCommand),
            counterpart: Counterpart::Gm,
        }),
        &content,
    );
    run_until(&mut [&mut a], &clock, idle).await;
    let given = *a
        .instance
        .player(bob_in_a)
        .unwrap()
        .player
        .inventory
        .get(inv(0))
        .unwrap();
    propose(
        &mut a,
        bob_in_a,
        TxnAction::Exchange(Exchange {
            receive: vec![],
            give: vec![Give {
                at: inv(0),
                count: 1,
            }],
            gold_delta: 0,
            reason: EconomyReason::Trade,
            counterpart: Counterpart::Player(CARA),
        }),
        &content,
    );
    run_until(&mut [&mut a], &clock, idle).await;
    assert_eq!(copies(pool, given.serial.0).await, (0, 0), "given away");
    let ann_in_b = enter(pool, &mut b, ann.id, &content).await;
    let take_over = || {
        TxnAction::Exchange(Exchange {
            receive: vec![Receive::Existing(given)],
            give: vec![],
            gold_delta: 0,
            reason: EconomyReason::Trade,
            counterpart: Counterpart::Player(CARA),
        })
    };
    propose(&mut a, bob_in_a, take_over(), &content);
    propose(&mut b, ann_in_b, take_over(), &content);
    run_until(&mut [&mut a, &mut b], &clock, idle).await;
    assert_eq!(copies(pool, given.serial.0).await, (1, 1), "stored once");
    let holders = [
        held(&a, bob_in_a).1.iter().any(|i| i.3 == given.serial.0),
        held(&b, ann_in_b).1.iter().any(|i| i.3 == given.serial.0),
    ];
    assert_eq!(
        holders.iter().filter(|h| **h).count(),
        1,
        "one instance holds it: {holders:?}"
    );
    let owner = if holders[0] { bob.id } else { ann.id };
    assert_eq!(
        stored_items(pool, owner).await,
        [(0, SWORD.0, 1, given.serial.0)]
    );
}

/// D-8 against the database: every committed Exchange writes its item rows and its gold row in its
/// own transaction, a Consume of gold its gold row, a Rearrange and a destroy none, and an
/// Exchange the database refuses writes none. Two characters run the same steps in two instances
/// at once; each one's rows are its own, and its stored gold and items are its start plus its rows
/// (less the destroyed sword and the piece taken behind the instance's back).
#[tokio::test]
async fn economy_log_matches_every_committed_exchange() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    seed(pool).await;
    let content = Arc::new(content());
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let names = ["LedgerAnn", "LedgerBob"];
    let mut rows = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let base = 88_000 + 10 * i64::try_from(n).unwrap();
        rows.push(
            character(
                pool,
                name,
                1_000,
                &[(0, POTION, 40, base + 1), (1, SWORD, 1, base + 2)],
            )
            .await,
        );
    }
    let mut a = server(pool, 1, &content, &clock);
    let mut b = server(pool, 2, &content, &clock);
    let pa = enter(pool, &mut a, rows[0].id, &content).await;
    let pb = enter(pool, &mut b, rows[1].id, &content).await;
    let steps: Vec<TxnAction> = vec![
        // A purchase.
        TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(NewItem::plain(SWORD, 1, 0))],
            give: vec![],
            gold_delta: -600,
            reason: EconomyReason::ItemGain(EGiveItemType::NpcShop),
            counterpart: Counterpart::Npc(MERCHANT),
        }),
        // A sale of part of a stack.
        sale(inv(0), 10, 400),
        // A pick-up of three potions into the stack, then of gold.
        TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(NewItem::plain(POTION, 3, 0))],
            give: vec![],
            gold_delta: 0,
            reason: EconomyReason::ItemGain(EGiveItemType::MonsterDrop),
            counterpart: Counterpart::Ground,
        }),
        TxnAction::Exchange(Exchange {
            receive: vec![],
            give: vec![],
            gold_delta: 50,
            reason: EconomyReason::Gold(EGoldLossType::NpcDrop),
            counterpart: Counterpart::Ground,
        }),
        // A gate's cost (a Consume of gold), a destroy and a move (no row).
        TxnAction::Pay {
            amount: Gold(30),
            reason: EGoldLossType::GateTeleport,
        },
        TxnAction::Destroy { at: inv(1) },
        TxnAction::Move {
            from: inv(0),
            to: inv(5),
        },
    ];
    for step in steps {
        propose(&mut a, pa, step.clone(), &content);
        propose(&mut b, pb, step, &content);
        run_until(&mut [&mut a, &mut b], &clock, idle).await;
    }
    // The write-behind changes are written behind: wait for the move.
    let deadline = tokio::time::Instant::now() + GUARD;
    for row in &rows {
        while !stored_items(pool, row.id)
            .await
            .iter()
            .any(|i| i.0 == 5 && i.1 == POTION.0)
        {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the move is never written"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    // A piece taken behind the instances' backs: memory holds one potion more than the database,
    // so a sale planned against memory is refused by the conditional write and writes no row.
    for (row, base) in rows.iter().zip([88_000i64, 88_010]) {
        sqlx::query("UPDATE game.item_instance SET amount = amount - 1 WHERE item_serial = $1")
            .bind(base + 1)
            .execute(pool)
            .await
            .unwrap();
        let items = stored_items(pool, row.id).await;
        assert!(items.iter().any(|i| i.0 == 5 && i.2 == 32), "{items:?}");
    }
    propose(&mut a, pa, sale(inv(5), 5, 200), &content);
    propose(&mut b, pb, sale(inv(5), 5, 200), &content);
    run_until(&mut [&mut a, &mut b], &clock, idle).await;

    let npc = Some(i16::from(u8::from(EconomyCounterpartKind::Npc)));
    let ground = Some(i16::from(u8::from(EconomyCounterpartKind::Ground)));
    let merchant = Some(i64::from(MERCHANT.0));
    let mut expected: Vec<Logged> = vec![
        (
            KIND_ITEM,
            i16::from(u8::from(EGiveItemType::NpcShop)),
            Some(SWORD.0),
            Some(1),
            None,
            npc,
            merchant,
        ),
        (
            KIND_GOLD,
            i16::from(u8::from(EGoldLossType::NpcBuy)),
            None,
            None,
            Some(-600),
            npc,
            merchant,
        ),
        (
            KIND_ITEM,
            i16::from(u8::from(
                EItemDeleteOperationType::DeleteOperationNpcSelling,
            )),
            Some(POTION.0),
            Some(-10),
            None,
            npc,
            merchant,
        ),
        (
            KIND_GOLD,
            i16::from(u8::from(EGoldLossType::NpcSell)),
            None,
            None,
            Some(400),
            npc,
            merchant,
        ),
        (
            KIND_ITEM,
            i16::from(u8::from(EGiveItemType::MonsterDrop)),
            Some(POTION.0),
            Some(3),
            None,
            ground,
            None,
        ),
        (
            KIND_GOLD,
            i16::from(u8::from(EGoldLossType::NpcDrop)),
            None,
            None,
            Some(50),
            ground,
            None,
        ),
        (
            KIND_GOLD,
            i16::from(u8::from(EGoldLossType::GateTeleport)),
            None,
            None,
            Some(-30),
            None,
            None,
        ),
    ];
    expected.sort_unstable();
    for (row, (server, player)) in rows.iter().zip([(&a, pa), (&b, pb)]) {
        let log = log_rows(pool, row.id).await;
        let mut got = logged(&log);
        got.sort_unstable();
        assert_eq!(
            got, expected,
            "{:?}: one row set per committed change",
            row.id
        );
        // The ledger: start plus the rows.
        let gold: i64 = log.iter().filter_map(|r| r.gold_delta).sum();
        assert_eq!(stored_gold(pool, row.id).await, 1_000 + gold);
        assert_eq!(stored_gold(pool, row.id).await, 820);
        let potions: i32 = log
            .iter()
            .filter(|r| r.item_id == Some(POTION.0))
            .filter_map(|r| r.amount)
            .sum();
        let swords: i32 = log
            .iter()
            .filter(|r| r.item_id == Some(SWORD.0))
            .filter_map(|r| r.amount)
            .sum();
        let items = stored_items(pool, row.id).await;
        let stored =
            |item: ItemId| -> i32 { items.iter().filter(|i| i.1 == item.0).map(|i| i.2).sum() };
        // Less the piece taken behind the instance's back and the destroyed sword (no rows).
        assert_eq!(stored(POTION), 40 + potions - 1);
        assert_eq!(stored(SWORD), 1 + swords - 1);
        // The refused sale changed nothing in memory either: its stale count stays.
        let (gold, held_items) = held(server, player);
        assert_eq!(gold, 820);
        assert!(
            held_items
                .iter()
                .any(|i| i.0 == 5 && i.1 == POTION.0 && i.2 == 33)
        );
    }
}
