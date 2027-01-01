//! The closed zones of Phase 5 Task 5b (K219 (2); content 0310 to 0319): the dungeons (package 3), the event arenas
//! (package 4) and the zones with a provisional number (package 6). Each is prepared as a zone a GM can walk
//! through: its default level, the level's ground, a landing per nation, its spawns loaded and, but for one boss
//! point, off (the classes Phase 7 owns), and its entry closed until the task named in its row.

use std::collections::{BTreeMap, BTreeSet};

use ro_content::{Nation, SpawnerClass};
use ro_import::seed::DEVELOPMENT_ZONES;
use ro_util::{NpcId, ZoneId};

use super::{content, grids};

/// A prepared zone: its number, its default level, the spawn points of its level (docs/phase-5/maps.md section 3,
/// "plain" + "other"), and how many of them spawn at boot.
struct Prepared {
    zone: i32,
    level: &'static str,
    points: usize,
    spawnable: usize,
}

const fn prepared(zone: i32, level: &'static str, points: usize, spawnable: usize) -> Prepared {
    Prepared {
        zone,
        level,
        points,
        spawnable,
    }
}

/// Packages 3 (dungeons), 4 (arenas) and 6 (provisional numbers), in zone order.
const PREPARED: [Prepared; 16] = [
    prepared(-2, "/Game/Maps/Deathmatch/MAP/L_MageTournement", 8, 0),
    // Phase 11 BATCH21-M (content 1040): its 42 placed guard towers stand with the level; in the event's room a player
    // with a side is no tower's target (`ro_game::ai::tower`), the event's own crystal and team towers stay its own.
    prepared(-1, "/Game/Maps/BloodValley/L_BloodValley", 45, 42),
    // Balrog 21005, the one boss point of the closed zones (content 0311), in its fight's own group since content 0985
    // (only Titan's Arena brings it, F20957), so it spawns nothing by itself. Export v10: the arena's boss point and its
    // five Five Clan crystals (the mode spawns them; the report counts them apart).
    prepared(2500, "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5", 1 + 5, 0),
    prepared(8000, "/Game/Maps/ClanBoss/L_ClanBoss", 1, 0),
    prepared(8500, "/Game/Maps/Svaland/L_Svaland", 39, 0),
    prepared(9000, "/Game/Maps/KalebDungeon/L_KalebDungeon", 38, 0),
    prepared(
        10_000,
        "/Game/Maps/CrystalFortress/L_CrystalFortress",
        15,
        0,
    ),
    prepared(11_000, "/Game/Maps/MountRace/L_MountRace", 0, 0),
    prepared(12_000, "/Game/Maps/Inferno/L_InfernoTemple", 9, 0),
    prepared(13_000, "/Game/Maps/8v8/L_8v8Arena", 1, 0),
    // K316 (content 0550): Land of Despair and Dragon's Lair on their guessed levels
    prepared(15_000, "/Game/Maps/L_SoloDungeon", 33, 0),
    prepared(15_500, "/Game/Maps/ClanDungeon/L_ClanDungeon", 39, 0),
    prepared(16_500, "/Game/Maps/LavaDungeon/L_LavaDungeon", 4, 0),
    prepared(17_000, "/Game/Maps/SwampDungeon/L_SwampDungeon", 83, 0),
    prepared(
        17_500,
        "/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon",
        4,
        0,
    ),
    prepared(18_000, "/Game/Maps/Deathmatch/MAP/L_DeathMatch", 0, 0),
];

/// Every level of the three packages loads with its ground, its landing and its spawns; only field slots and boss
/// points (and Blood Valley's guard towers, content 1040) can spawn, the classes of Phase 7 are loaded and stay off.
#[tokio::test]
async fn every_level_boots_with_ground_and_its_spawns() {
    let (_db, c) = content().await;
    let grids = grids();
    let report = c.spawns.spawnable(&c.npc_stats);
    let mut points = 0;
    let mut spawning = 0;
    for p in &PREPARED {
        let zone = ZoneId(p.zone);
        let level = c
            .zones
            .default_level(zone)
            .unwrap_or_else(|| panic!("zone {}: a default level", p.zone));
        assert_eq!(level.level_path, p.level, "zone {}", p.zone);
        assert!(c.zones.definition(zone).is_some(), "zone {}", p.zone);
        assert!(grids.level(p.level).is_some(), "{}: ground", p.level);
        // its WorldSettings and chat area, which the boot needs (ro-game zone_setup_db builds the served ones)
        assert!(!c.npcs.level_actors(p.level).is_empty(), "{}", p.level);
        let loaded = c.spawns.for_level(p.level);
        assert_eq!(loaded.len(), p.points, "{}: spawn points", p.level);
        let spawnable = report.level(p.level).map_or(0, |l| l.spawnable.len());
        assert_eq!(spawnable, p.spawnable, "{}: spawnable", p.level);
        if let Some(l) = report.level(p.level) {
            assert!(
                l.spawnable.iter().all(|s| matches!(
                    s.class,
                    SpawnerClass::FieldSlot | SpawnerClass::Boss | SpawnerClass::Tower
                )),
                "{}: only field slots, boss points and guard towers spawn",
                p.level
            );
        }
        points += loaded.len();
        spawning += spawnable;
        // a landing for both nations (package 0's rule, content 0319), but the Karus-only team arena
        for nation in [Nation::Karus, Nation::Elmorad] {
            let towns = c.zones.town_points(p.level, nation);
            let hole = p.zone == 2500 && nation == Nation::Elmorad;
            assert_eq!(
                towns.is_empty(),
                hole,
                "zone {} {nation:?}: landing",
                p.zone
            );
        }
    }
    // Balrog has a combat-ready row (content 0311)
    assert!(c.npc_stats.is_combat_ready(NpcId(21_005)));
    // vacuum guard: the points of the sixteen levels, none spawning by itself (the arena's boss waits for its fight,
    // content 0985) but Blood Valley's 42 guard towers (content 1040); export v10 adds the arena's five crystals (the
    // castle war's level is an event level of zone 5000 since K399 (1): `the_castle_war_level_is_an_event_level`)
    assert_eq!((points, spawning), (320 + 5, 42));
}

/// The zones whose entry content 0310 closes: packages 3, 4 and 6 of this branch and the two closed zones of
/// package 2 (Sevenfold, Exile Island); each names the task that opens it. No open zone of the development rows is
/// closed by mistake.
#[tokio::test]
async fn the_closed_zones_are_the_planned_ones() {
    let (_db, c) = content().await;
    let closed: BTreeMap<i32, &str> = c
        .zones
        .closed_zones()
        .map(|z| (z.zone_id.0, z.opened_by.as_str()))
        .collect();
    let mut planned: BTreeSet<i32> = PREPARED.iter().map(|p| p.zone).collect();
    // K349: the Snowball War's own zone (content 0553). K399 (1): -4 stays closed without a level (content 0921).
    planned.extend([-4, -3, 5500, 7500, 18_501]);
    assert_eq!(closed.keys().copied().collect::<BTreeSet<_>>(), planned);
    assert!(closed.values().all(|by| !by.is_empty()));
    assert_eq!(closed[&17_500], "Phase 7 Task 11a");
    assert_eq!(closed[&18_000], "Phase 7 Task 17");
    assert_eq!(closed[&18_501], "Phase 7 Task 17");
    for open in [1000, 2000, 3000, 4000, 6000, 7000, 19_000] {
        assert!(!c.zones.is_entry_closed(ZoneId(open)), "{open}");
    }
    assert_eq!(closed.len(), 21);
}

/// Package 6: a provisional number has its zone row and level, but no development row serves it (the database and
/// the boot refuse one: `ro-server::network`, `ro-game::channels`).
#[tokio::test]
async fn a_provisional_zone_is_prepared_and_never_served() {
    let (_db, c) = content().await;
    let provisional: Vec<i32> = PREPARED
        .iter()
        .map(|p| p.zone)
        .filter(|&z| ZoneId(z).is_provisional())
        .collect();
    // -5, Dragon's Lair's provisional number, keeps its row but no level since K316 (content 0550); -4 since K399 (1)
    // (content 0921: its level is an event level of zone 5000)
    assert_eq!(provisional, [-2, -1]);
    assert!(
        c.zones.default_level(ZoneId(-4)).is_none(),
        "-4 has no level"
    );
    for zone in &provisional {
        assert!(c.zones.default_level(ZoneId(*zone)).is_some(), "{zone}");
    }
    assert!(
        DEVELOPMENT_ZONES
            .iter()
            .all(|z| !ZoneId(z.zone_id).is_provisional())
    );
    // vacuum guard: the closed zones of packages 3 and 4 are served in development
    let served: BTreeSet<i32> = DEVELOPMENT_ZONES.iter().map(|z| z.zone_id).collect();
    let closed_served = PREPARED
        .iter()
        .filter(|p| p.zone > 0 && served.contains(&p.zone))
        .count();
    assert_eq!(closed_served, 14);
}

/// K399 (1), content 0921: the castle war's level is an event level of zone 5000, not its default (Narungard stays), with
/// its crystal and four doors (export v9: placed pawns the report counts apart) and a landing for both nations.
#[tokio::test]
async fn the_castle_war_level_is_an_event_level_of_narungard_zone() {
    const CASTLE: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";
    let (_db, c) = content().await;
    let zone = ZoneId(5000);
    assert_eq!(
        c.zones
            .default_level(zone)
            .map(|level| level.level_path.as_str()),
        Some("/Game/Maps/Narungard/L_Narungard"),
        "Narungard stays the default"
    );
    let castle = c
        .zones
        .levels(zone)
        .find(|level| level.level_path == CASTLE)
        .expect("the castle war's level in zone 5000");
    assert!(!castle.is_default);
    assert_eq!(castle.level_selection, ro_content::LevelSelection::Event);
    assert_eq!(
        c.spawns.for_level(CASTLE).len(),
        5,
        "the crystal and four doors"
    );
    for nation in [Nation::Karus, Nation::Elmorad] {
        assert!(
            !c.zones.town_points(CASTLE, nation).is_empty(),
            "{nation:?}: landing"
        );
    }
}
