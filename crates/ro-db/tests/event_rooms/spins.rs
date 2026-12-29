//! The spins of the spin board in the database (Phase 7 Task 28): price, prize and count are one transaction, and the
//! limit of the day is held by the statement.

use std::num::{NonZeroI32, NonZeroI64};

use ro_db::{
    EconomyLogEntry, ItemRepo, ItemRepoError, ItemTxnRecord, PastSpin, PgItemRepo, PointDelta,
    PointPeriod, PricePoints, ReasonCode, RewardWrite, SpinCount, SpinRepo,
};

use super::rewards::txn;
use super::*;

const WHEEL: i16 = 5;
const PRICE: i64 = 100;
const DAY: i32 = 20_810;
/// `EGiveItemType::SpinBoardEvent`; the test only needs one reason.
const REASON: u16 = 21;
const CHEST: i32 = 385_054_000;

fn spin(character: CharacterId, day: i32, limit: Option<i16>) -> ItemTxnRecord {
    let count = SpinCount {
        group_type: WHEEL,
        day,
        spins: 1,
        limit,
    };
    txn(character, -PRICE, RewardWrite::Spin(count))
}

async fn is_done(w: &World, record: &ItemTxnRecord) -> bool {
    match PgItemRepo::new(w.db.pool().clone()).apply_txn(record).await {
        Ok(()) => true,
        Err(ItemRepoError::Conflict(_)) => false,
        Err(other) => panic!("unexpected error: {other:?}"),
    }
}

#[tokio::test]
async fn the_limit_of_a_day_holds_and_a_refused_spin_takes_nothing() {
    let w = world().await;
    let hero = w.character("Hero", 1_000).await;
    let spins = SpinRepo::new(w.db.pool().clone());
    assert_eq!(spins.last_day(hero, WHEEL).await.unwrap(), None);
    for (day, done, after, gold) in [
        (DAY, true, (DAY, 1), 900),
        (DAY, true, (DAY, 2), 800),
        (DAY, false, (DAY, 2), 800),
        // A clock that steps back counts for the later day.
        (DAY - 1, false, (DAY, 2), 800),
        (DAY + 1, true, (DAY + 1, 1), 700),
        (DAY, true, (DAY + 1, 2), 600),
    ] {
        assert_eq!(is_done(&w, &spin(hero, day, Some(2))).await, done);
        assert_eq!(spins.last_day(hero, WHEEL).await.unwrap(), Some(after));
        assert_eq!(w.gold(hero).await, gold);
    }
    assert!(is_done(&w, &spin(hero, DAY + 1, None)).await, "no limit");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_spins_at_once_do_not_both_take_the_last_place() {
    let w = world_in(TestDb::pooled().await).await;
    let hero = w.character("Hero", 1_000).await;
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let items = PgItemRepo::new(w.db.pool().clone());
        let record = spin(hero, DAY, Some(3));
        tasks.push(tokio::spawn(async move { items.apply_txn(&record).await }));
    }
    let mut done = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => done += 1,
            Err(ItemRepoError::Conflict(_)) => {}
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!((done, w.gold(hero).await), (3, 700));
}

#[tokio::test]
async fn the_past_is_what_the_log_says_the_newest_first() {
    let w = world().await;
    let hero = w.character("Hero", 1_000).await;
    let spins = SpinRepo::new(w.db.pool().clone());
    // The log names its items (economy_log_item_id_fkey); the database of the test imports none. Each one is a
    // content row with every other NOT NULL column at its zero value, as `seed_item` writes the Coin.
    for id in [CHEST, CHEST + 4_000, 7] {
        let item = format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{id}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = 'item' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
             END $$"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(item))
            .execute(w.db.pool())
            .await
            .unwrap();
    }
    for (at_s, item_id, reason) in [
        (1, CHEST, REASON),
        (2, CHEST + 4_000, REASON),
        (3, 7, REASON + 1),
    ] {
        let record = ItemTxnRecord {
            occurred_at: at(at_s),
            log: vec![EconomyLogEntry::Item {
                item_id,
                serial: 1,
                amount: NonZeroI32::new(1).unwrap(),
                reason: ReasonCode::new(reason).unwrap(),
            }],
            gold: NonZeroI64::new(-PRICE).map(|delta| ro_db::GoldChange {
                delta,
                cap: 1_000_000,
            }),
            ..spin(hero, DAY, None)
        };
        assert!(is_done(&w, &record).await);
    }
    let of = |item_id| PastSpin { item_id, amount: 1 };
    let reason = i16::try_from(REASON).unwrap();
    let past = spins.past(hero, reason, 50).await.unwrap();
    assert_eq!(past, [of(CHEST + 4_000), of(CHEST)]);
    assert_eq!(spins.past(hero, reason, 1).await.unwrap().len(), 1);
}

/// Sets the stored battle points and experience of `character` (the test plays an earlier writer).
async fn store_points(w: &World, character: CharacterId, loyalty: i64, experience: i64) {
    sqlx::query("UPDATE game.character SET loyalty = $2, experience = $3 WHERE character_id = $1")
        .bind(character.0)
        .bind(loyalty)
        .bind(experience)
        .execute(w.db.pool())
        .await
        .unwrap();
}

/// The stored battle points and experience of `character`.
async fn stored_points(w: &World, character: CharacterId) -> (i64, i64) {
    sqlx::query_as("SELECT loyalty, experience FROM game.character WHERE character_id = $1")
        .bind(character.0)
        .fetch_one(w.db.pool())
        .await
        .unwrap()
}

fn priced_spin(
    character: CharacterId,
    battle_points: i64,
    experience: i64,
    carried: Option<PointDelta>,
) -> ItemTxnRecord {
    let spin = SpinCount {
        group_type: WHEEL,
        day: DAY,
        spins: 1,
        limit: None,
    };
    let price = PricePoints {
        carried,
        battle_points,
        experience,
    };
    txn(
        character,
        0,
        RewardWrite::Points {
            price,
            spin: Some(spin),
        },
    )
}

/// P9-481 (plan Phase 7 Task 7): a price in battle points or experience is taken with the spin, relative to the
/// stored values; the battle points earned since the last write travel with it and are added first.
#[tokio::test]
async fn price_in_points_is_taken_with_the_item() {
    let w = world().await;
    let hero = w.character("Hero", 1_000).await;
    store_points(&w, hero, 500, 9_000).await;
    let spins = SpinRepo::new(w.db.pool().clone());
    assert!(is_done(&w, &priced_spin(hero, 200, 0, None)).await);
    assert_eq!(stored_points(&w, hero).await, (300, 9_000));
    assert!(is_done(&w, &priced_spin(hero, 0, 4_000, None)).await);
    assert_eq!(stored_points(&w, hero).await, (300, 5_000));
    assert_eq!(spins.last_day(hero, WHEEL).await.unwrap(), Some((DAY, 2)));
    // 50 earned since the last write come first: 300 + 50 - 350.
    let period = PointPeriod::new(
        jiff::civil::date(2026, 12, 27),
        jiff::civil::date(2026, 12, 1),
        jiff::civil::date(2027, 1, 1),
    )
    .unwrap();
    let carried = PointDelta {
        battle_points: 50,
        ..PointDelta::none(period)
    };
    assert!(is_done(&w, &priced_spin(hero, 350, 0, Some(carried))).await);
    assert_eq!(stored_points(&w, hero).await, (0, 5_000));
    assert_eq!(w.gold(hero).await, 1_000, "no gold was taken");
}

/// P9-481: points below the price refuse the whole transaction: no point, no spin.
#[tokio::test]
async fn points_below_the_price_are_refused() {
    let w = world().await;
    let hero = w.character("Hero", 1_000).await;
    store_points(&w, hero, 100, 1_000).await;
    let spins = SpinRepo::new(w.db.pool().clone());
    for (battle_points, experience) in [(101, 0), (0, 1_001), (100, 1_001), (-1, 0)] {
        assert!(
            !is_done(&w, &priced_spin(hero, battle_points, experience, None)).await,
            "{battle_points} {experience}"
        );
    }
    assert_eq!(stored_points(&w, hero).await, (100, 1_000));
    assert_eq!(spins.last_day(hero, WHEEL).await.unwrap(), None);
    assert!(
        is_done(&w, &priced_spin(hero, 100, 1_000, None)).await,
        "exactly what it has"
    );
    assert_eq!(stored_points(&w, hero).await, (0, 0));
}
