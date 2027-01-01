//! What the tests of the clan, market and friend repositories share (Phase 6 Task 3): content rows, four
//! characters, and the same characters in Postgres and in memory. Each test binary uses a part of it.
#![allow(dead_code, reason = "shared by three test binaries")]

use std::num::{NonZeroI32, NonZeroI64};
use std::sync::Arc;

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, EconomyLogEntry, GoldChange,
    ItemOpRecord, ItemRepo, ItemRune, ItemTxnRecord, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, MemClanRepo, MemFriendRepo, MemMarketRepo, NewCharacter, NewItemRow,
    PasswordHash, PgAccountRepo, PgCashShop, PgCharacterRepo, PgClanRepo, PgFriendRepo, PgItemRepo,
    PgMarketRepo, PgPool, Place, ReasonCode, StartGrant,
};
use ro_util::{AccountId, CharacterId, ManualClock};
use sqlx::AssertSqlSafe;

pub const KARUS: i32 = 1;
pub const ELMORAD: i32 = 2;
const RACE: i32 = 12;
const OTHER_RACE: i32 = 22;
const CLASS: i32 = 101;
const OTHER_CLASS: i32 = 201;
pub const ZONE: i32 = 7000;
/// A stackable item, a single item and a second stackable one.
pub const POTION: i32 = 930_001;
pub const SWORD: i32 = 930_002;
pub const PLANK: i32 = 930_003;
/// Two capes and two buildings of the test content.
pub const CAPE: i16 = 7;
pub const OTHER_CAPE: i16 = 8;
pub const HALL: i32 = 1;

pub const INVENTORY: i16 = 2;
/// The carried-gold cap the tests pass.
pub const CAP: i64 = 2_100_000_000;
/// What every character starts with.
pub const GOLD: i64 = 100_000_000;
pub const LOYALTY: i64 = 5_000;
pub const ACTION_POINTS: i32 = 300;
/// The Rise Cash of the first account.
pub const CASH: i64 = 900;

/// Any reason: the repository stores it and does not read it.
pub fn reason(code: u16) -> ReasonCode {
    ReasonCode::new(code).unwrap()
}

/// Second `s` of the tests' time.
pub fn at(s: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + s).unwrap()
}

async fn seed(pool: &PgPool) {
    let mut statements =
        vec!["INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned()];
    for (race, nation, class) in [(RACE, KARUS, CLASS), (OTHER_RACE, ELMORAD, OTHER_CLASS)] {
        statements.push(format!(
            "INSERT INTO content.class_coefficient VALUES ({class}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ));
        statements.push(format!(
            "INSERT INTO content.class_start VALUES ({race}, {nation}, 0, {class}, 100, 60, 60, 40, 40, \
             0, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING"
        ));
    }
    statements.push(format!(
        "INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
         100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
         false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
         'test') ON CONFLICT DO NOTHING"
    ));
    for item in [POTION, SWORD, PLANK] {
        // Every NOT NULL column of content.item with its zero value, the key set.
        statements.push(format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{item}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = 'item' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
             END $$"
        ));
    }
    for cape in [CAPE, OTHER_CAPE] {
        statements.push(format!(
            "INSERT INTO content.clan_cape VALUES ({cape}, 1, 0, 0, '', 0, 0) ON CONFLICT DO NOTHING"
        ));
    }
    statements.push(format!(
        "INSERT INTO content.clan_building_type VALUES ({HALL}, 'Main Hall', 'Main Hall', 12) \
         ON CONFLICT DO NOTHING"
    ));
    for sql in statements {
        sqlx::raw_sql(AssertSqlSafe(sql.clone()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

pub fn new_character(account: AccountId, name: &str, nation: i32) -> NewCharacter {
    let (race, class) = if nation == KARUS {
        (RACE, CLASS)
    } else {
        (OTHER_RACE, OTHER_CLASS)
    };
    NewCharacter {
        account,
        name: name.to_owned(),
        nation,
        race,
        class,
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
            gold: GOLD,
            loyalty: LOYALTY,
            loyalty_monthly: LOYALTY,
            action_points: ACTION_POINTS,
            ..StartGrant::default()
        },
        guessed_fields: vec![],
    }
}

/// Four characters, each of an account of its own; the last one is of the other nation.
pub struct Cast {
    pub a: CharacterRow,
    pub b: CharacterRow,
    pub c: CharacterRow,
    pub foreigner: CharacterRow,
}

async fn cast(accounts: &impl AccountRepo, characters: &impl CharacterRepo) -> Cast {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let mut rows = Vec::new();
    for (name, nation) in [
        ("SocialA", KARUS),
        ("SocialB", KARUS),
        ("SocialC", KARUS),
        ("SocialD", ELMORAD),
    ] {
        let account = accounts.create(name, &hash).await.unwrap().id;
        let new = new_character(account, name, nation);
        rows.push(characters.create(&new).await.unwrap());
    }
    let [a, b, c, foreigner]: [CharacterRow; 4] = rows.try_into().unwrap();
    Cast { a, b, c, foreigner }
}

/// Reads an account's Rise Cash.
pub trait Wallet {
    fn cash_of(&self, account: AccountId) -> impl Future<Output = i64>;
}

impl Wallet for PgCashShop {
    async fn cash_of(&self, account: AccountId) -> i64 {
        self.cash(account).await.unwrap().unwrap()
    }
}

impl Wallet for MemAccountRepo {
    async fn cash_of(&self, account: AccountId) -> i64 {
        self.cash(account).unwrap()
    }
}

/// The repositories on Postgres.
pub struct Pg {
    pub db: TestDb,
    pub items: PgItemRepo,
    pub characters: PgCharacterRepo,
    pub market: PgMarketRepo,
    pub clans: PgClanRepo,
    pub friends: PgFriendRepo,
    pub cash: PgCashShop,
    pub cast: Cast,
}

pub async fn pg() -> Pg {
    let db = TestDb::pooled().await;
    let pool = db.pool().clone();
    seed(&pool).await;
    let characters = PgCharacterRepo::new(pool.clone());
    let cast = cast(&PgAccountRepo::new(pool.clone()), &characters).await;
    sqlx::query("UPDATE game.account SET cash = $2 WHERE account_id = $1")
        .bind(cast.a.account.0)
        .bind(CASH)
        .execute(&pool)
        .await
        .unwrap();
    Pg {
        items: PgItemRepo::new(pool.clone()),
        characters,
        market: PgMarketRepo::new(pool.clone()),
        clans: PgClanRepo::new(pool.clone()),
        friends: PgFriendRepo::new(pool.clone()),
        cash: PgCashShop::new(pool),
        cast,
        db,
    }
}

/// The repositories in memory.
pub struct Mem {
    pub accounts: Arc<MemAccountRepo>,
    pub characters: Arc<MemCharacterRepo>,
    pub market: Arc<MemMarketRepo>,
    pub clans: MemClanRepo,
    pub friends: MemFriendRepo,
    pub cast: Cast,
}

pub async fn mem() -> Mem {
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock));
    let cast = cast(&*accounts, &*characters).await;
    accounts.set_cash(cast.a.account, CASH);
    let market = Arc::new(MemMarketRepo::new(characters.clone()));
    Mem {
        clans: MemClanRepo::new(characters.clone(), market.clone()),
        friends: MemFriendRepo::new(characters.clone()),
        accounts,
        characters,
        market,
        cast,
    }
}

pub fn bag(slot_number: i32) -> Place {
    Place {
        container: INVENTORY,
        slot_number,
    }
}

pub fn item(serial: i64, item_id: i32, amount: i32) -> NewItemRow {
    NewItemRow {
        serial,
        item_id,
        amount,
        duration: 7,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 0,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    }
}

pub fn txn(character: CharacterId, ops: Vec<ItemOpRecord>) -> ItemTxnRecord {
    ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character,
        ops,
        gold: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(0),
        shop_order: None,
        reward: None,
        sign_in: None,
        bingo: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    }
}

/// A side of `character` that does `ops` and moves `gold`, with its log rows; each op moves pieces of
/// `item_id`.
pub fn side(
    character: CharacterId,
    ops: Vec<ItemOpRecord>,
    item_id: i32,
    gold: i64,
) -> ItemTxnRecord {
    let mut log: Vec<EconomyLogEntry> = ops
        .iter()
        .map(|op| {
            let (serial, pieces) = match op {
                ItemOpRecord::Create { item, .. } => (item.serial, item.amount),
                ItemOpRecord::Delete { serial, amount, .. } => (*serial, -amount),
                ItemOpRecord::SetAmount {
                    serial, from, to, ..
                } => (*serial, to - from),
                other => panic!("not used here: {other:?}"),
            };
            EconomyLogEntry::Item {
                serial,
                item_id,
                amount: NonZeroI32::new(pieces).unwrap(),
                reason: reason(20),
            }
        })
        .collect();
    let gold = NonZeroI64::new(gold);
    log.extend(gold.map(|delta| EconomyLogEntry::Gold {
        delta,
        reason: reason(4),
    }));
    ItemTxnRecord {
        gold: gold.map(|delta| GoldChange { delta, cap: CAP }),
        log,
        ..txn(character, ops)
    }
}

pub fn create(at: Place, item: NewItemRow) -> ItemOpRecord {
    ItemOpRecord::Create { at, item }
}

pub fn delete(at: Place, serial: i64, amount: i32) -> ItemOpRecord {
    ItemOpRecord::Delete { at, serial, amount }
}

pub fn set(at: Place, serial: i64, from: i32, to: i32) -> ItemOpRecord {
    ItemOpRecord::SetAmount {
        at,
        serial,
        from,
        to,
    }
}

/// Gives `character` items out of nothing.
pub async fn stock(items: &impl ItemRepo, character: CharacterId, ops: Vec<ItemOpRecord>) {
    items.apply_txn(&txn(character, ops)).await.unwrap();
}

/// What an entry of `character` loads: its gold and its items as (serial, container, slot, amount).
pub async fn entry(
    characters: &impl CharacterRepo,
    character: CharacterId,
) -> (i64, Vec<(i64, i16, i32, i32)>) {
    let entry = characters.load_entry(character).await.unwrap().unwrap();
    let items = entry
        .items
        .iter()
        .map(|i| (i.serial, i.container, i.slot_number, i.amount))
        .collect();
    (entry.row.gold, items)
}

/// Asserts that a record was refused by a check.
#[track_caller]
pub fn conflict<T: std::fmt::Debug>(result: Result<T, ro_db::SocialRepoError>) {
    assert!(
        matches!(result, Err(ro_db::SocialRepoError::Conflict(_))),
        "expected a conflict, got {result:?}"
    );
}
