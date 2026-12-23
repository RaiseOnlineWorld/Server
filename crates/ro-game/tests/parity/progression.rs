//! P-EXP per kill (§8.5) and P-REG (§8.6): experience per kill and the sitting ticks, both exact
//! (no random term, nothing fitted but M1's experience from kill 1). Acceptance only (`parity`
//! category): both wait for their registered samples.

use ro_content::{NpcStat, PlayerClass, Stat, ValueStatus};
use ro_game::progression::exp;
use ro_game::random_stream::FRandomStream;
use ro_game::regen::{self, RegenInputs, RegenSettings};
use ro_pcap::assert_non_vacuous;
use ro_protocol::enums::PlayerResHpType;
use ro_util::Exp;

use crate::profiles::{self, MOUNTAIN_HARPIE, P82};
use crate::recorded::{self, WAITS_FOR_SESSION, counted};
use crate::registered::{K1, R1};
use crate::samples::{self, Vital};

/// M1's experience in the client build of the recording, before patch 17.0.0 halved the experience of Haddar:
/// the whole number that gives the recorded 4692 at a quarter, 22 levels above it. The stored row is the
/// value after the patch, so the recording is not compared with it.
const M1_EXPERIENCE_BEFORE_PATCH: f32 = 18_768.0;

/// §8.5: M1's experience is fitted from kill 1 ([`M1_EXPERIENCE_BEFORE_PATCH`]); kills 2 … 20 each give
/// exactly our experience for a level 82, and the totals follow the changes.
///
/// Waits for K1 = 20 Mountain Harpie kills with experience (2026-12-12: 18; the kills of the drop
/// sample, Task 12a, complete it).
#[tokio::test]
async fn p_exp_experience_is_exact_per_kill() {
    let content = profiles::content().await;
    let row = NpcStat {
        experience: Some(Stat {
            value: M1_EXPERIENCE_BEFORE_PATCH,
            status: ValueStatus::Guessed,
        }),
        ..profiles::stored_row(&content, MOUNTAIN_HARPIE).clone()
    };
    let (fx, changes) = recorded::official_changes();
    let kills = recorded::m1_kills(&changes);
    let first = kills.first().expect("kill 1 of M1");
    // The fit: kill 1's change is what the level difference leaves of it (a solo kill takes it whole).
    let ours = exp::by_level(exp::for_kill(&row, 1, 1), P82.level, &row);
    assert_eq!(ours, Exp(first.change), "the fitted experience is kill 1's");
    let mut compared = 0;
    for kill in &kills[1..] {
        assert_eq!(Exp(kill.change), ours, "frame {}", kill.frame);
        compared += 1;
    }
    for pair in changes.windows(2) {
        assert_eq!(
            pair[0].total + pair[1].change,
            pair[1].total,
            "the total follows"
        );
    }
    println!(
        "P-EXP: M1 kills {}, fitted from kill 1: {}, exact: {compared} of {}",
        kills.len(),
        first.change,
        kills.len() - 1
    );
    assert_non_vacuous(compared, &fx);
    assert!(
        kills.len() >= K1,
        "vacuum (§8.5): {} M1 kills < K1 = {K1}",
        kills.len()
    );
}

/// The port's tick (`HPTimeChange`) of a level-82 priest in `posture` at `hp`/`mp` of the maxima:
/// (HP amount, MP amount).
fn port_tick(
    settings: &RegenSettings,
    posture: PlayerResHpType,
    hp: (i32, i32),
    mp: (i32, i32),
) -> (i32, i32) {
    let mut unit = crate::common::player(&crate::common::warrior_row(), 1).unit;
    (unit.health, unit.max_health) = hp;
    (unit.mana, unit.max_mana) = mp;
    let inputs = RegenInputs {
        res_hp_type: posture,
        ..RegenInputs::standing(u8::try_from(P82.level).unwrap(), PlayerClass::Paladin)
    };
    let mut stream = FRandomStream::with_seed(1);
    let tick = regen::tick(&unit, &inputs, &mut stream, 0, settings)
        .unwrap()
        .expect("a living player ticks");
    (tick.hp, tick.mp)
}

/// The value and maximum of the latest record of `records` at or before `frame`; the first record's
/// maximum (full) when none is that early.
fn state_at(records: &[Vital], frame: u64) -> (i32, i32) {
    records
        .iter()
        .rev()
        .find(|v| v.frame <= frame)
        .or(records.first())
        .map_or((1, 1), |v| {
            if v.frame <= frame {
                (v.value, v.maximum)
            } else {
                (v.maximum, v.maximum)
            }
        })
}

/// §8.6: every counted sitting tick equals the port of `HPTimeChange` exactly (level 82: +309 HP,
/// +153 MP), HP and MP each counted on its own (R1 for each); after the stand-up every MP tick is
/// the port's standing term and HP does not regenerate (the port's standing HP amount is 0 and no
/// HP record after the stand-up gains).
///
/// Each tick is the difference of two consecutive records of one resource; the port runs at the
/// state of the earlier one, with the other resource at its latest record by then (the sitting
/// amounts do not depend on it, the low-HP triggers do).
///
/// Waits for R1 = 10 HP and 10 MP sitting ticks and a stand-up (2026-12-12: 5 + 5 records, 4 + 4
/// ticks, the sit ended by a town return): protocol `#a7`.
#[tokio::test]
async fn p_reg_sitting_ticks_are_exact() {
    let content = profiles::content().await;
    let settings = RegenSettings::new(&content.mechanics, false);
    let fx = samples::fixture("official", "combat-sit", WAITS_FOR_SESSION);
    let sits = samples::sits(&fx);
    let (mut hp_ticks, mut mp_ticks, mut standing) = (0, 0, 0);
    let sitting = PlayerResHpType::PlayerUserSitdown;
    let up = PlayerResHpType::PlayerUserStanding;
    for sit in &sits {
        assert!(
            sit.sat && sit.sitter.is_some(),
            "the sit and its echo are recorded"
        );
        for (before, after) in counted(&sit.hp) {
            let mp = state_at(&sit.mp, before.frame);
            let (gain, _) = port_tick(&settings, sitting, (before.value, before.maximum), mp);
            assert_eq!(
                after.value - before.value,
                gain,
                "HP tick at frame {}",
                after.frame
            );
            hp_ticks += 1;
        }
        for (before, after) in counted(&sit.mp) {
            let hp = state_at(&sit.hp, before.frame);
            let (_, gain) = port_tick(&settings, sitting, hp, (before.value, before.maximum));
            assert_eq!(
                after.value - before.value,
                gain,
                "MP tick at frame {}",
                after.frame
            );
            mp_ticks += 1;
        }
        if sit.stood_up {
            // The standing records follow the last sitting record of their resource.
            let mp: Vec<Vital> = sit
                .mp
                .last()
                .into_iter()
                .chain(&sit.standing_mp)
                .copied()
                .collect();
            let hp: Vec<Vital> = sit
                .hp
                .last()
                .into_iter()
                .chain(&sit.standing_hp)
                .copied()
                .collect();
            for (before, after) in counted(&mp) {
                let state = state_at(&hp, before.frame);
                let (hp_gain, mp_gain) =
                    port_tick(&settings, up, state, (before.value, before.maximum));
                assert_eq!(hp_gain, 0, "the port regenerates no HP standing");
                assert_eq!(
                    after.value - before.value,
                    mp_gain,
                    "standing MP tick at frame {}",
                    after.frame
                );
                standing += 1;
            }
            for pair in hp.windows(2) {
                assert!(
                    pair[1].value <= pair[0].value,
                    "no HP regeneration while standing (frame {})",
                    pair[1].frame
                );
            }
        }
    }
    println!(
        "P-REG: exact sitting ticks HP {hp_ticks}, MP {mp_ticks}; standing MP ticks {standing}"
    );
    assert_non_vacuous(fx.records.len(), &fx);
    assert!(
        hp_ticks >= R1 && mp_ticks >= R1,
        "vacuum (§8.6): {hp_ticks} HP and {mp_ticks} MP ticks < R1 = {R1}"
    );
    assert!(
        standing > 0,
        "precondition (§8.6): a stand-up with its standing MP ticks"
    );
}
