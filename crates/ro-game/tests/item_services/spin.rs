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

/// P9-523, punishment kind 23 (`SpinPunishment`, Phase 8 Task 19): a punished player's spin is refused before
/// anything is written; under kind 24 the same; under another kind (18, experience) and after the end the wheel
/// turns, which is the vacuum guard of the row.
#[tokio::test]
async fn a_spin_punished_player_is_refused_before_anything_is_written() {
    use ro_db::moderation::{PunishmentOwner, PunishmentRow};
    use ro_game::moderation::punishment::Punishments;
    use ro_protocol::enums::EPunishmentTypes as Kind;
    const LASTS: std::time::Duration = std::time::Duration::from_secs(60);

    let cases = [
        (Kind::EarnXpPunishment, false),
        (Kind::SpinPunishment, true),
        (Kind::PunishmentAll, true),
    ];
    let mut refused = 0;
    for (kind, stops) in cases {
        let mut s = ready().await;
        let now = s.now();
        let character = s.player().character;
        let row = PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(character),
            kind: i16::from(u8::from(kind)),
            starts_at: now,
            ends_at: Some(now + LASTS),
        };
        s.player_mut().punishments = std::sync::Arc::new(Punishments::from_rows(&[row]));
        if stops {
            assert_eq!(s.refused(WHEEL, 0), SpinFailure::Forbidden, "{kind:?}");
            assert_eq!((s.items().len(), s.player().gold), (0, crate::PURSE));
            refused += 1;
            // After its end the wheel turns again.
            s.h.clock.advance(LASTS);
            s.h.tick();
        }
        let mut answer = s.spin(WHEEL, 0);
        s.spin_commit(Ok(()));
        assert!(
            answer.try_recv().unwrap().is_ok(),
            "{kind:?}: the wheel turns"
        );
    }
    assert_eq!(refused, 2, "vacuum guard");
}

/// A wheel priced in experience (`price_type` 2) and one in battle points (3), each spun for [`PRICE`].
const EXPERIENCE_WHEEL: i16 = 6;
const POINTS_WHEEL: i16 = 7;

fn with_point_wheels() -> Content {
    let mut content = content(None, crate::FREE_MINUTES);
    let wheel = |group_type, price_type| SpinGroupRow {
        group_type,
        group_name: "Wheel".to_owned(),
        price_type,
        price: PRICE,
        required_empty_weight: 0,
        requires_premium: false,
        required_level: None,
        daily_spin_limit: None,
        is_enabled: true,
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
        vec![wheel(EXPERIENCE_WHEEL, 2), wheel(POINTS_WHEEL, 3)],
        &[field(EXPERIENCE_WHEEL), field(POINTS_WHEEL)],
        |_| Some(PrizeKind::Item { per_slot: 9_999 }),
    )
    .unwrap();
    content
}

/// The price of a spin's transaction.
fn price_of(record: &ItemTxnRecord) -> ro_db::PricePoints {
    match record.reward.as_deref() {
        Some(RewardWrite::Points {
            price,
            spin: Some(_),
        }) => *price,
        other => panic!("no spin paid with points: {other:?}"),
    }
}

/// P9-481 (plan Phase 7 Task 7, rule 4): a spin paid with battle points takes them with the prize. They leave
/// memory at once, with what was earned since the last write travelling in the price, so a save while the
/// spin waits writes none of them; no gold is taken.
#[tokio::test]
async fn a_periodic_save_during_a_pending_price_leaves_the_points_out() {
    let mut s = serve_content(None, true, with_point_wheels).await;
    s.player_mut().loyalty = 1_500;
    let mut answer = s.spin(POINTS_WHEEL, 0);
    assert_eq!(answer.try_recv(), Err(TryRecvError::Empty), "no commit yet");
    assert_eq!(s.player().loyalty, 500, "held");
    assert_eq!(
        s.player().unsaved_points(),
        (0, 0),
        "a save now writes no point"
    );
    let record = s.spin_commit(Ok(()));
    let price = price_of(&record);
    assert_eq!((price.battle_points, price.experience), (PRICE, 0));
    assert!(
        price.carried.is_some(),
        "the points earned since the last write go first"
    );
    assert!(record.gold.is_none(), "no gold");
    assert_eq!(answer.try_recv().unwrap().unwrap().item, POTION);
    assert_eq!(
        (s.player().loyalty, s.player().unsaved_points()),
        (500, (0, 0))
    );
}

/// P9-481 (rule 4): a spin paid with experience. Memory keeps the experience until the commit, and every save
/// meanwhile leaves level and experience out; the commit takes it from memory too, a refusal leaves it. After an
/// unknown outcome the player is disconnected and its final save writes neither, whether the database holds the
/// price or not.
#[tokio::test]
async fn a_final_save_after_an_unknown_spin_writes_no_points() {
    for (outcome, exp_after) in [(Ok(()), 4_000), (Err(ItemTxnFailure::Conflict), 5_000)] {
        let mut s = spending_experience().await;
        let record = s.spin_commit(outcome);
        let price = price_of(&record);
        assert_eq!((price.battle_points, price.experience), (0, PRICE));
        assert_eq!(s.player().exp.0, exp_after, "{outcome:?}");
        assert!(
            s.player().snapshot().writes_level_and_experience,
            "{outcome:?}"
        );
    }
    let mut s = spending_experience().await;
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    let final_save = s.spin_final_save();
    assert!(!final_save.writes_level_and_experience);
    assert!(
        final_save.settled_rewards.is_empty(),
        "nor settles experience"
    );
}

/// A player with 5,000 experience whose spin of the experience wheel waits for its commit.
async fn spending_experience() -> Services {
    let mut s = serve_content(None, true, with_point_wheels).await;
    s.player_mut().exp = ro_util::Exp(5_000);
    assert!(s.player().snapshot().writes_level_and_experience);
    let _answer = s.spin(EXPERIENCE_WHEEL, 0);
    assert_eq!(s.player().exp.0, 5_000, "kept until the commit");
    assert!(
        !s.player().snapshot().writes_level_and_experience,
        "a save while it waits leaves level and experience out"
    );
    s
}

impl Services {
    /// The final save of the disconnect that follows an unknown outcome.
    fn spin_final_save(&mut self) -> ro_db::CharacterSnapshot {
        std::iter::from_fn(|| self.jobs.try_recv().ok())
            .find_map(|job| match job {
                ro_game::persist::PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
                _ => None,
            })
            .expect("the disconnect's final save")
    }
}

/// P9-481: points below the price refuse the spin before anything is taken or written.
#[tokio::test]
async fn points_below_the_price_are_refused() {
    let mut s = serve_content(None, true, with_point_wheels).await;
    s.player_mut().loyalty = PRICE - 1;
    s.player_mut().exp = ro_util::Exp(PRICE - 1);
    for wheel in [POINTS_WHEEL, EXPERIENCE_WHEEL] {
        assert_eq!(
            s.refused(wheel, 0),
            SpinFailure::Refused(SpinRefusal::Price),
            "{wheel}"
        );
    }
    assert_eq!(
        (s.player().loyalty, s.player().exp.0),
        (PRICE - 1, PRICE - 1)
    );
}
