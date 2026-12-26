//! The official rules of the ROW Assistant that the server enforces (P9-185, G-P4-134). The client
//! enforces none of them: its helper is one Blueprint (`CharacterHelperComponent`) without a craft gate
//! or a health stop, and the native `CharacterHelperSystem` has no reachable check
//! (`docs/phase-9/re-p9-194-185-helper-townforce.md`). So the server does (R-PROTO-7).
//!
//! | Rule | Source | Where |
//! |---|---|---|
//! | no crafting while it runs | PN 5.0.4 (10 May 2023) | `Instance::on_craft_exchange` |
//! | it stops when the character's health falls below 50 % on a PvP map | PN 11.0.0 (14 Aug 2025), item 42 | [`stop_on_hit`] |
//! | in Death Valley it stops as soon as the other nation deals damage | PN 9.5.0 | [`stop_on_hit`] |
//! | it cannot be started in the Death Valley centre zone | PN 9.5.0 | not built: no source names the centre's bounds (gap row G-P4-134) |
//! | start and stop have a 10 s cooldown | PN 5.0.4 | [`SWITCH_COOLDOWN`], [`super::HelperPace`] |
//!
//! The rules are official; every text the player reads is ours (`guessed`), and so is the reading of
//! "PvP map" ([`is_pvp_map`]).

use std::time::Duration;

use ro_content::{Nation, ZoneDefinition};
use ro_util::ZoneId;

use super::HelperRefusal;

/// Death Valley (`content.zone_definition` 6000, wire at TCP 26000; `docs/data/tables/zone_definition.md`).
pub const DEATH_VALLEY: ZoneId = ZoneId(6000);

/// The least time between two starts or stops the client asks for (PN 5.0.4: "a 10 second cooldown"
/// for the start and stop buttons; official). A stop the server makes itself does not count.
pub const SWITCH_COOLDOWN: Duration = Duration::from_secs(10);

/// Below this share of its maximum health, percent, a hit on a PvP map stops the helper (PN 11.0.0;
/// official). Exactly half does not.
pub const LOW_HEALTH_PERCENT: i64 = 50;
/// The whole of a percent.
const WHOLE_PERCENT: i64 = 100;

/// What the assistant window shows when a hit on a PvP map left less than half the health (our text,
/// `guessed`: the official one is not published).
pub const TEXT_LOW_HEALTH: &str = "ROWA stopped: health below 50% on a PvP map.";
/// What it shows when the other nation dealt damage in Death Valley (`guessed`).
pub const TEXT_ENEMY_HIT: &str = "ROWA stopped: attacked by the enemy nation.";
/// What it shows when a start or stop comes within [`SWITCH_COOLDOWN`] of the last one (`guessed`).
pub const TEXT_COOLDOWN: &str = "Please wait 10 seconds between starting and stopping ROWA.";

/// Whether `zone` is a PvP map: its rule lets players fight, of either nation (our reading of the
/// patch note's "PVP maps", `guessed`; `content.zone_definition` `is_attack_other_nation`,
/// `is_attack_same_nation`).
pub fn is_pvp_map(zone: &ZoneDefinition) -> bool {
    zone.is_attack_other_nation || zone.is_attack_same_nation
}

/// A hit on a player whose helper runs, as the rules read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    /// The zone of the instance.
    pub zone: ZoneId,
    /// The zone is a PvP map ([`is_pvp_map`]).
    pub pvp_map: bool,
    /// The struck player's nation.
    pub own: Nation,
    /// The nation of the player who dealt it; `None` for a monster, an effect without a source, or the
    /// player itself.
    pub attacker: Option<Nation>,
    /// The health after the hit.
    pub hp: i32,
    /// The maximum health.
    pub max_hp: i32,
}

/// Why `hit` stops the helper; `None` when it runs on. Damage of the other nation in Death Valley
/// first, then the health on a PvP map.
pub fn stop_on_hit(hit: &Hit) -> Option<HelperRefusal> {
    let enemy = hit.attacker.is_some_and(|nation| nation != hit.own);
    if hit.zone == DEATH_VALLEY && enemy {
        return Some(HelperRefusal::EnemyHit);
    }
    let below = i64::from(hit.hp).saturating_mul(WHOLE_PERCENT)
        < i64::from(hit.max_hp).saturating_mul(LOW_HEALTH_PERCENT);
    (hit.pvp_map && below).then_some(HelperRefusal::LowHealth)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ELSEWHERE: ZoneId = ZoneId(7000);

    fn hit(zone: ZoneId, pvp_map: bool, attacker: Option<Nation>, hp: i32) -> Hit {
        Hit {
            zone,
            pvp_map,
            own: Nation::Karus,
            attacker,
            hp,
            max_hp: 1001,
        }
    }

    #[test]
    fn half_the_health_runs_on_and_one_point_less_stops_on_a_pvp_map_only() {
        // 1001 / 2 = 500.5: 501 is above it, 500 below.
        assert_eq!(stop_on_hit(&hit(ELSEWHERE, true, None, 501)), None);
        assert_eq!(
            stop_on_hit(&hit(ELSEWHERE, true, None, 500)),
            Some(HelperRefusal::LowHealth)
        );
        assert_eq!(stop_on_hit(&hit(ELSEWHERE, false, None, 500)), None);
        assert_eq!(stop_on_hit(&hit(ELSEWHERE, false, None, 0)), None);
        // An even maximum: exactly half runs on.
        let even = Hit {
            max_hp: 1000,
            ..hit(ELSEWHERE, true, None, 500)
        };
        assert_eq!(stop_on_hit(&even), None);
        assert_eq!(
            stop_on_hit(&Hit { hp: 499, ..even }),
            Some(HelperRefusal::LowHealth)
        );
    }

    #[test]
    fn in_death_valley_the_other_nation_stops_it_and_the_own_does_not() {
        let other = Some(Nation::Elmorad);
        let own = Some(Nation::Karus);
        // Full health, and Death Valley's own PvP rule set aside: only the nation decides.
        assert_eq!(
            stop_on_hit(&hit(DEATH_VALLEY, false, other, 1001)),
            Some(HelperRefusal::EnemyHit)
        );
        assert_eq!(stop_on_hit(&hit(DEATH_VALLEY, false, own, 1001)), None);
        assert_eq!(stop_on_hit(&hit(DEATH_VALLEY, false, None, 1001)), None);
        // Outside Death Valley the other nation alone stops nothing.
        assert_eq!(stop_on_hit(&hit(ELSEWHERE, true, other, 1001)), None);
        // In Death Valley the nation is told before the health.
        assert_eq!(
            stop_on_hit(&hit(DEATH_VALLEY, true, other, 1)),
            Some(HelperRefusal::EnemyHit)
        );
        assert_eq!(
            stop_on_hit(&hit(DEATH_VALLEY, true, own, 1)),
            Some(HelperRefusal::LowHealth)
        );
    }

    #[test]
    fn the_texts_are_distinct_and_fit_the_wire() {
        let texts = [TEXT_LOW_HEALTH, TEXT_ENEMY_HIT, TEXT_COOLDOWN];
        // Vacuum guard: three texts, none empty (an empty one makes the client show its own).
        assert_eq!(texts.len(), 3);
        for (i, text) in texts.iter().enumerate() {
            assert!(!text.is_empty() && text.is_ascii(), "{text}");
            assert!(!texts[..i].contains(text), "{text}");
        }
    }
}
