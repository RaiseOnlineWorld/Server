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
//! | it cannot be started in the Death Valley centre zone | PN 9.5.0; K421 (2) reads the centre as a radius around the Nation Crystal's points (P11-020) | [`in_the_centre`] |
//! | start and stop have a 10 s cooldown | PN 5.0.4 | [`SWITCH_COOLDOWN`], [`super::HelperPace`] |
//! | in a dungeon a start is taken and stopped at once with a message | the official recording of 2026-12-26 (Land of Despair; K409 (3)) | [`stops_at_once`] |
//! | it stops when the character is sent to town | mini update F 14968 (27 Sep 2022) | `Instance::helper_sent_to_town` |
//! | it stops for every party member when a Mage casts Recall | F 14968 | `Effect::Recalled` from the `Recall` warp (`magic/type8.rs`), applied as `Instance::helper_sent_to_town`, for every member Recall sends (this instance's, before its town return; the caster's own is left, `guessed`) |
//!
//! The rules are official; every text the player reads is ours (`guessed`), and so is the reading of
//! "PvP map" ([`is_pvp_map`]).

use std::time::Duration;

use glam::Vec3;
use ro_content::{Nation, SpawnPointDef, ZoneDefinition};
use ro_protocol::enums::RoomType;
use ro_protocol::facts;
use ro_util::{NpcId, ZoneId};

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
/// What it shows when the character was sent to town (`guessed`).
pub const TEXT_SENT_TO_TOWN: &str = "ROWA stopped: sent to town.";
/// What it shows when a start or stop comes within [`SWITCH_COOLDOWN`] of the last one (`guessed`).
pub const TEXT_COOLDOWN: &str = "Please wait 10 seconds between starting and stopping ROWA.";

/// What it shows when it was started in a dungeon and stopped at once (`guessed`: the official text of the
/// recording of 2026-12-26 is masked).
pub const TEXT_DUNGEON: &str = "ROWA cannot be used in dungeons.";

/// What it shows when a start in the Death Valley centre is refused (`guessed`: the client has no text of its own
/// for it, RE `docs/phase-11/re-p11-020-rowa-start-refusal.md`).
pub const TEXT_CENTRE: &str = "ROWA cannot be started in the Death Valley centre.";

/// A non-negative `i64` fact as `i32`; out of range fails the build.
const fn fact_i32(value: i64) -> i32 {
    assert!(
        value >= 0 && value <= i32::MAX as i64,
        "fact out of i32 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked by the assert above"
    )]
    let v = value as i32;
    v
}

/// A non-negative `i64` fact of at most 2^24 as an exact `f32`; out of range fails the build.
const fn fact_f32(value: i64) -> f32 {
    assert!(
        value >= 0 && value <= 1 << 24,
        "fact out of exact f32 range"
    );
    #[expect(
        clippy::cast_precision_loss,
        reason = "at most 2^24, exact in f32 (assert above)"
    )]
    let v = value as f32;
    v
}

/// The NPC whose spawn points mark the Death Valley centre: the Nation Crystal (`udp.helper.centre_npc`, K421 (2)).
pub const CENTRE_NPC: NpcId = NpcId(fact_i32(facts::UDP_HELPER_CENTRE_NPC));

/// The radius of the centre around each of those points on the ground plane, cm (`udp.helper.centre_radius_cm`,
/// `guessed`).
pub const CENTRE_RADIUS_CM: f32 = fact_f32(facts::UDP_HELPER_CENTRE_RADIUS_CM);

/// Where the points of `points` that spawn [`CENTRE_NPC`] stand: each location of a boss point, or the point's own
/// position when it has none (content `spawn_point`, never a constant of the code).
pub fn centre_points<'a>(points: impl IntoIterator<Item = &'a SpawnPointDef>) -> Vec<Vec3> {
    points
        .into_iter()
        .filter(|point| {
            point.entries.iter().any(|entry| entry.npc == CENTRE_NPC)
                || point.untimed_entries.contains(&CENTRE_NPC)
        })
        .flat_map(|point| {
            if point.locations.is_empty() {
                vec![point.placement.location_cm]
            } else {
                point
                    .locations
                    .iter()
                    .map(|location| location.placement.location_cm)
                    .collect()
            }
        })
        .collect()
}

/// Whether a start at `at` in `zone` is in the Death Valley centre (PN 9.5.0, K421 (2)): in Death Valley, within
/// [`CENTRE_RADIUS_CM`] on the ground plane of one of `centres` (the edge included; the height is not looked at,
/// `guessed`). Arden Valley's crystal marks no centre: the patch note names Death Valley only.
pub fn in_the_centre(zone: ZoneId, at: Vec3, centres: &[Vec3]) -> bool {
    zone == DEATH_VALLEY
        && centres
            .iter()
            .any(|centre| (at - *centre).truncate().length() <= CENTRE_RADIUS_CM)
}

/// Why a start in `zone` is taken and stopped at once; `None` where the helper may run. The official server
/// answers a start in a dungeon with a start (s2c 0x83 start true, `ChangePlayerHelper(true)`) and at once a
/// stop with a message (0x83 start false, `StopMode`, `ChangePlayerHelper(false)`): one sample, Land of Despair
/// (zone 15000, recording of 2026-12-26, `docs/phase-11/p11-d-recordings-sweep.md`); K409 (3) rules it for the
/// dungeons, read as the zones whose `room_type` is `Dungeon` (`guessed` beyond 15000).
pub fn stops_at_once(zone: &ZoneDefinition) -> Option<HelperRefusal> {
    (zone.room_type == RoomType::Dungeon).then_some(HelperRefusal::Dungeon)
}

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

    /// A point of `npc` at `placement`, with boss `locations`.
    fn point(npc: i32, at: Vec3, locations: &[Vec3]) -> SpawnPointDef {
        use ro_content::{
            Placement, Rotation, SpawnEntryDef, SpawnGroupRef, SpawnLocationDef, SpawnPointId,
            SpawnerClass,
        };
        let placement = |location_cm| Placement {
            location_cm,
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        };
        SpawnPointDef {
            id: SpawnPointId {
                level_path: "/Game/Maps/DeathValley/L_DeathValley".to_owned(),
                slot_object_name: format!("point_{npc}"),
            },
            class: SpawnerClass::Monument,
            group: SpawnGroupRef {
                code: String::new(),
                is_enabled: true,
                is_level_group: true,
            },
            placement: placement(at),
            radius_cm: 0.0,
            is_enabled: true,
            is_map_npc: true,
            is_dungeon: false,
            entries: vec![SpawnEntryDef {
                npc: NpcId(npc),
                count: 1,
                respawn_min_ms: 0,
                respawn_max_ms: 0,
                corpse_ms: 0,
            }],
            untimed_entries: Vec::new(),
            locations: locations
                .iter()
                .map(|at| SpawnLocationDef {
                    placement: placement(*at),
                    radius_cm: 0.0,
                })
                .collect(),
        }
    }

    /// K421 (2): the crystal is 65001, the radius a fact; its points come from the spawn points that spawn it, each
    /// boss location or the point itself, and no other NPC's point counts.
    #[test]
    fn the_centre_is_where_the_crystal_points_stand() {
        assert_eq!(CENTRE_NPC, NpcId(65_001));
        let a = Vec3::new(1_000.0, 2_000.0, 0.0);
        let b = Vec3::new(-5_000.0, 0.0, 300.0);
        let points = [
            point(65_001, a, &[]),
            point(65_001, Vec3::ZERO, &[b]),
            point(65_014, Vec3::new(9.0, 9.0, 9.0), &[]),
        ];
        assert_eq!(centre_points(&points), [a, b]);
        assert!(centre_points(&points[2..]).is_empty(), "vacuum guard");
    }

    /// Inside the radius on the ground plane (the edge included, the height not looked at) the start is in the
    /// centre; one centimetre beyond it, in another zone or without a crystal it is not.
    #[test]
    fn a_start_within_the_radius_of_a_crystal_in_death_valley_is_in_the_centre() {
        let crystal = Vec3::new(1_000.0, 2_000.0, 500.0);
        let centres = [crystal];
        let edge = crystal + Vec3::new(CENTRE_RADIUS_CM, 0.0, 9_000.0);
        assert!(in_the_centre(DEATH_VALLEY, crystal, &centres));
        assert!(in_the_centre(DEATH_VALLEY, edge, &centres));
        let beyond = crystal + Vec3::new(0.0, CENTRE_RADIUS_CM + 1.0, 0.0);
        assert!(!in_the_centre(DEATH_VALLEY, beyond, &centres));
        assert!(!in_the_centre(ELSEWHERE, crystal, &centres));
        assert!(!in_the_centre(DEATH_VALLEY, crystal, &[]));
        assert_eq!(HelperRefusal::CentreZone.text(), TEXT_CENTRE);
    }

    #[test]
    fn the_texts_are_distinct_and_fit_the_wire() {
        let texts = [
            TEXT_LOW_HEALTH,
            TEXT_ENEMY_HIT,
            TEXT_COOLDOWN,
            TEXT_DUNGEON,
            TEXT_CENTRE,
        ];
        // Vacuum guard: five texts, none empty (an empty one makes the client show its own).
        assert_eq!(texts.len(), 5);
        assert_eq!(HelperRefusal::Dungeon.text(), TEXT_DUNGEON);
        for (i, text) in texts.iter().enumerate() {
            assert!(!text.is_empty() && text.is_ascii(), "{text}");
            assert!(!texts[..i].contains(text), "{text}");
        }
    }
}
