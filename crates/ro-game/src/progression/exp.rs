//! The experience of a kill (plan Phase 3 Task 27; `fpl` §1.2, D-4 point 1, D-9), in this order:
//!
//! 1. [`eligible`]: who gets any. The gates `RecvUserExpServer` `0x1457ABA90` keeps (verified; called once
//!    per damager with its own damage and the monster's total): the monster has experience, loyalty or
//!    action points; the damage and the total are positive; the receiver is a player within
//!    [`SOLO_RANGE_M`] of the monster; it lives; it is not above the monster's own
//!    `maximum_experience_drop_level`, when that is at least 1. The solo branch is stripped after its range
//!    test: that the last two hold for a solo player as for a party member is registered. A party's
//!    damage is one share, which its members split (Phase 6 Task 6, [`crate::party::share::experience`]).
//! 2. [`for_kill`]: the share. The monster's `experience` (an `f32`) becomes the `i32` of the kept
//!    signature by truncation, as the client does for money (`fpl` §9.2; registered); a solo killer takes it
//!    whole, several damagers in proportion to their damage (D-4 point 1, registered).
//! 3. [`by_level`]: what a receiver far above the monster keeps of it, rounded (observed). The amounts of the
//!    session 2026-12-12 (4692 per Mountain Harpie ×18, 11956 per Cunning Harpie) are those of a level 82
//!    after this cut, not the monsters' base values.
//! 4. [`raised`]: premium, worn gear and experience boost, added (observed), the one place that says how they
//!    combine. No clan, title or event percent exists yet.
//!
//! The level is the receiver's before the kill's own level-up.

use ro_content::{Content, NpcStat};
use ro_util::Exp;

use crate::player::Player;

/// The solo player's range to the monster, metres (`RecvUserExpServer`: the `f32` constant 50.0,
/// compared with `GetActorDistance` `0x145608F40`).
pub const SOLO_RANGE_M: f32 = 50.0;

/// What is left of the experience, in percent, from how many levels above the monster on, the largest
/// first; below the last step all of it. Measured in the official recording of 2026-12-22 (311 kills with
/// experience, 75 without; `tools/drop-tables`). Observed: 9 / 10 and 30 / 31 exactly, 75 % at 8. Guessed:
/// that 7 gives all (no kill decides it) and that 20 is already 25 % (no kill at 20; 19 is 50 %, 21 is 25 %).
const LEVEL_STEPS: [(i32, i64); 4] = [(31, 0), (20, 25), (10, 50), (8, 75)];
/// The percent base of [`LEVEL_STEPS`].
const PERCENT: i64 = 100;

/// The monster's experience as the kept signature carries it (`iNpcExp: i32`): the stored float
/// truncated toward zero (registered); 0 when absent, not a number or outside `i32`.
pub fn npc_experience(stat: &NpcStat) -> i32 {
    stat.experience
        .map_or(0, |e| truncate_to_i32(e.value).unwrap_or(0))
}

/// The monster's loyalty as the kept signature carries it (`iNpcLoyalty: i32`), truncated.
fn npc_loyalty(stat: &NpcStat) -> i32 {
    stat.loyalty
        .map_or(0, |l| truncate_to_i32(l.value).unwrap_or(0))
}

/// `trunc_i32` of a float: toward zero; `None` outside the `i32` range or for NaN.
fn truncate_to_i32(value: f32) -> Option<i32> {
    let truncated = f64::from(value).trunc();
    if !truncated.is_finite() || truncated < f64::from(i32::MIN) || truncated > f64::from(i32::MAX)
    {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is whole and inside the i32 range (checked above)"
    )]
    Some(truncated as i32)
}

/// Whether `player`, who dealt `damage` of the monster's `total` and stands `distance_m` from it,
/// takes part in the experience of the monster `npc` (the kept gates, module documentation).
pub fn eligible(player: &Player, npc: &NpcStat, damage: i32, total: i32, distance_m: f32) -> bool {
    let action_points = npc.action_point.map_or(0, |a| a.value);
    let rewards = npc_experience(npc) > 0 || npc_loyalty(npc) > 0 || action_points > 0;
    if !rewards || damage <= 0 || total <= 0 {
        return false;
    }
    // `distance > 50.0` refuses; a distance that is not a number never passes.
    if distance_m.is_nan() || distance_m > SOLO_RANGE_M {
        return false;
    }
    if player.is_dead() {
        return false;
    }
    npc.maximum_experience_drop_level
        .is_none_or(|limit| limit.value.allows(player.level))
}

/// The experience of a damager that dealt `damage` of the monster's `total_damage` (module
/// documentation): the whole amount for a solo killer, the proportional share otherwise, truncated;
/// 0 for a monster without experience or a damage that is not positive.
pub fn for_kill(stat: &NpcStat, damage: i32, total_damage: i32) -> Exp {
    let amount = npc_experience(stat);
    if amount <= 0 || damage <= 0 || total_damage <= 0 {
        return Exp(0);
    }
    // A damager never takes more than the whole (a damage above the total is the whole).
    let share = i64::from(amount)
        .checked_mul(i64::from(damage.min(total_damage)))
        .and_then(|product| product.checked_div(i64::from(total_damage)))
        .unwrap_or(0);
    Exp(share)
}

/// What a receiver of `player_level` keeps of its `share` of the monster `npc` ([`LEVEL_STEPS`]), rounded
/// to a whole number before any bonus (observed: 55 at half gave 28, 71 at half 36; a half goes to the
/// even number, guessed, as the measured base values were solved with it). The cut follows the split between
/// damagers (guessed: every measured kill was a solo one). All of it for a monster without a level.
///
/// The rule holds for every monster; `maximum_experience_drop_level` is a further limit of single monsters
/// ([`eligible`]).
pub fn by_level(share: Exp, player_level: i32, npc: &NpcStat) -> Exp {
    let Some(level) = npc.level else {
        return share;
    };
    let above = player_level.saturating_sub(level.value);
    let kept = LEVEL_STEPS
        .iter()
        .find(|(from, _)| above >= *from)
        .map_or(PERCENT, |(_, percent)| *percent);
    let product = share.0.saturating_mul(kept);
    let (whole, rest) = (product / PERCENT, product % PERCENT);
    let half = PERCENT / 2;
    let up = rest > half || (rest == half && whole % 2 != 0);
    Exp(whole.saturating_add(i64::from(up)))
}

/// `share` raised by what `player` has: its premium by its level's percent, its worn runes and sets, and
/// its running experience boost within the levels of its item ([`crate::buff::gains`]), each a
/// percent of the share, all **added** (observed, official recording 2026-12-22: 9 times the share = 1 + 5
/// of the XP premium + 3 of a server event), each truncated by itself (guessed: whole multiples cannot
/// show it; Phase 4 Tasks 14 and 37, G-P4-26, K222).
///
/// The one place that combines them: an event's rate (Phase 7) joins here as one more percent.
pub fn raised(share: Exp, player: &Player, content: &Content) -> Exp {
    let premium = player
        .premiums
        .modifiers(&content.premiums)
        .experience_percent(player.level);
    let worn = u16::from(player.derived.gear.experience_gain);
    let boost = player.boosted_experience_percent(content);
    // Its clan's buildings and Clan Premium (Phase 6 Task 12b).
    let clan = player.clan_bonuses.experience_percent;
    Exp(crate::premium::raised_by(
        share.0,
        [premium, worn, boost, clan],
    ))
}
