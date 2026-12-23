//! Boss spawners (`bossSpawner_C`, D-10 as ruled; Rise's rules, `event-spawn-model.md` §1.2).

use super::*;

#[test]
fn boss_is_absent_at_start_and_appears_after_its_delay() {
    // Ent's level values (event-spawn-model.md §1.1: Ent and Wraith 18000-21600 s), 12 locations;
    // a second boss whose point has no map npc is removed at start and never comes.
    let mut w = World::of(content(
        vec![
            boss_point("Ent", 0, vec![entry(BOSS, 1, 18_000, 21_600, 10)], 12, 0.0),
            SpawnPointDef {
                is_map_npc: false,
                ..boss_point("Gone", 1, vec![entry(BOSS, 1, 60, 0, 10)], 1, 0.0)
            },
        ],
        &[BOSS],
    ));
    w.tick_at(FIRST_DELAY);
    assert!(w.npcs().is_empty(), "a boss counts as killed at start");
    // Killed at begin-play through the death path: the corpse time (10 s), then a wait in
    // [RegTime, MaxRegTime].
    let due = w.instance.spawns().next_due_at().unwrap();
    assert!(
        (w.at(secs(10 + 18_000))..=w.at(secs(10 + 21_600))).contains(&due),
        "the first wait follows the corpse time and lies in [RegTime, MaxRegTime]"
    );
    assert_eq!(
        w.instance.spawns().pending(),
        1,
        "the boss without map npc never comes"
    );
    let wait = due - w.start;
    w.tick_at(wait - ms(1));
    assert!(w.npcs().is_empty());
    w.tick_at(wait);
    let alive = w.alive();
    assert_eq!(alive.len(), 1);
    assert_eq!(w.npc(alive[0]).spawn.point.slot_object_name, "Ent");
    w.tick_at(secs(48 * 3600));
    assert_eq!(w.npcs().len(), 1);
}

#[test]
fn boss_delay_is_the_double_draw_inside_its_bounds() {
    // 400 boss points, RegTime 60 s, MaxRegTime 1060 s, corpse 10 s. A double draw averages 60 +
    // 3/4 × 1000 = 810 s; one uniform draw would average 560 s. Sample size and threshold fixed
    // before the run: 400 first waits (after the 10 s corpse of the begin-play kill), standard
    // deviation of their mean about 11 s; 685 s lies more than ten deviations from both.
    let points = (0..400)
        .map(|n| {
            boss_point(
                &format!("Boss{n}"),
                n,
                vec![entry(BOSS, 1, 60, 1060, 10)],
                1,
                0.0,
            )
        })
        .collect();
    let mut w = World::of(content(points, &[BOSS]));
    let mut waits: Vec<Duration> = Vec::new();
    // Step through the schedule: each tick at the next due time spawns the bosses due then.
    let mut steps = 0;
    while let Some(due) = w.instance.spawns().next_due_at() {
        steps += 1;
        assert!(
            steps <= 400,
            "a tick at a due time spawns the bosses due then"
        );
        let since_start = due - w.start;
        let before = w.npcs().len();
        w.tick_at(since_start);
        for _ in before..w.npcs().len() {
            waits.push(since_start - secs(10));
        }
    }
    assert_eq!(waits.len(), 400);
    assert!(waits.iter().all(|d| (secs(60)..=secs(1060)).contains(d)));
    let mean = waits.iter().sum::<Duration>() / 400;
    assert!(mean > secs(685), "{mean:?}");
    // After a death each wait lies in [the boss's RespawnTime, MaxRegTime], after the corpse time.
    let key = w.alive()[0];
    let respawn_time = w.instance.spawns().boss_respawn_ms(key).unwrap();
    assert!((60_000..=1_060_000).contains(&respawn_time));
    let death = w.clock.now();
    w.kill(key);
    let respawn_at = w.instance.spawns().respawn_due_at(key).unwrap();
    let wait = respawn_at - (death + secs(10));
    assert!(
        (ms(u64::from(respawn_time))..=secs(1060)).contains(&wait),
        "{wait:?} {respawn_time}"
    );
}

#[test]
fn boss_spawns_at_one_of_its_locations_with_a_random_yaw() {
    // 30 bosses of 3 exact locations each (radius 0) at 1 m steps from the point.
    let points = (0..30)
        .map(|n| {
            boss_point(
                &format!("Boss{n}"),
                n,
                vec![entry(BOSS, 1, 60, 0, 10)],
                3,
                0.0,
            )
        })
        .collect();
    let mut w = World::of(content(points, &[BOSS]));
    // The begin-play kill's corpse (10 s), then the fixed wait (60 s).
    w.tick_at(secs(10 + 60));
    assert_eq!(w.alive().len(), 30);
    let mut yaws: Vec<u32> = Vec::new();
    let mut used = [0_u32; 3];
    for (_, npc) in w.npcs() {
        let n: u16 = npc.spawn.point.slot_object_name[4..].parse().unwrap();
        let offset = npc.unit.position - position(n);
        let location = (0..3)
            .find(|i| offset == Vec3::new(0.0, 100.0 * *i as f32, 0.0))
            .unwrap_or_else(|| panic!("not on a location: {offset}"));
        used[location] += 1;
        assert!((0.0..360.0).contains(&npc.unit.yaw_deg));
        yaws.push(npc.unit.yaw_deg.to_bits());
    }
    // Each location is taken (30 draws of 3: each misses with (2/3)^30 ≈ 5e-6), the yaws differ.
    assert!(used.iter().all(|n| *n > 0), "{used:?}");
    yaws.sort_unstable();
    yaws.dedup();
    assert_eq!(yaws.len(), 30);
    // A location's radius is honoured.
    let mut w = World::of(content(
        vec![boss_point(
            "Wide",
            0,
            vec![entry(BOSS, 1, 60, 0, 10)],
            1,
            500.0,
        )],
        &[BOSS],
    ));
    w.tick_at(secs(10 + 60));
    let at = w.npc(w.alive()[0]).unit.position;
    let rounding = 2.0 * position(0).abs().max_element() * f32::EPSILON;
    assert!(horizontal(at, position(0)) <= 500.0 + rounding);
}

#[test]
fn boss_on_an_upper_channel_spawns_only_on_a_passed_roll() {
    // 1010 bosses, corpse 10 s, a fixed wait of 60 s: due 70 s after the start (the begin-play
    // kill's corpse, then the wait). On channel 2 every one spawns then; on channel 3 each spawns
    // only when its roll in 0..=100 is at most 10 (11 of 101): 110 expected (standard deviation
    // 9.9); the bounds are six deviations, fixed before the run. A failed roll waits another full
    // delay (60 s, no corpse: nothing died).
    let points = || {
        (0..1010)
            .map(|n| {
                boss_point(
                    &format!("Boss{n}"),
                    n,
                    vec![entry(BOSS, 1, 60, 0, 10)],
                    1,
                    0.0,
                )
            })
            .collect::<Vec<_>>()
    };
    let mut lower = World::new(content(points(), &[BOSS]), 2, 18);
    lower.tick_at(secs(70));
    assert_eq!(lower.alive().len(), 1010);
    let mut upper = World::new(content(points(), &[BOSS]), 3, 18);
    upper.tick_at(secs(70));
    let passed = upper.alive().len();
    assert!((51..=169).contains(&passed), "{passed}");
    // Every boss that failed waits one more full delay (60 s) and rolls again.
    assert_eq!(upper.instance.spawns().pending(), 1010 - passed);
    assert_eq!(
        upper.instance.spawns().next_due_at(),
        Some(upper.at(secs(130)))
    );
    upper.tick_at(secs(130));
    let second = upper.alive().len() - passed;
    assert!((40..=160).contains(&second), "{second}");

    // The respawn rolls too. Every living boss dies at 130 s: its corpse ends at 140 s, its respawn
    // is due at 200 s. On channel 2 all come back; on channel 3 a boss comes back only on a passed
    // roll, and a failed one waits exactly one more full delay (until 260 s). The bound on the
    // returns is fixed before the run: of n killed, n × 11/101 expected, at most that plus six
    // standard deviations (n = 208 with this seed, the expectation 1010 × (1 − (90/101)²): about
    // 22.7 expected, bound about 49.6); without the roll all n would return. At least one returns:
    // none would come back with probability (90/101)^208 ≈ 4e-11, below the upper bound's tail.
    lower.tick_at(secs(130));
    let lower_killed = lower.alive();
    for key in &lower_killed {
        lower.kill(*key);
    }
    lower.tick_at(secs(200));
    assert!(
        lower_killed.iter().all(|key| lower.npc(*key).is_alive()),
        "below channel 3 every boss comes back without a roll"
    );
    let killed = upper.alive();
    for key in &killed {
        upper.kill(*key);
    }
    upper.tick_at(secs(200));
    let back = killed
        .iter()
        .filter(|key| upper.npc(**key).is_alive())
        .count();
    let n = killed.len() as f64;
    let (pass, fail) = (11.0 / 101.0, 90.0 / 101.0);
    let bound = n * pass + 6.0 * (n * pass * fail).sqrt();
    assert!(
        (back as f64) <= bound,
        "{back} of {n} came back (bound {bound})"
    );
    assert!(back >= 1, "no boss passed its respawn roll");
    for key in &killed {
        let life = upper.npc(*key).life;
        assert!(
            life == NpcLife::Alive
                || life
                    == NpcLife::AwaitingRespawn {
                        at: upper.at(secs(260))
                    },
            "{life:?}"
        );
    }
    assert_eq!(
        upper
            .instance
            .spawns()
            .respawn_due_at(*killed.iter().find(|k| !upper.npc(**k).is_alive()).unwrap()),
        Some(upper.at(secs(260)))
    );
}

#[test]
fn dungeon_boss_appears_at_once_and_never_respawns() {
    let mut w = World::of(content(
        vec![SpawnPointDef {
            is_dungeon: true,
            ..boss_point("Kaleb", 0, vec![entry(BOSS, 1, 3600, 7200, 10)], 2, 0.0)
        }],
        &[BOSS],
    ));
    // Alive before the first tick: populated at the start, not killed at begin-play.
    let alive = w.alive();
    assert_eq!(alive.len(), 1);
    assert_eq!(w.instance.spawns().pending(), 0);
    let key = alive[0];
    w.tick_at(secs(1));
    w.kill(key);
    w.tick_at(secs(1 + 10));
    assert!(
        w.instance.npc(key).is_none(),
        "removed after its corpse time"
    );
    w.tick_at(secs(48 * 3600));
    assert!(w.npcs().is_empty(), "never respawns");
}
