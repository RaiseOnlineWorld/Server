//! The five bases of Titan's Arena as an instance sees them (the official rules of PN 10.0.0 item 32 and 10.0.4; RE
//! RE-TA-1/2, `docs/phase-9/world-events-plan.md`): who stands in each base, whether its gate (the firewall) stands,
//! and the base timer. Pure: the instance tells it where the living players stand, it answers what changed.
//!
//! - **The gate** of a base stands while the boss lives, and lifts while [`BaseRules::crowd`] or more players stand
//!   in the base; once the boss is dead it stays lifted (RE-TA-1: `OnBossDeath`, `OnBossRespawn`). The client hears it
//!   as `FiveClansTownArena_C.CurrentGateState` (RepLayout command 16, net cache index 10; RE-TA-6 and RE-TA e7f115e8c).
//! - **The base timer** starts when [`BaseRules::crowd`] or more stand in the base and runs on when fewer stay; after
//!   [`BaseRules::limit`] every player still in the base dies. It starts again from nothing once the base is empty
//!   (`guessed`).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};
use ro_content::event::config::FiveClanBase;
use ro_util::CharacterId;

/// Whether `at` stands in the box of `base` (its `Volume`, oriented by its yaw; level export v11).
pub fn in_box(base: &FiveClanBase, at: Vec3) -> bool {
    let [cx, cy, cz] = base.center_cm.map(|v| v as f32);
    let [hx, hy, hz] = base.half_extent_cm.map(|v| v as f32);
    let yaw = (base.yaw_deg as f32).to_radians();
    // Into the box's own axes: turned back by its yaw.
    let offset = Vec2::new(at.x - cx, at.y - cy);
    let (sin, cos) = yaw.sin_cos();
    let along = offset.x * cos + offset.y * sin;
    let across = -offset.x * sin + offset.y * cos;
    along.abs() <= hx && across.abs() <= hy && (at.z - cz).abs() <= hz
}

/// The number of the base whose `PlayerTown_C` actor is `actor`, among the bases' actors `by_name` in actor-name
/// order (1 = the first); `None` for an actor that is no base.
pub fn base_named<'a>(by_name: impl IntoIterator<Item = &'a str>, actor: &str) -> Option<u8> {
    let index = by_name.into_iter().position(|name| name == actor)?;
    u8::try_from(index).ok()?.checked_add(1)
}

/// The rules of the bases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseRules {
    /// The players that lift the gate and start the timer (official: 2).
    pub crowd: usize,
    /// How long players may stay in a base once the timer runs (official: 120 s).
    pub limit: Duration,
}

/// The official rules.
pub const OFFICIAL_RULES: BaseRules = BaseRules {
    crowd: 2,
    limit: Duration::from_secs(120),
};

/// One base.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Base {
    inside: BTreeSet<CharacterId>,
    timer_since: Option<Instant>,
    gate_up: bool,
}

/// What a look at the bases changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseChanges {
    /// The gates that changed: the base and whether its gate stands now.
    pub gates: Vec<(u8, bool)>,
    /// The players the base timer kills now.
    pub expired: Vec<CharacterId>,
}

/// The bases of one fight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bases {
    rules: BaseRules,
    bases: BTreeMap<u8, Base>,
}

impl Bases {
    /// The bases `numbers`, every gate standing while the boss lives.
    pub fn new(rules: BaseRules, numbers: impl IntoIterator<Item = u8>) -> Self {
        Self {
            rules,
            bases: numbers
                .into_iter()
                .map(|number| {
                    (
                        number,
                        Base {
                            gate_up: true,
                            ..Base::default()
                        },
                    )
                })
                .collect(),
        }
    }

    /// Whether the gate of `base` stands; `false` for a base that does not exist.
    pub fn gate_up(&self, base: u8) -> bool {
        self.bases.get(&base).is_some_and(|base| base.gate_up)
    }

    /// The players in `base` now.
    pub fn inside(&self, base: u8) -> impl Iterator<Item = CharacterId> + '_ {
        self.bases
            .get(&base)
            .into_iter()
            .flat_map(|base| base.inside.iter().copied())
    }

    /// A look at `now`: `standing` names the base each living player stands in (a player in no base is left out),
    /// `boss_alive` whether the boss lives.
    pub fn look(
        &mut self,
        standing: impl IntoIterator<Item = (CharacterId, u8)>,
        boss_alive: bool,
        now: Instant,
    ) -> BaseChanges {
        let mut found: BTreeMap<u8, BTreeSet<CharacterId>> = BTreeMap::new();
        for (character, base) in standing {
            found.entry(base).or_default().insert(character);
        }
        let mut changes = BaseChanges::default();
        for (number, base) in &mut self.bases {
            base.inside = found.remove(number).unwrap_or_default();
            let crowded = base.inside.len() >= self.rules.crowd;
            if base.inside.is_empty() {
                base.timer_since = None;
            } else if crowded && base.timer_since.is_none() {
                base.timer_since = Some(now);
            }
            if base
                .timer_since
                .is_some_and(|since| now.saturating_duration_since(since) > self.rules.limit)
            {
                changes.expired.extend(base.inside.iter().copied());
            }
            let gate_up = boss_alive && !crowded;
            if gate_up != base.gate_up {
                base.gate_up = gate_up;
                changes.gates.push((*number, gate_up));
            }
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALI: CharacterId = CharacterId(1);
    const KAAN: CharacterId = CharacterId(2);
    const AYSE: CharacterId = CharacterId(3);

    fn bases() -> Bases {
        Bases::new(OFFICIAL_RULES, 1..=5)
    }

    fn secs(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    /// The box of `_1` of level export v11: 8706 x 5788 cm half extent, centre (65501, 40530, -19850), yaw -20.
    fn arena_one() -> FiveClanBase {
        FiveClanBase {
            arena: "FiveClansTownArena_C_1".to_owned(),
            town: "PlayerTown_C_1".to_owned(),
            center_cm: [65_501, 40_530, -19_850],
            half_extent_cm: [8_706, 5_788, 21_416],
            yaw_deg: -20,
        }
    }

    #[test]
    fn a_base_box_is_turned_by_its_yaw() {
        let base = arena_one();
        let center = Vec3::new(65_501.0, 40_530.0, -19_850.0);
        assert!(in_box(&base, center), "its centre");
        // 8,000 cm along the box's own X (yaw -20): inside, though 8,000 cm along the world's Y is not.
        let yaw = (-20.0_f32).to_radians();
        let along = Vec3::new(yaw.cos(), yaw.sin(), 0.0) * 8_000.0;
        assert!(in_box(&base, center + along));
        assert!(
            !in_box(&base, center + Vec3::Y * 8_000.0),
            "beyond its 5,788 across"
        );
        assert!(
            !in_box(&base, center + along * 1.2),
            "beyond its 8,706 along"
        );
        assert!(!in_box(&base, center + Vec3::Z * 21_500.0), "above it");
    }

    /// Export v10: a crystal's `PlayerTown_C` names its base, numbered by the bases' actor names.
    #[test]
    fn a_base_actor_names_its_base_number() {
        let names = [
            "PlayerTown_C_1",
            "PlayerTown_C_3",
            "PlayerTown_C_5",
            "PlayerTown_C_7",
            "PlayerTown_C_9",
        ];
        assert_eq!(base_named(names, "PlayerTown_C_1"), Some(1));
        assert_eq!(base_named(names, "PlayerTown_C_7"), Some(4));
        assert_eq!(base_named(names, "PlayerTown_C_2"), None);
    }

    #[test]
    fn the_gate_stands_while_the_boss_lives_and_lifts_with_two_in_the_base() {
        let start = Instant::now();
        let mut b = bases();
        assert!(b.gate_up(1), "the boss lives: every gate stands");
        assert!(!b.gate_up(9), "no such base");
        assert_eq!(b.look([(ALI, 1)], true, start), BaseChanges::default());
        assert!(b.gate_up(1), "one player keeps it standing");
        let two = b.look([(ALI, 1), (KAAN, 1)], true, secs(start, 1));
        assert_eq!(two.gates, [(1, false)]);
        assert!(!b.gate_up(1));
        assert_eq!(b.look([(ALI, 1)], true, secs(start, 2)).gates, [(1, true)]);
        // The boss dies: every gate lifts and stays lifted.
        let dead = b.look([], false, secs(start, 3));
        assert_eq!(dead.gates.len(), 5, "{dead:?}");
        assert!(!b.gate_up(3));
    }

    #[test]
    fn the_base_timer_kills_who_stays_over_the_limit_and_runs_on_with_fewer() {
        let start = Instant::now();
        let mut b = bases();
        b.look([(ALI, 2)], true, start);
        b.look([(ALI, 2)], true, secs(start, 200));
        assert!(
            b.look([(ALI, 2)], true, secs(start, 201))
                .expired
                .is_empty(),
            "alone, no timer"
        );
        // Two start it at 300; one leaves, the timer runs on.
        b.look([(ALI, 2), (KAAN, 2)], true, secs(start, 300));
        b.look([(ALI, 2), (AYSE, 3)], true, secs(start, 360));
        assert!(
            b.look([(ALI, 2)], true, secs(start, 420))
                .expired
                .is_empty(),
            "at the limit"
        );
        assert_eq!(b.look([(ALI, 2)], true, secs(start, 421)).expired, [ALI]);
        assert_eq!(b.inside(2).collect::<Vec<_>>(), [ALI]);
    }

    #[test]
    fn an_empty_base_starts_its_timer_again() {
        let start = Instant::now();
        let mut b = bases();
        b.look([(ALI, 4), (KAAN, 4)], true, start);
        b.look([], true, secs(start, 100));
        b.look([(ALI, 4), (KAAN, 4)], true, secs(start, 110));
        assert!(
            b.look([(ALI, 4), (KAAN, 4)], true, secs(start, 200))
                .expired
                .is_empty(),
            "90 s since the new start"
        );
        assert_eq!(
            b.look([(ALI, 4), (KAAN, 4)], true, secs(start, 231))
                .expired,
            [ALI, KAAN]
        );
    }
}
