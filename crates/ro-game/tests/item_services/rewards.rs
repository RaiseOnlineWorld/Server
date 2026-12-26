//! Waiting rewards through the instance (Phase 7 Task 7, `docs/data/tables/pending_reward.md`): they are read
//! after the entry and when somebody says so, given once, and a full bag keeps them. The test is the desk
//! that reads the database, and the writer that commits.

use std::time::Duration;

use glam::Vec3;
use jiff::SignedDuration;
use ro_db::{
    CharacterRepo, CharacterSnapshot, EconomyLogEntry, EventKey, EventRoomRunId, EventRunId,
    ItemOpRecord, ItemRepo, LoggedCurrency, PendingReward, RewardBasis, RewardContent, RewardItem,
    RewardLineRow, RewardSource, RewardWrite,
};
use ro_game::effect::Effect;
use ro_game::instance::InstanceInput;
use ro_game::item::ItemTxnFailure;
use ro_game::persist::PersistJob;
use ro_game::reward::delivery::plan_claim;
use ro_game::unit::Life;
use ro_game::world::{HomePlace, RoomKey, RoomPlace, RoomSeat};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Clock, EventId, Exp, Gold, ItemId, ZoneId};

use crate::{CAP, POTION, PURSE, RED, SWORD, Services, common, held, inv, services};

const WAITING: &str =
    "Rewards are waiting for you. Free some space or weight in your inventory to receive them.";
const DELIVERED: &str = "You have received your reward.";
/// `EGiveItemType::EventReward`, `EGoldLossType::EventReward`.
const ITEM_REASON: i16 = 15;
const GOLD_REASON: i16 = 26;
/// `ItemFlag` 12: soul bound.
const SOULBOUND: i16 = 12;
/// Slots of the inventory.
const SLOTS: u16 = 32;

fn line(id: i64, content: RewardContent) -> PendingReward {
    PendingReward {
        id,
        source: RewardSource::EventRoom,
        content,
    }
}

fn gift(item: ItemId, count: i32) -> RewardItem {
    RewardItem {
        item,
        count,
        duration: 7,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: 0,
    }
}

fn potions(id: i64, count: i32) -> PendingReward {
    line(id, RewardContent::Item(gift(POTION, count)))
}

fn delivered(record: &ro_db::ItemTxnRecord) -> (&[i64], i32) {
    match record.reward.as_deref() {
        Some(RewardWrite::Deliver {
            rows,
            action_points,
        }) => (rows, *action_points),
        other => panic!("a delivery: {other:?}"),
    }
}

impl Services {
    /// Answers the question for the waiting rewards with `rows` and runs the tick that takes it.
    fn rewards_are(&mut self, rows: &[PendingReward]) {
        let query = self.reward_queries.try_recv().expect("the desk was asked");
        assert_eq!(query.character, self.player().character);
        query.reply.send(rows.to_vec()).unwrap();
        self.h.tick();
    }

    fn nobody_asks(&mut self) {
        assert!(self.reward_queries.try_recv().is_err(), "no question");
    }

    fn wait(&mut self, seconds: u64) {
        self.h.clock.advance(Duration::from_secs(seconds));
        self.h.tick();
        self.h.ack();
    }

    /// The server's own write says that something waits.
    fn parked(&mut self) {
        let character = self.player().character;
        self.h
            .inbound
            .try_send(InstanceInput::RewardParked { character })
            .unwrap();
        self.h.tick();
    }

    /// The saves queued since the last look.
    fn saves(&mut self) -> Vec<CharacterSnapshot> {
        std::iter::from_fn(|| self.jobs.try_recv().ok())
            .filter_map(|job| match job {
                PersistJob::Snapshot(snapshot) | PersistJob::FinalSave { snapshot, .. } => {
                    Some(snapshot)
                }
                _ => None,
            })
            .collect()
    }

    /// A bag without a free slot, of things that weigh nothing.
    fn fill_the_bag(&mut self) {
        let full: Vec<_> = (0..SLOTS)
            .map(|slot| (inv(slot), held(100 + i64::from(slot), RED, 1)))
            .collect();
        self.set_items(&full);
    }
}

// covers: rpc:ModularPlayerCharacter_C.SendClientActionPointsChange
#[tokio::test]
async fn offline_winner_gets_it_at_login() {
    let mut s = services().await;
    let points = s.player().action_points;
    let mark = s.mark();
    s.rewards_are(&[
        potions(11, 3),
        line(12, RewardContent::Gold(500)),
        line(13, RewardContent::ActionPoints(100)),
    ]);
    assert_eq!(s.items(), [], "nothing before the commit");
    let record = s.answer_item(Ok(()));
    assert_eq!(delivered(&record), (&[11, 12, 13][..], 100));
    assert_eq!(record.gold.unwrap().delta.get(), 500);
    let logged: Vec<(i64, i16)> = record
        .log
        .iter()
        .map(|entry| match entry {
            EconomyLogEntry::Item { amount, reason, .. } => (i64::from(amount.get()), reason.get()),
            EconomyLogEntry::Gold { delta, reason } => (delta.get(), reason.get()),
            EconomyLogEntry::Currency {
                currency,
                delta,
                reason,
            } => {
                assert_eq!(*currency, LoggedCurrency::ActionPoints);
                (delta.get(), reason.get())
            }
        })
        .collect();
    assert_eq!(
        logged,
        [(3, ITEM_REASON), (500, GOLD_REASON), (100, GOLD_REASON)]
    );
    let bag = s.items();
    assert_eq!(bag.len(), 1);
    assert_eq!((bag[0].1.item, bag[0].1.amount), (POTION, 3));
    assert_eq!(s.player().gold, Gold(PURSE.0 + 500));
    assert_eq!(s.player().action_points, points + 100);
    // The client is told what was given, after the commit.
    let gold = s.pawn_calls::<pawn::ChangeGoldClinetSendParams>(mark);
    assert_eq!(gold.len(), 1);
    assert_eq!(gold[0].new_gold, Some(500));
    let shown = s.pawn_calls::<pawn::SendClientActionPointsChangeParams>(mark);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].newi_action_points, Some(points + 100));
    assert_eq!(s.lines().await, [(DELIVERED.to_owned(), true)]);
    // And never again.
    s.wait(120);
    s.no_item_job();
    s.nobody_asks();
}

#[tokio::test]
async fn full_bag_reward_waits_and_is_told_once() {
    let mut s = services().await;
    s.fill_the_bag();
    s.rewards_are(&[potions(11, 1)]);
    s.no_item_job();
    assert_eq!(s.lines().await, [(WAITING.to_owned(), false)]);
    // Tried again every minute, told no second time.
    s.wait(59);
    s.wait(61);
    s.no_item_job();
    assert_eq!(s.lines().await, []);
    // A slot is free: within a minute the reward is there.
    s.set_items(&[]);
    s.wait(1);
    s.no_item_job();
    s.wait(60);
    let record = s.next_item_job();
    assert_eq!(delivered(&record.record), (&[11][..], 0));
    record.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.items().len(), 1);
    assert_eq!(s.lines().await, [(DELIVERED.to_owned(), true)]);
}

#[tokio::test]
async fn what_fits_is_given_and_the_rest_waits() {
    let mut s = services().await;
    // Two swords weigh more than the player carries, one does not.
    let sword = |id| line(id, RewardContent::Item(gift(SWORD, 1)));
    s.rewards_are(&[sword(11), sword(12), line(13, RewardContent::Gold(5))]);
    let record = s.answer_item(Ok(()));
    assert_eq!(delivered(&record), (&[11, 13][..], 0));
    s.no_item_job();
    assert_eq!(
        s.lines().await,
        [(DELIVERED.to_owned(), true), (WAITING.to_owned(), false)]
    );
    s.set_items(&[]);
    s.wait(60);
    assert_eq!(delivered(&s.answer_item(Ok(()))), (&[12][..], 0));
}

#[tokio::test]
async fn gold_beyond_the_cap_waits() {
    let mut s = services().await;
    s.player_mut().gold = CAP;
    s.rewards_are(&[line(11, RewardContent::Gold(1))]);
    s.no_item_job();
    s.player_mut().gold = Gold(CAP.0 - 1);
    s.wait(60);
    s.answer_item(Ok(()));
    assert_eq!(s.player().gold, CAP);
}

#[tokio::test]
async fn the_time_of_an_item_starts_at_the_delivery_and_its_binding_stays() {
    let mut s = services().await;
    s.fill_the_bag();
    let bound = RewardItem {
        expiration_time: 60,
        flag: SOULBOUND,
        ..gift(SWORD, 1)
    };
    s.rewards_are(&[line(11, RewardContent::Item(bound))]);
    s.wait(120);
    s.no_item_job();
    s.set_items(&[]);
    s.wait(60);
    let now = s.now();
    let record = s.answer_item(Ok(()));
    let [ItemOpRecord::Create { item, .. }] = &record.ops[..] else {
        panic!("one new item: {:?}", record.ops);
    };
    assert_eq!(item.item_flag, SOULBOUND);
    let end = now.checked_add(SignedDuration::from_hours(1)).unwrap();
    assert_eq!(item.expires_at, Some(end));
}

#[tokio::test]
async fn a_reward_that_no_longer_exists_does_not_hold_back_the_others() {
    let mut s = services().await;
    s.rewards_are(&[
        line(11, RewardContent::Item(gift(ItemId(999_999_000), 1))),
        potions(12, 1),
    ]);
    assert_eq!(delivered(&s.answer_item(Ok(()))), (&[12][..], 0));
    // The broken one stays in the database and is not tried again in this stay.
    s.wait(120);
    s.no_item_job();
    assert_eq!(s.lines().await, [(DELIVERED.to_owned(), true)]);
}

#[tokio::test]
async fn a_refused_delivery_asks_the_database_again() {
    let mut s = services().await;
    s.rewards_are(&[potions(11, 1), potions(12, 2)]);
    // Another session delivered line 11 meanwhile.
    s.answer_item(Err(ItemTxnFailure::Conflict));
    assert_eq!(s.items(), []);
    s.wait(59);
    s.no_item_job();
    s.nobody_asks();
    s.wait(1);
    s.rewards_are(&[potions(12, 2)]);
    assert_eq!(delivered(&s.answer_item(Ok(()))), (&[12][..], 0));
    assert_eq!(s.items()[0].1.amount, 2);
}

#[tokio::test]
async fn an_unknown_outcome_disconnects_and_gives_nothing_in_memory() {
    let mut s = services().await;
    s.rewards_are(&[potions(11, 1), line(12, RewardContent::ActionPoints(5))]);
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none());
    // What the final save writes holds neither the item nor a settled line.
    let saves = s.saves();
    assert_eq!(saves.len(), 1);
    assert!(saves[0].settled_rewards.is_empty());
}

// covers: rpc:ModularPlayerCharacter_C.SendClinetLoyaltyChange
#[tokio::test]
async fn experience_and_points_are_named_by_every_save_that_holds_them() {
    let mut s = services().await;
    s.saves();
    let player = s.player_mut();
    player.level = 85;
    player.exp = Exp(0);
    let (total, season) = (player.loyalty, player.loyalty_monthly);
    let mark = s.mark();
    s.rewards_are(&[
        line(11, RewardContent::Experience(300)),
        line(12, RewardContent::Loyalty(250)),
        line(13, RewardContent::Experience(200)),
    ]);
    assert_eq!(s.player().exp, Exp(500));
    assert_eq!(
        (s.player().loyalty, s.player().loyalty_monthly),
        (total + 250, season + 250)
    );
    let shown = s.pawn_calls::<pawn::SendClinetLoyaltyChangeParams>(mark);
    assert_eq!(shown.len(), 1);
    // One save at once; every later one names the lines too, so a dropped one loses nothing.
    let saves = s.saves();
    assert_eq!(saves.len(), 1);
    let later = s.player().snapshot();
    assert_eq!(later.settled_rewards, [11, 13], "read without the points");
    let mut settled = saves[0].settled_rewards.clone();
    settled.sort_unstable();
    assert_eq!(settled, [11, 12, 13]);
    assert_eq!((saves[0].experience, later.experience), (500, 500));
    let points = saves[0].points.unwrap();
    assert_eq!(
        (points.battle_points, points.battle_points_monthly),
        (250, 250)
    );
}

/// A level-up asks for a save in the middle of the giving. No save may name a line whose points it does not
/// hold: if it were the last one before a crash, that line would be lost.
#[tokio::test]
async fn a_save_never_names_a_line_it_does_not_hold() {
    let mut s = services().await;
    s.saves();
    let player = s.player_mut();
    player.level = 84;
    player.exp = Exp(0);
    s.rewards_are(&[
        line(11, RewardContent::Experience(1_000)),
        line(12, RewardContent::Experience(70)),
    ]);
    let seen: Vec<(i32, i64, Vec<i64>)> = s
        .saves()
        .into_iter()
        .map(|save| (save.level, save.experience, save.settled_rewards))
        .collect();
    assert_eq!(
        seen,
        [(85, 70, vec![11, 12])],
        "one save at the end of the tick"
    );
}

#[tokio::test]
async fn an_answer_that_is_too_old_gives_nothing_twice() {
    let mut s = services().await;
    s.player_mut().level = 85;
    s.player_mut().exp = Exp(0);
    let rows = [
        line(11, RewardContent::Experience(300)),
        line(12, RewardContent::Gold(5)),
    ];
    s.rewards_are(&rows);
    s.answer_item(Ok(()));
    // The desk read before the save and the delivery committed.
    s.parked();
    s.rewards_are(&rows);
    s.no_item_job();
    assert_eq!(s.player().exp, Exp(300));
    assert_eq!(s.player().gold, Gold(PURSE.0 + 5));
}

#[tokio::test]
async fn online_player_gets_a_parked_reward_without_a_zone_change() {
    let mut s = services().await;
    s.rewards_are(&[]);
    s.wait(120);
    s.nobody_asks();
    s.parked();
    s.rewards_are(&[potions(11, 1)]);
    s.answer_item(Ok(()));
    assert_eq!(s.items().len(), 1);
}

/// Told while a question is under way, whose answer may be older than the news: it asks once more.
#[tokio::test]
async fn news_during_a_question_is_not_lost() {
    let mut s = services().await;
    s.parked();
    s.rewards_are(&[]);
    s.rewards_are(&[potions(11, 1)]);
    s.answer_item(Ok(()));
    s.nobody_asks();
}

#[tokio::test]
async fn a_question_without_an_answer_is_asked_again() {
    let mut s = services().await;
    drop(s.reward_queries.try_recv().unwrap());
    s.h.tick();
    s.nobody_asks();
    s.wait(60);
    s.rewards_are(&[potions(11, 1)]);
    s.answer_item(Ok(()));
}

/// What the player owes of its action points is saved before the reward is added: the save that starts a month
/// writes only its own points, so after the delivery it would take the reward away.
#[tokio::test]
async fn action_points_of_a_reward_wait_for_the_save_before_them() {
    let mut s = services().await;
    s.saves();
    s.player_mut().earn_action_points(5);
    s.rewards_are(&[line(11, RewardContent::ActionPoints(100))]);
    let PersistJob::Snapshot(first) = s.jobs.try_recv().unwrap() else {
        panic!("the save comes first");
    };
    assert_eq!(first.points.unwrap().action_points, 5);
    assert_eq!(delivered(&s.answer_item(Ok(()))), (&[11][..], 100));
    // Gold alone needs no save.
    s.saves();
    s.player_mut().earn_action_points(5);
    s.parked();
    s.rewards_are(&[line(12, RewardContent::Gold(1))]);
    let job = s.jobs.try_recv().unwrap();
    assert!(matches!(job, PersistJob::ItemTxn(_)), "{job:?}");
}

/// A full answer whose lines nobody can be given does not hide the ones behind it.
#[tokio::test]
async fn lines_behind_a_hundred_broken_ones_are_read_too() {
    let mut s = services().await;
    let broken: Vec<_> = (1..=100)
        .map(|id| line(id, RewardContent::Item(gift(ItemId(999_999_000), 1))))
        .collect();
    s.rewards_are(&broken);
    let query = s.reward_queries.try_recv().expect("the next page");
    assert_eq!(query.after, 100);
    query.reply.send(vec![potions(101, 1)]).unwrap();
    s.h.tick();
    assert_eq!(delivered(&s.answer_item(Ok(()))), (&[101][..], 0));
    s.nobody_asks();
    // News start again with the first line.
    s.parked();
    assert_eq!(s.reward_queries.try_recv().unwrap().after, 0);
}

#[tokio::test]
async fn a_dead_player_and_one_in_a_room_wait() {
    let mut s = services().await;
    let since = s.h.clock.now();
    s.player_mut().unit.life = Life::Dead { since };
    s.rewards_are(&[potions(11, 1)]);
    s.no_item_job();
    s.player_mut().unit.life = Life::Alive;
    s.player_mut().room = Some(RoomSeat {
        run: EventRoomRunId(5),
        key: RoomKey {
            zone: ZoneId(common::DORION),
            room: 3,
        },
        event: EventId(-12),
        room_type: None,
        team: None,
        home: HomePlace {
            zone: ZoneId(common::DORION),
            channel: None,
            place: RoomPlace {
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
            },
        },
    });
    s.wait(2);
    s.no_item_job();
    s.player_mut().room = None;
    s.wait(2);
    assert_eq!(delivered(&s.answer_item(Ok(()))), (&[11][..], 0));
}

fn numbered(contents: &[RewardContent]) -> Vec<RewardLineRow> {
    (1..)
        .zip(contents)
        .map(|(number, content)| RewardLineRow {
            number,
            content: *content,
        })
        .collect()
}

impl Services {
    /// The next item transaction, past any save, answered with `answer`.
    fn answer_item(&mut self, answer: Result<(), ItemTxnFailure>) -> ro_db::ItemTxnRecord {
        let job = self.next_item_job();
        job.done.send(answer).unwrap();
        self.h.tick();
        job.record
    }

    /// The player takes the reward `lines` of `key` itself.
    fn claim_lines(&mut self, key: EventKey, lines: &[RewardLineRow]) {
        let txn = plan_claim(
            self.player(),
            key,
            RewardBasis::default(),
            lines,
            &self.content.items,
            CAP,
            self.now(),
        );
        let player = self.h.viewer;
        self.h
            .instance
            .apply(&mut vec![Effect::ItemTxn { player, txn }]);
    }
}

#[tokio::test]
async fn an_online_claim_with_a_full_bag_keeps_what_does_not_fit() {
    let mut s = services().await;
    s.rewards_are(&[]);
    s.fill_the_bag();
    let key = EventKey::Occurrence(EventRunId(4));
    let lines = numbered(&[
        RewardContent::Gold(500),
        RewardContent::Item(gift(POTION, 1)),
        RewardContent::Experience(70),
    ]);
    s.claim_lines(key, &lines);
    let record = s.answer_item(Ok(()));
    assert_eq!(record.gold.unwrap().delta.get(), 500);
    assert_eq!(record.ops, []);
    assert_eq!(
        record.reward.as_deref(),
        Some(&RewardWrite::Claim {
            key,
            basis: RewardBasis::default(),
            waiting: lines[1..].to_vec(),
        })
    );
    // The lines it left are read at once.
    assert!(s.reward_queries.try_recv().is_ok());
}

/// The two ways to pay one reward against the repository's rules, in both orders.
#[tokio::test]
async fn a_claim_and_the_servers_own_write_pay_once() {
    let mut s = services().await;
    s.rewards_are(&[]);
    let repo = std::sync::Arc::clone(&s.h.characters);
    let id = s.h.character;
    let lines = numbered(&[RewardContent::Gold(500), RewardContent::Loyalty(5)]);
    let stored = repo.load(id).await.unwrap().unwrap().gold;
    for (run, server_first) in [(1, true), (2, false)] {
        let key = EventKey::Occurrence(EventRunId(run));
        if server_first {
            assert!(repo.pay_reward(id, key, &lines));
        }
        s.claim_lines(key, &lines);
        let job = s.next_item_job();
        let claimed = repo.apply_txn(&job.record).await;
        assert_eq!(claimed.is_err(), server_first);
        assert!(!repo.pay_reward(id, key, &lines));
        job.done
            .send(claimed.map_err(|_| ItemTxnFailure::Conflict))
            .unwrap();
        s.h.tick();
    }
    // One claim gave its gold into the purse, the other one left both lines waiting.
    assert_eq!(repo.load(id).await.unwrap().unwrap().gold, stored + 500);
    let waiting: Vec<RewardContent> = repo
        .waiting_rewards(id)
        .iter()
        .map(|line| line.content)
        .collect();
    assert_eq!(
        waiting,
        [
            RewardContent::Gold(500),
            RewardContent::Loyalty(5),
            RewardContent::Loyalty(5)
        ]
    );
    assert_eq!(s.player().gold, Gold(PURSE.0 + 500));
}
