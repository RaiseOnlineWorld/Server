//! Drop and loot against the database (plan Phase 3 Task 30 Step 2; D-1, D-2, D-8, K133,
//! `docs/data/tables/economy_log.md` §6): the pick-up of a box entry planned by `loot::pickup`
//! commits its item (or its gold) and its economy log row in one database transaction. Runs in the
//! rollback-mode database (`TestDb::tx`); `RO_TEST_DB_URL` is mandatory (db category, never
//! skipped).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{
    ChestChance, ChestLot, Content, DropReward, Item, ItemBase, ItemDef, Nation, SellingGroupId,
};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, EconomyLogRow, ItemRepo, MORPH_ARRAY_LEN,
    NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, PgEconomyLog, PgItemRepo, PgPool,
    StartGrant,
};

use ro_game::player::Player;

use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, EconomyCounterpartKind, ItemFlag,
};
use ro_protocol::structs::ItemRuinSlot;

/// The rune slots of a plain item, as the client sends them (the server ignores them).
fn no_runes() -> ItemRuinSlot {
    ro_game::item::wire::slot_info(&ro_game::player::ItemSlot::default()).ruin
}
use ro_util::{Gold, ItemId, NpcId};
use sqlx::AssertSqlSafe;

/// Test content rows (not the real tables).
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
/// A stackable potion at 200 and the `Carving Knife (+8)` of `fpl` §6.5 at 38400.
const POTION: ItemId = ItemId(930_011_000);
const KNIFE: ItemId = ItemId(930_012_000);
/// A chest whose one lot always gives two potions (fix round 1 of the task review, m-5).
const CHEST: ItemId = ItemId(930_013_000);
/// The potions of the chest's lot.
const CHEST_POTIONS: u32 = 2;
const LIST: SellingGroupId = SellingGroupId(253);
const MERCHANT: NpcId = NpcId(7111);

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
    for item in [POTION, KNIFE, CHEST] {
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

/// A stored character that carries `gold`.
async fn character(pool: &PgPool, gold: i64) -> CharacterRow {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(pool.clone())
        .create("LootTakerTest", &hash)
        .await
        .unwrap();
    PgCharacterRepo::new(pool.clone())
        .create(&NewCharacter {
            account: account.id,
            name: "LootTakerHero".to_owned(),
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
    for def in [row(POTION, 1, 200), row(KNIFE, 0, 38_400), row(CHEST, 1, 0)] {
        let id = def.item.item_id;
        builder = builder
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(def)
            .shop_row(LIST, id, 0);
    }
    builder
        .chest_lot(
            CHEST,
            ChestLot {
                slot_number: 1,
                reward: DropReward::Item(POTION),
                count: Some(CHEST_POTIONS),
                duration: None,
                expiration: None,
                item_flag: ItemFlag::ItemFlagNone,
                nation: Nation::All,
                level_minimum: 0,
                level_maximum: 0,
                chance: Some(ChestChance::BasisPoints(10_000)),
                is_active: true,
            },
        )
        .build()
        .unwrap()
}

fn at_time() -> Timestamp {
    Timestamp::from_second(1_800_000_000).unwrap()
}

async fn stored_gold(pool: &PgPool, row: &CharacterRow) -> i64 {
    sqlx::query_scalar("SELECT gold FROM game.character WHERE character_id = $1")
        .bind(row.id.0)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn stored_items(pool: &PgPool, row: &CharacterRow) -> Vec<(i32, i32, i32)> {
    sqlx::query_as(
        "SELECT s.slot_number, i.item_id, i.amount
         FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
         WHERE s.character_id = $1 ORDER BY s.container, s.slot_number",
    )
    .bind(row.id.0)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn log_rows(pool: &PgPool, row: &CharacterRow) -> Vec<EconomyLogRow> {
    PgEconomyLog::new(pool.clone())
        .rows_of(row.id)
        .await
        .unwrap()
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

/// Commits the transaction `txn` of `player` and applies it to `player` as the instance does after
/// the commit.
async fn commit(
    repo: &PgItemRepo,
    player: &mut Player,
    txn: &ro_game::item::ItemTxn,
    content: &Content,
) {
    let record = txn
        .to_record(
            &player.inventory,
            &content.items,
            Some(content.mechanics.gold_carry_cap()),
            at_time(),
        )
        .unwrap();
    repo.apply_txn(&record).await.unwrap();
    player.inventory.apply(txn, &content.items).unwrap();
    player.gold = Gold(player.gold.0 + txn.gold_delta());
}

#[tokio::test]
async fn pick_up_writes_the_item_and_its_log_in_one_transaction() {
    use ro_game::loot::pickup::plan_take;
    use ro_game::loot::{DropEntry, GOLD_ITEM};
    let db = TestDb::tx().await;
    let pool = db.pool();
    seed(pool).await;
    let stored = character(pool, 1_000).await;
    let repo = PgItemRepo::new(pool.clone());
    let content = content();
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = stored.id;
    player.gold = Gold(1_000);
    player.weight.maximum = 1000;

    // An item entry: three potions, created at the pick-up's commit.
    let potions = DropEntry {
        item: POTION,
        count: 3,
        ..DropEntry::EMPTY
    };
    let txn = plan_take(&player, &potions, &content, at_time())
        .unwrap()
        .unwrap();
    commit(&repo, &mut player, &txn, &content).await;
    assert_eq!(stored_items(pool, &stored).await, [(0, POTION.0, 3)]);
    // The gold entry: 1265 pieces (the first official pick-up, official-session-mining §12).
    let gold = DropEntry {
        item: GOLD_ITEM,
        count: 1265,
        ..DropEntry::EMPTY
    };
    let txn = plan_take(&player, &gold, &content, at_time())
        .unwrap()
        .unwrap();
    commit(&repo, &mut player, &txn, &content).await;
    assert_eq!(stored_gold(pool, &stored).await, 2_265);

    let ground = Some(i16::from(u8::from(EconomyCounterpartKind::Ground)));
    assert_eq!(
        logged(&log_rows(pool, &stored).await),
        [
            (
                KIND_ITEM,
                i16::from(u8::from(EGiveItemType::MonsterDrop)),
                Some(POTION.0),
                Some(3),
                None,
                ground,
                None
            ),
            (
                KIND_GOLD,
                i16::from(u8::from(EGoldLossType::NpcDrop)),
                None,
                None,
                Some(1265),
                ground,
                None
            ),
        ]
    );
    let _ = (
        KNIFE,
        MERCHANT,
        EItemDeleteOperationType::DeleteOperationNone,
        no_runes(),
    );
}

#[tokio::test]
async fn a_chest_opening_writes_its_exchange_rows_in_one_transaction() {
    use ro_game::item::{Container, SlotRef};
    use ro_game::loot::DropEntry;
    use ro_game::loot::pickup::plan_take;
    let db = TestDb::tx().await;
    let pool = db.pool();
    seed(pool).await;
    let stored = character(pool, 0).await;
    let repo = PgItemRepo::new(pool.clone());
    let content = content();
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = stored.id;
    player.weight.maximum = 1000;
    // The chest arrives from a box, then opens: one Exchange gives the chest and receives the lot.
    let chest = DropEntry {
        item: CHEST,
        count: 1,
        ..DropEntry::EMPTY
    };
    let txn = plan_take(&player, &chest, &content, at_time())
        .unwrap()
        .unwrap();
    commit(&repo, &mut player, &txn, &content).await;
    let at = SlotRef::new(Container::Inventory, 0).unwrap();
    let before = log_rows(pool, &stored).await.len();
    let txn = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || 1,
    )
    .unwrap();
    commit(&repo, &mut player, &txn, &content).await;
    let held: Vec<(i32, i32)> = stored_items(pool, &stored)
        .await
        .into_iter()
        .map(|(_, item, amount)| (item, amount))
        .collect();
    assert_eq!(held, [(POTION.0, i32::try_from(CHEST_POTIONS).unwrap())]);
    let rows = log_rows(pool, &stored).await;
    let mut written = logged(&rows[before..]);
    written.sort();
    let mut expected = vec![
        // The chest given: the removal's code with a negative amount.
        (
            KIND_ITEM,
            i16::from(u8::from(
                EItemDeleteOperationType::DeleteOperationItemExchange,
            )),
            Some(CHEST.0),
            Some(-1),
            None,
            None,
            None,
        ),
        // The lot received: the gain's code with a positive amount.
        (
            KIND_ITEM,
            i16::from(u8::from(EGiveItemType::ExchangeSystem)),
            Some(POTION.0),
            Some(i32::try_from(CHEST_POTIONS).unwrap()),
            None,
            None,
            None,
        ),
    ];
    expected.sort();
    assert_eq!(written, expected);
    // Both rows are the one commit's: the same time and the one Exchange's two sides.
    assert!(rows[before..].iter().all(|r| r.occurred_at == at_time()));
}
