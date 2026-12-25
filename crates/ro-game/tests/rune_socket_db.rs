//! The rune socket against the database (Phase 5 Task 3): the fee, the stone and the changed socket commit
//! in one transaction with their economy rows, a failed attempt commits the fee and the stone alone, and a
//! commit whose answer is lost leaves one of the two states and cannot be written twice. Runs in the
//! rollback-mode database (`TestDb::tx`); `RO_TEST_DB_URL` is mandatory (db category, never skipped).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{Content, Item, ItemBase, ItemDef, ItemGear, RuneBonusRow, RuneBonusTable};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, ItemRepo, ItemTxnRecord, MORPH_ARRAY_LEN,
    NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, PgEconomyLog, PgItemRepo, PgPool,
    StartGrant, StartItem,
};
use ro_game::item::rune::{RuneOutcome, RuneRequest, plan_rune};
use ro_game::item::{Container, Inventory, ItemInstance, ItemTxn, SlotRef};
use ro_game::player::Player;
use ro_game::random_stream::FRandomStream;
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType};
use ro_util::{CharacterId, Gold, ItemId, ItemSerial};
use sqlx::AssertSqlSafe;

/// Test content rows (not the real tables).
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
const BLADE: ItemId = ItemId(930_003_000);
const GENESIS: ItemId = ItemId(508_150_107);
const COMMON_RUNE: ItemId = ItemId(508_150_101);
const GOLD: i64 = 50_000_000;
/// The fees of a common item: opening a socket, and everything else.
const OPEN_FEE: i64 = 10_000_000;
const FEE: i64 = 1_000_000;
const HP: i32 = 30;

const BLADE_SERIAL: i64 = 88_001;
const GENESIS_SERIAL: i64 = 88_002;
const RUNES_SERIAL: i64 = 88_003;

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
    for item in [BLADE, GENESIS, COMMON_RUNE] {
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

/// The items of the character, in the database and in memory: a blade without a socket, a stone that
/// opens one, and three common runes.
const START: [(i32, ItemId, i32, i64); 3] = [
    (0, BLADE, 1, BLADE_SERIAL),
    (1, GENESIS, 1, GENESIS_SERIAL),
    (2, COMMON_RUNE, 3, RUNES_SERIAL),
];

fn content() -> Content {
    let row = |id, kind, slot, quality, countable| ItemDef {
        gear: ItemGear {
            quality,
            ..ItemGear::default()
        },
        ..ItemDef::from_item(Item {
            item_id: id,
            extension_number: 0,
            name: String::new(),
            kind,
            slot,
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
    };
    let mut builder = common::content_builder(common::dorion());
    for def in [
        row(BLADE, 21, 0, 1, 0),
        row(GENESIS, 97, 17, 0, 0),
        row(COMMON_RUNE, 97, 17, 0, 1),
    ] {
        builder = builder
            .item_base(ItemBase {
                item_base_id: ItemId(def.item.item_id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(def);
    }
    builder
        .rune_bonus(
            RuneBonusTable::OneHand,
            COMMON_RUNE.0,
            RuneBonusRow {
                kind: ERuinType::Hpbonus,
                minimum: HP,
                maximum: HP,
                weight: 800,
                flag: ERuinFlagType::None,
                limited: ERuinLimitedSlotType::None,
                lifetime_minutes: 0,
            },
        )
        .build()
        .unwrap()
}

fn at_time() -> Timestamp {
    Timestamp::from_second(1_800_000_000).unwrap()
}

/// The player of the stored character, with [`START`] in its inventory.
fn player(stored: &CharacterRow, content: &Content) -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = stored.id;
    player.gold = Gold(GOLD);
    player.weight.maximum = 1_000;
    let mut inventory = Inventory::new();
    for (slot, item, amount, serial) in START {
        let at = SlotRef::new(Container::Inventory, u16::try_from(slot).unwrap()).unwrap();
        let amount = u32::try_from(amount).unwrap();
        let held = ItemInstance::plain(ItemSerial(serial), item, amount, 0);
        let is_stack = content.items.get(item).unwrap().is_stack();
        inventory.place(at, held, is_stack).unwrap();
    }
    player.inventory = inventory;
    player
}

/// The transaction of the first attempt with the stone in `stone_slot` that has the wanted `outcome`,
/// and its record.
fn attempt(
    player: &Player,
    content: &Content,
    stone_slot: u8,
    outcome: fn(&RuneOutcome) -> bool,
) -> (ItemTxn, ItemTxnRecord) {
    let request = RuneRequest {
        item_slot: 0,
        socket: 1,
        stone_slot,
    };
    let attempt = plan_rune(player, request, content, at_time()).unwrap();
    let plan = (0..1_000)
        .map(|seed| {
            attempt
                .roll(&mut FRandomStream::with_seed(seed), at_time())
                .unwrap()
        })
        .find(|plan| outcome(&plan.outcome))
        .expect("the outcome in 1000 rolls");
    let txn = attempt.transaction(player, content, &plan).unwrap();
    let cap = Some(content.mechanics.gold_carry_cap());
    let record = txn
        .to_record(&player.inventory, &content.items, cap, at_time())
        .unwrap();
    (txn, record)
}

/// What the instance does after the commit.
fn follow(player: &mut Player, txn: &ItemTxn, content: &Content) {
    player.inventory.apply(txn, &content.items).unwrap();
    player.gold = Gold(player.gold.0 + txn.gold_delta());
}

/// (slot, item, pieces, first socket open, its type, its value) of a character, by slot.
type Stored = (i32, i32, i32, bool, i16, i32);

async fn stored(pool: &PgPool, id: CharacterId) -> (i64, Vec<Stored>) {
    let gold = sqlx::query_scalar("SELECT gold FROM game.character WHERE character_id = $1")
        .bind(id.0)
        .fetch_one(pool)
        .await
        .unwrap();
    let items = sqlx::query_as(
        "SELECT s.slot_number, i.item_id, i.amount, i.is_rune1_slot_open, i.rune1_type, i.rune1_value
         FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
         WHERE s.character_id = $1 ORDER BY s.container, s.slot_number",
    )
    .bind(id.0)
    .fetch_all(pool)
    .await
    .unwrap();
    (gold, items)
}

/// What memory holds, in the form of [`stored`].
fn remembered(player: &Player) -> (i64, Vec<Stored>) {
    let items = player
        .inventory
        .all()
        .map(|entry| {
            let rune = entry.item.runes[0];
            (
                i32::from(entry.at.index()),
                entry.item.item.0,
                i32::try_from(entry.item.amount).unwrap(),
                rune.is_open,
                i16::from(u8::from(rune.kind)),
                rune.value,
            )
        })
        .collect();
    (player.gold.0, items)
}

/// The economy rows of a character: kind, reason, item, pieces, gold; sorted.
async fn logged(
    pool: &PgPool,
    id: CharacterId,
) -> Vec<(i16, i16, Option<i32>, Option<i32>, Option<i64>)> {
    let rows = PgEconomyLog::new(pool.clone()).rows_of(id).await.unwrap();
    let mut rows: Vec<_> = rows
        .iter()
        .map(|r| (r.kind, r.reason, r.item_id, r.amount, r.gold_delta))
        .collect();
    rows.sort_unstable();
    rows
}

const UNLOCKED: i16 = 1;
const HP_BONUS: i16 = 3;

#[tokio::test]
async fn fee_stone_and_rune_commit_together() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    seed(pool).await;
    let row = character(pool, "RuneSmith", GOLD, &START).await;
    let repo = PgItemRepo::new(pool.clone());
    let content = content();
    let mut player = player(&row, &content);
    assert_eq!(
        stored(pool, row.id).await,
        remembered(&player),
        "vacuum guard"
    );

    // A socket is opened: the stone is gone, the blade has an empty socket.
    let (txn, record) = attempt(&player, &content, 1, |o| *o == RuneOutcome::Opened);
    repo.apply_txn(&record).await.unwrap();
    follow(&mut player, &txn, &content);
    let expected = (
        GOLD - OPEN_FEE,
        vec![
            (0, BLADE.0, 1, true, UNLOCKED, 0),
            (2, COMMON_RUNE.0, 3, false, 0, 0),
        ],
    );
    assert_eq!(stored(pool, row.id).await, expected);
    assert_eq!(remembered(&player), expected);

    // A failed attempt: the fee and one stone, the blade as it was, its serial too.
    let blade = player.inventory.all().next().unwrap().item.serial;
    let (txn, record) = attempt(&player, &content, 2, |o| *o == RuneOutcome::Failed);
    repo.apply_txn(&record).await.unwrap();
    follow(&mut player, &txn, &content);
    let expected = (
        GOLD - OPEN_FEE - FEE,
        vec![
            (0, BLADE.0, 1, true, UNLOCKED, 0),
            (2, COMMON_RUNE.0, 2, false, 0, 0),
        ],
    );
    assert_eq!(stored(pool, row.id).await, expected);
    assert_eq!(remembered(&player), expected);
    assert_eq!(player.inventory.all().next().unwrap().item.serial, blade);

    // One that works: the bonus stands in the socket.
    let (txn, record) = attempt(&player, &content, 2, |o| {
        matches!(o, RuneOutcome::Written(_))
    });
    repo.apply_txn(&record).await.unwrap();
    follow(&mut player, &txn, &content);
    let expected = (
        GOLD - OPEN_FEE - 2 * FEE,
        vec![
            (0, BLADE.0, 1, true, HP_BONUS, HP),
            (2, COMMON_RUNE.0, 1, false, 0, 0),
        ],
    );
    assert_eq!(stored(pool, row.id).await, expected);
    assert_eq!(remembered(&player), expected);

    // DeleteOperationItemExchange 13, ChangeItemModule 25, RuneCost 16.
    let item = |reason, id: ItemId, pieces| (1, reason, Some(id.0), Some(pieces), None);
    let fee = |gold: i64| (2, 16, None, None, Some(-gold));
    let mut expected = vec![
        item(13, GENESIS, -1),
        item(13, COMMON_RUNE, -1),
        item(13, COMMON_RUNE, -1),
        item(13, BLADE, -1),
        item(13, BLADE, -1),
        item(25, BLADE, 1),
        item(25, BLADE, 1),
        fee(OPEN_FEE),
        fee(FEE),
        fee(FEE),
    ];
    expected.sort_unstable();
    assert_eq!(logged(pool, row.id).await, expected);
}

/// The commit may stand although its answer was lost, or not: the player loads one of the two states whole,
/// and the same record written once more is refused in the first case.
#[tokio::test]
async fn an_unknown_outcome_neither_doubles_nor_loses_the_stone() {
    for (name, committed) in [("RuneLost", true), ("RuneNever", false)] {
        let db = TestDb::tx().await;
        let pool = db.pool();
        seed(pool).await;
        let row = character(pool, name, GOLD, &START).await;
        let repo = PgItemRepo::new(pool.clone());
        let content = content();
        let mut player = player(&row, &content);
        let before = remembered(&player);
        let (txn, record) = attempt(&player, &content, 1, |o| *o == RuneOutcome::Opened);
        if committed {
            repo.apply_txn(&record).await.unwrap();
            follow(&mut player, &txn, &content);
        }
        let expected = remembered(&player);
        assert_eq!(expected == before, !committed, "vacuum guard");
        assert_eq!(stored(pool, row.id).await, expected);
        let blades = expected.1.iter().filter(|item| item.1 == BLADE.0).count();
        assert_eq!(blades, 1);

        let again = repo.apply_txn(&record).await;
        assert_eq!(again.is_err(), committed, "{again:?}");
        if committed {
            assert_eq!(
                stored(pool, row.id).await,
                expected,
                "nothing is taken twice"
            );
        }
    }
}
