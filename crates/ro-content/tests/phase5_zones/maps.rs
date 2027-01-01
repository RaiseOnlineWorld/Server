//! Task 5b, packages 0 to 2 of `docs/phase-5/maps.md` (K219 (2); content 0300 to 0304): the landing rule, Narungard
//! 5000 and Arden Valley 3500 as open zones, Exile Island 5500 and Sevenfold 7500 prepared and closed. Per level: the
//! zone row and its default level, ground, the landing of both nations and ground under it, the gates, the spawns
//! and the placed NPCs; Sevenfold's 8 new monster rows recomputed from the rule.

use std::collections::BTreeSet;

use ro_content::event::SpawnAction;
use ro_content::{Nation, NpcStat, SpawnerClass, ValueStatus};
use ro_import::seed::DEVELOPMENT_ZONES;
use ro_util::{Gold, NpcId, ZoneId};

use super::{DISK_STEPS, DORION_LEVEL, content, grids, ways};

const NARUNGARD: ZoneId = ZoneId(5000);
const ARDEN_VALLEY: ZoneId = ZoneId(3500);
const EXILE_ISLAND: ZoneId = ZoneId(5500);
const SEVENFOLD: ZoneId = ZoneId(7500);
const NARUNGARD_LEVEL: &str = "/Game/Maps/Narungard/L_Narungard";
const ARDEN_VALLEY_LEVEL: &str = "/Game/Maps/ArdenValley/L_ArdenValley";
const EXILE_ISLAND_LEVEL: &str = "/Game/Maps/JailIsland/L_JailIsland";
const SEVENFOLD_LEVEL: &str = "/Game/Maps/SevenFold/L_SevenFold";
const CASTLE_WAR_LEVEL: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";
const DEATH_VALLEY_LEVEL: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
const TITANS_ARENA_LEVEL: &str = "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5";

/// The four zones of the packages: zone, its level, the `LevelNumber` of its landing (content 0300), whether its
/// entry is closed (content 0310; served all the same, K271 (2)).
const PACKAGES: [(ZoneId, &str, i32, bool); 4] = [
    (NARUNGARD, NARUNGARD_LEVEL, 5000, false),
    (ARDEN_VALLEY, ARDEN_VALLEY_LEVEL, 21, false),
    (EXILE_ISLAND, EXILE_ISLAND_LEVEL, 21, true),
    (SEVENFOLD, SEVENFOLD_LEVEL, 21, true),
];

/// The zones the development rows serve.
fn served() -> BTreeSet<ZoneId> {
    DEVELOPMENT_ZONES
        .iter()
        .map(|z| ZoneId(z.zone_id))
        .collect()
}

#[tokio::test]
async fn every_package_zone_has_its_level_as_default() {
    let (_db, c) = content().await;
    for (zone, level, landing, _) in PACKAGES {
        let row = c.zones.default_level(zone).expect("a default level");
        assert_eq!(row.level_path, level, "{zone:?}");
        // K399 (1): an event level a room loads (the castle war's of zone 5000) stands beside it.
        let others = c
            .zones
            .levels(zone)
            .filter(|level| level.level_selection != ro_content::LevelSelection::Event)
            .count();
        assert_eq!(others, 1, "{zone:?}: its only level");
        assert_eq!(row.landing_number(), landing, "{zone:?}");
        // the column is set only where the points carry another zone's number
        assert_eq!(
            row.landing_level_number.is_none(),
            landing == zone.0,
            "{zone:?}"
        );
    }
}

#[tokio::test]
async fn narungard_is_zone_5000_with_the_levels_of_the_gate_table() {
    let (_db, c) = content().await;
    let zone = c.zones.definition(NARUNGARD).unwrap();
    assert_eq!(zone.zone_name, "Narungard");
    assert_eq!((zone.minimum_level, zone.maximum_level), (1, 85));
    // the level's own rules stand ("Pve,Pvp" in the gate table): the nations fight there
    assert!(zone.is_attack_other_nation);
    assert!(zone.is_player_kill_zone);
    assert_eq!(zone.row_status, ValueStatus::Verified);
}

#[tokio::test]
async fn arden_valley_is_zone_3500_with_the_levels_of_the_gate_table() {
    let (_db, c) = content().await;
    let zone = c.zones.definition(ARDEN_VALLEY).unwrap();
    assert_eq!(zone.zone_name, "Arden Valley");
    assert_eq!((zone.minimum_level, zone.maximum_level), (50, 65));
    assert!(zone.is_attack_other_nation);
}

/// The plan's `narungard_and_arden_valley_are_open`: all four have an endpoint in the development rows (K271 (2))
/// and a landing for each nation; the entry of Exile Island and Sevenfold is closed, only a GM goes in.
#[tokio::test]
async fn narungard_and_arden_valley_are_open() {
    let (_db, c) = content().await;
    let served = served();
    for (zone, level, _, closed) in PACKAGES {
        assert!(served.contains(&zone), "{zone:?}");
        assert_eq!(c.zones.is_entry_closed(zone), closed, "{zone:?}");
        for nation in [Nation::Karus, Nation::Elmorad] {
            let town = c.zones.town_points(level, nation);
            assert_eq!(town.len(), 1, "{level} {nation:?}");
            assert_eq!(town[0].town_nation, nation, "{level}");
            assert!(c.zones.start_point(level, nation).is_some(), "{level}");
        }
    }
}

/// Without the landing rule a zone lands on the points of its own number: Arden Valley, Exile Island and Sevenfold
/// would have none (docs/phase-5/maps.md section 2), and with it Sevenfold's Death Valley copies (6000) stay out.
#[tokio::test]
async fn the_landing_takes_the_points_of_the_landing_number_only() {
    let (_db, c) = content().await;
    let numbers = |level: &str| -> BTreeSet<i32> {
        c.zones
            .start_points(level)
            .iter()
            .map(|p| p.level_number)
            .collect()
    };
    assert_eq!(numbers(ARDEN_VALLEY_LEVEL), BTreeSet::from([21]));
    assert_eq!(numbers(EXILE_ISLAND_LEVEL), BTreeSet::from([21]));
    assert_eq!(numbers(SEVENFOLD_LEVEL), BTreeSet::from([21, 6000]));
    let names = |nation| -> Vec<&str> {
        c.zones
            .town_points(SEVENFOLD_LEVEL, nation)
            .into_iter()
            .map(|p| p.actor_name.as_str())
            .collect()
    };
    assert_eq!(names(Nation::Karus), ["PlayerTown6_1"]);
    assert_eq!(names(Nation::Elmorad), ["PlayerTown5_0"]);
    assert_eq!(
        c.zones.start_points(SEVENFOLD_LEVEL).len(),
        6,
        "vacuum guard"
    );
}

/// RE A7 (live and level export, build 2026-12-23; `docs/phase-11/re-p11-a7-sevenfold-slots-live.md` on phase-4-item):
/// Sevenfold's monster slots are its 47 `BP_SpawnerSlot_C`, each one body of one monster (`Count` 1), respawning after
/// a fixed `RegTime` and staying `DisappearTime` dead, in a slot of 200 uu (`Radius` = the `SlotRadius` sphere, the
/// area the contested-slot rule counts, WP-5.7). The seven monsters 84001-84007 stand on 46 slots (35 s, 6 s;
/// Lightwarden 84007 60 s dead); the 47th holds DarKhan 84008 (10800 s).
#[tokio::test]
async fn sevenfolds_slots_are_the_seven_monsters_of_re_a7_in_spheres_of_200() {
    let (_db, c) = content().await;
    let slots: Vec<_> = c
        .spawns
        .for_level(SEVENFOLD_LEVEL)
        .iter()
        .filter(|p| p.class == SpawnerClass::FieldSlot)
        .collect();
    // vacuum guard (R-TEST-3)
    assert_eq!(slots.len(), 47);
    let mut per_monster = std::collections::BTreeMap::new();
    for slot in &slots {
        assert_eq!(slot.radius_cm.to_bits(), 200.0_f32.to_bits(), "{}", slot.id);
        assert!(slot.is_enabled && slot.is_map_npc, "{}", slot.id);
        let [entry] = slot.entries.as_slice() else {
            panic!("{}: {:?}", slot.id, slot.entries);
        };
        assert_eq!(entry.count, 1, "{}", slot.id);
        let (respawn_ms, corpse_ms) = match entry.npc.0 {
            84_001..=84_006 => (35_000, 6_000),
            84_007 => (35_000, 60_000),
            84_008 => (10_800_000, 6_000),
            other => panic!("{}: monster {other}", slot.id),
        };
        assert_eq!(
            entry.delay_bounds_ms(),
            (respawn_ms, respawn_ms),
            "{}",
            slot.id
        );
        assert_eq!(entry.corpse_ms, corpse_ms, "{}", slot.id);
        *per_monster.entry(entry.npc.0).or_insert(0_u32) += 1;
    }
    assert_eq!(
        per_monster.into_iter().collect::<Vec<_>>(),
        [
            (84_001, 6),
            (84_002, 7),
            (84_003, 7),
            (84_004, 10),
            (84_005, 5),
            (84_006, 5),
            (84_007, 6),
            (84_008, 1),
        ]
    );
}

/// The level of each package: ground, the spawns that stand there today (field slots with complete rows; the guard
/// towers since Phase 11 BATCH21-M gave NPC 100000 its row, content 1040: 26 in Arden Valley, 37 in Sevenfold; Arden
/// Valley's monument is off, since a monument stands only in the Death Valley zone, K423 (4); the seasonal Santa Claus
/// has no row), and the placed NPCs.
#[tokio::test]
async fn every_package_level_boots_with_ground_and_its_spawns() {
    let (_db, c) = content().await;
    let grids = grids();
    let report = c.spawns.spawnable(&c.npc_stats);
    // level, spawnable field slots, their bodies, placed NPCs
    for (level, slots, bodies, npcs) in [
        (NARUNGARD_LEVEL, 0, 0, 10),
        (ARDEN_VALLEY_LEVEL, 7 + 26, 33 + 26, 6),
        (EXILE_ISLAND_LEVEL, 0, 0, 2),
        (SEVENFOLD_LEVEL, 47 + 37, 47 + 37, 11),
    ] {
        assert!(grids.level(level).is_some(), "{level}: ground");
        let spawnable = report
            .level(level)
            .map_or(&[][..], |r| r.spawnable.as_slice());
        assert_eq!(spawnable.len(), slots, "{level}");
        assert!(
            spawnable
                .iter()
                .all(|p| matches!(p.class, SpawnerClass::FieldSlot | SpawnerClass::Tower))
        );
        let count: u32 = spawnable
            .iter()
            .flat_map(|p| p.entries.iter().map(|e| u32::from(e.count)))
            .sum();
        assert_eq!(count, bodies, "{level}");
        let placed = c
            .npcs
            .level_actors(level)
            .iter()
            .filter(|a| a.actor_class == "NPC_C")
            .count();
        assert_eq!(placed, npcs, "{level}");
    }
    // the classes are there: Arden Valley's 26 towers and monument, Sevenfold's 37 towers (both standing since BATCH21-M), Narungard's
    // seasonal boss
    let of = |level: &str, class| {
        c.spawns
            .for_level(level)
            .iter()
            .filter(|p| p.class == class)
            .count()
    };
    assert_eq!(of(ARDEN_VALLEY_LEVEL, SpawnerClass::Tower), 26);
    // K423 (4): Arden Valley's monument is there, switched off (content 1047, the seed's rule).
    assert_eq!(of(ARDEN_VALLEY_LEVEL, SpawnerClass::Monument), 1);
    let monument_on = c
        .spawns
        .for_level(ARDEN_VALLEY_LEVEL)
        .iter()
        .any(|p| p.class == SpawnerClass::Monument && p.is_enabled);
    assert!(!monument_on, "Arden Valley's monument is off");
    assert_eq!(of(SEVENFOLD_LEVEL, SpawnerClass::Tower), 37);
    assert_eq!(of(NARUNGARD_LEVEL, SpawnerClass::Boss), 1);
    // K390 (3), export v9: the castle war's crystal and four doors, and the Sevenfold monument of Death Valley.
    assert_eq!(of(CASTLE_WAR_LEVEL, SpawnerClass::CastleWarCrystal), 1);
    assert_eq!(of(CASTLE_WAR_LEVEL, SpawnerClass::CastleWarDoor), 4);
    assert_eq!(of(DEATH_VALLEY_LEVEL, SpawnerClass::SevenfoldMonument), 1);
    let npc_of = |level: &str, class| {
        c.spawns
            .for_level(level)
            .iter()
            .filter(|p| p.class == class)
            .flat_map(|p| p.entries.iter().map(|e| e.npc.0))
            .collect::<Vec<i32>>()
    };
    assert_eq!(
        npc_of(CASTLE_WAR_LEVEL, SpawnerClass::CastleWarCrystal),
        [200_002]
    );
    assert_eq!(
        npc_of(DEATH_VALLEY_LEVEL, SpawnerClass::SevenfoldMonument),
        [65_002]
    );
    // Export v10: the five Five Clan crystals of Titan's Arena, NPC 4317 (content 0915).
    assert_eq!(
        npc_of(TITANS_ARENA_LEVEL, SpawnerClass::FiveClanCrystal),
        [4317; 5]
    );
    assert!(
        c.npc_stats.get(NpcId(62005)).is_none(),
        "the level's Santa Claus has no row"
    );
    // K331 (content 0552, the seed's `SEASONS`): the point waits for the 23:00 event in its group, with Ayaz Ata.
    let boss = &c.spawns.for_level(NARUNGARD_LEVEL)[0];
    assert_eq!(boss.group.code, "L_Narungard/santa");
    assert!(!boss.group.is_level_group);
    let npcs: Vec<i32> = boss.entries.iter().map(|e| e.npc.0).collect();
    assert_eq!(npcs, [62018]);
    assert!(
        c.npc_stats
            .get(NpcId(62018))
            .is_some_and(NpcStat::is_combat_ready)
    );
    // K411 (22): Ayaz Ata's `boss_time` event (−26) does not make it Thunderbreath; it keeps the K140 owner. Every group
    // the seeded Thunderbreath event of Death Valley adds does draw its owner.
    assert!(!c.events.is_thunderbreath_group(&boss.group.code));
    let thunderbreath = c
        .events
        .by_code("thunderbreath_time_boss_isle")
        .expect("the Thunderbreath event of Death Valley");
    let added: Vec<&str> = c
        .events
        .spawns(thunderbreath.id)
        .iter()
        .filter(|spawn| spawn.action == SpawnAction::Add)
        .map(|spawn| spawn.spawn_group.as_str())
        .collect();
    assert!(!added.is_empty(), "the event adds its time-boss groups");
    for group in added {
        assert!(c.events.is_thunderbreath_group(group), "{group}");
    }
}

/// A landing keeps the point's height; every spot of the disk needs ground at or below it, or the disk is lifted onto
/// the terrain (`ro_game::teleport::town::TownPoint::of`). In the four levels that is Narungard's `PlayerTown_2` alone
/// (terrain up to 57 cm above it on 407 of its 1961 spots); every spot of every landing has ground.
#[tokio::test]
async fn every_landing_spot_has_ground_and_one_disk_is_lifted() {
    let (_db, c) = content().await;
    let grids = grids();
    let mut buried = Vec::new();
    let mut points = 0;
    let mut spots = 0;
    for (_, level, ..) in PACKAGES {
        let ground = grids.level(level).unwrap();
        for nation in [Nation::Karus, Nation::Elmorad] {
            for p in c.zones.town_points(level, nation) {
                points += 1;
                let (x, y, z) = (
                    f64::from(p.location_cm.x),
                    f64::from(p.location_cm.y),
                    f64::from(p.location_cm.z),
                );
                let own = ground.ground_at(x, y, z).expect("ground at the centre");
                assert!(f64::from(own) <= z, "{}: {own} above {z}", p.actor_name);
                let radius = f64::from(p.random_radius_cm);
                let step = radius / f64::from(DISK_STEPS);
                for i in -DISK_STEPS..=DISK_STEPS {
                    for j in -DISK_STEPS..=DISK_STEPS {
                        let (dx, dy) = (f64::from(i) * step, f64::from(j) * step);
                        if dx.hypot(dy) > radius {
                            continue;
                        }
                        spots += 1;
                        assert!(
                            ground.step_at(x + dx, y + dy, f64::from(own)).is_some(),
                            "{level} {}: no ground at {dx} {dy}",
                            p.actor_name
                        );
                    }
                }
                let top = ground.highest_within(x, y, z, radius).unwrap();
                if f64::from(top) > z {
                    buried.push(p.actor_name.as_str());
                }
            }
        }
    }
    assert_eq!(buried, ["PlayerTown_2"]);
    // vacuum guard: two points in each of the four levels, 1961 spots each
    assert_eq!(points, 8);
    assert_eq!(spots, 8 * 1961);
}

#[tokio::test]
async fn the_dorion_gates_lead_to_narungard() {
    let (_db, c) = content().await;
    let mut found = ways(&c, DORION_LEVEL, NARUNGARD);
    found.sort_by_key(|w| w.0 as u8);
    assert_eq!(
        found,
        [
            (Nation::Karus, 1, 85, Gold(10_000), true),
            (Nation::Elmorad, 1, 85, Gold(10_000), true),
        ]
    );
}

/// Narungard's five gates lead back to Dorion and to the kingdom of their nation, and three of them to Narun Tower.
#[tokio::test]
async fn the_narungard_gates_lead_out() {
    let (_db, c) = content().await;
    let count = |zone: i32| ways(&c, NARUNGARD_LEVEL, ZoneId(zone)).len();
    assert_eq!(c.gates.gates_of_level(NARUNGARD_LEVEL).count(), 5);
    assert_eq!(count(7000), 4);
    assert_eq!(count(19_000), 3);
    let nations = |zone: i32| -> BTreeSet<u8> {
        ways(&c, NARUNGARD_LEVEL, ZoneId(zone))
            .into_iter()
            .map(|w| w.0 as u8)
            .collect()
    };
    assert_eq!(nations(2000), BTreeSet::from([Nation::Karus as u8]));
    assert_eq!(nations(1000), BTreeSet::from([Nation::Elmorad as u8]));
    // every way out lands
    for zone in [1000, 2000, 7000, 19_000] {
        assert!(
            ways(&c, NARUNGARD_LEVEL, ZoneId(zone)).iter().all(|w| w.4),
            "{zone}"
        );
    }
}

/// No gate of any level leads to Arden Valley, Exile Island or Sevenfold (only a GM gets there); Arden Valley's and
/// Sevenfold's own gates lead out to Dorion and the kingdom of their nation; Exile Island has none.
#[tokio::test]
async fn only_a_gm_reaches_arden_valley_exile_island_and_sevenfold() {
    let (db, c) = content().await;
    let levels: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT level_path FROM content.map_gate ORDER BY 1")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert!(levels.len() > 10, "vacuum guard: {}", levels.len());
    for zone in [ARDEN_VALLEY, EXILE_ISLAND, SEVENFOLD] {
        for level in &levels {
            assert!(
                ways(&c, level, zone).is_empty(),
                "{level} leads to {zone:?}"
            );
        }
    }
    for level in [ARDEN_VALLEY_LEVEL, SEVENFOLD_LEVEL] {
        assert_eq!(c.gates.gates_of_level(level).count(), 2, "{level}");
        for (zone, nation) in [
            (7000, None),
            (2000, Some(Nation::Karus)),
            (1000, Some(Nation::Elmorad)),
        ] {
            let out = ways(&c, level, ZoneId(zone));
            assert!(
                !out.is_empty() && out.iter().all(|w| w.4),
                "{level} to {zone}"
            );
            if let Some(nation) = nation {
                assert!(out.iter().all(|w| w.0 == nation), "{level} to {zone}");
            }
        }
    }
    assert_eq!(c.gates.gates_of_level(EXILE_ISLAND_LEVEL).count(), 0);
}

#[allow(clippy::cast_possible_truncation, reason = "the rules truncate")]
fn whole(value: f64) -> i32 {
    value.trunc() as i32
}

/// Sevenfold's 8 monsters (content 0304): level 88 (rule r1z: the lowest MinLevel 84 of the two quests that need
/// the zone, + 4), the K161 rules for HP, MP, resistances, rates, experience and money, K244 (3) for attack and
/// defence, no drop level limit (K242 (5)); every value guessed, with its status row.
#[tokio::test]
async fn the_sevenfold_monsters_follow_the_fill_rule() {
    let (db, c) = content().await;
    const LEVEL: i32 = 88;
    let l = f64::from(LEVEL);
    let hp = whole((3.604_824_372_483_748_5 + 0.095_679_528_110_083_64 * l).exp());
    let mp = whole((5.936_645_397_595_47 + 0.039_707_730_391_456_114 * l).exp());
    let ids: Vec<i32> = (84_001..=84_008).collect();
    let official = crate::monsters::official();
    for &id in &ids {
        let s = c
            .npc_stats
            .get(NpcId(id))
            .unwrap_or_else(|| panic!("{id}: no row"));
        assert!(s.is_combat_ready(), "{id}");
        assert!(c.ai.get(NpcId(id)).is_some(), "{id}: AI row");
        assert_eq!(s.level.unwrap().value, LEVEL, "{id}");
        // The HP, attack and defence of a guessed monster take the calibration of K400 (content 9010 on; before it
        // the family estimate of K355) where one is written; the rule r2 and K244 (3) otherwise.
        let written = |column: &str| official.get(&(id, column.to_owned())).copied();
        // K400 (content 9011 on): MP, gold and experience too; the rules r3, r10 and r9 otherwise
        assert_eq!(
            s.maximum_mana.unwrap().value,
            written("maximum_mana").unwrap_or(mp),
            "{id}"
        );
        assert_eq!(
            s.maximum_health.unwrap().value,
            written("maximum_health").unwrap_or(hp),
            "{id}"
        );
        let damage = written("damage").unwrap_or_else(|| whole(0.227 * l.powf(2.10)));
        let defense = written("defense").unwrap_or_else(|| whole(7.99 * l.powf(0.98)));
        assert_eq!(s.damage.unwrap().value, damage, "{id}");
        assert_eq!(s.defense.unwrap().value, defense, "{id}");
        let r = &s.resistances;
        for v in [r.fire, r.cold, r.lightning, r.magic, r.disease, r.poison] {
            assert_eq!(v.unwrap().value, LEVEL * 233 / 60, "{id}");
        }
        assert_eq!(
            s.money_amount(),
            Some(written("money").unwrap_or_else(|| whole(27.55 * l))),
            "{id}"
        );
        assert_eq!(
            f64::from(s.experience.unwrap().value),
            written("experience").map_or_else(|| (f64::from(hp) * 0.349).trunc(), f64::from),
            "{id}"
        );
        for limit in [s.maximum_gold_drop_level, s.maximum_experience_drop_level] {
            assert!(limit.unwrap().value.allows(LEVEL + 31), "{id}: no limit");
        }
    }
    // 84001 .. 84008 are no kill target: rule r1a would have no level of the map
    let targets: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM content.quest_kill_task WHERE character_to_kill_id BETWEEN 84001 AND 84008 \
         OR secondary_alternative_character_to_kill_id BETWEEN 84001 AND 84008",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(targets, 0);
    let (rows, guessed): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE value_status = 'guessed') \
         FROM content.npc_stat_value_status WHERE npc_id = ANY($1) AND value_basis <> ''",
    )
    .bind(ids.clone())
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!((rows, guessed), (8 * 31, 8 * 31));
}
