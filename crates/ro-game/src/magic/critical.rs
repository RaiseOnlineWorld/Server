//! Critical hits of a player (Phase 4 Task 38c, K224). The client's damage core rolls none for a weapon
//! skill, so the whole rule is guessed (`docs/phase-3/guessed-values.md`):
//!
//! - **The chance** stands in `avoid_rate` of a type-4 row, the percent of the damage in `hit_rate`: 5 and
//!   150 of `Deadly Touch` ("by %5"), 20 and 150 of `Who is next` ("%20 crit rate"), 40 and 200 of
//!   `Hunter's Insight` ("doubles the damage", official guide). The sources never add up ("Doesn't stack
//!   with other critic hit chance bonuses"): kind 177 holds one entry, and beside the passive the higher
//!   chance counts.
//! - `Hunter's Insight` "doesn't work on monsters": its row alone holds `special_amount` 1.
//! - `Deadly Touch` "doesn't work on archers": not with a bow in hand.
//! - **`Camouflage`**: the hit out of it is critical for sure with its `vision` 125 (official patch notes:
//!   the factor is 1.25); `Stealth Potion` and `Leeching Strike` hold 100.
//!
//! - **The gear score** scales the extra of a rolled critical hit ([`gear_share`]): half of it below 3500,
//!   all of it from 4900. The table is the client's (`RO_CritMultByGearScore_BracketTable`, read live on
//!   client 17.0.0, `docs/phase-4/re-build17-live-globals-and-clock.md` "B5"); that it scales the extra and
//!   not the whole hit, that the server applies it, and that build 2026-12-04 has the same table are guessed.
//!
//! One roll per hit, on the attacker's stream A after the draws of the damage body; without a source of a
//! chance nothing is drawn. The heal of a hit grows with it.

use ro_content::{Content, MagicEffect};

use super::passive;
use super::type9::StealthState;
use crate::buff::{BuffType, entry};
use crate::combat::arith::{CombatError, mul_div};
use crate::combat::stats::wields_bow;
use crate::combat::{DamageOutcome, HitBand};
use crate::player::Player;
use crate::random_stream::UnitStreams;
use crate::unit::UnitRef;

/// `RandRange(1, 100)` of a critical roll.
const ROLL: (i32, i32) = (1, 100);
/// A percent that changes nothing.
const NEUTRAL: i32 = 100;

/// The brackets of the gear score: the least gear score of each and the percent of a critical hit's extra
/// it gives (the client's 0.5 to 1.0). The table ends at 100511; a gear score below its first bracket takes
/// the first and one above it the last (the client's default for those is not read; guessed).
const GEAR_SCORE_SHARE: [(i32, i32); 6] = [
    (0, 50),
    (3500, 60),
    (4000, 70),
    (4300, 80),
    (4600, 90),
    (4900, 100),
];

/// The percent of a critical hit's extra that `gear_score` gives.
pub fn gear_share(gear_score: i32) -> i32 {
    GEAR_SCORE_SHARE
        .iter()
        .rev()
        .find(|(least, _)| gear_score >= *least)
        .or(GEAR_SCORE_SHARE.first())
        .map_or(NEUTRAL, |(_, share)| *share)
}

/// A source of critical hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Critical {
    /// The chance, percent.
    pub chance: i32,
    /// What a critical hit deals, percent.
    pub percent: i32,
}

/// The chance `attacker` has against a player (`on_player`) or a monster, if any.
pub fn chance_of(attacker: &Player, on_player: bool, content: &Content) -> Option<Critical> {
    let magic = &content.magic;
    let held = entry::row_of(&attacker.unit.buffs, BuffType::CRITICAL, magic)
        .filter(|row| on_player || row.special_amount == 0);
    let learned = passive::learned(attacker, BuffType::CRITICAL_PASSIVE, magic)
        .map(|(_, row)| row)
        .filter(|_| !wields_bow(attacker, &content.items));
    held.into_iter()
        .chain(learned)
        .map(|row| Critical {
            chance: row.avoid_rate,
            percent: row.hit_rate,
        })
        .max_by_key(|c| c.chance)
}

/// The percent of the hit that ends the stealth of `attacker` (`Camouflage`).
fn from_stealth(attacker: &Player, content: &Content) -> i32 {
    let row = attacker
        .unit
        .combat
        .stealth
        .filter(|stealth| stealth.state == StealthState::UntilAttacking)
        .and_then(|stealth| content.magic.get(stealth.magic))
        .and_then(|def| {
            [&def.first, &def.second]
                .into_iter()
                .flatten()
                .find_map(|e| match e {
                    MagicEffect::Stealth(row) => Some(row),
                    _ => None,
                })
        });
    row.map_or(NEUTRAL, |row| row.vision)
}

/// Makes the landed hit `outcome` of `attacker` on `target` critical when a roll or its stealth says so.
///
/// # Errors
/// [`CombatError`] for content outside `i32`.
pub fn apply(
    attacker: &Player,
    target: UnitRef,
    content: &Content,
    outcome: &mut DamageOutcome,
    streams: &mut UnitStreams,
) -> Result<(), CombatError> {
    if outcome.refusal.is_some() || !outcome.band.is_some_and(HitBand::lands) || outcome.damage <= 0
    {
        return Ok(());
    }
    let mut percent = from_stealth(attacker, content);
    let on_player = matches!(target, UnitRef::Player(_));
    if let Some(critical) = chance_of(attacker, on_player, content).filter(|c| c.chance > 0)
        && streams.a.rand_range(ROLL.0, ROLL.1) <= critical.chance
    {
        let extra = critical.percent.saturating_sub(NEUTRAL).max(0);
        let share = gear_share(attacker.combat.gear_score);
        percent = percent.max(NEUTRAL.saturating_add(mul_div(extra, share, NEUTRAL)?));
    }
    if percent > NEUTRAL {
        outcome.damage = mul_div(outcome.damage, percent, NEUTRAL)?;
        let heal = &mut outcome.side.leech.attacker_heal;
        *heal = mul_div(*heal, percent, NEUTRAL)?;
    }
    Ok(())
}
