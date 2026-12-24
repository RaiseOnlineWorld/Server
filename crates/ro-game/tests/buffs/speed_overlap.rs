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

/// The real `Dash` of the Karus Bounty Hunter (`dump_ram_MAGIC` 30160181, builds 2026-12-04 and
/// 2026-12-17): free page 1080, level 7, 15 MP, `Range` 25, `CastTime` 15 (a cast bar), `ReCastTime` 0,
/// `Moral` 2, `SuccessRate` 100, `ItemGroup` 9; `MAGIC_TYPE4` row `BuffType` 6, `Speed` 150, 600 s.
const DASH: i32 = 30_160_181;

fn real_dash() -> (ro_content::MagicBase, Vec<ro_content::MagicEffect>) {
    let base = crate::rows::base(
        DASH,
        1080,
        7,
        15,
        0,
        15.0,
        0.0,
        25.0,
        ro_protocol::enums::SkillMoral::MoralFriendWithme,
        (4, 0),
        100,
        9,
    );
    (base, vec![crate::rows::buff(DASH, 6, 150, 600)])
}

/// Audit of play row 11 (item 3): a monster's slow lands on a Bounty Hunter whose real `Dash` runs; while
/// the slow runs the client's `Dash` is refused, and once it ended the client's `Dash` (open, 1.5 s, land)
/// is accepted and its 150 % is back for 600 s. The re-cast rule itself is `guessed`
/// (`docs/phase-4/guessed-values.md`, Phase 4 Task 38c).
#[test]
fn the_real_dash_is_cast_again_through_the_client_after_a_monsters_slow() {
    use ro_content::MagicId;
    use ro_game::effect::Effect;
    use ro_game::magic::monster::{MonsterAim, MonsterCast, MonsterCastOrigin};
    use ro_game::unit::UnitRef;
    use ro_protocol::TcpMessage;

    use crate::harness::{CASTING, EFFECTING, on_self, result_of};

    const ME: i64 = 7;
    let slow = crate::skills::skill(
        crate::skills::row(skills::SLOW_40, 40, 5, |r| r.movement_speed_percent = 50),
        ro_protocol::enums::SkillMoral::MoralEnemy,
    );
    let (dash, dash_rows) = real_dash();
    let builder = crate::world::content(20_000)
        .magic_def(slow.0, slow.1)
        .magic_def(dash, dash_rows);
    let mut w = crate::world::World::new(builder, 1);
    let p = w.add_player(ME, 300.0);
    {
        let player = w.instance.player_mut(p).unwrap();
        player.class = ro_content::PlayerClass::BountyHunter;
        player.level = 82;
        player.unit.max_mana = 1000;
        player.unit.mana = 1000;
    }
    let me = UnitRef::Player(p);
    let judge = |w: &crate::world::World, cast| {
        let placed = w.instance.player(p).unwrap();
        ro_game::magic::on_cast(&w.instance.view(), p, placed, &cast, w.start + w.elapsed())
    };
    let dash_through_the_client = |w: &mut crate::world::World| {
        w.send(ME, TcpMessage::SkillCast(on_self(CASTING, DASH)));
        w.step();
        w.run(Duration::from_millis(1600));
        let landing = judge(w, on_self(EFFECTING, DASH));
        w.send(ME, TcpMessage::SkillCast(on_self(EFFECTING, DASH)));
        w.step();
        result_of(&landing)
    };
    let speed_slot = |w: &crate::world::World| w.unit(me).speed.slot;
    let holds = |w: &crate::world::World, kind| w.unit(me).buffs.get(kind).is_some();

    w.run(Duration::from_secs(1));
    assert_eq!(
        dash_through_the_client(&mut w),
        Some(None),
        "the first Dash lands"
    );
    assert_eq!(speed_slot(&w), SpeedSlot::Percent(150));

    // The monster's turn casts the slow at the player (not an injected buff).
    w.apply(vec![Effect::NpcTurnCast {
        npc: w.npc,
        cast: MonsterCast {
            magic: MagicId(skills::SLOW_40),
            aim: MonsterAim::Unit(me),
            origin: MonsterCastOrigin::Turn,
        },
    }]);
    w.step();
    assert!(
        holds(&w, BuffType::SPEED) && holds(&w, BuffType::SLOW),
        "vacuum guard: the slow landed and Dash still runs"
    );
    assert_eq!(speed_slot(&w), SpeedSlot::Percent(50));
    let refused = result_of(&judge(&w, on_self(CASTING, DASH)));
    assert!(
        matches!(refused, Some(Some(_))),
        "refused while the slow runs: {refused:?}"
    );

    while holds(&w, BuffType::SLOW) {
        w.step();
    }
    assert!(holds(&w, BuffType::SPEED), "vacuum guard: Dash still runs");
    assert_eq!(speed_slot(&w), SpeedSlot::Neutral);
    assert_eq!(
        dash_through_the_client(&mut w),
        Some(None),
        "accepted again"
    );
    assert_eq!(speed_slot(&w), SpeedSlot::Percent(150), "the speed is back");
    let dash = w.unit(me).buffs.get(BuffType::SPEED).copied().unwrap();
    assert_eq!(dash.magic, MagicId(DASH));
    assert_eq!(
        dash.ends_at - (w.start + w.elapsed()),
        Duration::from_secs(600),
        "a new 600 s"
    );
}
