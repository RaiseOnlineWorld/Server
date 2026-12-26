//! The spin board through the instance (Phase 7 Task 28): the price, the prize and the count are one transaction, the
//! answer follows the commit, and a refusal takes nothing. The test is the server's desk and the writer.

use ro_content::Content;
use ro_content::spin_board::{PrizeKind, SpinBoardTable, SpinGroupRow, SpinItemRow};
use ro_db::{EconomyLogEntry, ItemTxnRecord, RewardWrite, SpinCount};
use ro_game::daily::spin_board::{
    DaySpins, SpinFailure, SpinInput, SpinPlay, SpinRefusal, SpinResult,
};
use ro_game::fair_draw::{DrawSeed, SEED_BYTES};
use ro_game::game_day::{DAILY_RESET_MINUTE_UTC, game_day};
use ro_game::instance::InstanceInput;
use ro_game::item::ItemTxnFailure;
use ro_util::Gold;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

use crate::{POTION, PURSE, RED, Services, content, held, inv, serve_content};

const WHEEL: i16 = 5;
const OFF: i16 = 1;
const PRICE: i64 = 1_000;
const LIMIT: i16 = 2;
/// Slots of the inventory.
const SLOTS: u16 = 32;

type Answer = Result<SpinResult, SpinFailure>;

fn with_wheels() -> Content {
    let mut content = content(None, crate::FREE_MINUTES);
    let wheel = |group_type, is_enabled| SpinGroupRow {
        group_type,
        group_name: "Wheel".to_owned(),
        price_type: 1,
        price: PRICE,
        required_empty_weight: 0,
        requires_premium: false,
        required_level: None,
        daily_spin_limit: Some(LIMIT),
        is_enabled,
    };
    let field = |group_type| SpinItemRow {
        group_type,
        item_number: 1,
        item: POTION,
        item_count: 3,
        duration: None,
        drop_weight: 1,
    };
    content.spin_board = SpinBoardTable::new(
        vec![wheel(WHEEL, true), wheel(OFF, false)],
        &[field(WHEEL), field(OFF)],
        |_| Some(PrizeKind::Item { per_slot: 9_999 }),
    )
    .unwrap();
    content
}

async fn ready() -> Services {
    serve_content(None, true, with_wheels).await
}

impl Services {
    fn ask_spin(&mut self, input: SpinInput) {
        self.h
            .inbound
            .try_send(InstanceInput::Spin(Box::new(input)))
            .unwrap();
        self.h.tick();
    }

    fn spin_day(&self) -> i32 {
        game_day(self.now(), DAILY_RESET_MINUTE_UTC).0
    }

    /// One spin of a player that spun `spun` times today.
    fn spin(&mut self, wheel: i16, spun: u16) -> oneshot::Receiver<Answer> {
        let (reply, answer) = oneshot::channel();
        let play = SpinPlay {
            character: self.player().character,
            wheel,
            spun: DaySpins {
                day: ro_game::game_day::GameDay(self.spin_day()),
                count: spun,
            },
            seed: DrawSeed::from_bytes([7; SEED_BYTES]),
            reply,
        };
        self.ask_spin(SpinInput::Play(play));
        answer
    }

    fn refused(&mut self, wheel: i16, spun: u16) -> SpinFailure {
        let failure = self.spin(wheel, spun).try_recv().unwrap().unwrap_err();
        self.no_item_job();
        failure
    }

    /// The commit of the spin under way arrives as `answer`.
    fn spin_commit(&mut self, answer: Result<(), ItemTxnFailure>) -> ItemTxnRecord {
        let job = self.next_item_job();
        job.done.send(answer).unwrap();
        self.h.tick();
        job.record
    }
}

#[tokio::test]
async fn a_spin_is_paid_given_and_counted_in_one_transaction() {
    let mut s = ready().await;
    let mut answer = s.spin(WHEEL, 1);
    assert_eq!(answer.try_recv(), Err(TryRecvError::Empty), "no commit yet");
    let record = s.spin_commit(Ok(()));
    assert_eq!(record.gold.unwrap().delta.get(), -PRICE);
    assert_eq!(
        record.reward.as_deref(),
        Some(&RewardWrite::Spin(SpinCount {
            group_type: WHEEL,
            day: s.spin_day(),
            spins: 1,
            limit: Some(LIMIT),
        }))
    );
    let logged: Vec<i64> = record
        .log
        .iter()
        .map(|entry| match entry {
            EconomyLogEntry::Item { amount, .. } => i64::from(amount.get()),
            EconomyLogEntry::Gold { delta, .. } | EconomyLogEntry::Currency { delta, .. } => {
                delta.get()
            }
        })
        .collect();
    assert_eq!(logged, [3, -PRICE]);
    let won = answer.try_recv().unwrap().unwrap();
    assert_eq!((won.item, won.count), (POTION, 3));
    let bag = s.items();
    assert_eq!((bag.len(), bag[0].1.amount), (1, 3));
    assert_eq!(s.player().gold, Gold(PURSE.0 - PRICE));
}

#[tokio::test]
async fn a_refused_commit_takes_nothing_and_says_so() {
    let mut s = ready().await;
    let mut answer = s.spin(WHEEL, 0);
    s.spin_commit(Err(ItemTxnFailure::Conflict));
    assert_eq!(answer.try_recv().unwrap(), Err(SpinFailure::NotDone));
    assert_eq!((s.items().len(), s.player().gold), (0, PURSE));
    // The next one goes on.
    s.rest();
    let mut answer = s.spin(WHEEL, 0);
    s.spin_commit(Ok(()));
    assert!(answer.try_recv().unwrap().is_ok());
}

#[tokio::test]
async fn every_rule_refuses_before_anything_is_written() {
    let mut s = ready().await;
    let rule = SpinFailure::Refused;
    assert_eq!(s.refused(OFF, 0), rule(SpinRefusal::NotOffered));
    assert_eq!(s.refused(77, 0), rule(SpinRefusal::NotOffered));
    assert_eq!(s.refused(WHEEL, 2), rule(SpinRefusal::DailyLimit));
    s.player_mut().gold = Gold(PRICE - 1);
    assert_eq!(s.refused(WHEEL, 0), rule(SpinRefusal::Price));
    let full: Vec<_> = (0..SLOTS)
        .map(|slot| (inv(slot), held(100 + i64::from(slot), RED, 1)))
        .collect();
    s.set_items(&full);
    assert_eq!(s.refused(WHEEL, 0), rule(SpinRefusal::Room));
}

#[tokio::test]
async fn a_second_spin_during_the_first_is_refused() {
    let mut s = ready().await;
    let _first = s.spin(WHEEL, 0);
    let mut second = s.spin(WHEEL, 0);
    assert_eq!(second.try_recv().unwrap(), Err(SpinFailure::Busy));
    s.spin_commit(Ok(()));
    s.no_item_job();
}

#[tokio::test]
async fn the_balance_is_the_gold_of_the_player() {
    let mut s = ready().await;
    let (reply, mut coins) = oneshot::channel();
    let character = s.player().character;
    s.ask_spin(SpinInput::Balance { character, reply });
    assert_eq!(coins.try_recv(), Ok(PURSE.0));
    // Somebody who is not here gets no answer.
    let (reply, mut coins) = oneshot::channel();
    let character = ro_util::CharacterId(character.0 + 1);
    s.ask_spin(SpinInput::Balance { character, reply });
    assert_eq!(coins.try_recv(), Err(TryRecvError::Closed));
}
