//! The kingdoms in the database (WP-2.2, K412 (5); official F 18550, F 19669): every reign starts with a full
//! treasury and no tax, gold never falls below 0, an event is paid and written together, gold a king sends waits in
//! the box of its receiver, and the nation changes are stamped.

use ro_db::market::ClaimReason;
use ro_db::{
    KingElectionRepo, KingdomRepo, MarketRepo, PgMarketRepo, StoredElectionTimes, StoredKingEvent,
    StoredKingdom, TREASURY_AFTER_ELECTION,
};

use crate::rewards::character_row;
use crate::{KARUS, TestDb, at, world, world_in};

const HOUR: i64 = 3_600;

fn times(start: i64) -> StoredElectionTimes {
    StoredElectionTimes {
        nomination_starts_at: at(start),
        voting_starts_at: at(start + HOUR),
        counting_starts_at: at(start + 2 * HOUR),
        reign_starts_at: at(start + 3 * HOUR),
        reign_ends_at: at(start + 24 * HOUR),
    }
}

/// In a pooled database: the gift is read back from the My Orders box, which `PgMarketRepo::claims` reads in a
/// snapshot transaction of its own (`BEGIN ISOLATION LEVEL ...`) that a rollback-mode connection cannot open inside
/// its outer transaction (sqlx refuses a custom `BEGIN` there).
#[tokio::test]
async fn every_reign_starts_with_a_full_treasury_that_never_goes_negative() {
    let w = world_in(TestDb::pooled().await).await;
    let elections = KingElectionRepo::new(w.db.pool().clone());
    let kingdoms = KingdomRepo::new(w.db.pool().clone());
    assert_eq!(
        kingdoms.kingdoms().await.unwrap(),
        [],
        "vacuum guard: no reign yet"
    );
    let king = w.character("King", 0).await;
    let first = elections.start(KARUS, &times(0)).await.unwrap().unwrap();
    assert!(
        elections
            .close(first, Some(king), Some(&times(24 * HOUR)), at(3 * HOUR))
            .await
            .unwrap()
    );
    let full = StoredKingdom {
        election: first,
        nation: KARUS,
        tax_percent: 0,
        gold: TREASURY_AFTER_ELECTION,
    };
    assert_eq!(kingdoms.kingdoms().await.unwrap(), [full]);
    assert_eq!(TREASURY_AFTER_ELECTION, 2_000_000_000);
    assert!(kingdoms.set_tax(first, 3, at(3 * HOUR)).await.unwrap());
    assert_eq!(
        kingdoms.add_gold(first, 30, at(4 * HOUR)).await.unwrap(),
        Some(2_000_000_030)
    );
    assert_eq!(
        kingdoms
            .add_gold(first, -2_000_000_031, at(4 * HOUR))
            .await
            .unwrap(),
        None,
        "never below 0"
    );
    // An event is paid and written together; one the treasury cannot pay writes nothing.
    let event = StoredKingEvent {
        kind: 1,
        value: 10,
        price: 30,
        starts_at: at(5 * HOUR),
        ends_at: at(8 * HOUR),
    };
    assert_eq!(
        kingdoms
            .start_event(first, &event, at(5 * HOUR))
            .await
            .unwrap(),
        Some(TREASURY_AFTER_ELECTION)
    );
    let dear = StoredKingEvent {
        price: TREASURY_AFTER_ELECTION + 1,
        ..event
    };
    assert_eq!(
        kingdoms
            .start_event(first, &dear, at(5 * HOUR))
            .await
            .unwrap(),
        None
    );
    assert_eq!(kingdoms.events(first, at(6 * HOUR)).await.unwrap(), [event]);
    assert_eq!(kingdoms.events(first, at(8 * HOUR)).await.unwrap(), []);
    // Gold sent waits in the receiver's box.
    let friend = w.character("Friend", 0).await;
    assert_eq!(
        kingdoms
            .send_gold(first, friend, 1_000, at(6 * HOUR))
            .await
            .unwrap(),
        Some(TREASURY_AFTER_ELECTION - 1_000)
    );
    let market = PgMarketRepo::new(w.db.pool().clone());
    let waiting = market.claims(friend).await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].reason, ClaimReason::KingdomGift);
    // The next reign starts full again, without the tax.
    let second = elections.open().await.unwrap()[0].id;
    assert!(
        elections
            .close(second, None, None, at(27 * HOUR))
            .await
            .unwrap()
    );
    let next = kingdoms.kingdoms().await.unwrap();
    assert_eq!(
        next,
        [StoredKingdom {
            election: second,
            ..full
        }]
    );
}

#[tokio::test]
async fn a_nation_change_is_stamped_on_the_account() {
    let w = world().await;
    let kingdoms = KingdomRepo::new(w.db.pool().clone());
    let hero = w.character("Hero", 0).await;
    let account = character_row(&w, hero).await.account;
    assert_eq!(kingdoms.account_changed_at(account.0).await.unwrap(), None);
    sqlx::query("UPDATE game.account SET nation_changed_at = TIMESTAMPTZ 'epoch' + interval '1765000000 seconds' WHERE account_id = $1")
        .bind(account.0)
        .execute(w.db.pool())
        .await
        .unwrap();
    assert_eq!(
        kingdoms.account_changed_at(account.0).await.unwrap(),
        Some(at(0))
    );
    assert_eq!(
        kingdoms.clan_changed_at(-1).await.unwrap(),
        None,
        "no such clan"
    );
}

/// K424 (2) (review r2-lifecycle-4): a king's event still running when a new reign begins runs to its end, so the
/// running events are read for every reign of the nation, not only the newest.
#[tokio::test]
async fn an_event_of_the_last_reign_runs_on_in_the_new_one() {
    /// Catalog enum `Nation`: the other nation.
    const ELMORAD: i32 = 2;
    let w = world().await;
    let elections = KingElectionRepo::new(w.db.pool().clone());
    let kingdoms = KingdomRepo::new(w.db.pool().clone());
    let king = w.character("King", 0).await;
    let first = elections.start(KARUS, &times(0)).await.unwrap().unwrap();
    assert!(
        elections
            .close(first, Some(king), Some(&times(24 * HOUR)), at(3 * HOUR))
            .await
            .unwrap()
    );
    let event = StoredKingEvent {
        kind: 1,
        value: 20,
        price: 30,
        starts_at: at(26 * HOUR),
        ends_at: at(29 * HOUR),
    };
    assert!(
        kingdoms
            .start_event(first, &event, at(26 * HOUR))
            .await
            .unwrap()
            .is_some()
    );
    let second = elections.open().await.unwrap()[0].id;
    assert!(
        elections
            .close(second, None, None, at(27 * HOUR))
            .await
            .unwrap()
    );
    assert_eq!(
        kingdoms.kingdoms().await.unwrap()[0].election,
        second,
        "vacuum guard: the new reign is the nation's kingdom"
    );
    assert_eq!(
        kingdoms.events(second, at(28 * HOUR)).await.unwrap(),
        [],
        "vacuum guard: the new reign itself started nothing"
    );
    assert_eq!(
        kingdoms.running_events(KARUS, at(28 * HOUR)).await.unwrap(),
        [event]
    );
    assert_eq!(
        kingdoms
            .running_events(ELMORAD, at(28 * HOUR))
            .await
            .unwrap(),
        [],
        "the other nation's kingdom has none"
    );
    assert_eq!(
        kingdoms.running_events(KARUS, at(29 * HOUR)).await.unwrap(),
        [],
        "it ends at its end"
    );
}
