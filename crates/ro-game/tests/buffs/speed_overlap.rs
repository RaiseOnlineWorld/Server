//! The speed factor of several speed kinds (Phase 4 Task 23; G-P3-113, RE-15): the client has no
//! fold. The speed-type buff applied last sets its one factor (`Speed / 100`, 0 for a stun or a
//! freeze), and the end of any speed type sets it back to 1.0, also while another one still runs
//! (`MMOCharacter_C.MultiCastType4Event`, `MagicType4DamageRemoveEvent`, `SetSpeedPercent`). The
//! move check judges with the same factor. And the bound of a saved buff's replay (final review B
//! m-4).

use std::time::Duration;

use ro_game::buff::BuffType;
use ro_game::movement::SpeedSlot;

use crate::flow::Buffs;
use crate::skills;

fn runs(b: &Buffs, kind: BuffType) -> bool {
    b.unit().buffs.get(kind).is_some()
}

/// The slot the move check judges with, always judged (K96: the source is wired).
fn slot(b: &Buffs) -> SpeedSlot {
    assert_eq!(b.unit().speed.effective().unwired, None, "judged");
    b.unit().speed.slot
}

#[test]
fn the_last_applied_speed_kind_wins_and_any_end_resets_the_factor() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    assert!(
        b.run(1.5, 10) > 0,
        "vacuum guard: 1.5 times the run is refused unbuffed"
    );
    b.cast(crate::rows::SPRINT_112);
    assert_eq!(slot(&b), SpeedSlot::Percent(150));
    let me = b.me();
    b.land(me, skills::SLOW_40);
    assert!(
        runs(&b, BuffType::SPEED) && runs(&b, BuffType::SLOW),
        "vacuum guard: both run"
    );
    // The slow was applied last: its 50 % alone, neither 150 % nor 75 %.
    assert_eq!(slot(&b), SpeedSlot::Percent(50));
    assert!(b.run(1.0, 5) > 0, "the plain run is beyond the slow");
    // The slow ends under the running speed-up: the client runs at 1.0, not at Sprint's 150 %.
    while runs(&b, BuffType::SLOW) {
        b.w.step();
    }
    assert!(runs(&b, BuffType::SPEED), "vacuum guard: Sprint still runs");
    assert_eq!(slot(&b), SpeedSlot::Neutral);
    b.w.run(Duration::from_secs(1));
    assert_eq!(b.run(1.0, 5), 0, "the plain run passes");
    assert!(b.run(1.5, 10) > 0, "Sprint's speed does not come back");
}

#[test]
fn a_stun_is_a_speed_kind_of_factor_zero_whose_end_resets_the_factor() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    b.cast(crate::rows::SPRINT_112);
    let me = b.me();
    b.land(me, skills::STUN_47);
    assert_eq!(slot(&b), SpeedSlot::Percent(0));
    assert_eq!(b.unit().effective_speed().cm_per_s, 0.0);
    while runs(&b, BuffType::STUN) {
        b.w.step();
    }
    assert!(runs(&b, BuffType::SPEED), "vacuum guard: Sprint still runs");
    assert_eq!(slot(&b), SpeedSlot::Neutral);
    b.w.run(Duration::from_secs(1));
    assert_eq!(b.run(1.0, 5), 0, "free again at the plain run");
}

/// The end of a stun resets the factor of a slow that landed after it and still runs.
#[test]
fn the_end_of_a_stun_resets_the_factor_of_a_later_slow() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    let me = b.me();
    b.land(me, skills::STUN_47);
    b.land(me, skills::SLOW_40);
    assert_eq!(slot(&b), SpeedSlot::Percent(50), "the slow came last");
    while runs(&b, BuffType::STUN) {
        b.w.step();
    }
    assert!(
        runs(&b, BuffType::SLOW),
        "vacuum guard: the slow still runs"
    );
    assert_eq!(slot(&b), SpeedSlot::Neutral);
}

/// One speed kind alone stays judged: Sprint raises the limit the check uses, no more.
#[test]
fn one_speed_kind_alone_stays_judged() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    b.cast(crate::rows::SPRINT_112);
    assert!(runs(&b, BuffType::SPEED), "vacuum guard: Sprint runs");
    assert_eq!(b.unit().speed.effective().unwired, None);
    assert!(b.run(2.0, 10) > 0, "twice the run is beyond Sprint's 150 %");
}

/// Final review B m-4: a stored saved-buff row whose end lies far past its logout (corrupt or
/// edited by hand) is replayed for at most its skill's own duration (`Chosen`: 900 s), never for
/// the stored time, and never panics the instance.
#[test]
fn a_saved_buff_never_outlasts_its_skill() {
    let mut b = Buffs::new();
    {
        let player = b.w.instance.player_mut(b.p).unwrap();
        player.restore = vec![ro_game::buff::Pending {
            magic: ro_content::MagicId(skills::CHOSEN),
            left: Duration::from_millis(u64::try_from(i64::MAX).unwrap()),
        }];
    }
    b.w.step();
    let chosen = b
        .unit()
        .buffs
        .get(BuffType::MAX_HEALTH)
        .copied()
        .expect("vacuum guard: replayed");
    assert_eq!(chosen.ends_at - b.now(), Duration::from_secs(900));
}

/// A `Dash` (600 s) whose speed a slow took: the client's factor stays at 1.0 when the slow ends, so the
/// skill may be cast again; while its own speed runs, or a slow does, it may not (Phase 4 Task 38c).
#[test]
fn a_speed_buff_that_lost_its_speed_may_be_cast_again() {
    let mut b = Buffs::new();
    b.w.run(Duration::from_secs(1));
    b.cast(crate::rows::SPRINT_112);
    let me = b.me();
    let refuses = |b: &Buffs| b.unit().buffs.refuses(BuffType::SPEED, false);
    assert!(refuses(&b), "it runs with its speed");
    b.land(me, skills::SLOW_40);
    assert!(refuses(&b), "a slow runs");
    while runs(&b, BuffType::SLOW) {
        b.w.step();
    }
    assert!(runs(&b, BuffType::SPEED), "vacuum guard: Sprint still runs");
    assert_eq!(slot(&b), SpeedSlot::Neutral);
    assert!(!refuses(&b), "without its speed");
    b.land(me, crate::rows::SPRINT_112);
    assert_eq!(slot(&b), SpeedSlot::Percent(150), "the speed is back");
    assert!(refuses(&b));
}
