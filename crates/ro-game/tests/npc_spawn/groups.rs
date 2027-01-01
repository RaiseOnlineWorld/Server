//! Spawn groups by zone and channel, and the groups an event brings and takes away (Phase 7 Task 8,
//! G-P3-40; `event-spawn-model.md` section 3).

use std::num::NonZeroU16;

use ro_content::{ChannelLimit, SpawnRules};
use ro_game::npc::{AttachMode, AttachRefused, Leave, SpawnOwner};

use super::*;

const LEVEL: &str = "L_Dorion/level";
const EVENT: &str = "L_Dorion/event";
const OTHER_EVENT: &str = "L_Dorion/other_event";
const OWNER: SpawnOwner = SpawnOwner::EventRun(1);
const OTHER_OWNER: SpawnOwner = SpawnOwner::RoomRun(1);
const ONCE: AttachMode = AttachMode::Once { corpse_ms: 10_000 };

/// `point` in group `code`: a level group when a zone spawns it by default.
fn in_group(point: SpawnPointDef, code: &str, is_level_group: bool) -> SpawnPointDef {
    SpawnPointDef {
        group: SpawnGroupRef {
            code: code.to_owned(),
            is_enabled: true,
            is_level_group,
        },
        ..point
    }
}

/// An event's field slot: `count` monsters, 20 s to the respawn after a corpse of 60 s.
fn event_slot(name: &str, n: u16, code: &str, count: u16) -> SpawnPointDef {
    let slot = field(name, n, vec![entry(OTHER_MONSTER, count, 20, 0, 60)]);
    in_group(slot, code, false)
}

/// A time boss: its entry has no times.
fn time_boss(n: u16) -> SpawnPointDef {
    SpawnPointDef {
        untimed_entries: vec![BOSS],
        ..in_group(boss_point("TimeBoss", n, Vec::new(), 4, 0.0), EVENT, false)
    }
}

/// The level's own slot of two monsters.
fn level_slot() -> SpawnPointDef {
    field("Level", 0, vec![entry(MONSTER, 2, 20, 0, 60)])
}

fn world(points: Vec<SpawnPointDef>) -> World {
    World::of(content(points, &[MONSTER, OTHER_MONSTER, BOSS]))
}

fn limit(only: Option<u16>, up_to: Option<u16>) -> ChannelLimit {
    ChannelLimit {
        only: only.and_then(NonZeroU16::new),
        up_to: up_to.and_then(NonZeroU16::new),
    }
}

/// The slot names of the bodies, sorted.
fn names(w: &World) -> Vec<String> {
    let mut names: Vec<String> = w
        .npcs()
        .iter()
        .map(|(_, npc)| npc.spawn.point.slot_object_name.clone())
        .collect();
    names.sort_unstable();
    names
}

/// The bodies of the slot `name`.
fn bodies_of(w: &World, name: &str) -> Vec<NpcKey> {
    w.npcs()
        .into_iter()
        .filter(|(_, npc)| npc.spawn.point.slot_object_name == name)
        .map(|(key, _)| key)
        .collect()
}

#[test]
fn each_channel_spawns_its_own_groups() {
    // "First": once in the zone, on channel 1. "Low": channels 1 and 2. "Second": the link says 2.
    // "Foreign": another zone's. "All": no limit.
    let dorion = ZoneId(common::DORION);
    let mut rules = SpawnRules::new();
    rules.link(dorion, "all", ChannelLimit::default());
    rules.link(dorion, "first", ChannelLimit::default());
    rules.limit_group("first", limit(Some(1), None));
    rules.link(dorion, "low", ChannelLimit::default());
    rules.limit_group("low", limit(None, Some(2)));
    rules.link(dorion, "second", limit(Some(2), None));
    rules.link(ZoneId(6000), "foreign", ChannelLimit::default());
    let points = || {
        ["all", "first", "low", "second", "foreign"]
            .into_iter()
            .zip(0..)
            .map(|(code, n)| {
                in_group(
                    field(code, n, vec![entry(MONSTER, 1, 20, 0, 60)]),
                    code,
                    true,
                )
            })
            .collect::<Vec<_>>()
    };
    for (channel, expected) in [
        (1, vec!["all", "first", "low"]),
        (2, vec!["all", "low", "second"]),
        (3, vec!["all"]),
    ] {
        let builder = content(points(), &[MONSTER]).spawn_rules(rules.clone());
        let mut w = World::new(builder, channel, 18);
        w.tick_at(FIRST_DELAY);
        assert_eq!(names(&w), expected, "channel {channel}");
    }
}

#[test]
fn a_group_without_a_limit_spawns_as_before() {
    // The rules of today's rows change neither a body nor a draw: the same slots at the same places.
    let points = || {
        vec![
            level_slot(),
            boss_point("Ent", 1, vec![entry(BOSS, 1, 60, 1060, 10)], 12, 0.0),
        ]
    };
    let mut rules = SpawnRules::new();
    rules.link(ZoneId(common::DORION), LEVEL, ChannelLimit::default());
    let mut plain = world(points());
    let mut ruled = World::of(content(points(), &[MONSTER, BOSS]).spawn_rules(rules));
    let placed = |w: &mut World| -> Vec<(String, Vec3)> {
        w.tick_at(secs(1080));
        w.npcs()
            .iter()
            .map(|(_, npc)| (npc.spawn.point.slot_object_name.clone(), npc.unit.position))
            .collect()
    };
    let before = placed(&mut plain);
    assert_eq!(before.len(), 3, "vacuum guard: two monsters and the boss");
    assert_eq!(placed(&mut ruled), before);
}

#[test]
fn detach_removes_only_its_own_monsters() {
    let mut w = world(vec![
        level_slot(),
        event_slot("Event", 1, EVENT, 3),
        event_slot("Other", 2, OTHER_EVENT, 1),
    ]);
    let attach = |w: &mut World, code, owner| {
        w.instance
            .attach_spawn_group(code, owner, AttachMode::AsPlaced)
    };
    assert_eq!(attach(&mut w, EVENT, OWNER), Ok(3));
    assert_eq!(attach(&mut w, OTHER_EVENT, OTHER_OWNER), Ok(1));
    w.tick_at(FIRST_DELAY);
    assert_eq!(
        names(&w),
        ["Event", "Event", "Event", "Level", "Level", "Other"]
    );
    let event = bodies_of(&w, "Event");
    // One is a corpse, one is alive, one waits: whatever they do, they go.
    w.kill(event[0]);
    w.tick_at(secs(15 + 60));
    w.kill(event[1]);
    w.instance.detach_spawn_owner(OWNER, Leave::Now);
    assert_eq!(names(&w), ["Level", "Level", "Other"]);
    assert_eq!(w.instance.spawns().pending(), 0, "nothing of it is to come");
    w.tick_at(secs(3600));
    assert_eq!(names(&w), ["Level", "Level", "Other"]);
    assert_eq!(w.instance.spawns().group_owner(EVENT), None);
    assert_eq!(
        w.instance.spawns().group_owner(OTHER_EVENT),
        Some(OTHER_OWNER)
    );
    // The others still respawn.
    let level = bodies_of(&w, "Level")[0];
    w.kill(level);
    w.tick_at(secs(3600 + 60));
    w.tick_at(secs(3600 + 80));
    assert_eq!(w.npc(level).life, NpcLife::Alive);
}

#[test]
fn a_group_taken_away_before_it_spawned_never_comes() {
    let mut w = world(vec![level_slot(), event_slot("Event", 1, EVENT, 3)]);
    w.instance
        .attach_spawn_group(EVENT, OWNER, AttachMode::AsPlaced)
        .unwrap();
    w.instance
        .detach_spawn_group(EVENT, OTHER_OWNER, Leave::Now);
    assert_eq!(
        w.instance.spawns().pending(),
        5,
        "not the owner's: it stays"
    );
    w.instance.detach_spawn_group(EVENT, OWNER, Leave::Now);
    w.tick_at(FIRST_DELAY);
    assert_eq!(names(&w), ["Level", "Level"]);
}

#[test]
fn a_group_beyond_the_actor_range_is_not_attached() {
    // Eight ids; the level's two bodies have not spawned yet, but their ids are not free any more.
    let builder = content(
        vec![
            level_slot(),
            event_slot("Large", 1, EVENT, 7),
            event_slot("Fits", 2, OTHER_EVENT, 6),
        ],
        &[MONSTER, OTHER_MONSTER],
    );
    let mut w = World::unpopulated(builder.build().unwrap(), 1, 18);
    w.instance.populate_npcs(
        NpcConfig {
            max_per_instance: NonZeroU32::new(2000).unwrap(),
        },
        ActorIdRange {
            first: 1024,
            last: 1031,
        },
    );
    assert_eq!(w.instance.spawns().free_actor_ids(), 6);
    let mut attach = |code| {
        w.instance
            .attach_spawn_group(code, OWNER, AttachMode::AsPlaced)
    };
    assert_eq!(
        attach(EVENT),
        Err(AttachRefused::ActorIds { needed: 7, free: 6 })
    );
    assert_eq!(attach(OTHER_EVENT), Ok(6));
    assert_eq!(w.instance.spawns().free_actor_ids(), 0);
    w.tick_at(FIRST_DELAY);
    assert_eq!(
        names(&w),
        [
            "Fits", "Fits", "Fits", "Fits", "Fits", "Fits", "Level", "Level"
        ],
        "all of one group, nothing of the other"
    );
}

#[test]
fn a_refused_group_changes_nothing() {
    let mut points = vec![
        level_slot(),
        event_slot("Event", 1, EVENT, 1),
        in_group(
            field("Window", 3, vec![entry(MONSTER, 1, 20, 0, 60)]),
            "windows",
            false,
        ),
        event_slot("Off", 4, "off", 1),
        event_slot("First", 5, "first", 1),
    ];
    // An hour-window boss comes only with its window (a guard tower stands like a field slot since BATCH21-M).
    points[2].class = SpawnerClass::BossHourWindow;
    points[3].group.is_enabled = false;
    let mut rules = SpawnRules::new();
    rules.link(ZoneId(common::DORION), LEVEL, ChannelLimit::default());
    rules.limit_group("first", limit(Some(1), None));
    let builder = content(points, &[MONSTER, OTHER_MONSTER]).spawn_rules(rules);
    let mut w = World::new(builder, 2, 18);
    let mut attach = |code| {
        w.instance
            .attach_spawn_group(code, OWNER, AttachMode::AsPlaced)
    };
    assert_eq!(attach(EVENT), Ok(1));
    for (code, refused) in [
        (EVENT, AttachRefused::AlreadyThere),
        (LEVEL, AttachRefused::AlreadyThere),
        ("nowhere", AttachRefused::UnknownGroup),
        ("off", AttachRefused::Disabled),
        ("first", AttachRefused::OtherChannel),
        ("windows", AttachRefused::NothingToSpawn),
    ] {
        assert_eq!(attach(code), Err(refused), "{code}");
    }
    assert_eq!(w.instance.spawns().pending(), 3);
    // The level's own group belongs to nobody, so no event takes it away.
    w.instance.detach_spawn_group(LEVEL, OWNER, Leave::Now);
    w.tick_at(FIRST_DELAY);
    assert_eq!(names(&w), ["Event", "Level", "Level"]);
}

#[test]
fn no_group_comes_into_an_instance_without_npcs() {
    let builder = content(vec![event_slot("Event", 1, EVENT, 1)], &[OTHER_MONSTER]);
    let mut w = World::unpopulated(builder.build().unwrap(), 1, 18);
    assert_eq!(
        w.instance
            .attach_spawn_group(EVENT, OWNER, AttachMode::AsPlaced),
        Err(AttachRefused::NotPopulated)
    );
}

#[test]
fn a_boss_of_an_event_follows_its_own_delay() {
    // As after a start of the server: the corpse time, then a wait inside its window.
    let boss = boss_point("Santa", 1, vec![entry(BOSS, 1, 300, 400, 10)], 3, 0.0);
    let mut w = world(vec![level_slot(), in_group(boss, EVENT, false)]);
    w.tick_at(FIRST_DELAY);
    w.tick_at(secs(1000));
    w.instance
        .attach_spawn_group(EVENT, OWNER, AttachMode::AsPlaced)
        .unwrap();
    let due = w.instance.spawns().next_due_at().unwrap();
    assert!((w.at(secs(1310))..=w.at(secs(1410))).contains(&due));
    w.tick_at(secs(1410));
    assert_eq!(names(&w), ["Level", "Level", "Santa"]);
}

#[test]
fn a_time_boss_stands_once_however_often_it_is_called() {
    let mut w = world(vec![level_slot(), time_boss(1)]);
    w.tick_at(FIRST_DELAY);
    // Its entry has no times, so it cannot follow the slots' clock.
    assert_eq!(
        w.instance
            .attach_spawn_group(EVENT, OWNER, AttachMode::AsPlaced),
        Err(AttachRefused::NothingToSpawn)
    );
    assert_eq!(w.instance.attach_spawn_group(EVENT, OWNER, ONCE), Ok(1));
    assert!(
        bodies_of(&w, "TimeBoss").is_empty(),
        "the next tick brings it"
    );
    w.tick_at(secs(16));
    let boss = bodies_of(&w, "TimeBoss");
    assert_eq!(boss.len(), 1);
    // The event ends, nobody killed it: it stays, and the next event finds its place taken.
    w.instance.detach_spawn_owner(OWNER, Leave::Killed);
    w.tick_at(secs(3600));
    assert_eq!(
        w.instance.attach_spawn_group(EVENT, OTHER_OWNER, ONCE),
        Ok(0)
    );
    w.tick_at(secs(3601));
    assert_eq!(bodies_of(&w, "TimeBoss"), boss);
    // Killed: its corpse stays 10 s and it does not come back by itself.
    w.kill(boss[0]);
    w.tick_at(secs(3610));
    assert_eq!(bodies_of(&w, "TimeBoss"), boss, "still a corpse");
    w.tick_at(secs(3611));
    assert!(bodies_of(&w, "TimeBoss").is_empty());
    w.tick_at(secs(48 * 3600));
    assert!(bodies_of(&w, "TimeBoss").is_empty());
    // The next event brings a new one.
    w.instance.detach_spawn_owner(OTHER_OWNER, Leave::Killed);
    assert_eq!(w.instance.attach_spawn_group(EVENT, OWNER, ONCE), Ok(1));
    w.tick_at(secs(48 * 3600 + 1));
    assert_eq!(bodies_of(&w, "TimeBoss").len(), 1);
}

#[test]
fn a_time_boss_takes_no_roll_on_an_upper_channel() {
    // Ten seeds on channel 3: the roll of a waiting boss would let 11 of 101 pass.
    for seed in 0..10 {
        let builder = content(vec![level_slot(), time_boss(1)], &[MONSTER, BOSS]);
        let mut w = World::new(builder, 3, seed);
        w.instance.attach_spawn_group(EVENT, OWNER, ONCE).unwrap();
        w.tick_at(secs(1));
        assert_eq!(bodies_of(&w, "TimeBoss").len(), 1, "seed {seed}");
    }
}

/// The bosses of an hour window: at once, again when the wait of the last spawn is over, never two at a time,
/// and gone with the window.
#[test]
fn a_window_boss_comes_again_after_its_wait_and_leaves_with_the_window() {
    let boss = |n| SpawnPointDef {
        class: SpawnerClass::BossHourWindow,
        ..time_boss(n)
    };
    let mut w = world(vec![level_slot(), boss(1)]);
    // Ten minutes between two spawns, the corpse 10 s.
    let window = AttachMode::Window {
        corpse_ms: 10_000,
        minimum_ms: 600_000,
        maximum_ms: 600_000,
    };
    for other in [AttachMode::AsPlaced, ONCE] {
        assert_eq!(
            w.instance.attach_spawn_group(EVENT, OWNER, other),
            Err(AttachRefused::NothingToSpawn)
        );
    }
    let alive = |w: &World| {
        w.npcs()
            .iter()
            .filter(|(_, npc)| npc.spawn.point.slot_object_name == "TimeBoss" && npc.is_alive())
            .count()
    };
    assert_eq!(w.instance.attach_spawn_group(EVENT, OWNER, window), Ok(1));
    w.tick_at(secs(1));
    assert_eq!(alive(&w), 1);
    // Killed soon: the wait counts from its spawn.
    w.tick_at(secs(60));
    w.kill(bodies_of(&w, "TimeBoss")[0]);
    w.tick_at(secs(599));
    assert_eq!(alive(&w), 0);
    w.tick_at(secs(601));
    assert_eq!(alive(&w), 1);
    // It outlives its wait: no second one, and the next comes right after its corpse.
    w.tick_at(secs(3_000));
    assert_eq!(alive(&w), 1);
    w.kill(bodies_of(&w, "TimeBoss")[0]);
    w.tick_at(secs(3_009));
    assert_eq!(alive(&w), 0);
    w.tick_at(secs(3_011));
    assert_eq!(alive(&w), 1);
    // The window closes: nothing stays and nothing comes.
    w.instance.detach_spawn_owner(OWNER, Leave::Now);
    assert!(bodies_of(&w, "TimeBoss").is_empty());
    w.tick_at(secs(24 * 3_600));
    assert!(bodies_of(&w, "TimeBoss").is_empty());
}

#[test]
fn monsters_that_stay_are_not_replaced() {
    let mut w = world(vec![level_slot(), event_slot("Event", 1, EVENT, 3)]);
    w.instance
        .attach_spawn_group(EVENT, OWNER, AttachMode::AsPlaced)
        .unwrap();
    w.tick_at(FIRST_DELAY);
    let event = bodies_of(&w, "Event");
    assert_eq!(event.len(), 3);
    let (waiting, corpse, alive) = (event[0], event[1], event[2]);
    w.kill(waiting);
    w.tick_at(secs(15 + 60));
    w.kill(corpse);
    w.instance.detach_spawn_owner(OWNER, Leave::Killed);
    // The one that waited for its respawn is gone, the corpse lies on for its 60 s.
    assert_eq!(bodies_of(&w, "Event"), [corpse, alive]);
    w.tick_at(secs(15 + 120));
    assert_eq!(bodies_of(&w, "Event"), [alive]);
    // Killed after the event: it does not come back.
    w.kill(alive);
    w.tick_at(secs(15 + 180));
    w.tick_at(secs(3600));
    assert_eq!(names(&w), ["Level", "Level"]);
}

/// Death Valley's Deathmatch mode (official guide F 20151): its event holds the level's own groups off, so their
/// bodies vanish and nothing of them respawns while it runs; the groups of events stay. Released, they come back as
/// at the instance's start, once.
#[test]
fn an_event_holds_the_level_groups_off_and_brings_them_back() {
    let mut w = world(vec![level_slot(), event_slot("Event", 1, EVENT, 1)]);
    w.instance
        .attach_spawn_group(EVENT, OTHER_OWNER, AttachMode::AsPlaced)
        .unwrap();
    w.tick_at(FIRST_DELAY);
    assert_eq!(names(&w), ["Event", "Level", "Level"]);
    w.instance.hold_off_level_groups(OWNER);
    assert_eq!(names(&w), ["Event"]);
    w.tick_at(secs(3600));
    assert_eq!(names(&w), ["Event"], "nothing of the level comes back");
    assert_eq!(w.instance.release_level_groups(OWNER), 2);
    w.tick_at(secs(3600) + FIRST_DELAY);
    assert_eq!(names(&w), ["Event", "Level", "Level"]);
    assert_eq!(w.instance.release_level_groups(OWNER), 0, "once");
}

/// Review r2-lifecycle-2: the placed pawns of the world events are no monsters of the zone. The Sevenfold monument
/// stands on Death Valley's level, so the mode's hold-off leaves it standing, and a Sevenfold occurrence that waits for
/// its fall can still be won; the level's monsters go and come back as before.
#[test]
fn the_hold_off_leaves_the_pawns_of_the_world_events() {
    let monument = SpawnPointDef {
        class: SpawnerClass::SevenfoldMonument,
        ..field("Monument", 2, vec![entry(MONSTER, 1, 20, 0, 60)])
    };
    let mut w = world(vec![level_slot(), monument]);
    w.tick_at(FIRST_DELAY);
    assert_eq!(
        names(&w),
        ["Level", "Level", "Monument"],
        "vacuum guard: the monument stands with its level"
    );
    w.instance.hold_off_level_groups(OWNER);
    assert_eq!(names(&w), ["Monument"]);
    w.tick_at(secs(3600));
    assert_eq!(names(&w), ["Monument"]);
    assert_eq!(
        w.instance.release_level_groups(OWNER),
        2,
        "only the level's monsters come back"
    );
    w.tick_at(secs(3600) + FIRST_DELAY);
    assert_eq!(names(&w), ["Level", "Level", "Monument"]);
}
