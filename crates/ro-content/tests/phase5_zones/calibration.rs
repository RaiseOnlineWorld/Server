//! K400: no monster a served zone spawns is left without drops or with too little health or attack. On the real
//! snapshot of the served build, with the migrations and the drop copy (`ro-import copy-drops`): every spawnable
//! monster with a client drop list has a slot that can fire, unless the client never drops a box for it (family 180,
//! 181, 252) or its box mode says no drops; its HP and attack stand at least at the floor of the calibration
//! (`data/official-values/calibration/floors.csv`, written by `tools/monster-calibration`) unless a recording or a
//! decision gave the value; and a database copied before the calibration holds, once its migrations ran, the chances
//! of a fresh copy.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use ro_content::{BoxMode, SpawnerClass, ValueStatus};
use ro_import::drops::{CopyOptions, run_drop_copy};
use ro_util::NpcId;
use sqlx::{AssertSqlSafe, PgPool};

use super::{content, repository_root};
use crate::monsters::served_levels;

/// Families the client never drops a box for (`npc_stat.md`, `family_type`; monster death 0x1457A0400).
const NO_BOX_FAMILIES: [i32; 3] = [180, 181, 252];
/// Spawnable monsters the client gives no drop list at all (no `RATE_INFO_MONSTER` row in build 2026-12-23): nothing
/// can drop and no list is made up (`docs/phase-9/monster-calibration.md`).
const WITHOUT_LIST: [i32; 2] = [70036, 84008];

/// One row of `floors.csv`: (level, HP floor, attack floor), or the reason the monster has none.
type Floor = Result<(i32, i32, i32), String>;

fn floors() -> BTreeMap<i32, Floor> {
    let path = repository_root().join("data/official-values/calibration/floors.csv");
    let text = fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("npc_id,level,family,maximum_health_floor,damage_floor,exempt")
    );
    lines
        .map(|line| {
            let cells: Vec<&str> = line.splitn(6, ',').collect();
            let floor = if cells[5].is_empty() {
                Ok((
                    cells[1].parse().unwrap(),
                    cells[3].parse().unwrap(),
                    cells[4].parse().unwrap(),
                ))
            } else {
                Err(cells[5].trim_matches('"').to_owned())
            };
            (cells[0].parse().unwrap(), floor)
        })
        .collect()
}

async fn ids(pool: &PgPool, sql: &str) -> BTreeSet<i32> {
    sqlx::query_scalar::<_, i32>(AssertSqlSafe(sql.to_owned()))
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .collect()
}

/// (npc, column) of the HP and attack values a recording or a decision gave (they win over any floor).
async fn measured(pool: &PgPool) -> BTreeSet<(i32, String)> {
    sqlx::query_as::<_, (i32, String, String, String)>(
        "SELECT npc_id, column_name, value_status, value_basis FROM content.npc_stat_value_status \
         WHERE column_name IN ('maximum_health', 'damage')",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .filter(|(_, _, status, basis)| {
        ValueStatus::parse(status) != Some(ValueStatus::Guessed)
            || basis.starts_with("K238 ")
            || basis.starts_with("decided:")
    })
    .map(|(npc, column, _, _)| (npc, column))
    .collect()
}

/// md5 of every drop slot, so two databases can be compared.
async fn slots_digest(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "SELECT md5(string_agg(concat_ws(' ', drop_table_id, slot_number, drop_rate, verified_on), '|' \
         ORDER BY drop_table_id, slot_number)) FROM content.monster_drop_slot",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The (table, slot, old chance) rows of a calibration migration's chance list.
fn calibration_rows(sql: &str) -> Vec<(i32, i32, i32)> {
    let Some((_, list)) = sql.split_once("INSERT INTO calibrated_chance VALUES\n") else {
        return Vec::new();
    };
    let list = list.split_once(";\n").unwrap().0;
    list.lines()
        .map(|line| {
            let cells: Vec<&str> = line
                .trim()
                .trim_end_matches(',')
                .trim_matches(|c| c == '(' || c == ')')
                .split(", ")
                .collect();
            (
                cells[0].parse().unwrap(),
                cells[1].parse().unwrap(),
                cells[5].parse().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn every_spawnable_monster_drops_and_fights_at_least_at_its_floor() {
    let (db, c) = content().await;
    let pool = db.pool();
    let report = run_drop_copy(pool, &CopyOptions { overwrite: false })
        .await
        .unwrap();
    assert!(report.matches(), "a fresh copy writes every row");

    let mut spawnable = BTreeSet::new();
    for level in served_levels(&c) {
        for point in c.spawns.for_level(&level).iter().filter(|p| {
            matches!(p.class, SpawnerClass::FieldSlot | SpawnerClass::Boss)
                && p.group.is_level_group
        }) {
            for entry in &point.entries {
                if c.npc_stats.is_combat_ready(entry.npc) {
                    spawnable.insert(entry.npc.0);
                }
            }
        }
    }
    // vacuum guard: the kill targets alone are more than 100 (`monsters::every_kill_target_of_a_served_zone_has_stats`)
    assert!(spawnable.len() > 150, "{}", spawnable.len());

    let listed = ids(pool, "SELECT npc_id FROM content.monster_drop_table").await;
    let dropping = ids(
        pool,
        "SELECT DISTINCT drop_table_id FROM content.monster_drop_slot WHERE drop_rate > 0",
    )
    .await;
    let floors = floors();
    let measured = measured(pool).await;
    let (mut without_list, mut silent, mut weak, mut no_floor) =
        (BTreeSet::new(), Vec::new(), Vec::new(), Vec::new());
    let mut checked = 0;
    for &npc in &spawnable {
        let s = c.npc_stats.get(NpcId(npc)).unwrap();
        let family = s.family_type.map_or(0, |f| f.value);
        let no_box = NO_BOX_FAMILIES.contains(&family)
            || s.box_mode.is_some_and(|m| m.value == BoxMode::NoDrops);
        if no_box {
            // the client drops no box for it: nothing to check
        } else if !listed.contains(&npc) {
            without_list.insert(npc);
        } else if !dropping.contains(&npc) {
            silent.push(npc);
        }
        match floors.get(&npc) {
            None => no_floor.push(npc),
            Some(Err(_)) => {}
            Some(Ok((level, health, attack))) => {
                assert_eq!(
                    s.level.unwrap().value,
                    *level,
                    "{npc}: floors.csv is stale (run tools/monster-calibration/calibrate.py)"
                );
                for (column, value, floor) in [
                    ("maximum_health", s.maximum_health.unwrap().value, *health),
                    ("damage", s.damage.unwrap().value, *attack),
                ] {
                    checked += 1;
                    if value < floor && !measured.contains(&(npc, column.to_owned())) {
                        weak.push(format!("{npc} {column} {value} < {floor}"));
                    }
                }
            }
        }
    }
    assert_eq!(
        silent,
        Vec::<i32>::new(),
        "spawnable monsters without a drop"
    );
    assert_eq!(
        without_list,
        BTreeSet::from(WITHOUT_LIST),
        "spawnable monsters without a list"
    );
    assert_eq!(
        no_floor,
        Vec::<i32>::new(),
        "spawnable monsters without a floor row"
    );
    assert_eq!(
        weak,
        Vec::<String>::new(),
        "guessed values under their floor"
    );
    assert!(checked > 300, "vacuum guard: {checked}");

    // A database copied before the calibration (each slot of the first calibration's list at its old chance) holds,
    // once the calibration migrations ran in order, the chances of the fresh copy.
    let fresh = slots_digest(pool).await;
    let folder = repository_root().join("migrations/content");
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with("_monster_calibration.sql"))
        .collect();
    names.sort_unstable();
    let texts: Vec<String> = names
        .iter()
        .map(|name| fs::read_to_string(folder.join(name)).unwrap())
        .collect();
    let first = calibration_rows(&texts[0]);
    assert!(first.len() > 1000, "vacuum guard: {}", first.len());
    let reset: String = first
        .iter()
        .map(|(table, slot, old)| {
            format!(
                "UPDATE content.monster_drop_slot SET drop_rate = {old}, verified_on = NULL \
                 WHERE drop_table_id = {table} AND slot_number = {slot};\n"
            )
        })
        .collect();
    sqlx::raw_sql(AssertSqlSafe(reset))
        .execute(pool)
        .await
        .unwrap();
    assert_ne!(slots_digest(pool).await, fresh, "vacuum guard");
    for text in &texts {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(AssertSqlSafe(text.clone()))
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    assert_eq!(slots_digest(pool).await, fresh);
}
