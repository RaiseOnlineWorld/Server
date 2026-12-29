//! `ro_db::character_export` (K245 (1), Phase 8): a character changes its account in one transaction or not at all.

use super::*;
use jiff::Timestamp;
use ro_db::character_export::{
    EXPORT_SCROLL, ExportCode, ExportError, ExportRefusal, PgCharacterExport,
};
use ro_db::{AccountAuthority, ReasonCode};
use sqlx::AssertSqlSafe;

const BEGIN: i64 = 1_797_000_000;
const SCROLL: i64 = 9_001;
const SWORD: i32 = 120_010_041;

fn at(hour: i64) -> Timestamp {
    Timestamp::from_second(BEGIN + hour * 3_600).unwrap()
}

/// The code of `n`: a code takes the low five bits of each byte, so `n` below 32 keeps the codes apart.
fn code(n: u8) -> ExportCode {
    assert!(n < 32, "code {n} would be the code of {}", n & 31);
    ExportCode::of_random([n; 20])
}

fn reason() -> ReasonCode {
    ReasonCode::new(1007).unwrap()
}

/// Ali's hero with a scroll and a sword, and Kaan, who has a character of the same nation.
struct World {
    db: TestDb,
    exports: PgCharacterExport,
    characters: PgCharacterRepo,
    ali: AccountId,
    kaan: AccountId,
    hero: CharacterId,
}

async fn world() -> World {
    let db = seeded_db().await;
    let characters = PgCharacterRepo::new(db.pool().clone());
    let (ali, kaan) = (account(&db, "Ali").await.id, account(&db, "Kaan").await.id);
    let hero = characters
        .create(&new_character(ali, "Alihero", KARUS))
        .await
        .unwrap()
        .id;
    characters
        .create(&new_character(kaan, "Kaanhero", KARUS))
        .await
        .unwrap();
    let w = World {
        exports: PgCharacterExport::new(db.pool().clone()),
        characters,
        db,
        ali,
        kaan,
        hero,
    };
    for item in [EXPORT_SCROLL, SWORD] {
        w.exec(&format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{item}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' AND table_name = 'item' \
             AND is_nullable = 'NO' AND column_default IS NULL; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); END $$"
        ))
        .await;
    }
    w.item(SCROLL, EXPORT_SCROLL, 7).await;
    w.item(SCROLL + 1, SWORD, 8).await;
    w
}

impl World {
    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(self.db.pool())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }

    async fn item(&self, serial: i64, item: i32, slot: i32) {
        self.exec(&format!(
            "BEGIN; INSERT INTO game.item_instance (item_serial, item_id, amount) VALUES ({serial}, {item}, 1); \
             INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number) \
             VALUES ({serial}, 2, {}, {slot}); COMMIT",
            self.hero.0
        ))
        .await;
    }

    async fn give(&self, n: u8) -> Result<(), ExportRefusal> {
        match self
            .exports
            .give(self.ali, self.hero, &code(n), at(0))
            .await
        {
            Ok(_) => Ok(()),
            Err(ExportError::Refused(refusal)) => Err(refusal),
            // Diagnostic (p8-fix3: a duplicate `code_hash`): the rows of the table when it happened.
            Err(error) => panic!("give {n}: {error}; rows: {}", self.dump().await),
        }
    }

    /// Every row of `game.character_export`, for a failure message.
    async fn dump(&self) -> String {
        let rows: Vec<(i64, i64, i64, String, bool, bool)> = sqlx::query_as(
            "SELECT character_export_id, character_id, from_account_id, \
                    left(encode(code_hash, 'hex'), 12), imported_at IS NOT NULL, cancelled_at IS NOT NULL \
             FROM game.character_export ORDER BY character_export_id",
        )
        .fetch_all(self.db.pool())
        .await
        .unwrap();
        format!("{rows:?}")
    }

    async fn take(&self, by: AccountId, n: u8, hour: i64) -> Result<(), ExportRefusal> {
        match self.exports.take(by, &code(n), at(hour), reason()).await {
            Ok(_) => Ok(()),
            Err(ExportError::Refused(refusal)) => Err(refusal),
            Err(error) => panic!("take {n}: {error}; rows: {}", self.dump().await),
        }
    }

    async fn names(&self, account: AccountId) -> Vec<String> {
        let rows = self.characters.list(account).await.unwrap();
        rows.into_iter().map(|row| row.name).collect()
    }

    /// The serials the hero holds.
    async fn items(&self) -> Vec<i64> {
        sqlx::query_scalar(
            "SELECT item_serial FROM game.inventory_slot WHERE character_id = $1 ORDER BY 1",
        )
        .bind(self.hero.0)
        .fetch_all(self.db.pool())
        .await
        .unwrap()
    }
}

fn refusal<T>(result: Result<T, ExportError>) -> Result<(), ExportRefusal> {
    match result {
        Ok(_) => Ok(()),
        Err(ExportError::Refused(refusal)) => Err(refusal),
        Err(error) => panic!("{error}"),
    }
}

#[tokio::test]
async fn a_character_moves_with_its_things_and_the_scroll_is_used_up() {
    let w = world().await;
    assert_eq!(w.give(1).await, Ok(()));
    // On its way: in no list, and nobody can enter it.
    assert_eq!(w.names(w.ali).await, Vec::<String>::new());
    assert!(w.characters.load(w.hero).await.unwrap().is_none());
    assert!(w.characters.load_entry(w.hero).await.unwrap().is_none());
    assert_eq!(
        w.items().await,
        [SCROLL, SCROLL + 1],
        "nothing is taken yet"
    );
    let (own, open) = w.exports.of_account(w.ali, at(0)).await.unwrap();
    assert!(own.is_empty());
    assert_eq!(
        (open[0].character.character, open[0].expires_at),
        (w.hero, at(24))
    );
    assert_eq!(
        w.exports.under(&code(1), at(1)).await.unwrap(),
        Some(w.hero)
    );

    assert_eq!(w.take(w.kaan, 1, 1).await, Ok(()));
    assert_eq!(w.names(w.kaan).await, ["Kaanhero", "Alihero"]);
    assert_eq!(w.names(w.ali).await, Vec::<String>::new());
    assert_eq!(w.items().await, [SCROLL + 1]);
    let row = w.characters.load(w.hero).await.unwrap().unwrap();
    assert_eq!((row.account, row.slot), (w.kaan, 1));
    // The code is used once.
    assert_eq!(w.take(w.kaan, 1, 1).await, Err(ExportRefusal::NoSuchCode));
    let events: Vec<(i64, i16, i64)> = sqlx::query_as(
        "SELECT account_id, kind, character_id FROM game.account_event ORDER BY account_event_id",
    )
    .fetch_all(w.db.pool())
    .await
    .unwrap();
    let (ali, kaan, hero) = (w.ali.0, w.kaan.0, w.hero.0);
    assert_eq!(events, [(ali, 18, hero), (ali, 20, hero), (kaan, 21, hero)]);
    let used: Vec<(i64, i32, i16)> = sqlx::query_as(
        "SELECT item_serial, amount, reason FROM game.economy_log WHERE character_id = $1",
    )
    .bind(hero)
    .fetch_all(w.db.pool())
    .await
    .unwrap();
    assert_eq!(used, [(SCROLL, -1, 1007)]);
}

/// The database holds the hash of a code and nothing it could be made from.
#[tokio::test]
async fn the_code_itself_is_stored_nowhere() {
    let w = world().await;
    w.give(1).await.unwrap();
    let row: String =
        sqlx::query_scalar("SELECT row_to_json(e)::text FROM game.character_export e")
            .fetch_one(w.db.pool())
            .await
            .unwrap();
    let shown = code(1).shown();
    for part in [shown.clone(), shown.replace('-', "")] {
        assert!(!row.contains(&part), "{row}");
    }
}

#[tokio::test]
async fn the_owner_takes_it_back_and_the_code_is_dead() {
    let w = world().await;
    w.give(1).await.unwrap();
    assert_eq!(w.give(2).await, Err(ExportRefusal::UnderWay));
    let back = |account| w.exports.take_back(account, w.hero, at(1));
    assert_eq!(refusal(back(w.kaan).await), Err(ExportRefusal::NoSuchCode));
    assert_eq!(refusal(back(w.ali).await), Ok(()));
    assert_eq!(w.names(w.ali).await, ["Alihero"]);
    assert_eq!(w.take(w.kaan, 1, 1).await, Err(ExportRefusal::NoSuchCode));
    // A second code for the same character is another transfer.
    assert_eq!(w.give(2).await, Ok(()));
    assert_eq!(w.take(w.kaan, 2, 1).await, Ok(()));
}

/// P9-586: a closed or banned owner takes nothing back, although its panel session may outlive the ban;
/// open again, it can.
#[tokio::test]
async fn a_closed_owner_takes_nothing_back() {
    let w = world().await;
    w.give(1).await.unwrap();
    let status = |status: &'static str| {
        sqlx::query("UPDATE game.account SET status = $2 WHERE account_id = $1")
            .bind(w.ali.0)
            .bind(status)
            .execute(w.db.pool())
    };
    status("closed").await.unwrap();
    let back = || w.exports.take_back(w.ali, w.hero, at(1));
    assert_eq!(refusal(back().await), Err(ExportRefusal::NotYours));
    status("active").await.unwrap();
    assert_eq!(
        refusal(back().await),
        Ok(()),
        "vacuum guard: the open owner takes it back"
    );
}

#[tokio::test]
async fn an_expired_code_moves_nothing_and_the_character_waits_for_its_owner() {
    let w = world().await;
    w.give(1).await.unwrap();
    assert_eq!(w.exports.under(&code(1), at(24)).await.unwrap(), None);
    assert_eq!(w.take(w.kaan, 1, 24).await, Err(ExportRefusal::NoSuchCode));
    assert!(w.characters.load(w.hero).await.unwrap().is_none());
    refusal(w.exports.take_back(w.ali, w.hero, at(30)).await).unwrap();
    assert_eq!(w.names(w.ali).await, ["Alihero"]);
}

#[tokio::test]
async fn the_other_account_must_fit() {
    let w = world().await;
    let accounts = PgAccountRepo::new(w.db.pool().clone());
    let stranger = account(&w.db, "Yabanci").await.id;
    w.give(1).await.unwrap();
    assert_eq!(w.take(w.ali, 1, 1).await, Err(ExportRefusal::OwnAccount));
    assert_eq!(
        w.take(stranger, 1, 1).await,
        Err(ExportRefusal::OtherNation)
    );
    w.characters
        .create(&new_character(stranger, "Yabanci", ELMORAD))
        .await
        .unwrap();
    assert_eq!(
        w.take(stranger, 1, 1).await,
        Err(ExportRefusal::OtherNation)
    );
    for name in ["Kaanbir", "Kaaniki", "Kaanuc"] {
        w.characters
            .create(&new_character(w.kaan, name, KARUS))
            .await
            .unwrap();
    }
    assert_eq!(w.take(w.kaan, 1, 1).await, Err(ExportRefusal::NoFreePlace));
    accounts.set_authority("Kaan", 250).await.unwrap();
    assert_eq!(w.take(w.kaan, 1, 1).await, Err(ExportRefusal::NotYours));
    assert_eq!(w.items().await, [SCROLL, SCROLL + 1], "nothing was changed");
}

/// Each thing that holds a character back, at the gift and again at the taking: the last save may bring it.
#[tokio::test]
async fn what_holds_a_character_back_is_looked_at_twice() {
    let hero = "(SELECT character_id FROM game.character WHERE name = 'Alihero')";
    let sword = SCROLL + 1;
    let flag = |flag: i32| {
        (
            format!("UPDATE game.item_instance SET item_flag = {flag} WHERE item_serial = {sword}"),
            format!("UPDATE game.item_instance SET item_flag = 0 WHERE item_serial = {sword}"),
        )
    };
    let punish = |owner: &str, id: &str| {
        (
            format!(
                "INSERT INTO game.character_punishment ({owner}, punishment_type, starts_at) \
                 VALUES ({id}, 2, to_timestamp({BEGIN}))"
            ),
            "DELETE FROM game.character_punishment".to_owned(),
        )
    };
    let ali = "(SELECT account_id FROM game.account WHERE login_name = 'Ali')";
    let cases = [
        (flag(3), ExportRefusal::LockedItem),
        (flag(13), ExportRefusal::LockedItem),
        (flag(1), ExportRefusal::LockedItem),
        (punish("character_id", hero), ExportRefusal::Punished),
        (punish("account_id", ali), ExportRefusal::Punished),
        (
            (
                "UPDATE game.character SET zone_id = 5500 WHERE name = 'Alihero'".to_owned(),
                "UPDATE game.character SET zone_id = 7000 WHERE name = 'Alihero'".to_owned(),
            ),
            ExportRefusal::Punished,
        ),
        (
            (
                format!(
                    "UPDATE game.inventory_slot SET container = 3 WHERE item_serial = {SCROLL}"
                ),
                format!(
                    "UPDATE game.inventory_slot SET container = 2 WHERE item_serial = {SCROLL}"
                ),
            ),
            ExportRefusal::NoScroll,
        ),
        // Sent to Exile Island and never arrived: the time is over by the clock, the sentence is not.
        (
            (
                format!(
                    "INSERT INTO game.character_punishment \
                         (character_id, punishment_type, parameters, starts_at, ends_at) \
                     VALUES ({hero}, 9, 'exile_island', to_timestamp({BEGIN} - 900), to_timestamp({BEGIN} - 300))"
                ),
                "DELETE FROM game.character_punishment".to_owned(),
            ),
            ExportRefusal::Punished,
        ),
        // Banned after the code was made.
        (
            (
                "UPDATE game.account SET status = 'closed' WHERE login_name = 'Ali'".to_owned(),
                "UPDATE game.account SET status = 'active' WHERE login_name = 'Ali'".to_owned(),
            ),
            ExportRefusal::NotYours,
        ),
        (
            (
                "UPDATE game.account SET authority = 255 WHERE login_name = 'Ali'".to_owned(),
                "UPDATE game.account SET authority = 1 WHERE login_name = 'Ali'".to_owned(),
            ),
            ExportRefusal::NotYours,
        ),
    ];
    let w = world().await;
    for (n, ((stop, free), expected)) in (1_u8..).zip(cases) {
        w.exec(&stop).await;
        assert_eq!(w.give(n).await, Err(expected), "{stop}");
        w.exec(&free).await;
        assert_eq!(w.give(n).await, Ok(()), "{free}");
        w.exec(&stop).await;
        assert_eq!(w.take(w.kaan, n, 1).await, Err(expected), "{stop}");
        w.exec(&free).await;
        refusal(w.exports.take_back(w.ali, w.hero, at(1)).await).unwrap();
    }
    // One soulbound item goes along, two do not.
    w.exec(&flag(12).0).await;
    assert_eq!(w.give(30).await, Ok(()));
    refusal(w.exports.take_back(w.ali, w.hero, at(1)).await).unwrap();
    w.exec(&format!(
        "UPDATE game.item_instance SET item_flag = 12 WHERE item_serial = {SCROLL}"
    ))
    .await;
    assert_eq!(w.give(31).await, Err(ExportRefusal::TooManySoulbound));
}

/// Writes each `(what is written, what then holds the hero back, what frees it again)` and gives the hero with code
/// 2, 3, ... after each: refused while the row holds it back, given once it is freed. A case without a refusal
/// holds nobody.
async fn held_and_freed(w: &World, cases: Vec<(String, Option<ExportRefusal>, String)>) {
    for (n, (stop, expected, free)) in (2_u8..).zip(cases) {
        w.exec(&stop).await;
        if let Some(expected) = expected {
            assert_eq!(w.give(n).await, Err(expected), "{stop}");
            w.exec(&free).await;
        }
        assert_eq!(w.give(n).await, Ok(()), "{stop} / {free}");
        refusal(w.exports.take_back(w.ali, w.hero, at(1)).await).unwrap();
    }
}

/// The tables of `cases` that have a row holding the hero back, of `tables`.
fn held_by(tables: &[&str], cases: &[(String, Option<ExportRefusal>, String)]) -> Vec<String> {
    tables
        .iter()
        .filter(|table| {
            let named = format!("{table} ");
            cases
                .iter()
                .any(|(stop, refusal, _)| refusal.is_some() && stop.contains(&named))
        })
        .map(|table| (*table).to_owned())
        .collect()
}

/// Phase 6's tables (G-P8-67): each row that holds a character back, and the same row in the state in which it no
/// longer does: a member of a clan, the leader of one, a hired merchant, goods for sale, a buy order and the My
/// Orders box. Rows of somebody else hold nobody.
#[tokio::test]
async fn a_clan_and_the_market_hold_a_character_back() {
    let w = world().await;
    assert_eq!(w.give(1).await, Ok(()), "empty tables hold nobody");
    refusal(w.exports.take_back(w.ali, w.hero, at(1)).await).unwrap();
    let hero = w.hero.0;
    let other: i64 =
        sqlx::query_scalar("SELECT character_id FROM game.character WHERE name = 'Kaanhero'")
            .fetch_one(w.db.pool())
            .await
            .unwrap();
    // The moment of the gift, at(0), in SQL.
    let now = format!("to_timestamp({BEGIN})");
    let clan = |name: &str, leader: i64| {
        format!(
            "INSERT INTO game.clan (name, nation, type_flag, grade, notice, description, symbol, \
                 application_type, minimum_level, minimum_points, leader_character_id, created_at) \
             SELECT '{name}', nation, 0, 0, '', '', 0, 0, 0, 0, character_id, {now} \
             FROM game.character WHERE character_id = {leader}"
        )
    };
    let member = |character: i64, clan: &str| {
        format!(
            "INSERT INTO game.clan_member (character_id, clan_id, authority, joined_at) \
             SELECT {character}, clan_id, 1, {now} FROM game.clan WHERE name = '{clan}'"
        )
    };
    let stall = |character: i64| {
        format!(
            "INSERT INTO game.market_stall (character_id, zone_id, channel, position_x, position_y, \
                 position_z, yaw, title, opened_at, closes_at) \
             SELECT character_id, zone_id, 1, 0, 0, 0, 0, 'Pazar', {now}, {now} + INTERVAL '1 hour' \
             FROM game.character WHERE character_id = {character}"
        )
    };
    // EPazarOpType 3 (BuyPazar): two swords at 10 gold each, their 20 gold held.
    let buy_order = |id: i64, character: i64| {
        format!(
            "INSERT INTO game.market_listing (market_listing_id, character_id, kind, item_id, unit_price, \
                 amount_left, escrow_gold, listed_at) \
             VALUES ({id}, {character}, 3, {SWORD}, 10, 2, 20, {now})"
        )
    };
    // Sold goods' gold in the My Orders box, 5 of it taxed.
    let claim = |character: i64| {
        format!(
            "INSERT INTO game.market_claim (character_id, reason, gold, tax, created_at) \
             VALUES ({character}, 1, 100, 5, {now})"
        )
    };
    // A sword of the hero on sale (EPazarOpType 2, SellPazar), lying in its seller's container 100 (game/0234).
    let on_sale = SCROLL + 50;
    let cases: Vec<(String, Option<ExportRefusal>, String)> = vec![
        // A member of a clan another one leads; then it leaves.
        (
            format!("{}; {}", clan("Ocak", other), member(hero, "Ocak")),
            Some(ExportRefusal::InAClan),
            format!("DELETE FROM game.clan_member WHERE character_id = {hero}"),
        ),
        // The leader of a clan, without a member row; then the clan is disbanded.
        (
            clan("Kale", hero),
            Some(ExportRefusal::InAClan),
            format!("UPDATE game.clan SET disbanded_at = {now} WHERE name = 'Kale'"),
        ),
        // A hired merchant in the world; then it is closed.
        (
            stall(hero),
            Some(ExportRefusal::OnTheMarket),
            format!("DELETE FROM game.market_stall WHERE character_id = {hero}"),
        ),
        // Goods for sale on the marketplace; then they are sold.
        (
            format!(
                "INSERT INTO game.item_instance (item_serial, item_id, amount) VALUES ({on_sale}, {SWORD}, 1); \
                 INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number) \
                 VALUES ({on_sale}, 100, {hero}, 0); \
                 INSERT INTO game.market_listing (market_listing_id, character_id, kind, item_id, unit_price, \
                     amount_left, item_serial, escrow_gold, listed_at) \
                 VALUES (1, {hero}, 2, {SWORD}, 50, 1, {on_sale}, 0, {now})"
            ),
            Some(ExportRefusal::OnTheMarket),
            format!(
                "DELETE FROM game.market_listing WHERE market_listing_id = 1; \
                 DELETE FROM game.inventory_slot WHERE item_serial = {on_sale}; \
                 DELETE FROM game.item_instance WHERE item_serial = {on_sale}"
            ),
        ),
        // A buy order with its gold; then it is filled.
        (
            buy_order(2, hero),
            Some(ExportRefusal::OnTheMarket),
            "DELETE FROM game.market_listing WHERE market_listing_id = 2".to_owned(),
        ),
        // Gold in the My Orders box; then it is taken out.
        (
            claim(hero),
            Some(ExportRefusal::OnTheMarket),
            format!("DELETE FROM game.market_claim WHERE character_id = {hero}"),
        ),
        // Rows of somebody else hold nobody: Kaanhero leads Ocak and is its member, and has a merchant, a buy
        // order and gold in the box.
        (
            format!(
                "{}; {}; {}; {}",
                member(other, "Ocak"),
                stall(other),
                buy_order(3, other),
                claim(other)
            ),
            None,
            String::new(),
        ),
    ];
    // Vacuum guard: every table of Phase 6 the transfer reads has a row that holds the hero back.
    let phase_6 = [
        "game.clan",
        "game.clan_member",
        "game.market_claim",
        "game.market_listing",
        "game.market_stall",
    ];
    assert_eq!(held_by(&phase_6, &cases), phase_6);
    held_and_freed(&w, cases).await;
    // The rows of somebody else are all there at the end: 1 member, 2 clans (1 living), 1 merchant, 1 buy order
    // and 1 entry of the box, each Kaanhero's.
    let left: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM game.clan_member WHERE character_id = $1), \
                (SELECT count(*) FROM game.clan), \
                (SELECT count(*) FROM game.clan WHERE disbanded_at IS NULL AND leader_character_id = $1), \
                (SELECT count(*) FROM game.market_stall WHERE character_id = $1), \
                (SELECT count(*) FROM game.market_listing WHERE character_id = $1), \
                (SELECT count(*) FROM game.market_claim WHERE character_id = $1)",
    )
    .bind(other)
    .fetch_one(w.db.pool())
    .await
    .unwrap();
    assert_eq!(left, (1, 2, 1, 1, 1, 1));
}

/// Phase 7's tables (G-P8-67), with the columns of `game/0360_pending_reward.sql`, `game/0353_king_election.sql`
/// and `game/0380_king_title.sql`: each row that holds a character back, and the same row in the state in which it
/// no longer does: a waiting reward, one held back for a while, a candidate of an open election, the elected king
/// before and during the reign, and the crown. Rows of somebody else hold nobody.
#[tokio::test]
async fn a_waiting_reward_and_the_kings_election_hold_a_character_back() {
    let w = world().await;
    assert_eq!(w.give(1).await, Ok(()), "empty tables hold nobody");
    refusal(w.exports.take_back(w.ali, w.hero, at(1)).await).unwrap();
    let hero = w.hero.0;
    let other: i64 =
        sqlx::query_scalar("SELECT character_id FROM game.character WHERE name = 'Kaanhero'")
            .fetch_one(w.db.pool())
            .await
            .unwrap();
    // The king's own title and another of the court (`content.king_title`, which the test database does not
    // import).
    w.exec(
        "INSERT INTO content.king_title (title_id, title_name) VALUES (1, 'Title one'), (2, 'Title two') \
         ON CONFLICT DO NOTHING",
    )
    .await;
    // The moment of the gift, at(0), in SQL.
    let now = format!("to_timestamp({BEGIN})");
    let days = |n: i64| format!("{now} + INTERVAL '{n} days'");
    // An election of `nation` whose reign begins `reign` days from now and lasts 30 days; its steps lie a day
    // apart before it (the table's order of times).
    let election = |id: i64, nation: i32, reign: i64, elected: &str, closed: &str| {
        format!(
            "INSERT INTO game.king_election (king_election_id, nation, nomination_starts_at, voting_starts_at, \
                 counting_starts_at, reign_starts_at, reign_ends_at, elected_character_id, closed_at) \
             OVERRIDING SYSTEM VALUE \
             VALUES ({id}, {nation}, {}, {}, {}, {}, {}, {elected}, {closed})",
            days(reign - 3),
            days(reign - 2),
            days(reign - 1),
            days(reign),
            days(reign + 30),
        )
    };
    let candidate = |election: i64, character: i64, clan: i32| {
        format!(
            "INSERT INTO game.king_candidate (king_election_id, character_id, clan_id, \
                 nominated_by_character_id, created_at) \
             VALUES ({election}, {character}, {clan}, {character}, {})",
            days(-4)
        )
    };
    // 100 gold of a finished event room, promised an hour ago; `held_until` holds it back a day more.
    let reward = |character: i64, line: i16, held: &str| {
        format!(
            "INSERT INTO game.pending_reward (character_id, source_kind, source_id, line_number, gold, \
                 created_at, held_until) \
             VALUES ({character}, 'event_room', 1, {line}, 100, {now} - INTERVAL '1 hour', {held})"
        )
    };
    let delivered = format!(
        "UPDATE game.pending_reward SET delivered_at = {now}, held_until = NULL WHERE character_id = {hero}"
    );
    let cases: Vec<(String, Option<ExportRefusal>, String)> = vec![
        // A reward that waits; then it is delivered.
        (
            reward(hero, 1, "NULL"),
            Some(ExportRefusal::SomethingWaits),
            delivered.clone(),
        ),
        // A reward held back for a day; then it is delivered.
        (
            reward(hero, 2, &days(1)),
            Some(ExportRefusal::SomethingWaits),
            delivered,
        ),
        // Nominated in an open election; the election closes with another king.
        (
            format!(
                "{}; {}",
                election(1, 1, 3, "NULL", "NULL"),
                candidate(1, hero, 1)
            ),
            Some(ExportRefusal::King),
            format!(
                "UPDATE game.king_election SET closed_at = {now}, elected_character_id = {other} \
                 WHERE king_election_id = 1"
            ),
        ),
        // Elected; the reign begins in three days. Then the reign is over: the whole election lies in the past.
        (
            format!(
                "UPDATE game.king_election SET elected_character_id = {hero} WHERE king_election_id = 1"
            ),
            Some(ExportRefusal::King),
            format!(
                "UPDATE game.king_election SET nomination_starts_at = {}, voting_starts_at = {}, \
                     counting_starts_at = {}, reign_starts_at = {}, reign_ends_at = {now} \
                 WHERE king_election_id = 1",
                days(-34),
                days(-33),
                days(-32),
                days(-31),
            ),
        ),
        // Elected and reigning; then the reign is over.
        (
            election(2, 2, -1, &hero.to_string(), &days(-2)),
            Some(ExportRefusal::King),
            format!(
                "UPDATE game.king_election SET reign_ends_at = {now} WHERE king_election_id = 2"
            ),
        ),
        // Crowned; then it holds another title of the court only.
        (
            format!(
                "INSERT INTO game.king_title_holder (nation, title_id, character_id, assigned_at) \
                 VALUES (1, 1, {hero}, {now})"
            ),
            Some(ExportRefusal::King),
            format!("UPDATE game.king_title_holder SET title_id = 2 WHERE character_id = {hero}"),
        ),
        // Rows of somebody else hold nobody: Kaanhero has a waiting reward, is the reigning king and wears the
        // crown, and is a candidate of an open election.
        (
            format!(
                "{}; {}; {}; {}; \
                 INSERT INTO game.king_title_holder (nation, title_id, character_id, assigned_at) \
                 VALUES (1, 1, {other}, {now})",
                reward(other, 1, "NULL"),
                election(3, 1, -1, &other.to_string(), &days(-2)),
                election(4, 2, 3, "NULL", "NULL"),
                candidate(4, other, 2),
            ),
            None,
            String::new(),
        ),
    ];
    // Vacuum guard: every table of Phase 7 the transfer reads has a row that holds the hero back.
    let phase_7 = [
        "game.king_candidate",
        "game.king_election",
        "game.king_title_holder",
        "game.pending_reward",
    ];
    assert_eq!(held_by(&phase_7, &cases), phase_7);
    held_and_freed(&w, cases).await;
    // The rows of somebody else are all there at the end, each still holding Kaanhero.
    let left: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM game.pending_reward WHERE character_id = $1 AND delivered_at IS NULL), \
                (SELECT count(*) FROM game.king_election WHERE elected_character_id = $1 \
                     AND reign_ends_at > to_timestamp($2::bigint)), \
                (SELECT count(*) FROM game.king_candidate c JOIN game.king_election e USING (king_election_id) \
                     WHERE c.character_id = $1 AND e.closed_at IS NULL), \
                (SELECT count(*) FROM game.king_title_holder WHERE character_id = $1 AND title_id = 1)",
    )
    .bind(other)
    .bind(BEGIN)
    .fetch_one(w.db.pool())
    .await
    .unwrap();
    assert_eq!(left, (1, 1, 1, 1));
}

/// Two people with one code, many times: one gets the character, the other a dead code, and one scroll is used.
#[tokio::test]
async fn of_two_people_with_one_code_one_gets_the_character() {
    let w = world().await;
    let ayse = account(&w.db, "Ayse").await.id;
    w.characters
        .create(&new_character(ayse, "Aysehero", KARUS))
        .await
        .unwrap();
    w.exec(
        "UPDATE game.server_settings SET value = '0' WHERE key = 'character_transfer_wait_days'",
    )
    .await;
    let mut owner = w.ali;
    for n in 1..=10_u8 {
        if n > 1 {
            w.item(SCROLL + 10 + i64::from(n), EXPORT_SCROLL, 9).await;
        }
        let held = w.items().await.len();
        // Each round later than the transfer before it: a wait of 0 days frees the character from
        // the moment of its last transfer on, not before it.
        let hour = 2 * i64::from(n);
        refusal(w.exports.give(owner, w.hero, &code(n), at(hour)).await).unwrap();
        let others: Vec<AccountId> = [w.ali, w.kaan, ayse]
            .into_iter()
            .filter(|account| *account != owner)
            .collect();
        // Ali has no other character: his nation stays the account's.
        let (first, second) = tokio::join!(
            w.take(others[0], n, hour + 1),
            w.take(others[1], n, hour + 1)
        );
        let winner = match (first, second) {
            (Ok(()), Err(ExportRefusal::NoSuchCode)) => others[0],
            (Err(ExportRefusal::NoSuchCode), Ok(())) => others[1],
            other => panic!("{n}: {other:?}"),
        };
        let row = w.characters.load(w.hero).await.unwrap().unwrap();
        assert_eq!(row.account, winner);
        assert_eq!(w.items().await.len(), held - 1);
        owner = winner;
    }
}

/// The owner takes it back while somebody enters the code: exactly one of the two happens.
#[tokio::test]
async fn a_character_is_taken_or_taken_back_never_both() {
    let w = world().await;
    let mut taken = 0;
    for n in 1..=10_u8 {
        refusal(w.exports.give(w.ali, w.hero, &code(n), at(0)).await).unwrap();
        let back = async { refusal(w.exports.take_back(w.ali, w.hero, at(1)).await) };
        let (came, back) = tokio::join!(w.take(w.kaan, n, 1), back);
        let row = w.characters.load(w.hero).await.unwrap().unwrap();
        match (came, back) {
            (Ok(()), Err(ExportRefusal::NoSuchCode)) => {
                assert_eq!(row.account, w.kaan);
                taken += 1;
                break;
            }
            (Err(ExportRefusal::NoSuchCode), Ok(())) => assert_eq!(row.account, w.ali),
            other => panic!("{n}: {other:?}"),
        }
    }
    let ended: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM game.character_export WHERE imported_at IS NOT NULL",
    )
    .fetch_one(w.db.pool())
    .await
    .unwrap();
    assert_eq!(ended, taken);
}

/// The last place goes to a new character or to the one that comes, not to both.
#[tokio::test]
async fn the_last_place_is_given_once() {
    let w = world().await;
    for name in ["Kaanbir", "Kaaniki"] {
        w.characters
            .create(&new_character(w.kaan, name, KARUS))
            .await
            .unwrap();
    }
    w.give(1).await.unwrap();
    let new = new_character(w.kaan, "Kaanuc", KARUS);
    let (came, made) = tokio::join!(w.take(w.kaan, 1, 1), w.characters.create(&new));
    match (came, made) {
        (Ok(()), Err(CreateCharacterError::SlotTaken))
        | (Err(ExportRefusal::NoFreePlace), Ok(_)) => {}
        (came, made) => panic!("{came:?} {:?}", made.map(|row| row.name)),
    }
    assert_eq!(w.names(w.kaan).await.len(), 4);
}

/// K404 (5), P9-276: by default a transferred character waits for nothing: it can be given again at once.
#[tokio::test]
async fn by_default_a_transferred_character_can_be_given_again_at_once() {
    let w = world().await;
    let stored: String = sqlx::query_scalar(
        "SELECT value FROM game.server_settings WHERE key = 'character_transfer_wait_days'",
    )
    .fetch_one(w.db.pool())
    .await
    .unwrap();
    assert_eq!(stored, "0");
    // Ali keeps a character, so that the hero can come back.
    w.characters
        .create(&new_character(w.ali, "Aliiki", KARUS))
        .await
        .unwrap();
    w.give(1).await.unwrap();
    assert_eq!(
        w.take(w.kaan, 1, 1).await,
        Ok(()),
        "vacuum guard: transferred"
    );
    w.item(SCROLL + 20, EXPORT_SCROLL, 9).await;
    let give = refusal(w.exports.give(w.kaan, w.hero, &code(2), at(2)).await);
    assert_eq!(give, Ok(()), "no wait after the transfer");
}

/// K251: seven days when the operator sets them, looked at when the code is made and when it is used; the page says
/// from when on.
#[tokio::test]
async fn a_character_waits_seven_days_between_two_transfers() {
    let w = world().await;
    let set = |days: &'static str| {
        format!(
            "UPDATE game.server_settings SET value = '{days}' WHERE key = 'character_transfer_wait_days'"
        )
    };
    // The default is no wait (K404 (5)): the operator's seven days.
    w.exec(&set("7")).await;
    // Ali keeps a character, so that the hero can come back.
    w.characters
        .create(&new_character(w.ali, "Aliiki", KARUS))
        .await
        .unwrap();
    w.give(1).await.unwrap();
    assert_eq!(w.take(w.kaan, 1, 1).await, Ok(()));
    w.item(SCROLL + 20, EXPORT_SCROLL, 9).await;
    let free = at(1 + 7 * 24);
    let give = async |n, hour| refusal(w.exports.give(w.kaan, w.hero, &code(n), at(hour)).await);
    assert_eq!(give(2, 7 * 24).await, Err(ExportRefusal::TooSoon(free)));
    let (own, _) = w.exports.of_account(w.kaan, at(7 * 24)).await.unwrap();
    assert_eq!((own[0].free_from, own[1].free_from), (None, Some(free)));
    let (own, _) = w.exports.of_account(w.kaan, free).await.unwrap();
    assert_eq!(own[1].free_from, None);

    // Free by a shorter setting; the longer one counts again when the code is used.
    w.exec(&set("1")).await;
    assert_eq!(give(3, 25).await, Ok(()));
    w.exec(&set("7")).await;
    assert_eq!(
        w.take(w.ali, 3, 26).await,
        Err(ExportRefusal::TooSoon(free))
    );
    w.exec(&set("1")).await;
    assert_eq!(w.take(w.ali, 3, 26).await, Ok(()));

    // What is no number of days lets nobody through.
    for wrong in ["soon", "-1", "99999"] {
        w.exec(&set(wrong)).await;
        assert!(
            w.exports.of_account(w.kaan, at(0)).await.is_err(),
            "{wrong}"
        );
    }
}

/// P9-292 (a): a punishment written in the same instant the code is used. Its writer holds the account's row
/// `FOR SHARE` (as `jail::change` does, and Phase 6's `moderation::change_in`); the transfer waits for that row
/// and then finds the punishment: the character stays, of the character's own punishment and of its account's.
#[tokio::test]
async fn a_punishment_written_while_the_code_is_used_holds_the_character_back() {
    let w = world().await;
    let owners = [("character_id", w.hero.0), ("account_id", w.ali.0)];
    for (n, (owner, id)) in (1_u8..).zip(owners) {
        w.give(n).await.unwrap();
        let mut punishment = w.db.pool().begin().await.unwrap();
        sqlx::query("SELECT 1 FROM game.account WHERE account_id = $1 FOR SHARE")
            .bind(w.ali.0)
            .execute(&mut *punishment)
            .await
            .unwrap();
        let taken = w.take(w.kaan, n, 1);
        let punish = async {
            super::jail::wait_for_a_waiter(w.db.pool()).await;
            sqlx::query(AssertSqlSafe(format!(
                "INSERT INTO game.character_punishment ({owner}, punishment_type, starts_at) \
                 VALUES ($1, 2, to_timestamp({BEGIN}))"
            )))
            .bind(id)
            .execute(&mut *punishment)
            .await
            .unwrap();
            punishment.commit().await.unwrap();
        };
        let (taken, ()) = tokio::join!(taken, punish);
        assert_eq!(taken, Err(ExportRefusal::Punished), "{owner}");
        assert!(
            w.characters.load(w.hero).await.unwrap().is_none(),
            "still on its way"
        );
        w.exec("DELETE FROM game.character_punishment").await;
        refusal(w.exports.take_back(w.ali, w.hero, at(1)).await).unwrap();
    }
}
