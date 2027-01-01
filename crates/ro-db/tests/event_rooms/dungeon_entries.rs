//! What a dungeon entry costs (Phase 7 Task 10; `docs/data/tables/account_dungeon_entry.md`): entries count
//! per account and dungeon day, a group pays as one, and what nobody used comes back once.

use std::num::NonZeroI64;

use ro_db::{
    DungeonCharges, DungeonEntryRepo, DungeonPrices, GoldChange, ItemRepo, ItemRepoError,
    ItemTxnRecord, PendingRewardRepo, PgItemRepo, PgPendingRewardRepo, RewardContent, RewardItem,
    RewardSource, RewardWrite,
};
use ro_util::AccountId;

use super::*;

/// The key of the tests: the one item they have a content row for.
const KEY: ItemId = ItemId(900_000_000);
const KEY_DURATION: i32 = 1;
const ONE_KEY: EntryCharge = EntryCharge::Item {
    item: KEY,
    count: 1,
};

struct Dungeons {
    w: World,
    members: EventRoomRepo<DungeonCharges>,
    runs: EventRoomRunRepo<DungeonCharges>,
    entries: DungeonEntryRepo,
}

/// A world whose room zone is a dungeon with `limit` entries a day; `free` = they renew for everybody.
async fn dungeons(db: TestDb, limit: i32, free: bool) -> Dungeons {
    let w = world_in(db).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO content.dungeon VALUES ({}, 'test', 'L_Test', 'Test', 1, 8, 0, 0) \
         ON CONFLICT DO NOTHING",
        ROOM_ZONE.0
    )))
    .execute(w.db.pool())
    .await
    .unwrap();
    seed_item(&w).await;
    let charges = DungeonCharges::new(DungeonPrices {
        daily_limits: [(ROOM_ZONE, limit)].into(),
        key_durations: [(KEY, KEY_DURATION)].into(),
        renewal_needs_premium: !free,
    });
    let pool = w.db.pool().clone();
    Dungeons {
        members: EventRoomRepo::new(pool.clone(), charges.clone()),
        runs: EventRoomRunRepo::new(pool.clone(), charges),
        entries: DungeonEntryRepo::new(pool),
        w,
    }
}

impl Dungeons {
    async fn account_of(&self, character: CharacterId) -> AccountId {
        // runtime: test support (K81)
        AccountId(
            sqlx::query_scalar("SELECT account_id FROM game.character WHERE character_id = $1")
                .bind(character.0)
                .fetch_one(self.w.db.pool())
                .await
                .unwrap(),
        )
    }

    /// `(day, count)` of the character's account.
    async fn used(&self, character: CharacterId) -> Option<(i32, i32)> {
        let account = self.account_of(character).await;
        let used = self.entries.used(&[account], ROOM_ZONE).await.unwrap();
        used.first().map(|used| (used.day, used.count))
    }

    /// Puts `character` into the account of `other`, in a slot of its own.
    async fn share_account(&self, character: CharacterId, other: CharacterId) {
        // runtime: test support (K81)
        sqlx::query(
            "UPDATE game.character SET account_id = $2, \
             slot = (SELECT max(slot) + 1 FROM game.character WHERE account_id = $2) \
             WHERE character_id = $1",
        )
        .bind(character.0)
        .bind(self.account_of(other).await.0)
        .execute(self.w.db.pool())
        .await
        .unwrap();
    }

    async fn premium_until(&self, character: CharacterId, end: Timestamp) {
        // The premium kind the row names; the database of the test imports none (identity_change.rs does the same).
        let zeros = ", 0".repeat(31);
        let kind =
            format!("INSERT INTO content.premium_type VALUES (1{zeros}) ON CONFLICT DO NOTHING");
        sqlx::raw_sql(sqlx::AssertSqlSafe(kind))
            .execute(self.w.db.pool())
            .await
            .unwrap();
        // runtime: test support (K81)
        sqlx::query(
            "INSERT INTO game.account_premium (account_id, premium_type, active_server, expires_at, \
             is_active) VALUES ($1, 1, 0, to_timestamp($2::double precision), true)",
        )
        .bind(self.account_of(character).await.0)
        .bind(end.as_second())
        .execute(self.w.db.pool())
        .await
        .unwrap();
    }

    async fn enter_on(
        &self,
        room: i32,
        day: i32,
        members: &[CharacterId],
    ) -> (EventRoomRunId, Result<(), EnterError>) {
        let run = self.w.room(DUNGEON, None, room).await.unwrap();
        let members: Vec<_> = members
            .iter()
            .map(|&character| (character, EntryCharge::Count { day }))
            .collect();
        let entered = self.members.enter(&batch(run, &members)).await;
        (run, entered)
    }
}

fn is_unpaid(result: &Result<(), EnterError>, who: CharacterId) -> bool {
    matches!(result, Err(EnterError::NotPaid(c)) if *c == who)
}

#[tokio::test]
async fn second_character_of_the_account_has_no_entry() {
    let d = dungeons(TestDb::tx().await, 1, true).await;
    let first = d.w.character("First", 0).await;
    let second = d.w.character("Second", 0).await;
    d.share_account(second, first).await;
    let (run, entered) = d.enter_on(1, DAY, &[first]).await;
    entered.unwrap();
    assert!(d.members.arrived(run, first, at(20)).await.unwrap());
    assert!(d.members.leave(run, first).await.unwrap());
    let (_, refused) = d.enter_on(2, DAY, &[second]).await;
    assert!(is_unpaid(&refused, second), "{refused:?}");
    assert_eq!(d.w.record(second).await, None);
    assert_eq!(d.used(second).await, Some((DAY, 1)));
}

#[tokio::test]
async fn two_characters_of_an_account_at_once_use_one_entry() {
    // Two connections: the second one waits at the account's row, or at its key while the first one
    // inserts it.
    let d = dungeons(TestDb::pooled().await, 1, true).await;
    let first = d.w.character("First", 0).await;
    let second = d.w.character("Second", 0).await;
    d.share_account(second, first).await;
    let (a, b) = tokio::join!(
        async {
            let run = d.w.room(DUNGEON, None, 1).await.unwrap();
            d.members.enter(&batch(run, &[(first, COUNTED)])).await
        },
        async {
            let run = d.w.room(DUNGEON, None, 2).await.unwrap();
            d.members.enter(&batch(run, &[(second, COUNTED)])).await
        }
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    assert_eq!(d.used(first).await, Some((DAY, 1)));
    let inside = [d.w.record(first).await, d.w.record(second).await];
    assert_eq!(inside.iter().flatten().count(), 1);
}

#[tokio::test]
async fn two_requests_use_one_entry() {
    let d = dungeons(TestDb::pooled().await, 2, true).await;
    let hero = d.w.character("Hero", 0).await;
    let one = d.w.room(DUNGEON, None, 1).await.unwrap();
    let two = d.w.room(DUNGEON, None, 2).await.unwrap();
    let (batch_one, batch_two) = (
        batch(one, &[(hero, COUNTED)]),
        batch(two, &[(hero, COUNTED)]),
    );
    let (a, b) = tokio::join!(d.members.enter(&batch_one), d.members.enter(&batch_two));
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    assert!(
        [&a, &b]
            .into_iter()
            .any(|r| matches!(r, Err(EnterError::AlreadyInRoom(c)) if *c == hero))
    );
    assert_eq!(d.used(hero).await, Some((DAY, 1)));
}

#[tokio::test]
async fn a_group_with_one_member_without_an_entry_stays_outside() {
    let d = dungeons(TestDb::tx().await, 1, true).await;
    let mut group = Vec::new();
    for name in ["A", "B", "C"] {
        group.push(d.w.character(name, 0).await);
    }
    let spent = group[1];
    let (run, alone) = d.enter_on(1, DAY, &[spent]).await;
    alone.unwrap();
    assert!(d.members.arrived(run, spent, at(20)).await.unwrap());
    assert!(d.members.leave(run, spent).await.unwrap());
    let (_, refused) = d.enter_on(2, DAY, &group).await;
    assert!(is_unpaid(&refused, spent), "{refused:?}");
    for (member, used) in group.iter().zip([None, Some((DAY, 1)), None]) {
        assert_eq!(d.used(*member).await, used);
        assert_eq!(d.w.record(*member).await, None);
    }
    // The next day all of them go.
    let (_, entered) = d.enter_on(3, DAY + 1, &group).await;
    entered.unwrap();
    for member in &group {
        assert_eq!(d.used(*member).await, Some((DAY + 1, 1)));
    }
}

#[tokio::test]
async fn count_resets_at_the_dungeon_reset() {
    let d = dungeons(TestDb::tx().await, 1, true).await;
    let hero = d.w.character("Hero", 0).await;
    let (run, entered) = d.enter_on(1, DAY, &[hero]).await;
    entered.unwrap();
    assert!(d.members.leave(run, hero).await.unwrap());
    // The same day, and a clock that stepped back: nothing.
    for (room, day) in [(2, DAY), (3, DAY - 1)] {
        let (_, refused) = d.enter_on(room, day, &[hero]).await;
        assert!(is_unpaid(&refused, hero), "{refused:?}");
    }
    let (_, entered) = d.enter_on(4, DAY + 1, &[hero]).await;
    entered.unwrap();
    assert_eq!(d.used(hero).await, Some((DAY + 1, 1)));
}

#[tokio::test]
async fn unused_entry_lowers_the_count_of_the_same_day_only() {
    let d = dungeons(TestDb::tx().await, 2, true).await;
    let hero = d.w.character("Hero", 0).await;
    let friend = d.w.character("Friend", 0).await;
    d.share_account(friend, hero).await;
    // At the door while 12:00 passes; the other character of the account enters on the new day.
    let (old, entered) = d.enter_on(1, DAY, &[hero]).await;
    entered.unwrap();
    let (new, entered) = d.enter_on(2, DAY + 1, &[friend]).await;
    entered.unwrap();
    assert_eq!(d.used(hero).await, Some((DAY + 1, 1)));
    assert_eq!(
        d.members.release(old, hero).await.unwrap(),
        Release::Released(COUNTED)
    );
    assert_eq!(d.used(hero).await, Some((DAY + 1, 1)));
    // The entry of the new day comes back to it, once.
    for released in [
        Release::Released(EntryCharge::Count { day: DAY + 1 }),
        Release::NoRecord,
    ] {
        assert_eq!(d.members.release(new, friend).await.unwrap(), released);
        assert_eq!(d.used(hero).await, Some((DAY + 1, 0)));
    }
}

#[tokio::test]
async fn an_entry_that_was_used_never_comes_back() {
    let d = dungeons(TestDb::tx().await, 1, true).await;
    let hero = d.w.character("Hero", 0).await;
    let late = d.w.character("Late", 0).await;
    let (run, entered) = d.enter_on(1, DAY, &[hero, late]).await;
    entered.unwrap();
    assert!(d.members.arrived(run, hero, at(20)).await.unwrap());
    assert_eq!(
        d.members.release(run, hero).await.unwrap(),
        Release::Arrived
    );
    // The end of the room gives back to who stood at the door.
    let RoomEnd::Ended(released) = d.runs.end(run, EndReason::Empty, at(30)).await.unwrap() else {
        panic!("the room was open");
    };
    assert_eq!(released.len(), 2);
    assert_eq!(d.used(hero).await, Some((DAY, 1)));
    assert_eq!(d.used(late).await, Some((DAY, 0)));
}

#[tokio::test]
async fn no_premium_keeps_the_old_count() {
    let d = dungeons(TestDb::tx().await, 2, false).await;
    let hero = d.w.character("Hero", 0).await;
    let with_premium = d.w.character("Premium", 0).await;
    // `batch` enters at second 10.
    d.premium_until(with_premium, at(11)).await;
    let ended = d.w.character("Ended", 0).await;
    d.premium_until(ended, at(10)).await;
    for (room, character, counts) in [
        (10, hero, [Some(1), Some(2), None]),
        (20, with_premium, [Some(1), Some(1), Some(1)]),
        (30, ended, [Some(1), Some(2), None]),
    ] {
        for (index, count) in (0..).zip(counts) {
            let day = DAY + index;
            let (run, entered) = d.enter_on(room + index, day, &[character]).await;
            match count {
                Some(count) => {
                    entered.unwrap();
                    assert_eq!(d.used(character).await, Some((day, count)));
                    assert!(d.members.leave(run, character).await.unwrap());
                }
                None => {
                    assert!(is_unpaid(&entered, character), "{entered:?}");
                    assert_eq!(d.used(character).await, Some((day - 1, 2)));
                }
            }
        }
    }
}

#[tokio::test]
async fn unused_key_comes_back_once() {
    let d = dungeons(TestDb::tx().await, 1, true).await;
    let hero = d.w.character("Hero", 10).await;
    let run = d.w.room(DUNGEON, None, 1).await.unwrap();
    // The bag is the item transaction's: the book itself takes no key.
    assert!(is_unpaid(
        &d.members.enter(&batch(run, &[(hero, ONE_KEY)])).await,
        hero
    ));
    let items = PgItemRepo::new(d.w.db.pool().clone());
    items.apply_txn(&key_txn(hero, run)).await.unwrap();
    assert_eq!(d.w.gold(hero).await, 0);
    assert!(d.w.record(hero).await.is_some());
    assert_eq!(
        d.members.release(run, hero).await.unwrap(),
        Release::Released(ONE_KEY)
    );
    assert_eq!(
        d.members.release(run, hero).await.unwrap(),
        Release::NoRecord
    );
    let waiting = PgPendingRewardRepo::new(d.w.db.pool().clone())
        .waiting(hero, 0, 10)
        .await
        .unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].source, RewardSource::EntryKey);
    assert_eq!(
        waiting[0].content,
        RewardContent::Item(RewardItem {
            item: KEY,
            count: 1,
            duration: KEY_DURATION,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: 0,
        })
    );
    // A second key for the same room comes back beside the first.
    let rich = d.w.character("Rich", 20).await;
    for expected in [1, 2] {
        items.apply_txn(&key_txn(rich, run)).await.unwrap();
        d.members.release(run, rich).await.unwrap();
        let waiting = PgPendingRewardRepo::new(d.w.db.pool().clone())
            .waiting(rich, 0, 10)
            .await
            .unwrap();
        assert_eq!(waiting.len(), expected);
    }
}

#[tokio::test]
async fn key_and_entry_move_together() {
    let d = dungeons(TestDb::tx().await, 1, true).await;
    let hero = d.w.character("Hero", 20).await;
    let run = d.w.room(DUNGEON, None, 1).await.unwrap();
    let items = PgItemRepo::new(d.w.db.pool().clone());
    // A room that has ended takes no key.
    let ended = d.w.room(DUNGEON, None, 2).await.unwrap();
    d.runs
        .end(ended, EndReason::Cancelled, at(5))
        .await
        .unwrap();
    assert!(matches!(
        items.apply_txn(&key_txn(hero, ended)).await,
        Err(ItemRepoError::Conflict(_))
    ));
    assert_eq!((d.w.gold(hero).await, d.w.record(hero).await), (20, None));
    // Who cannot pay does not enter: the record goes with the refused transaction.
    let poor = d.w.character("Poor", 0).await;
    assert!(items.apply_txn(&key_txn(poor, run)).await.is_err());
    assert_eq!(d.w.record(poor).await, None);
    // The second click finds the record and pays nothing.
    items.apply_txn(&key_txn(hero, run)).await.unwrap();
    assert!(matches!(
        items.apply_txn(&key_txn(hero, run)).await,
        Err(ItemRepoError::Conflict(_))
    ));
    assert_eq!(d.w.gold(hero).await, 10);
}

/// The transaction of a player that enters with a key. The key is played by 10 gold: which rows an item
/// change touches is the item tests' matter, here it only has to be one transaction with the entry.
fn key_txn(character: CharacterId, run: EventRoomRunId) -> ItemTxnRecord {
    ItemTxnRecord {
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: NonZeroI64::new(-PRICE).map(|delta| GoldChange {
            delta,
            cap: 1_000_000,
        }),
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        service: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(10),
        shop_order: None,
        reward: Some(Box::new(RewardWrite::EnterRoom(batch(
            run,
            &[(character, ONE_KEY)],
        )))),
        skill_unlock: None,
        quest: None,
        sign_in: None,
        bingo: None,
        recovery: None,
        broken_pool: None,
    }
}

#[tokio::test]
async fn an_operator_gives_an_entry_back_and_never_more_than_was_used() {
    let d = dungeons(TestDb::tx().await, 1, false).await;
    let hero = d.w.character("Hero", 0).await;
    assert_eq!(d.entries.give_one(hero, ROOM_ZONE).await.unwrap(), None);
    let (run, entered) = d.enter_on(1, DAY, &[hero]).await;
    entered.unwrap();
    assert!(d.members.arrived(run, hero, at(20)).await.unwrap());
    assert!(d.members.leave(run, hero).await.unwrap());
    // Used up, also on the next day: without a premium nothing renews.
    let (_, refused) = d.enter_on(2, DAY + 1, &[hero]).await;
    assert!(is_unpaid(&refused, hero), "{refused:?}");
    let other = ZoneId(ROOM_ZONE.0 + 500);
    assert_eq!(d.entries.give_one(hero, other).await.unwrap(), None);
    assert_eq!(d.entries.give_one(hero, ROOM_ZONE).await.unwrap(), Some(0));
    assert_eq!(d.entries.give_one(hero, ROOM_ZONE).await.unwrap(), None);
    let (_, entered) = d.enter_on(3, DAY + 1, &[hero]).await;
    entered.unwrap();
}
