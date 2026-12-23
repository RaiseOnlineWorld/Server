//! The boss rules of a `bossSpawner_C` point (D-10 as ruled 2026-12-12, K140; Rise's own rules read
//! from the Blueprint bytecode, `docs/data/event-spawn-model.md` §1.2 "Boss" and §3 "Restart of
//! spawns", all verified):
//!
//! 1. **Start.** At instance start a boss counts as killed and does not appear. A point with
//!    `is_dungeon` appears at once and never respawns; a boss whose point has `is_map_npc` false is
//!    removed at start and never comes.
//! 2. **Delay.** `RespawnTime` is drawn once per boss at instance start, uniform in [`RegTime`,
//!    `MaxRegTime`]; every wait, the first one and each one after a death, is uniform in
//!    [`RespawnTime`, `MaxRegTime`]: a double draw, not one uniform draw.
//! 3. **Place.** A random one of its `spawn_point_location` rows, inside that row's radius, with a
//!    random yaw (`npc::placement`).
//! 4. **Upper channels.** On channel `BossUpperChannelFrom` (3) and up it spawns only when a seeded
//!    integer roll in `0..=BossUpperChannelRollMax` (100) is at most `BossUpperChannelPassMax`
//!    (10): 11 of 101; otherwise it waits another full delay. A global main zone
//!    ([`is_global_main_zone`]) skips the roll.
//! 5. **Nothing stored.** Every restart draws a fresh delay (K64 D4).
//!
//! The two exceptions of the bytecode are resolved (`docs/phase-3/blockers.md` "Task 18 —
//! boss-spawner CDO defaults" and "Task 18 follow-ups", verified). `IsSoloBos` (a boss that appears
//! at once) is a bool of `boss_NPC_Base_Child_C`, false in its class default object, and no class
//! derives from it: false for every boss, so every non-dungeon boss waits its delay.
//! `IsGolbalMainZone` is the native `MMOServerGlobalSetting::IsGolbalMainZone` ([`is_global_main_zone`]).
//! A boss point's times are level values the official server may replace (`IsLoadDB`): `guessed`,
//! as their rows say. A boss's scripted turns stay inert (K140 U-1, Task 21).

use rand::RngExt;
use ro_content::{SpawnEntryDef, SpawnPointDef};
use ro_util::ZoneId;

use super::spawn::SpawnSettings;

/// What a boss body does at instance start (rule 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BossStart {
    /// A dungeon boss: it appears at once and never respawns.
    AtOnce,
    /// A boss killed at start: it waits `wait_ms`, with its `RespawnTime` drawn now.
    Waits {
        /// The boss's `RespawnTime`, drawn once per instance start, ms.
        respawn_time_ms: u32,
        /// The first wait, ms.
        wait_ms: u32,
    },
    /// `is_map_npc` false: removed at start, never comes.
    Never,
}

/// The start of one boss body of `entry` at `point` (rules 1 and 2): `AtOnce` and `Never` draw
/// nothing; `Waits` draws `RespawnTime`, then the first wait.
pub(crate) fn start(
    point: &SpawnPointDef,
    entry: &SpawnEntryDef,
    rng: &mut impl rand::Rng,
) -> BossStart {
    if point.is_dungeon {
        return BossStart::AtOnce;
    }
    if !point.is_map_npc {
        return BossStart::Never;
    }
    let respawn_time_ms = respawn_time_ms(entry, rng);
    let wait_ms = wait_ms(respawn_time_ms, entry, rng);
    BossStart::Waits {
        respawn_time_ms,
        wait_ms,
    }
}

/// A boss's `RespawnTime`, ms: uniform in [`RegTime`, `MaxRegTime`], `RegTime` when `MaxRegTime`
/// is not larger (then nothing is drawn).
pub(crate) fn respawn_time_ms(entry: &SpawnEntryDef, rng: &mut impl rand::Rng) -> u32 {
    let (minimum, maximum) = entry.delay_bounds_ms();
    if maximum <= minimum {
        minimum
    } else {
        rng.random_range(minimum..=maximum)
    }
}

/// One wait of a boss whose `RespawnTime` is `respawn_time_ms`, ms: uniform in [`RespawnTime`,
/// `MaxRegTime`] (the second draw of rule 2); `RespawnTime` when `MaxRegTime` is not larger. The
/// bounds are verified: `bossSpawner_C` pushes the slot entry's `RegTime` and `MaxRegTime` into the
/// spawned boss (deferred `SpawnAI`, `docs/phase-3/blockers.md` "Task 18 — boss-spawner CDO
/// defaults"). The uniform whole-millisecond draw between them is **guessed** (registered) until
/// the kismet of `getRandomRegTimeBoss` is read.
pub(crate) fn wait_ms(
    respawn_time_ms: u32,
    entry: &SpawnEntryDef,
    rng: &mut impl rand::Rng,
) -> u32 {
    let (_, maximum) = entry.delay_bounds_ms();
    if maximum <= respawn_time_ms {
        respawn_time_ms
    } else {
        rng.random_range(respawn_time_ms..=maximum)
    }
}

/// The global main zone this server knows: none (**guessed**, registered as "`IsGolbalMainZone`
/// inputs"). `MMOServerGlobalSetting::IsGolbalMainZone` compares the current zone with the client
/// global `g_GlobalMainZoneId` (0x14BEEB6F4, 6030 in a live read), a setting no client code writes;
/// the official server's value is unknown. It is inert while the server announces no global server
/// (`docs/phase-3/blockers.md` "Task 18 follow-ups").
pub(crate) const GLOBAL_MAIN_ZONE: Option<ZoneId> = None;

/// `MMOServerGlobalSetting::IsGolbalMainZone(BaseZoneID, CurrentZoneId)`, the native body at
/// 0x1455434C0 (verified, `docs/phase-3/blockers.md` "Task 18 follow-ups"):
/// `g_bIsGlobalServer != 0 && CurrentZoneId == g_GlobalMainZoneId`; `BaseZoneID` is not read.
/// `global_server` is the byte this server sends in s2c 0x35 (`is_global_server`, which the client
/// stores as `g_bIsGlobalServer`); `current_zone` is taken as the instance's zone number on the wire
/// (**guessed**: the spawners' call-site arguments were not read; inert while `global_server` is
/// false); `global_main_zone` is [`GLOBAL_MAIN_ZONE`].
pub(crate) fn is_global_main_zone(
    global_server: bool,
    current_zone: ZoneId,
    global_main_zone: Option<ZoneId>,
) -> bool {
    global_server && global_main_zone == Some(current_zone)
}

/// Whether a boss due on channel `channel` spawns (rule 4): in a global main zone and below
/// `BossUpperChannelFrom` always, without a draw; from it on only when the roll in
/// `0..=BossUpperChannelRollMax` is at most `BossUpperChannelPassMax`.
pub(crate) fn passes_channel_roll(
    channel: u16,
    global_main_zone: bool,
    settings: &SpawnSettings,
    rng: &mut impl rand::Rng,
) -> bool {
    if global_main_zone || channel < settings.boss_upper_channel_from {
        return true;
    }
    roll_passes(rng.random_range(0..=settings.boss_roll_max), settings)
}

/// Whether the roll `roll` lets the boss spawn: at most `BossUpperChannelPassMax`.
pub(crate) fn roll_passes(roll: u32, settings: &SpawnSettings) -> bool {
    roll <= settings.boss_pass_max
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use ro_util::NpcId;

    /// The approved values of K146 (`mechanic_setting.md` §2).
    const SETTINGS: SpawnSettings = SpawnSettings {
        first_delay_ms: 15_000,
        boss_upper_channel_from: 3,
        boss_roll_max: 100,
        boss_pass_max: 10,
    };

    fn entry(minimum_ms: u32, maximum_ms: u32) -> SpawnEntryDef {
        SpawnEntryDef {
            npc: NpcId(20105),
            count: 1,
            respawn_min_ms: minimum_ms,
            respawn_max_ms: maximum_ms,
            corpse_ms: 10_000,
        }
    }

    #[test]
    fn every_wait_lies_between_its_respawn_time_and_max_reg_time() {
        // Bloodspiller's level values (event-spawn-model.md Case 3): 3600 s to 14400 s.
        let window = entry(3_600_000, 14_400_000);
        let mut rng = StdRng::seed_from_u64(11);
        for _ in 0..1000 {
            let respawn = respawn_time_ms(&window, &mut rng);
            assert!((3_600_000..=14_400_000).contains(&respawn));
            for _ in 0..5 {
                let wait = wait_ms(respawn, &window, &mut rng);
                assert!((respawn..=14_400_000).contains(&wait), "{respawn} {wait}");
            }
        }
    }

    #[test]
    fn the_double_draw_leans_toward_max_reg_time() {
        // From 0 to 1000 ms, a double draw averages 750 (the mean of RespawnTime is 500, the wait's
        // the middle of [RespawnTime, 1000]); one uniform draw would average 500. Sample size and
        // threshold fixed before the run: 10 000 waits, standard deviation of the mean about 2.2;
        // 625 lies more than 50 deviations from both.
        let window = entry(0, 1000);
        let mut rng = StdRng::seed_from_u64(5);
        let total: u64 = (0..10_000)
            .map(|_| {
                let respawn = respawn_time_ms(&window, &mut rng);
                u64::from(wait_ms(respawn, &window, &mut rng))
            })
            .sum();
        let mean = total / 10_000;
        assert!(mean > 625, "{mean}");
    }

    #[test]
    fn a_fixed_window_waits_reg_time() {
        let fixed = entry(28_800_000, 0);
        let mut rng = StdRng::seed_from_u64(2);
        let respawn = respawn_time_ms(&fixed, &mut rng);
        assert_eq!(respawn, 28_800_000);
        assert_eq!(wait_ms(respawn, &fixed, &mut rng), 28_800_000);
    }

    #[test]
    fn only_a_global_server_has_a_global_main_zone() {
        // The body: `g_bIsGlobalServer && CurrentZoneId == g_GlobalMainZoneId`.
        let main = Some(ZoneId(6030));
        assert!(is_global_main_zone(true, ZoneId(6030), main));
        assert!(!is_global_main_zone(true, ZoneId(6031), main));
        assert!(!is_global_main_zone(false, ZoneId(6030), main));
        // This server holds no global main zone: never one, even if it announced a global server.
        assert!(!is_global_main_zone(true, ZoneId(6030), GLOBAL_MAIN_ZONE));
        assert!(!is_global_main_zone(false, ZoneId(7000), GLOBAL_MAIN_ZONE));
    }

    #[test]
    fn the_roll_passes_up_to_pass_max_only() {
        assert!(roll_passes(0, &SETTINGS));
        assert!(roll_passes(10, &SETTINGS));
        assert!(!roll_passes(11, &SETTINGS));
        assert!(!roll_passes(100, &SETTINGS));
    }

    #[test]
    fn lower_channels_spawn_without_a_draw() {
        let mut rng = StdRng::seed_from_u64(3);
        let mut untouched = StdRng::seed_from_u64(3);
        for channel in [1, 2] {
            assert!(passes_channel_roll(channel, false, &SETTINGS, &mut rng));
        }
        // A global main zone never rolls, whatever the channel.
        for channel in [3, 9] {
            assert!(passes_channel_roll(channel, true, &SETTINGS, &mut rng));
        }
        assert_eq!(
            rng.random_range(0..u32::MAX),
            untouched.random_range(0..u32::MAX)
        );
    }

    #[test]
    fn upper_channels_pass_eleven_of_one_hundred_and_one() {
        // 101 000 rolls on channel 3: 11 000 expected to pass (standard deviation 99); the bounds
        // are six deviations, fixed before the run. A roll in 0..100 (exclusive) would pass about
        // 11 110 of them and still fall inside; `the_roll_passes_up_to_pass_max_only` pins the edge.
        let mut rng = StdRng::seed_from_u64(17);
        let passed = (0..101_000)
            .filter(|_| passes_channel_roll(3, false, &SETTINGS, &mut rng))
            .count();
        assert!((10_406..=11_594).contains(&passed), "{passed}");
    }
}
