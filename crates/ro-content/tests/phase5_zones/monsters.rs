//! The monsters of the served zones (Phase 5 Task 6; K161's fill rule, K219): every spawn slot and every
//! kill target there has a combat-ready row, Death Valley spawns, and the rows of content 0111 follow the
//! rule of `docs/data/tables/npc_stat.md` section 7, recomputed here.

use std::collections::{BTreeMap, BTreeSet};

use ro_content::{Content, NpcStat, SpawnerClass, ValueStatus};
use ro_import::seed::DEVELOPMENT_ZONES;
use ro_util::{NpcId, ZoneId};
use sqlx::PgPool;

use super::{HADDAR_LEVEL, HAGARD_LEVEL, content};

const DEATH_VALLEY_LEVEL: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
/// The monsters of the ten boss points of `L_ClanDungeon`, Dragon's Lair's guessed level (K316, content 0550): Scared
/// Rae 90027 and 90028, placed for zone 9000 with `IsLoadDB` false. No monster of a dungeon has a row yet, so
/// they do not spawn.
const CLAN_DUNGEON_BOSSES: [i32; 2] = [90027, 90028];
/// The boss points of `L_ClanDungeon` (the level export).
const CLAN_DUNGEON_BOSS_POINTS: usize = 10;

/// The levels the development rows serve.
pub(crate) fn served_levels(c: &Content) -> BTreeSet<String> {
    DEVELOPMENT_ZONES
        .iter()
        .map(|z| {
            c.zones
                .default_level(ZoneId(z.zone_id))
                .unwrap()
                .level_path
                .clone()
        })
        .collect()
}

/// The lowest `MinLevel` of the kill quests of each monster (every one of the six target columns).
async fn kill_targets(pool: &PgPool) -> BTreeMap<i32, i32> {
    sqlx::query_as::<_, (i32, i32)>(
        "SELECT v.npc_id, min(q.minimum_level) FROM content.quest_kill_task t \
         JOIN content.quest q USING (quest_id), \
         LATERAL (VALUES (character_to_kill_id), (secondary_alternative_character_to_kill_id), \
           (tertiary_alternative_character_to_kill_id), (quaternary_alternative_character_to_kill_id), \
           (fifth_alternate_character_to_kill_id), (sixth_alternate_character_to_kill_id)) v (npc_id) \
         WHERE v.npc_id > 0 GROUP BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .collect()
}

#[tokio::test]
async fn every_kill_target_of_a_served_zone_has_stats() {
    let (db, c) = content().await;
    let targets = kill_targets(db.pool()).await;
    let mut slots = 0;
    let mut wanted = BTreeSet::new();
    let mut missing = BTreeSet::new();
    let levels = served_levels(&c);
    // K316 serves L_ClanDungeon for Dragon's Lair 15500; Land of Despair 15000 took L_SoloDungeon over from 16000.
    // K349 serves L_SnowBall as the default level of the Snowball War's own zone 18501 (content 0553).
    assert_eq!(levels.len(), 9 + 2 + 15, "the served levels: {levels:?}");
    for level in &levels {
        let points = c.spawns.for_level(level);
        for point in points.iter().filter(|p| {
            matches!(p.class, SpawnerClass::FieldSlot | SpawnerClass::Boss)
                && p.group.is_level_group
        }) {
            slots += 1;
            for entry in &point.entries {
                if targets.contains_key(&entry.npc.0) {
                    wanted.insert(entry.npc.0);
                }
                let ready = c.npc_stats.get(entry.npc).is_some_and(|s| {
                    s.is_combat_ready() && s.attack_delay.is_some_and(|d| d.value.0 >= 1.0)
                });
                if !ready || c.ai.get(entry.npc).is_none() {
                    missing.insert(entry.npc.0);
                }
            }
        }
    }
    // Build 2026-12-17 brings three monsters into these levels: 62002 Snowman and 62006 Chestmunch in Dorion,
    // 70037 Hexcaller in both castles; they need their rows too. Narungard's boss point stands in the group of its
    // 23:00 event since K331 (content 0552, the seed's `SEASONS`), with Ayaz Ata 62018 for the level's Santa Claus.
    assert_eq!(
        missing,
        BTreeSet::from(CLAN_DUNGEON_BOSSES),
        "no complete row"
    );
    // vacuum guard: the field slots and bosses of the seven default levels of build 2026-12-17: Dorion
    // 353 + 2, the renewed Lunaskar 176 + 2 and Protean 189 + 2, Death Valley 92 + 15, the renewed Haddar
    // and Hagard 131 each, Narun Tower 61 (1154); Arden Valley 7, Sevenfold's 47 field slots
    // (content 0304; Exile Island has none), counted in build 2026-12-04 (their levels did not change their slots in
    // 2026-12-17, docs/tools/level-data-17.0.0.md); and kill targets of each. The one boss point of the closed
    // dungeons and arenas (Balrog 21005 in L_ClanBoss_5v5, content 0311) stands in its fight's own group since
    // content 0985 (F20957: it appears 5 to 7 minutes after the map opens): only Titan's Arena brings it. Dorion's 30
    // slots of the Snowmen and the Chestmunch (15 each) stand in the New Year's own group `L_Dorion/christmas`,
    // not in the level's group: only the event brings them (Phase 7, content 0542, the seed's `SEASONS`); so does
    // Narungard's one boss point (K331, content 0552). Build 2026-12-23 (17.0.1) adds 14 field slots to the renewed
    // Lunaskar, 176 to 190: `Chicken` to `Chicken14` (`BP_SpawnerSlot_C` of `L_LunaskarKingdomNew` in the level
    // export of `data/builds/2026-12-23`).
    assert_eq!(slots, 1154 + 14 - 30 + 7 + 47 + CLAN_DUNGEON_BOSS_POINTS);
    assert!(wanted.len() > 100, "{}", wanted.len());
    for npc in [52001, 40001, 60004, 70001, 70036] {
        assert!(wanted.contains(&npc), "{npc}");
    }
}

#[tokio::test]
async fn death_valley_spawns_are_enabled() {
    let (_db, c) = content().await;
    let report = c.spawns.spawnable(&c.npc_stats);
    let level = report.level(DEATH_VALLEY_LEVEL).unwrap();
    let of = |class| level.spawnable.iter().filter(|p| p.class == class).count();
    assert_eq!(of(SpawnerClass::FieldSlot), 92);
    assert_eq!(of(SpawnerClass::Boss), 15);
    // K415 (10), content 1032: the monument 65001 and the portals 65014 to 65016 stand with their level.
    assert_eq!(of(SpawnerClass::Monument), 1);
    assert_eq!(of(SpawnerClass::Portal), 3);
    // Phase 11 BATCH21-M, content 1040: the 44 guard towers stand with their level, each a guard of its nation.
    assert_eq!(of(SpawnerClass::Tower), 44);
    let guards: Vec<_> = level
        .spawnable
        .iter()
        .filter(|p| p.class == SpawnerClass::Tower)
        .filter_map(|p| c.spawns.guard_tower_of(&p.id))
        .collect();
    assert_eq!(guards.len(), 44, "every tower guards");
    let karus = guards
        .iter()
        .filter(|g| g.nation == ro_content::Nation::Karus)
        .count();
    assert_eq!((karus, guards.len() - karus), (26, 18));
    assert!(guards.iter().all(|g| g.target_area_radius_cm > 2000.0));
    assert_eq!(level.spawnable.len(), 155, "nothing else spawns");
}

/// The 54 monsters of content 0111.
const ROWS: [i32; 54] = [
    20112, 20113, 30001, 30003, 30004, 30005, 30006, 30008, 30009, 30011, 30012, 30013, 30014,
    30015, 30016, 30017, 30018, 30019, 30021, 30022, 55003, 55004, 70001, 70004, 70005, 70006,
    70007, 70008, 70009, 70010, 70011, 70012, 70013, 70014, 70015, 70016, 70017, 70018, 70019,
    70020, 70021, 70022, 70023, 70024, 70025, 70026, 70027, 70029, 70030, 70031, 70032, 70034,
    70036, 84101,
];
/// Level, maximum HP and MP of the monsters seen in the official session of 2026-12-12.
const OBSERVED: [(i32, i32, i32, i32); 5] = [
    (70001, 72, 54_400, 5492),
    (70009, 68, 37_900, 641),
    (70011, 65, 13_870, 5492),
    (70020, 61, 21_200, 5491),
    (70021, 70, 51_820, 5491),
];
/// Attack term and defence of the monsters with recorded hits: the middle of their own fit. 70009's are
/// replaced since by the measured values of a generated migration (`official()`).
const FITTED: [(i32, i32, i32); 2] = [(70009, 2579, 371), (70021, 4374, 834)];

/// The values the generated migrations (content 9001 on; `data/official-values/monster-values.csv`)
/// wrote over the rows: K244 (3)'s attack and defence of a monster nobody measured, and the measured ones
/// (K238, K268). `(npc, column) -> value`.
pub(crate) fn official() -> BTreeMap<(i32, String), i32> {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/official-values/monster-values.csv"
    );
    let text = std::fs::read_to_string(file).unwrap();
    let written: BTreeMap<(i32, String), i32> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut cells = line.splitn(5, ',');
            let (npc, column, value, status) =
                (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
            ["observed", "guessed"].contains(&status).then(|| {
                let value: f64 = value.parse().unwrap();
                #[allow(clippy::cast_possible_truncation, reason = "whole numbers in the file")]
                let value = value as i32;
                ((npc.parse().unwrap(), column.to_owned()), value)
            })
        })
        .collect();
    // vacuum guard
    assert!(written.len() > 100, "{}", written.len());
    written
}
/// The level, HP and MP cells of `data/official-values/monster-values.csv` that a recording observed (K238, K357).
fn observed_cells() -> BTreeSet<(i32, String)> {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/official-values/monster-values.csv"
    );
    std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut cells = line.splitn(5, ',');
            let (npc, column, _value, status) =
                (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
            (status == "observed" && ["level", "maximum_health", "maximum_mana"].contains(&column))
                .then(|| (npc.parse().unwrap(), column.to_owned()))
        })
        .collect()
}

/// Rule r1a: monsters without a kill quest, the lowest r1 level of their map. Client build 2026-12-17 gives
/// 70034 a kill quest of level 60 (`Haddar/Repeatable/RepeatableUD`): rule r1, the same 64 (content 0332).
const NO_QUEST: [(i32, i32); 3] = [(55003, 64), (55004, 64), (84101, 64)];

#[allow(clippy::cast_possible_truncation, reason = "the rules truncate")]
fn whole(value: f64) -> i32 {
    value.trunc() as i32
}

fn level_curve(level: i32, factor: f64, power: f64) -> i32 {
    whole((factor.exp() * f64::from(level).powf(power)).round()).max(1)
}

fn observed_count(s: &NpcStat) -> usize {
    [
        s.level.unwrap().status,
        s.maximum_health.unwrap().status,
        s.maximum_mana.unwrap().status,
        s.box_drop_type.unwrap().status,
    ]
    .into_iter()
    .filter(|status| *status == ValueStatus::Observed)
    .count()
}

#[tokio::test]
async fn the_new_rows_follow_the_fill_rule() {
    let (db, c) = content().await;
    let targets = kill_targets(db.pool()).await;
    let official = official();
    let written = |id: i32, column: &str| official.get(&(id, column.to_owned())).copied();
    let recorded = observed_cells();
    let mut by_generator = 0;
    let mut observed = 0;
    for id in ROWS {
        let s = c
            .npc_stats
            .get(NpcId(id))
            .unwrap_or_else(|| panic!("{id}: no row"));
        let seen = OBSERVED.iter().find(|r| r.0 == id);
        let level = seen.map_or_else(
            || match NO_QUEST.iter().find(|r| r.0 == id) {
                Some(r) => {
                    assert!(!targets.contains_key(&id), "{id} has a kill quest");
                    r.1
                }
                None => targets[&id] + 4,
            },
            |r| r.1,
        );
        let l = f64::from(level);
        let hp = seen.map_or_else(
            || whole((3.604_824_372_483_748_5 + 0.095_679_528_110_083_64 * l).exp()),
            |r| r.2,
        );
        let mp = seen.map_or_else(
            || whole((5.936_645_397_595_47 + 0.039_707_730_391_456_114 * l).exp()),
            |r| r.3,
        );
        let fit = FITTED.iter().find(|r| r.0 == id);
        let damage = fit.map_or_else(|| whole(f64::from(hp) * 1806.0 / 16_480.0), |r| r.1);
        let defense = fit.map_or_else(|| level * 272 / 49, |r| r.2);
        // the generated migrations' value wins: K244 (3) for a rule value, a measurement for 70009
        let damage = written(id, "damage").unwrap_or(damage);
        let defense = written(id, "defense").unwrap_or(defense);
        by_generator += usize::from(written(id, "damage").is_some());
        // a recording's level, HP and MP (K238, K357) or a family estimate of the HP (K355) stand in front of the
        // rule; the values the rule derives from the level and the HP (money, experience, rates) keep the rule's
        let stored = |column: &str, rule: i32| written(id, column).unwrap_or(rule);
        assert_eq!(
            s.level.unwrap().value,
            stored("level", level),
            "{id}: level"
        );
        assert_eq!(
            s.maximum_health.unwrap().value,
            stored("maximum_health", hp),
            "{id}: HP"
        );
        assert_eq!(
            s.maximum_mana.unwrap().value,
            stored("maximum_mana", mp),
            "{id}: MP"
        );
        assert_eq!(s.damage.unwrap().value, damage, "{id}: damage");
        assert_eq!(s.defense.unwrap().value, defense, "{id}: defence");
        let r = &s.resistances;
        for (column, v) in [
            ("fire_resistance", r.fire),
            ("cold_resistance", r.cold),
            ("lightning_resistance", r.lightning),
            ("magic_resistance", r.magic),
            ("disease_resistance", r.disease),
            ("poison_resistance", r.poison),
        ] {
            let wanted = written(id, column).unwrap_or(level * 233 / 60);
            assert_eq!(v.unwrap().value, wanted, "{id}: {column}");
        }
        // K400 (content 9011 on): gold and experience the calibration's where it wrote them; the rules r10 and r9
        // otherwise
        assert_eq!(
            s.money_amount(),
            Some(stored("money", whole(27.55 * l))),
            "{id}: money"
        );
        assert_eq!(
            f64::from(s.experience.unwrap().value),
            written(id, "experience").map_or_else(|| (f64::from(hp) * 0.349).trunc(), f64::from),
            "{id}: experience"
        );
        let rates: (i32, i32) =
            sqlx::query_as("SELECT hit_rate, evade_rate FROM content.npc_stat WHERE npc_id = $1")
                .bind(id)
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(
            rates,
            (
                level_curve(level, -2.842, 1.874),
                level_curve(level, -1.291, 1.652)
            ),
            "{id}: rates"
        );
        // A level-85 player is rewarded in the castle maps, whose two observed monsters have no limit; the
        // other maps keep level + 10.
        let castle = [HADDAR_LEVEL, HAGARD_LEVEL].iter().any(|level| {
            c.spawns
                .for_level(level)
                .iter()
                .any(|p| p.entries.iter().any(|e| e.npc.0 == id))
        });
        for limit in [s.maximum_gold_drop_level, s.maximum_experience_drop_level] {
            let limit = limit.unwrap().value;
            assert!(limit.allows(level + 10), "{id}");
            assert_eq!(limit.allows(level + 11), castle, "{id}");
        }
        // The rows of the 2026-12-26 recording (content 9009) have their level, HP and MP observed.
        let recorded_here = ["level", "maximum_health", "maximum_mana"]
            .iter()
            .filter(|column| recorded.contains(&(id, (**column).to_owned())))
            .count();
        assert_eq!(
            observed_count(s),
            if seen.is_some() { 4 } else { recorded_here },
            "{id}"
        );
        observed += observed_count(s);
    }
    // the 20 of the five observed rows, and the level, HP and MP of 22 rows of the 2026-12-26 recording
    assert_eq!(observed, 20 + 22 * 3);
    // the generated migrations (K244 (3), K355, since content 9010 the K400 calibration) gave the attack of every
    // row but 70021's own fit (70009's is measured)
    assert_eq!(by_generator, 53);
    // every value has its status row with a basis, and only the recorded ones are observed (R-PROTO-10)
    let (rows, seen): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE value_status = 'observed') \
         FROM content.npc_stat_value_status WHERE npc_id = ANY($1) AND value_basis <> ''",
    )
    .bind(ROWS.to_vec())
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!((rows, seen), (54 * 31, 20 + 22 * 3));
}
