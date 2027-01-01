//! The castle tax window's withdrawal in the database (P11-104): the leader of the owner clan takes gold of the
//! castle's balance into its My Orders box, both in one transaction; a clan that does not own the castle, an amount
//! above the balance or one not above 0 takes nothing and leaves no entry. The castle's tax history (K418 (1), P11-116):
//! each withdrawal and each weekly collection leaves one entry, written with its gold.

use ro_db::market::{ClaimContent, ClaimReason};
use ro_db::{
    CastleTaxEntry, CastleTaxEntryKind, EventStateKey, EventStateRepo, MarketRepo, OwnerChange,
    PgMarketRepo, TaxDeposit,
};
use ro_util::{CharacterId, ClanId, EventId, Gold};

use crate::{ROOM_ZONE, TestDb, at, world_in};

/// A castle war no import has.
const CASTLE: EventStateKey = EventStateKey {
    event: EventId(-9201),
    zone: Some(ROOM_ZONE),
    channel_number: 0,
};
const OWNER: ClanId = ClanId(21);
const RIVAL: ClanId = ClanId(22);
const WAITING: i16 = 1;

/// The castle of [`CASTLE`], owned by [`OWNER`] with `balance` gold assigned.
async fn castle(db: &TestDb, balance: i64) -> EventStateRepo {
    let sql = format!(
        "INSERT INTO content.event_definition (event_id, code, name, module, room_type, run_mode, priority, \
         exclusive_group, rule_override, configuration, configuration_version, row_status, row_basis) \
         VALUES ({}, 'test_tax_castle', 'Test', 'castle_war', 1, 'instance', 0, NULL, '{{}}', '{{}}', 1, \
         'guessed', 'test') ON CONFLICT DO NOTHING",
        CASTLE.event.0
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(db.pool())
        .await
        .unwrap();
    let repo = EventStateRepo::new(db.pool().clone());
    repo.create_missing(CASTLE, WAITING, at(0)).await.unwrap();
    let change = OwnerChange {
        from: None,
        to: Some(OWNER),
        alliance: None,
    };
    assert!(repo.change_owner(CASTLE, &change, at(1)).await.unwrap());
    let deposit = TaxDeposit {
        owner: OWNER,
        gold: Gold(balance),
        cap: None,
    };
    repo.collect_tax(CASTLE, &deposit, at(2)).await.unwrap();
    let assigned = repo.assign_tax(CASTLE, 1, None, at(2)).await.unwrap();
    assert_eq!(
        assigned,
        Some(Gold(balance)),
        "vacuum guard: a balance to take"
    );
    repo
}

/// In a pooled database: the box is read back by `PgMarketRepo::claims`, which opens a snapshot transaction of its own
/// (see `kingdom.rs`).
#[tokio::test]
async fn the_leader_takes_castle_tax_into_its_box_once() {
    let w = world_in(TestDb::pooled().await).await;
    let repo = castle(&w.db, 1_000).await;
    let leader = w.character("TaxLeader", 0).await;
    let market = PgMarketRepo::new(w.db.pool().clone());
    // Refused: nothing taken, no entry.
    for (clan, gold) in [(RIVAL, 100), (OWNER, 1_001), (OWNER, 0), (OWNER, -5)] {
        let left = repo
            .withdraw_tax_to_box(CASTLE, clan, leader, Gold(gold), at(3))
            .await
            .unwrap();
        assert_eq!(left, None, "{clan:?} {gold}");
    }
    assert!(market.claims(leader).await.unwrap().is_empty());
    let left = repo
        .withdraw_tax_to_box(CASTLE, OWNER, leader, Gold(600), at(3))
        .await
        .unwrap();
    assert_eq!(left, Some(Gold(400)));
    let waiting = market.claims(leader).await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].reason, ClaimReason::CastleTax);
    assert_eq!(waiting[0].content, ClaimContent::Gold { gold: 600, tax: 0 });
    assert_eq!(
        repo.castle(CASTLE).await.unwrap().unwrap().balance,
        Gold(400)
    );
    // The rest, then nothing more.
    let left = repo
        .withdraw_tax_to_box(CASTLE, OWNER, leader, Gold(400), at(4))
        .await
        .unwrap();
    assert_eq!(left, Some(Gold(0)));
    let left = repo
        .withdraw_tax_to_box(CASTLE, OWNER, leader, Gold(1), at(5))
        .await
        .unwrap();
    assert_eq!(left, None);
    assert_eq!(market.claims(leader).await.unwrap().len(), 2);
}

/// A clan named `name` led by `leader`; its id.
async fn clan(db: &TestDb, name: &str, leader: CharacterId) -> ClanId {
    let sql = format!(
        "INSERT INTO game.clan (name, nation, type_flag, grade, notice, description, symbol, application_type, \
         minimum_level, minimum_points, leader_character_id, created_at) \
         SELECT '{name}', nation, 0, 0, '', '', 0, 0, 0, 0, character_id, to_timestamp(0) \
         FROM game.character WHERE character_id = {}",
        leader.0
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(db.pool())
        .await
        .unwrap();
    let id: i32 = sqlx::query_scalar("SELECT clan_id FROM game.clan WHERE name = $1")
        .bind(name)
        .fetch_one(db.pool())
        .await
        .unwrap();
    ClanId(id)
}

/// K418 (1), RE 67fa7689b: the window's history lists the weekly collection and every withdrawal, the newest first,
/// with the clan's and the leader's names; a refused withdrawal and a week assigned again leave no entry, and the
/// page is cut at its limit.
#[tokio::test]
async fn the_tax_history_keeps_every_collection_and_withdrawal() {
    let w = world_in(TestDb::pooled().await).await;
    // The weekly collection of `castle`: 1,000 gold for OWNER, which has no clan row (the name is then empty).
    let repo = castle(&w.db, 1_000).await;
    assert_eq!(
        repo.assign_tax(CASTLE, 1, None, at(2)).await.unwrap(),
        None,
        "the same week again moves nothing"
    );
    let leader = w.character("TaxKeeper", 0).await;
    let keepers = clan(&w.db, "Keepers", leader).await;
    let change = OwnerChange {
        from: Some(OWNER),
        to: Some(keepers),
        alliance: None,
    };
    assert!(repo.change_owner(CASTLE, &change, at(3)).await.unwrap());
    // Refused: no entry.
    for (by, gold) in [(OWNER, 100), (keepers, 1_001), (keepers, 0)] {
        let left = repo
            .withdraw_tax_to_box(CASTLE, by, leader, Gold(gold), at(4))
            .await
            .unwrap();
        assert_eq!(left, None, "{by:?} {gold}");
    }
    for (gold, second) in [(300, 5), (200, 6)] {
        let left = repo
            .withdraw_tax_to_box(CASTLE, keepers, leader, Gold(gold), at(second))
            .await
            .unwrap();
        assert!(left.is_some(), "vacuum guard: {gold} taken");
    }
    let history = repo.tax_history(CASTLE, 50).await.unwrap();
    let withdrawal = |gold: i64, second: i64| CastleTaxEntry {
        kind: CastleTaxEntryKind::Withdrawal,
        amount: Gold(gold),
        clan: keepers,
        clan_name: "Keepers".to_owned(),
        character_name: Some("RoomsTaxKeeperHero".to_owned()),
        at: at(second),
    };
    assert_eq!(
        history,
        [
            withdrawal(200, 6),
            withdrawal(300, 5),
            CastleTaxEntry {
                kind: CastleTaxEntryKind::Collection,
                amount: Gold(1_000),
                clan: OWNER,
                clan_name: String::new(),
                character_name: None,
                at: at(2),
            },
        ]
    );
    assert_eq!(
        repo.tax_history(CASTLE, 1).await.unwrap(),
        [withdrawal(200, 6)]
    );
    assert_eq!(repo.tax_history(CASTLE, 0).await.unwrap(), []);
    // Another castle's page is its own.
    let elsewhere = EventStateKey {
        channel_number: 1,
        ..CASTLE
    };
    assert_eq!(repo.tax_history(elsewhere, 50).await.unwrap(), []);
}

/// A week whose share is nothing, or a castle nobody owns, moves no gold and leaves no entry.
#[tokio::test]
async fn an_empty_week_leaves_no_entry() {
    let w = world_in(TestDb::pooled().await).await;
    let repo = castle(&w.db, 400).await;
    assert_eq!(
        repo.assign_tax(CASTLE, 2, None, at(9)).await.unwrap(),
        Some(Gold(400)),
        "a new week with nothing collected"
    );
    let change = OwnerChange {
        from: Some(OWNER),
        to: None,
        alliance: None,
    };
    assert!(repo.change_owner(CASTLE, &change, at(10)).await.unwrap());
    assert_eq!(
        repo.assign_tax(CASTLE, 3, None, at(11)).await.unwrap(),
        Some(Gold(400))
    );
    let history = repo.tax_history(CASTLE, 50).await.unwrap();
    assert_eq!(
        history.len(),
        1,
        "only the first week's collection: {history:?}"
    );
    assert_eq!(history[0].amount, Gold(400));
}
