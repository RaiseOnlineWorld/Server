//! Rewards in the database (Phase 7 Task 7; `docs/data/tables/pending_reward.md`,
//! `character_event_reward.md`): the end of a room and its payments are one transaction, one key pays once
//! whichever way it is used, and a waiting line is delivered once.
//!
//! Two sessions at once need commits, so those tests lease a database of their own.

use std::num::NonZeroI64;

use jiff::civil::date;
use ro_db::{
    AwakeChange, CharacterProgress, CharacterSnapshot, EventKey, EventPayment, EventRewardRepo,
    FinishRoom, GoldChange, ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord, Paid,
    PendingReward, PendingRewardRepo, PgItemRepo, PgPendingRewardRepo, Place, PointDelta,
    PointPeriod, RewardBasis, RewardContent, RewardItem, RewardLineRow, RewardSource, RewardWrite,
    RoomFinish,
};

use super::*;

const GOLD: i64 = 500;
const CAP: i64 = 1_000_000;
/// An item number no content row has: a waiting line does not ask for one.
const GIFT: RewardItem = RewardItem {
    item: ItemId(385_054_000),
    count: 2,
    duration: 1,
    remaining_rental_time: 0,
    expiration_time: 1_440,
    flag: 4,
};

fn lines(contents: &[RewardContent]) -> Vec<RewardLineRow> {
    (1..)
        .zip(contents)
        .map(|(number, content)| RewardLineRow {
            number,
            content: *content,
        })
        .collect()
}

fn payment(character: CharacterId, contents: &[RewardContent]) -> EventPayment {
    EventPayment {
        character,
        basis: RewardBasis {
            team: Some(1),
            placement: Some(2),
            group: None,
        },
        lines: lines(contents),
    }
}

fn finish(run: EventRoomRunId, payments: Vec<EventPayment>, late: &[CharacterId]) -> FinishRoom {
    FinishRoom {
        run,
        winner: Some(1),
        scores: Some((1500, 900)),
        payments,
        late: late.to_vec(),
        held: Vec::new(),
        hold_until: at(160),
        at: at(100),
    }
}

/// An item transaction of `character` that gives `gold` and writes `reward`.
pub(super) fn txn(character: CharacterId, gold: i64, reward: RewardWrite) -> ItemTxnRecord {
    ItemTxnRecord {
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: NonZeroI64::new(gold).map(|delta| GoldChange { delta, cap: CAP }),
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        service: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(200),
        shop_order: None,
        reward: Some(Box::new(reward)),
        skill_unlock: None,
        quest: None,
        sign_in: None,
        bingo: None,
        recovery: None,
    }
}

fn deliver(rows: &[i64], action_points: i32) -> RewardWrite {
    RewardWrite::Deliver {
        rows: rows.to_vec(),
        action_points,
    }
}

impl World {
    fn rewards(&self) -> EventRewardRepo<GoldBook> {
        EventRewardRepo::new(self.db.pool().clone(), GoldBook)
    }

    fn items(&self) -> PgItemRepo {
        PgItemRepo::new(self.db.pool().clone())
    }

    async fn waiting(&self, character: CharacterId) -> Vec<PendingReward> {
        PgPendingRewardRepo::new(self.db.pool().clone())
            .waiting(character, 0, 100)
            .await
            .unwrap()
    }

    async fn contents(&self, character: CharacterId) -> Vec<RewardContent> {
        self.waiting(character)
            .await
            .iter()
            .map(|line| line.content)
            .collect()
    }

    async fn claims(&self, character: CharacterId) -> i64 {
        // runtime: test support (K81)
        sqlx::query_scalar(
            "SELECT count(*) FROM game.character_event_reward WHERE character_id = $1",
        )
        .bind(character.0)
        .fetch_one(self.db.pool())
        .await
        .unwrap()
    }

    /// A room with `members` inside, all of them arrived.
    async fn room_with(&self, members: &[CharacterId]) -> EventRoomRunId {
        let run = self.room(DUNGEON, None, 1).await.unwrap();
        let free: Vec<_> = members
            .iter()
            .map(|who| (*who, EntryCharge::Free))
            .collect();
        self.enter(run, &free).await.unwrap();
        for who in members {
            assert!(self.members.arrived(run, *who, at(20)).await.unwrap());
        }
        run
    }

    async fn is_conflict(&self, record: &ItemTxnRecord) -> bool {
        match self.items().apply_txn(record).await {
            Ok(()) => false,
            Err(ItemRepoError::Conflict(_)) => true,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
}

#[tokio::test]
async fn crash_after_the_finish_pays_once_at_login() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    let run = w.room_with(&[hero]).await;
    let given = [
        RewardContent::Item(GIFT),
        RewardContent::Gold(GOLD),
        RewardContent::Experience(1_000),
        RewardContent::Loyalty(250),
        RewardContent::ActionPoints(100),
    ];
    let end = finish(run, vec![payment(hero, &given)], &[]);
    let done = w.rewards().finish_room(&end).await.unwrap();
    assert!(
        matches!(&done, RoomFinish::Finished { paid, released }
            if *paid == [hero] && released.len() == 1),
        "{done:?}"
    );
    assert_eq!(
        w.end_of(run).await,
        (Some("completed".to_owned()), COMPLETED)
    );
    // The server stops here. The next boot finds nothing to end, and the lines wait as they were.
    assert_eq!(
        w.runs
            .end(run, EndReason::ServerStop, at(200))
            .await
            .unwrap(),
        RoomEnd::AlreadyEnded
    );
    assert_eq!(w.contents(hero).await, given);
    assert_eq!(w.record(hero).await, None);
    assert!(
        w.waiting(hero)
            .await
            .iter()
            .all(|line| line.source == RewardSource::EventRoom)
    );
}

#[tokio::test]
async fn crash_before_the_finish_pays_nothing() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    let run = w.room_with(&[hero]).await;
    w.runs
        .end(run, EndReason::ServerStop, at(90))
        .await
        .unwrap();
    // Even a finish that still comes changes nothing and says that nobody was paid.
    let end = finish(run, vec![payment(hero, &[RewardContent::Gold(GOLD)])], &[]);
    assert_eq!(
        w.rewards().finish_room(&end).await.unwrap(),
        RoomFinish::AlreadyEnded { paid: Vec::new() }
    );
    assert_eq!(w.contents(hero).await, []);
    assert_eq!(w.claims(hero).await, 0);
    assert_eq!(w.end_of(run).await.0, Some("server_stop".to_owned()));
}

#[tokio::test]
async fn finish_twice_pays_once() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    let run = w.room_with(&[hero]).await;
    let end = finish(run, vec![payment(hero, &[RewardContent::Gold(GOLD)])], &[]);
    w.rewards().finish_room(&end).await.unwrap();
    // The answer to a second try after an unknown commit names who was paid.
    assert_eq!(
        w.rewards().finish_room(&end).await.unwrap(),
        RoomFinish::AlreadyEnded { paid: vec![hero] }
    );
    assert_eq!(w.contents(hero).await, [RewardContent::Gold(GOLD)]);
}

#[tokio::test]
async fn leaver_gets_nothing_and_who_never_arrived_gets_the_entry_back() {
    let w = world().await;
    let stays = w.character("Stays", 0).await;
    let leaves = w.character("Leaves", 0).await;
    let absent = w.character("Absent", PRICE).await;
    let run = w.room_with(&[stays, leaves]).await;
    w.enter(run, &[(absent, COUNTED)]).await.unwrap();
    assert_eq!(w.gold(absent).await, 0);
    assert!(w.members.leave(run, leaves).await.unwrap());
    // The room believes that all three are inside.
    let gold = [RewardContent::Gold(GOLD)];
    let all = [stays, leaves, absent].map(|who| payment(who, &gold));
    let done = w
        .rewards()
        .finish_room(&finish(run, all.to_vec(), &[]))
        .await
        .unwrap();
    assert!(matches!(done, RoomFinish::Finished { paid, .. } if paid == [stays]));
    assert_eq!(w.contents(stays).await, gold);
    for nobody in [leaves, absent] {
        assert_eq!(w.contents(nobody).await, []);
        assert_eq!(w.claims(nobody).await, 0);
    }
    assert_eq!(w.gold(absent).await, PRICE);
}

/// The end of `run` with 500 gold held for each of `late`.
fn held_for(run: EventRoomRunId, late: &[CharacterId]) -> FinishRoom {
    FinishRoom {
        held: late
            .iter()
            .map(|who| payment(*who, &[RewardContent::Gold(GOLD)]))
            .collect(),
        ..finish(run, Vec::new(), late)
    }
}

#[tokio::test]
async fn late_return_is_paid_once_and_who_gives_up_is_not() {
    let w = world().await;
    let back = w.character("Back", 0).await;
    let gone = w.character("Gone", 0).await;
    let run = w.room_with(&[back, gone]).await;
    let end = held_for(run, &[back, gone]);
    let RoomFinish::Finished { paid, .. } = w.rewards().finish_room(&end).await.unwrap() else {
        panic!("the room was open");
    };
    assert_eq!(paid, [], "a held reward is not paid yet");
    // The answer of a write that is made again says the same.
    assert_eq!(
        w.rewards().finish_room(&end).await.unwrap(),
        RoomFinish::AlreadyEnded { paid: Vec::new() }
    );
    // Both keep the room record; what they would get is written and waits for nobody yet.
    for who in [back, gone] {
        assert!(w.record(who).await.is_some());
        assert_eq!((w.contents(who).await, w.claims(who).await), (vec![], 1));
    }
    let rewards = w.rewards();
    let pay = |who| {
        let rewards = rewards.clone();
        async move { rewards.pay_late(run, who).await.unwrap() }
    };
    assert_eq!(pay(back).await, Paid::Now);
    assert_eq!(pay(back).await, Paid::NotNow);
    assert_eq!(w.contents(back).await, [RewardContent::Gold(GOLD)]);
    assert_eq!(w.record(back).await, None);
    // The time is over: the place is given up, and claim and reward go with it.
    assert!(w.members.leave(run, gone).await.unwrap());
    assert_eq!(pay(gone).await, Paid::NotNow);
    assert_eq!((w.contents(gone).await, w.claims(gone).await), (vec![], 0));
    // Who was paid and leaves again loses nothing.
    assert!(!w.members.leave(run, back).await.unwrap());
    assert_eq!(w.contents(back).await, [RewardContent::Gold(GOLD)]);
}

/// A crash in the minute of the late ones: the boot frees what is held, because nobody could come back.
#[tokio::test]
async fn the_boot_frees_what_was_held() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    let run = w.room_with(&[hero]).await;
    w.rewards()
        .finish_room(&held_for(run, &[hero]))
        .await
        .unwrap();
    assert_eq!(w.contents(hero).await, []);
    assert_eq!(w.members.clear_ended().await.unwrap(), 1);
    assert_eq!(w.record(hero).await, None);
    assert_eq!(w.contents(hero).await, [RewardContent::Gold(GOLD)]);
    // Neither a second boot nor the return after it pays again.
    assert_eq!(w.members.clear_ended().await.unwrap(), 0);
    assert_eq!(w.rewards().pay_late(run, hero).await.unwrap(), Paid::NotNow);
    assert_eq!(w.waiting(hero).await.len(), 1);
}

/// Entering the next room takes the record of the ended one away, and with it what was held there.
#[tokio::test]
async fn who_enters_another_room_gives_the_held_reward_up() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    let run = w.room_with(&[hero]).await;
    w.rewards()
        .finish_room(&held_for(run, &[hero]))
        .await
        .unwrap();
    let next = w.room(DUNGEON, None, 2).await.unwrap();
    w.enter(next, &[(hero, EntryCharge::Free)]).await.unwrap();
    assert_eq!((w.contents(hero).await, w.claims(hero).await), (vec![], 0));
    assert_eq!(w.members.clear_ended().await.unwrap(), 0);
    assert_eq!(w.contents(hero).await, []);
}

#[tokio::test]
async fn an_open_room_pays_nobody_as_late() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    let run = w.room_with(&[hero]).await;
    assert_eq!(w.rewards().pay_late(run, hero).await.unwrap(), Paid::NotNow);
    assert!(
        w.record(hero).await.is_some(),
        "the member stays in the room"
    );
}

#[tokio::test]
async fn rider_and_batch_on_one_key_pay_once() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let key = EventKey::Occurrence(run);
    let claim = |who| {
        let write = RewardWrite::Claim {
            key,
            basis: RewardBasis::default(),
            waiting: vec![RewardLineRow {
                number: 2,
                content: RewardContent::Experience(70),
            }],
        };
        txn(who, GOLD, write)
    };
    let gold = [RewardContent::Gold(GOLD)];
    // The player first, then the server.
    let first = w.character("First", 0).await;
    assert!(!w.is_conflict(&claim(first)).await);
    let paid = w
        .rewards()
        .pay(run, &[payment(first, &gold)], at(100))
        .await
        .unwrap();
    assert_eq!(paid, []);
    assert_eq!(w.gold(first).await, GOLD);
    assert_eq!(w.contents(first).await, [RewardContent::Experience(70)]);
    // The server first, then the player.
    let second = w.character("Second", 0).await;
    let paid = w
        .rewards()
        .pay(run, &[payment(second, &gold)], at(100))
        .await
        .unwrap();
    assert_eq!(paid, [second]);
    assert!(w.is_conflict(&claim(second)).await);
    assert_eq!(w.gold(second).await, 0, "the refused claim gave no gold");
    assert_eq!(w.contents(second).await, gold);
    for who in [first, second] {
        assert_eq!(w.claims(who).await, 1);
    }
}

#[tokio::test]
async fn refused_commit_leaves_no_claim() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    let claim = RewardWrite::Claim {
        key: EventKey::Occurrence(run),
        basis: RewardBasis::default(),
        waiting: lines(&[RewardContent::Loyalty(5)]),
    };
    // The items come after the claim: a stack that is not there refuses the whole transaction.
    let broken = ItemTxnRecord {
        ops: vec![ItemOpRecord::Decrement {
            at: Place {
                container: 2,
                slot_number: 0,
            },
            serial: 1,
            by: 1,
        }],
        ..txn(hero, GOLD, claim.clone())
    };
    assert!(w.is_conflict(&broken).await);
    assert_eq!((w.claims(hero).await, w.gold(hero).await), (0, 0));
    assert_eq!(w.contents(hero).await, []);
    assert!(!w.is_conflict(&txn(hero, 0, claim)).await);
    assert_eq!(w.claims(hero).await, 1);
}

#[tokio::test]
async fn pending_reward_is_delivered_once_and_to_its_owner() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    let other = w.character("Other", 0).await;
    let given = [RewardContent::Gold(GOLD), RewardContent::ActionPoints(100)];
    w.rewards()
        .pay(run, &[payment(hero, &given)], at(100))
        .await
        .unwrap();
    let rows: Vec<i64> = w.waiting(hero).await.iter().map(|line| line.id).collect();
    assert_eq!(rows.len(), 2);
    assert!(w.is_conflict(&txn(other, GOLD, deliver(&rows, 100))).await);
    assert!(!w.is_conflict(&txn(hero, GOLD, deliver(&rows, 100))).await);
    assert!(w.is_conflict(&txn(hero, GOLD, deliver(&rows, 100))).await);
    // One line that was delivered refuses the ones beside it.
    assert!(
        w.is_conflict(&txn(hero, GOLD, deliver(&rows[..1], 0)))
            .await
    );
    assert_eq!((w.gold(hero).await, w.gold(other).await), (GOLD, 0));
    let row = character_row(&w, hero).await;
    assert_eq!(row.action_points, 100);
    assert_eq!(w.contents(hero).await, []);
}

/// The stored action points are of the month before: the save that starts the month goes before the delivery
/// (`ro-game::item_services`), and what comes after it keeps the reward.
#[tokio::test]
async fn action_points_of_a_reward_stay_in_the_month_they_came_in() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    // runtime: test support (K81)
    sqlx::query(
        "UPDATE game.character SET action_points = 40, action_points_reset_day = '2026-11-20'
         WHERE character_id = $1",
    )
    .bind(hero.0)
    .execute(w.db.pool())
    .await
    .unwrap();
    w.rewards()
        .pay(
            run,
            &[payment(hero, &[RewardContent::ActionPoints(100)])],
            at(100),
        )
        .await
        .unwrap();
    let rows: Vec<i64> = w.waiting(hero).await.iter().map(|line| line.id).collect();
    let repo = PgCharacterRepo::new(w.db.pool().clone());
    let row = character_row(&w, hero).await;
    let month_begins = |earned| {
        let mut snapshot = save(&row, 0, 0, &[]);
        if let Some(points) = &mut snapshot.points {
            points.brings_month = true;
            points.action_points = earned;
        }
        snapshot
    };
    repo.save_snapshot(&month_begins(0)).await.unwrap();
    assert_eq!(character_row(&w, hero).await.action_points, 0);
    w.items()
        .apply_txn(&txn(hero, 0, deliver(&rows, 100)))
        .await
        .unwrap();
    repo.save_snapshot(&month_begins(5)).await.unwrap();
    assert_eq!(character_row(&w, hero).await.action_points, 105);
}

/// More lines than one answer holds: the next question asks for those behind them.
#[tokio::test]
async fn waiting_lines_are_read_page_by_page() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    let given = [1, 2, 3].map(RewardContent::Gold);
    w.rewards()
        .pay(run, &[payment(hero, &given)], at(100))
        .await
        .unwrap();
    let repo = PgPendingRewardRepo::new(w.db.pool().clone());
    let first = repo.waiting(hero, 0, 2).await.unwrap();
    assert_eq!(first.len(), 2);
    let rest = repo.waiting(hero, first[1].id, 2).await.unwrap();
    let contents: Vec<_> = first.iter().chain(&rest).map(|line| line.content).collect();
    assert_eq!(contents, given);
}

#[tokio::test]
async fn a_deleted_character_is_not_paid_and_stops_nobody() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let gone = w.character("Gone", 0).await;
    let hero = w.character("Hero", 0).await;
    // runtime: test support (K81)
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(gone.0)
        .execute(w.db.pool())
        .await
        .unwrap();
    let gold = [RewardContent::Gold(GOLD)];
    let both = [payment(gone, &gold), payment(hero, &gold)];
    let paid = w.rewards().pay(run, &both, at(100)).await.unwrap();
    assert_eq!(paid, [hero]);
    assert_eq!(w.claims(gone).await, 0);
}

pub(crate) async fn character_row(w: &World, who: CharacterId) -> ro_db::CharacterRow {
    PgCharacterRepo::new(w.db.pool().clone())
        .load(who)
        .await
        .unwrap()
        .unwrap()
}

/// The month of the action points; these saves carry none of them.
pub(crate) fn month() -> PointPeriod {
    PointPeriod::new(date(2026, 12, 10), date(2026, 12, 1), date(2027, 1, 1)).unwrap()
}

/// A save of `row` that names `settled` and brings `earned` battle points, all and for the month.
pub(crate) fn save(
    row: &ro_db::CharacterRow,
    experience: i64,
    earned: i64,
    settled: &[i64],
) -> CharacterSnapshot {
    CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: Vec3::ZERO,
        rotation_yaw: 0.0,
        level: row.level,
        experience,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: 0,
        logged_out_at: None,
        shortcuts: None,
        saved_skills: None,
        professions: None,
        progress: Some(CharacterProgress {
            strength: row.strength,
            stamina: row.stamina,
            dexterity: row.dexterity,
            intelligence: row.intelligence,
            charisma: row.charisma,
            stat_points: row.stat_points,
            skill_points: row.skill_points,
            awake_level: row.awake_level,
            class: row.class,
        }),
        points: Some(PointDelta {
            battle_points: earned,
            battle_points_monthly: earned,
            ..PointDelta::none(month())
        }),
        item_durations: Vec::new(),
        item_decrements: Vec::new(),
        item_rune_flags: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        settled_rewards: settled.to_vec(),
        quests: ro_db::QuestSave::default(),
        hides_equipment_info: None,
    }
}

#[tokio::test]
async fn a_repeated_save_settles_a_row_once() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    let given = [
        RewardContent::Experience(1_000),
        RewardContent::Loyalty(250),
        RewardContent::Gold(GOLD),
    ];
    w.rewards()
        .pay(run, &[payment(hero, &given)], at(100))
        .await
        .unwrap();
    let rows: Vec<i64> = w.waiting(hero).await.iter().map(|line| line.id).collect();
    let row = character_row(&w, hero).await;
    let repo = PgCharacterRepo::new(w.db.pool().clone());
    // A save that does not hold the points settles nothing.
    repo.save_snapshot(&save(&row, 0, 0, &[])).await.unwrap();
    assert_eq!(w.contents(hero).await, given);
    // Named by mistake, a gold line is not a save's to settle.
    // The points are a difference: the second save has none left, and names the lines again.
    for earned in [250, 0] {
        repo.save_snapshot(&save(&row, 1_000, earned, &rows))
            .await
            .unwrap();
        assert_eq!(w.contents(hero).await, [RewardContent::Gold(GOLD)]);
        let stored = character_row(&w, hero).await;
        assert_eq!((stored.experience, stored.loyalty), (1_000, 250));
    }
}

/// The save leaves out the experience where the stored awake level is another one, so its line must stay:
/// settled without the value, the reward would be lost.
#[tokio::test]
async fn a_save_that_writes_no_experience_settles_none() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    let given = [RewardContent::Experience(1_000)];
    w.rewards()
        .pay(run, &[payment(hero, &given)], at(100))
        .await
        .unwrap();
    let rows: Vec<i64> = w.waiting(hero).await.iter().map(|line| line.id).collect();
    let before = character_row(&w, hero).await;
    let awakening = |reward: Option<RewardWrite>| ItemTxnRecord {
        awake: Some(AwakeChange {
            from: 0,
            to: 1,
            experience: 7,
            action_points: 0,
        }),
        reward: reward.map(Box::new),
        ..txn(hero, 0, deliver(&[], 0))
    };
    w.items().apply_txn(&awakening(None)).await.unwrap();
    let repo = PgCharacterRepo::new(w.db.pool().clone());
    repo.save_snapshot(&save(&before, 1_000, 0, &rows))
        .await
        .unwrap();
    assert_eq!(w.contents(hero).await, given);
    let stored = character_row(&w, hero).await;
    assert_eq!((stored.awake_level, stored.experience), (1, 7));
}

/// An awakening writes the counter as a number that holds the reward: a crash right after it must not leave
/// the line for the next login.
#[tokio::test]
async fn an_awakening_settles_the_experience_it_writes() {
    let w = world().await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    w.rewards()
        .pay(
            run,
            &[payment(hero, &[RewardContent::Experience(1_000)])],
            at(100),
        )
        .await
        .unwrap();
    let rows: Vec<i64> = w.waiting(hero).await.iter().map(|line| line.id).collect();
    assert_eq!(rows.len(), 1);
    let record = ItemTxnRecord {
        awake: Some(AwakeChange {
            from: 0,
            to: 1,
            experience: 7,
            action_points: 0,
        }),
        ..txn(hero, 0, RewardWrite::Settle { rows })
    };
    w.items().apply_txn(&record).await.unwrap();
    assert_eq!(w.contents(hero).await, []);
}

/// Every way to pay one key, all at the same time, on connections of their own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sessions_claim_once() {
    let w = world_in(TestDb::pooled().await).await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    let mut riders = Vec::new();
    let mut batches = Vec::new();
    for _ in 0..4 {
        let items = w.items();
        let record = txn(
            hero,
            GOLD,
            RewardWrite::Claim {
                key: EventKey::Occurrence(run),
                basis: RewardBasis::default(),
                waiting: Vec::new(),
            },
        );
        riders.push(tokio::spawn(async move { items.apply_txn(&record).await }));
        let rewards = w.rewards();
        let gold = payment(hero, &[RewardContent::Gold(GOLD)]);
        batches.push(tokio::spawn(async move {
            rewards.pay(run, &[gold], at(100)).await
        }));
    }
    let mut paid: i64 = 0;
    for rider in riders {
        match rider.await.unwrap() {
            Ok(()) => paid += 1,
            Err(ItemRepoError::Conflict(_)) => {}
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    for batch in batches {
        paid += i64::try_from(batch.await.unwrap().unwrap().len()).unwrap();
    }
    assert_eq!(paid, 1, "one of the eight");
    assert_eq!(w.claims(hero).await, 1);
    let waits = i64::try_from(w.waiting(hero).await.len()).unwrap();
    assert_eq!(w.gold(hero).await + waits * GOLD, GOLD);
}

/// The same waiting line, delivered by several sessions at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sessions_deliver_once() {
    let w = world_in(TestDb::pooled().await).await;
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let hero = w.character("Hero", 0).await;
    w.rewards()
        .pay(run, &[payment(hero, &[RewardContent::Gold(GOLD)])], at(100))
        .await
        .unwrap();
    let rows: Vec<i64> = w.waiting(hero).await.iter().map(|line| line.id).collect();
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let items = w.items();
        let record = txn(hero, GOLD, deliver(&rows, 0));
        tasks.push(tokio::spawn(async move { items.apply_txn(&record).await }));
    }
    let mut delivered = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => delivered += 1,
            Err(ItemRepoError::Conflict(_)) => {}
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!(delivered, 1);
    assert_eq!(w.gold(hero).await, GOLD);
}

/// The checks of the table: what the code cannot write, nobody else can either.
#[tokio::test]
async fn the_table_refuses_a_line_that_means_nothing() {
    let w = world_in(TestDb::pooled().await).await;
    let hero = w.character("Hero", 0).await;
    let row = |kind: &str, columns: &str, values: &str| {
        format!(
            "INSERT INTO game.pending_reward (character_id, source_kind, source_id, line_number, \
             created_at, {columns}) VALUES ({}, '{kind}', 1, 1, now(), {values})",
            hero.0
        )
    };
    let item =
        "item_id, item_count, item_duration, remaining_rental_time, expiration_time, item_flag";
    let cases = [
        ("no such source", row("mail", "gold", "5")),
        ("nothing", row("bingo", "gold", "NULL")),
        ("two things", row("bingo", "gold, experience", "5, 5")),
        ("no gold", row("bingo", "gold", "0")),
        ("negative experience", row("bingo", "experience", "-1")),
        ("negative points", row("bingo", "loyalty", "-1")),
        (
            "too many points",
            row("bingo", "action_points", "2147483648"),
        ),
        ("half an item", row("bingo", "item_id, item_count", "1, 1")),
        ("no piece", row("bingo", item, "1, 0, 1, 0, 0, 0")),
        (
            "a flag of two bytes",
            row("bingo", item, "1, 1, 1, 0, 0, 256"),
        ),
        (
            "delivered before it was made",
            row(
                "bingo",
                "gold, delivered_at",
                "5, now() - interval '1 hour'",
            ),
        ),
    ];
    for (what, sql) in cases {
        // runtime: test support (K81)
        let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(w.db.pool())
            .await
            .expect_err(what);
        let code = error.as_database_error().and_then(|e| e.code());
        assert_eq!(code.as_deref(), Some("23514"), "{what}: {error}");
    }
    // Vacuum guard: a sound line passes, and its key is taken then.
    let sound = row("bingo", item, "1, 1, 1, 0, 0, 0");
    for expected in [None, Some("23505")] {
        // runtime: test support (K81)
        let done = sqlx::raw_sql(sqlx::AssertSqlSafe(sound.clone()))
            .execute(w.db.pool())
            .await;
        let code = done
            .err()
            .and_then(|error| error.as_database_error()?.code().map(|c| c.into_owned()));
        assert_eq!(code.as_deref(), expected);
    }
}
