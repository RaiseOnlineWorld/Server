//! The respawn rule of a field slot (Rise's rule, `docs/data/event-spawn-model.md` §1.2; study S3,
//! `docs/phase-3/hdko-npc-ai.md` §5.4).
//!
//! - **One-sided delay.** A body respawns after `RegTime` when `MaxRegTime` is not larger, else after
//!   a uniform draw in [`RegTime`, `MaxRegTime`] (seeded, both ends included). It is never shorter
//!   than `RegTime` and there is no symmetric spread.
//! - **Corpse, then the delay.** The body stays `DisappearTime` ([`SpawnEntryDef::corpse_ms`]); the
//!   respawn delay starts when the corpse time ends. Whether Rise counts both from the death is open
//!   (Azurak's 20 s and 60 s allow both readings, study §5.4 item 2): **guessed** and registered,
//!   confirmed by session A `#a2` (the time from a kill to the same actor's next sign of life) and
//!   `#b9`. The boss delay follows the same order (`npc::boss`).
//! - **Who respawns.** Only a point with `is_map_npc` respawns its bodies; a point without it spawns
//!   once and its body is removed after its corpse time. A boss with `is_dungeon` never respawns.
//! - **Stamped once.** Everything is drawn in the apply of the death and written into the spawn
//!   queue once ([`super::SpawnManager`]); nothing is persisted (K64 D4).

use std::time::{Duration, Instant};

use rand::RngExt;
use ro_content::{SpawnEntryDef, SpawnPointDef, SpawnerClass};

/// The respawn delay of a field-slot body, ms: `RegTime` when the delay is fixed, else a uniform
/// draw in [`RegTime`, `MaxRegTime`] from `rng`. A fixed delay draws nothing.
pub(crate) fn field_delay_ms(entry: &SpawnEntryDef, rng: &mut impl rand::Rng) -> u32 {
    let (minimum, maximum) = entry.delay_bounds_ms();
    if maximum <= minimum {
        minimum
    } else {
        rng.random_range(minimum..=maximum)
    }
}

/// Whether the bodies of `point` respawn after their death: `is_map_npc`, and not a dungeon boss.
pub(crate) fn respawns(point: &SpawnPointDef) -> bool {
    point.is_map_npc && !(point.class == SpawnerClass::Boss && point.is_dungeon)
}

/// `now` plus `ms` milliseconds. A `u32` of milliseconds (at most about 49.7 days) never overflows
/// an `Instant` of a running instance; were it to, the time stays `now` rather than panicking.
pub(crate) fn after(now: Instant, ms: u32) -> Instant {
    now.checked_add(Duration::from_millis(u64::from(ms)))
        .unwrap_or(now)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use ro_util::NpcId;

    fn entry(minimum_ms: u32, maximum_ms: u32) -> SpawnEntryDef {
        SpawnEntryDef {
            npc: NpcId(52021),
            count: 1,
            respawn_min_ms: minimum_ms,
            respawn_max_ms: maximum_ms,
            corpse_ms: 60_000,
        }
    }

    #[test]
    fn a_fixed_delay_is_reg_time_and_draws_nothing() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut untouched = StdRng::seed_from_u64(1);
        assert_eq!(field_delay_ms(&entry(20_000, 0), &mut rng), 20_000);
        assert_eq!(field_delay_ms(&entry(20_000, 20_000), &mut rng), 20_000);
        assert_eq!(field_delay_ms(&entry(20_000, 10_000), &mut rng), 20_000);
        // No draw was taken: both streams are still at the same place.
        assert_eq!(
            rng.random_range(0..u32::MAX),
            untouched.random_range(0..u32::MAX)
        );
    }

    #[test]
    fn a_range_draws_between_reg_time_and_max_reg_time() {
        let mut rng = StdRng::seed_from_u64(9);
        let range = entry(20_000, 50_000);
        let delays: Vec<u32> = (0..1000)
            .map(|_| field_delay_ms(&range, &mut rng))
            .collect();
        assert!(delays.iter().all(|d| (20_000..=50_000).contains(d)));
        // A uniform draw over 30 001 values: 1000 draws are far from all equal; the lowest lies in
        // the bottom tenth and the highest in the top tenth (each fails with 0.9^1000 ≈ 2e-46).
        assert!(*delays.iter().min().unwrap() < 23_000);
        assert!(*delays.iter().max().unwrap() > 47_000);
    }

    #[test]
    fn after_adds_milliseconds() {
        let now = Instant::now();
        assert_eq!(after(now, 1500), now + Duration::from_millis(1500));
        assert_eq!(after(now, 0), now);
    }
}
