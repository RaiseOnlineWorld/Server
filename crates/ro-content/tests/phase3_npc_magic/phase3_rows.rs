//! The approved `npc_stat` rows of the Phase 3 monsters (Task 35, K161 and K162; content migrations
//! 0035 and 0036): one combat-ready row per monster of the served kingdoms and the two parity
//! monsters, every value with its status, Mountain Harpie's fitted values observed, the attack delay
//! of every monster; and Death Valley's monsters (K161, K162; content migration 0037), whose level group
//! content 0111 switched on (K219). The approval table: `.superpowers/sdd/2026-12-11-phase-3-combat/task-35-approval-table.md`;
//! the fill rule: `docs/data/tables/npc_stat.md` §7.

use super::*;

/// The 102 monsters of K161: Dorion 28, Lunaskar and Protean 72, Mountain Harpie 70002 and Cunning
/// Harpie 70003.
pub const PHASE3_MONSTERS: [i32; 102] = [
    20002, 20114, 20115, 20116, 20117, 40001, 40002, 40003, 40004, 40005, 40006, 40007, 40008,
    40009, 40010, 40011, 40012, 40013, 40014, 40015, 40016, 40017, 40018, 40019, 40020, 40021,
    40022, 40023, 40024, 40025, 40026, 40027, 40028, 40029, 40030, 40031, 40032, 40033, 40034,
    40035, 40036, 40037, 40038, 40039, 40040, 40041, 40042, 40043, 40044, 40045, 40046, 40047,
    40048, 40049, 40050, 40051, 40052, 40053, 40054, 40055, 40056, 40057, 40058, 40059, 40060,
    40061, 40064, 52001, 52002, 52003, 52004, 52005, 52006, 52007, 52008, 52009, 52010, 52011,
    52012, 52013, 52014, 52015, 52016, 52017, 52018, 52019, 52020, 52021, 52022, 52023, 55001,
    55002, 55005, 55006, 55007, 55008, 55009, 70002, 70003, 505050, 505051, 505052,
];

/// The 38 Death Valley monsters of the approval table: never observed, stored with all values
/// guessed; their level group `L_IsleOfConquest_Revize/level` is on since content 0111 (K219).
pub const DEATH_VALLEY_MONSTERS: [i32; 38] = [
    20007, 20008, 20101, 20102, 20103, 20104, 20105, 20106, 20109, 20208, 20209, 60004, 60005,
    60006, 60007, 60008, 60009, 60010, 60011, 60012, 60013, 60014, 60015, 60016, 60017, 60018,
    60020, 60023, 60025, 61001, 62001, 62007, 62010, 62011, 62012, 62013, 62015, 70033,
];

/// The 54 monsters of content 0111 (Phase 5 Task 6): their rows are checked in `phase5_zones`.
/// The monsters new in client build 2026-12-17 with a row of their own: Hexcaller 70037 (content 0175).
pub const BUILD_17_MONSTERS: [i32; 1] = [70037];

pub const PHASE5_MONSTERS: [i32; 54] = [
    20112, 20113, 30001, 30003, 30004, 30005, 30006, 30008, 30009, 30011, 30012, 30013, 30014,
    30015, 30016, 30017, 30018, 30019, 30021, 30022, 55003, 55004, 70001, 70004, 70005, 70006,
    70007, 70008, 70009, 70010, 70011, 70012, 70013, 70014, 70015, 70016, 70017, 70018, 70019,
    70020, 70021, 70022, 70023, 70024, 70025, 70026, 70027, 70029, 70030, 70031, 70032, 70034,
    70036, 84101,
];

/// The two Christmas monsters of client 17.0.0 (content 0177, K268): level, HP and MP observed, the rest by the
/// fill rule.
pub const CHRISTMAS_MONSTERS: [i32; 2] = [62002, 62006];

/// The training dummies (K161: level 1, 40 HP, no experience, gold or drops).
const TRAINING_DUMMIES: [i32; 3] = [505050, 505051, 505052];
/// Bandit Mage, Poisonous Rock and Flame Rock: one kill each at level 82 gave nothing (content 0161).
const OWN_LIMIT: [i32; 3] = [40039, 40054, 40057];
/// The two Haddar parity monsters (no drop-level limit).
const HADDAR: [i32; 2] = [70002, 70003];
/// The values K161 and K162 write per monster: level, maximum HP and MP, damage, defense, the two
/// rates, the six resistances, the seven weapon-kind ones and the mage magic resistance,
/// experience, money, box mode, title, family type, rank, the two drop levels, the box drop type
/// (K161, 30) and the attack delay (K162).
const VALUES_PER_ROW: usize = 31;
/// Observed values: K161's 74 (level, maximum HP and MP and box drop type of 17 monsters; Mountain
/// Harpie's defense, poison resistance and money and Cunning Harpie's money; both experiences) and
/// K162's three attack delays, less the two experiences content 0161 calculated anew (K242 (5)), less the three
/// attack delays K362 took from a later measurement (guessed, with its interval).
const OBSERVED: usize = 74 + 3 - 2 - 3;
/// K162: the attack delays observed in the session of 2026-12-12 (ms): Mountain Harpie, Stalker,
/// Bandit Mage; every other Phase 3 monster [`GUESSED_ATTACK_DELAY_MS`], guessed.
const OBSERVED_ATTACK_DELAYS_MS: [(i32, f32); 3] =
    [(70002, 1240.0), (40038, 1170.0), (40039, 1520.0)];
/// K162: the attack delay of every other Phase 3 monster (ms), guessed.
const GUESSED_ATTACK_DELAY_MS: f32 = 1240.0;

/// A value the generated migrations (content 9001 on, K238) put over a hand-written one.
struct Official {
    npc_id: i32,
    column: String,
    /// The value written (a recording's, a decided one, or a guess of the K400 calibration).
    value: f64,
    observed: bool,
    /// The hand-written value it replaced was `observed` too (a decided value, K268: M1's fit of K267),
    /// so it does not add an observed value.
    over_observed: bool,
}

/// The values of `data/official-values/monster-values.csv` that were written. The rows of content
/// 0035 to 0037 hold these instead of the fill rule's; `official_values.rs` compares them one by one.
fn official() -> Vec<Official> {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/official-values/monster-values.csv"
    );
    let text = std::fs::read_to_string(file).unwrap();
    let written: Vec<Official> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut cells = line.splitn(5, ',');
            let (npc, column, value, status) =
                (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
            // The last cell, hand_written_status; the basis before it may hold commas.
            let hand_written = line.rsplit(',').next()?;
            ["observed", "guessed"].contains(&status).then(|| Official {
                npc_id: npc.parse().unwrap(),
                column: column.to_owned(),
                value: value.parse().unwrap(),
                observed: status == "observed",
                over_observed: hand_written == "observed",
            })
        })
        .collect();
    // vacuum guard
    assert!(written.len() > 40, "{}", written.len());
    written
}

/// The value `official` wrote over `column` of `npc`, if any.
fn written(official: &[Official], npc: i32, column: &str) -> Option<f64> {
    official
        .iter()
        .find(|o| o.npc_id == npc && o.column == column)
        .map(|o| o.value)
}

/// [`written`] as a whole number (the integer columns).
#[allow(clippy::cast_possible_truncation, reason = "whole numbers in the file")]
fn written_whole(official: &[Official], npc: i32, column: &str) -> Option<i32> {
    written(official, npc, column).map(|v| v as i32)
}

/// The column of `monster-values.csv` of the value at `index` of [`statuses`], for the columns a recording
/// measures; `None` for the others.
fn column_of(index: usize) -> Option<&'static str> {
    match index {
        0 => Some("level"),
        1 => Some("maximum_health"),
        2 => Some("maximum_mana"),
        3 => Some("damage"),
        4 => Some("defense"),
        _ => None,
    }
}

/// The statuses of a row's values, in the order of [`VALUES_PER_ROW`]; `None` for a NULL value.
fn statuses(s: &NpcStat) -> Vec<Option<ValueStatus>> {
    let r = &s.resistances;
    let w = &s.weapon_resistances;
    vec![
        s.level.map(|v| v.status),
        s.maximum_health.map(|v| v.status),
        s.maximum_mana.map(|v| v.status),
        s.damage.map(|v| v.status),
        s.defense.map(|v| v.status),
        s.hit_rate.map(|v| v.status),
        s.evade_rate.map(|v| v.status),
        r.fire.map(|v| v.status),
        r.cold.map(|v| v.status),
        r.lightning.map(|v| v.status),
        r.magic.map(|v| v.status),
        r.disease.map(|v| v.status),
        r.poison.map(|v| v.status),
        w.dagger.map(|v| v.status),
        w.sword.map(|v| v.status),
        w.axe.map(|v| v.status),
        w.mace.map(|v| v.status),
        w.spear.map(|v| v.status),
        w.bow.map(|v| v.status),
        w.jamadar.map(|v| v.status),
        w.mage_magic.map(|v| v.status),
        s.experience.map(|v| v.status),
        s.money.map(|v| v.status),
        s.box_mode.map(|v| v.status),
        s.title.map(|v| v.status),
        s.family_type.map(|v| v.status),
        s.rank.map(|v| v.status),
        s.maximum_gold_drop_level.map(|v| v.status),
        s.maximum_experience_drop_level.map(|v| v.status),
        s.box_drop_type.map(|v| v.status),
        s.attack_delay.map(|v| v.status),
    ]
}

/// The migrated database (build row and every content migration, 0035 included).
async fn migrated() -> TestDb {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    db
}

#[tokio::test]
async fn phase_three_monsters_are_combat_ready() {
    let db = migrated().await;
    let c = load_content(db.pool()).await.unwrap();
    let official = official();
    let mut observed = 0;
    let mut values = 0;
    for id in PHASE3_MONSTERS {
        let s = c
            .npc_stats
            .get(NpcId(id))
            .unwrap_or_else(|| panic!("{id} has no npc_stat row"));
        assert!(s.is_combat_ready(), "{id}");
        let row = statuses(s);
        assert_eq!(row.len(), VALUES_PER_ROW);
        for (i, status) in row.iter().enumerate() {
            let status = status.unwrap_or_else(|| panic!("{id}: value {i} is NULL"));
            values += 1;
            observed += usize::from(status == ValueStatus::Observed);
            assert_ne!(status, ValueStatus::Verified, "{id}: value {i}");
        }
        // Not filled by K161: no unapproved value slipped in.
        assert_eq!(s.attack, None, "{id}");
        assert_eq!(s.loyalty, None, "{id}");
        assert_eq!(s.action_point, None, "{id}");
        assert_eq!(s.magic, [None; 3], "{id}");
        // K242 (5), content 0161: the general rules by level difference are in code; three monsters keep
        // a limit of their own. A gold limit a recording measured is compared in official_values.rs.
        let gold = s.maximum_gold_drop_level.unwrap().value;
        let exp = s.maximum_experience_drop_level.unwrap().value;
        let limit = if OWN_LIMIT.contains(&id) {
            DropLevelLimit::UpTo(81)
        } else {
            DropLevelLimit::Unlimited
        };
        assert_eq!(exp, limit, "{id}");
        if !official
            .iter()
            .any(|o| o.npc_id == id && o.column == "maximum_gold_drop_level")
        {
            assert_eq!(gold, limit, "{id}");
        }
    }
    // Vacuum guard and the approval's counts (K161: 74 observed values), and the official values that
    // replaced guessed ones since.
    assert_eq!(values, PHASE3_MONSTERS.len() * VALUES_PER_ROW);
    // Only the rows of these monsters: the recording of 2026-12-26 (content 9009) measured others too.
    let measured = official
        .iter()
        .filter(|o| o.observed && !o.over_observed && PHASE3_MONSTERS.contains(&o.npc_id))
        .count();
    assert_eq!(observed, OBSERVED + measured);
    // The 31 Dorion NPC seeds of content 0014, the 72 town NPC seeds of 0039, the two event NPCs of
    // 0240, the 102 monsters and the 38 of Death Valley, the 54 of content 0111, Hexcaller 70037 of 0175, the 2
    // Christmas monsters of 0177, the 8 of Sevenfold of content 0304, Balrog of content 0311, Ayaz Ata of 0330 and
    // Narungard's 23:00 Ayaz Ata 62018 of 0552 (K331), the 230 dungeon monsters of 0927 (P11), and Death Valley's
    // monument and three portals of 1032 (K415 (10)), and the guard tower 100000 of 1040 (BATCH21-M).
    let (sevenfold, balrog, ayaz_ata, narungard_ayaz_ata, dungeon_monsters) = (8, 1, 1, 1, 230);
    let death_valley_event_objects = 4;
    let guard_tower = 1;
    assert_eq!(
        c.counts().npc_stats,
        31 + 72
            + 2
            + PHASE3_MONSTERS.len()
            + DEATH_VALLEY_MONSTERS.len()
            + PHASE5_MONSTERS.len()
            + BUILD_17_MONSTERS.len()
            + CHRISTMAS_MONSTERS.len()
            + sevenfold
            + balrog
            + ayaz_ata
            + narungard_ayaz_ata
            + dungeon_monsters
            + death_valley_event_objects
            + guard_tower
    );
    // Every status row belongs to a written value (no orphan, no duplicate).
    let status_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM content.npc_stat_value_status WHERE npc_id = ANY($1)",
    )
    .bind(PHASE3_MONSTERS.to_vec())
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(
        usize::try_from(status_rows).unwrap(),
        PHASE3_MONSTERS.len() * VALUES_PER_ROW
    );

    // Observed rows: the Chicken of every capture, L4 20 / 120 HP / MP.
    let chicken = c.npc_stats.get(NpcId(55006)).unwrap();
    assert_eq!(
        (
            chicken.level.unwrap().value,
            chicken.maximum_health.unwrap().value,
            chicken.maximum_mana.unwrap().value,
            chicken.box_drop_type.unwrap().value
        ),
        (4, 20, 120, 0)
    );
    assert_eq!(chicken.level.unwrap().status, ValueStatus::Observed);
    // The zero rewards of the recordings hold: a level-82 priest got neither experience nor gold
    // from Bandit Mage, Poisonous Rock and Flame Rock; both Haddar monsters gave the level-82 priest
    // both. Stalker, Treant, Manki and the Chicken gave nothing by the general rule (more than 30
    // levels above), which is in code.
    for id in OWN_LIMIT {
        let s = c.npc_stats.get(NpcId(id)).unwrap();
        assert!(
            !s.maximum_experience_drop_level.unwrap().value.allows(82),
            "{id}"
        );
    }
    for id in OWN_LIMIT {
        let s = c.npc_stats.get(NpcId(id)).unwrap();
        assert!(!s.maximum_gold_drop_level.unwrap().value.allows(82), "{id}");
    }
    for id in HADDAR {
        let s = c.npc_stats.get(NpcId(id)).unwrap();
        assert!(s.maximum_experience_drop_level.unwrap().value.allows(82));
        assert!(s.maximum_gold_drop_level.unwrap().value.allows(82));
    }
    // Cunning Harpie: its base experience, calculated from the 11956 a level 82 got (K242 (5)); a decided value
    // (decided-values.csv, content 9013) that the K400 fit of experience does not replace.
    let harpie = c.npc_stats.get(NpcId(70003)).unwrap();
    assert_eq!(harpie.experience.unwrap().value, 11_956.0);
    assert_eq!(harpie.experience.unwrap().status, ValueStatus::Guessed);
    // The training dummies: level 1, 40 HP, no experience, gold or drops (K161).
    for id in TRAINING_DUMMIES {
        let s = c.npc_stats.get(NpcId(id)).unwrap();
        assert_eq!(s.level.unwrap().value, 1, "{id}");
        assert_eq!(s.maximum_health.unwrap().value, 40, "{id}");
        assert_eq!(s.experience.unwrap().value, 0.0, "{id}");
        assert_eq!(s.money_amount(), Some(0), "{id}");
        assert_eq!(s.box_mode.unwrap().value, BoxMode::NoDrops, "{id}");
        assert_eq!(s.level.unwrap().status, ValueStatus::Guessed, "{id}");
    }
    // A rule row: monster 52005, never seen, level 7 + 4 from its kill quests (r1), MP of the level fit (r3),
    // resistances 233 × L / 60 (r6), money 27.55 × L (r10), experience 0.349 × the rule's HP 105 (r9); HP,
    // attack, defence and attack delay the K400 calibration's (calibrated-values.csv) in place of r2, r4 and r5.
    let ruled = c.npc_stats.get(NpcId(52005)).unwrap();
    assert_eq!(
        (
            ruled.level.unwrap().value,
            ruled.resistances.poison.unwrap().value,
        ),
        (11, 42)
    );
    // K400: HP, MP, attack, defence, gold and experience the calibration's (content 9010 and 9011)
    let calibrated = |column: &str| written_whole(&official, 52005, column).unwrap();
    assert_eq!(
        (
            ruled.maximum_health.unwrap().value,
            ruled.maximum_mana.unwrap().value,
            ruled.damage.unwrap().value,
            ruled.defense.unwrap().value,
            ruled.money_amount(),
        ),
        (
            calibrated("maximum_health"),
            calibrated("maximum_mana"),
            calibrated("damage"),
            calibrated("defense"),
            Some(calibrated("money")),
        )
    );
    assert_eq!(
        f64::from(ruled.experience.unwrap().value),
        written(&official, 52005, "experience").unwrap()
    );
    assert_eq!(
        f64::from(ruled.attack_delay.unwrap().value.0),
        written(&official, 52005, "attack_delay").unwrap()
    );
    assert_eq!(ruled.box_mode.unwrap().value, BoxMode::Shared);
    assert_eq!(ruled.level.unwrap().status, ValueStatus::Guessed);
}

#[tokio::test]
async fn m1_defence_is_the_middle_of_theta() {
    // K267 (after K161 and K224): Θ of Mountain Harpie under the ported GetDamage and the flat part of
    // Superior Impact, over its six recorded hit groups, holds the defences 375 … 379, the middle is
    // 377, and the poison resistances that fit at 377 are 143 … 152, middle 147 (the lower one of an
    // even count); the generated migration content 9002 writes them from decided-values.csv (K268), and
    // `ro-game::npc_spawn_real` recomputes Θ with the port from this row. Its experience is the base calculated from kill 1 (P-EXP, 4692; K242 (5)), its money
    // the middle of 1564 … 1662 (P-GOLD), its attack term the middle of the P-HIT fit (guessed:
    // the monster-hit form is HDKO's F7).
    let db = migrated().await;
    let c = load_content(db.pool()).await.unwrap();
    let m1 = c.npc_stats.get(NpcId(70002)).unwrap();
    let observed = |v: Option<ro_content::Stat<i32>>| {
        let v = v.unwrap();
        assert_eq!(v.status, ValueStatus::Observed);
        v.value
    };
    assert_eq!(observed(m1.defense), 377);
    assert_eq!(observed(m1.resistances.poison), 147);
    assert_eq!(observed(m1.level), 60);
    // K362: the recording of 2026-12-26 (21200) wins over the older sourced 16480
    assert_eq!(observed(m1.maximum_health), 21_200);
    assert_eq!(observed(m1.maximum_mana), 5492);
    // K242 (5), a decided value since content 9013: the K400 fit of experience does not replace it
    assert_eq!(m1.experience.unwrap().value, 9384.0);
    assert_eq!(m1.experience.unwrap().status, ValueStatus::Guessed);
    // K362: the recording of 2026-12-12 (1638) wins over the older sourced 1613
    assert_eq!(m1.money.unwrap().value, 1638.0);
    assert_eq!(m1.money.unwrap().status, ValueStatus::Observed);
    // inside the P-HIT fit 1798 … 1814 (K161: its middle 1806; K238: the later fit 1812)
    assert_eq!(m1.damage.unwrap().value, 1812);
    assert_eq!(m1.damage.unwrap().status, ValueStatus::Guessed);
    // The other five resistances follow the rule (r6: 233 × 60 / 60), guessed.
    assert_eq!(m1.resistances.fire.unwrap().value, 233);
    assert_eq!(m1.resistances.fire.unwrap().status, ValueStatus::Guessed);
    // The basis names the fitted range (R-PROTO-10).
    let basis: String = sqlx::query_scalar(
        "SELECT value_basis FROM content.npc_stat_value_status \
         WHERE npc_id = 70002 AND column_name = 'defense'",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert!(basis.starts_with("decided: K267"), "{basis}");
}

#[tokio::test]
async fn every_phase_three_monster_has_its_attack_delay() {
    // K162 (content 0036): a monster swings only with an attack delay (read as milliseconds by the
    // AI); the three intervals of the official session are exact and observed, every other monster
    // has 1240 ms, guessed, or the interval a later recording gave it (K238).
    let db = migrated().await;
    let c = load_content(db.pool()).await.unwrap();
    let mut guessed = 0;
    // measured since: compared in official_values.rs
    // (of the Phase 3 monsters only: 70009 and the Snowman have one too since content 9005)
    let official: Vec<i32> = official()
        .iter()
        .filter(|o| o.column == "attack_delay" && PHASE3_MONSTERS.contains(&o.npc_id))
        .map(|o| o.npc_id)
        .collect();
    for id in PHASE3_MONSTERS {
        if official.contains(&id) {
            continue;
        }
        let delay = c
            .npc_stats
            .get(NpcId(id))
            .and_then(|s| s.attack_delay)
            .unwrap_or_else(|| panic!("{id} has no attack_delay"));
        match OBSERVED_ATTACK_DELAYS_MS.iter().find(|(n, _)| *n == id) {
            Some((_, ms)) => {
                assert_eq!(delay.value.0, *ms, "{id}");
                assert_eq!(delay.status, ValueStatus::Observed, "{id}");
            }
            None => {
                assert_eq!(delay.value.0, GUESSED_ATTACK_DELAY_MS, "{id}");
                assert_eq!(delay.status, ValueStatus::Guessed, "{id}");
                guessed += 1;
            }
        }
    }
    // Vacuum guard: every monster but the three observed ones.
    // (K362: the three of K162 are measured again since, so they stand in `official` too)
    let kept = OBSERVED_ATTACK_DELAYS_MS
        .iter()
        .filter(|(n, _)| !official.contains(n))
        .count();
    assert_eq!(guessed, PHASE3_MONSTERS.len() - kept - official.len());
}

#[tokio::test]
async fn death_valley_monsters_are_stored_and_switched_on() {
    // K161 stored Death Valley's monsters disabled; K219 switched them on. The switch is their level
    // group's `is_enabled` (content 0037 with its zone 6000 link, content 0111); the spawn seed finds
    // both "same" and fills the group's points. Every value is guessed: nothing of Death
    // Valley was observed; the attack delay is K162's 1240 ms where the K400 calibration wrote none.
    let db = migrated().await;
    let group: (String, bool, String) = sqlx::query_as(
        "SELECT level_path, is_enabled, row_status FROM content.spawn_group          WHERE spawn_group_code = 'L_IsleOfConquest_Revize/level'",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(
        group,
        (
            "/Game/Maps/DeathValley/L_IsleOfConquest_Revize".to_owned(),
            true,
            "guessed".to_owned()
        )
    );
    let zones: Vec<i32> = sqlx::query_scalar(
        "SELECT zone_id FROM content.zone_spawn_group          WHERE spawn_group_code = 'L_IsleOfConquest_Revize/level'",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(zones, [6000]);
    let c = load_content(db.pool()).await.unwrap();
    let official = official();
    for id in DEATH_VALLEY_MONSTERS {
        let s = c
            .npc_stats
            .get(NpcId(id))
            .unwrap_or_else(|| panic!("{id} has no npc_stat row"));
        assert!(s.is_combat_ready(), "{id}");
        let row = statuses(s);
        assert_eq!(row.len(), VALUES_PER_ROW);
        for (i, status) in row.iter().enumerate() {
            // A value a recording measured is observed (content 9009, K357); every other one is guessed.
            let is_recorded = column_of(i).is_some_and(|column| {
                official
                    .iter()
                    .any(|o| o.npc_id == id && o.column == column && o.observed)
            });
            let wanted = if is_recorded {
                ValueStatus::Observed
            } else {
                ValueStatus::Guessed
            };
            assert_eq!(*status, Some(wanted), "{id}: value {i}");
        }
        // K400: the calibration's attack delay where it wrote one, else K162's guess.
        let delay =
            written(&official, id, "attack_delay").unwrap_or(f64::from(GUESSED_ATTACK_DELAY_MS));
        assert_eq!(f64::from(s.attack_delay.unwrap().value.0), delay, "{id}");
    }
    let status_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM content.npc_stat_value_status WHERE npc_id = ANY($1)",
    )
    .bind(DEATH_VALLEY_MONSTERS.to_vec())
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(
        usize::try_from(status_rows).unwrap(),
        DEATH_VALLEY_MONSTERS.len() * VALUES_PER_ROW
    );
    // The approval table's rows (§6): Treant 60004 by the rule (level 60 + 4), Wyvern 20007 a boss
    // without a quest (88 + 5), Santa Claus 62001 seasonal (no experience, no gold). Their health is the rule's
    // + 20 %, cut (K325, PN 10.0.0: content 0551): 16,786 and 269,149 before. Since content 9009 (K357): Treant's
    // level, HP and MP are the recording's of 2026-12-25 (49, 4128), its attack and defence and Santa's HP,
    // attack and defence the family estimates of K355 (Santa's HP with the + 20 %); experience and money keep
    // the rule's; Wyvern's HP waits for a recording (K357 (2)).
    let row = |id: i32| {
        let s = c.npc_stats.get(NpcId(id)).unwrap();
        (
            s.level.unwrap().value,
            s.maximum_health.unwrap().value,
            s.damage.unwrap().value,
            s.defense.unwrap().value,
            f64::from(s.experience.unwrap().value),
            s.money_amount(),
        )
    };
    // K400 (content 9010 on): HP, attack, defence, experience and gold nobody measured are the calibration's
    // (calibrated-values.csv); Santa Claus's rewards of 0 are a decision (K161) and stay.
    let fitted = |id: i32, column: &str| written_whole(&official, id, column).unwrap();
    let exp = |id: i32| written(&official, id, "experience").unwrap();
    assert_eq!(
        row(60004),
        (
            49,
            4128,
            fitted(60004, "damage"),
            fitted(60004, "defense"),
            exp(60004),
            Some(fitted(60004, "money"))
        )
    );
    assert_eq!(
        row(20007),
        (
            93,
            fitted(20007, "maximum_health"),
            fitted(20007, "damage"),
            fitted(20007, "defense"),
            exp(20007),
            Some(fitted(20007, "money"))
        )
    );
    assert_eq!(
        row(62001),
        (
            64,
            fitted(62001, "maximum_health"),
            fitted(62001, "damage"),
            fitted(62001, "defense"),
            0.0,
            Some(0)
        )
    );
}

/// The 46 rows of `content.npc_swing_skill`: (monster, skill, percent of the swings).
const SWING_SKILLS: [(i32, i32, u32); 46] = [
    (40_004, 29_979_316, 20),
    (40_005, 29_979_644, 20),
    (40_006, 29_979_644, 20),
    (40_010, 29_979_644, 20),
    (40_017, 29_979_315, 20),
    (40_019, 29_951_158, 20),
    (40_030, 29_979_314, 20),
    (40_032, 29_979_218, 20),
    (40_041, 29_979_300, 20),
    (40_042, 29_979_610, 20),
    (40_044, 29_979_610, 20),
    (40_047, 29_951_108, 20),
    (40_048, 29_979_213, 20),
    (40_049, 29_979_213, 20),
    (40_050, 29_979_218, 20),
    (40_053, 29_979_213, 20),
    (40_056, 29_979_225, 20),
    (40_058, 29_979_225, 20),
    (40_059, 29_951_107, 20),
    (40_060, 29_979_225, 20),
    (40_061, 29_979_224, 20),
    (60_006, 29_979_212, 20),
    (60_007, 29_979_212, 20),
    (60_009, 29_979_229, 20),
    (60_010, 29_979_224, 20),
    (60_012, 29_979_225, 20),
    (60_013, 29_979_225, 20),
    (60_016, 29_979_223, 20),
    (60_017, 29_979_223, 20),
    (60_019, 29_951_108, 20),
    (60_020, 29_951_107, 20),
    (60_025, 29_979_300, 20),
    (70_002, 29_979_225, 20),
    (70_003, 29_979_224, 20),
    (70_004, 29_979_225, 20),
    (70_005, 29_979_224, 20),
    (70_006, 29_979_229, 20),
    (70_007, 29_979_224, 20),
    (70_010, 29_979_223, 20),
    (70_011, 29_979_217, 20),
    (70_015, 29_951_105, 20),
    (70_019, 29_979_212, 20),
    (70_020, 29_951_106, 20),
    (70_021, 29_979_212, 20),
    (70_025, 29_979_222, 20),
    (70_034, 29_979_300, 20),
];

/// Content 0131 (Phase 4 Task 38c) and 0178 (K280): the two harpies and the Lizardman (K241) of the official
/// session land their skill at 20 percent of their swings, and since K280 so do the 43 proposals (guessed); no
/// row is off.
#[tokio::test]
async fn every_swing_skill_is_on() {
    let db = migrated().await;
    let c = load_content(db.pool()).await.unwrap();
    let on: Vec<(i32, i32, u32)> = c
        .swing_skills
        .iter()
        .flat_map(|(npc, skills)| {
            skills
                .iter()
                .map(move |s| (npc.0, s.magic.0, s.chance_percent))
        })
        .collect();
    assert_eq!(on, SWING_SKILLS);
    let off: i64 =
        sqlx::query_scalar("SELECT count(*) FROM content.npc_swing_skill WHERE NOT is_enabled")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(off, 0);
    // The proposals stay guessed and say who switched them on.
    let k280: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM content.npc_swing_skill \
         WHERE row_status = 'guessed' AND row_basis LIKE 'switched on by the user unmeasured (K280); proposal, %'",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(k280, 43);
    // Skills that are more likely together than every swing stop the boot.
    sqlx::query(
        "INSERT INTO content.npc_swing_skill VALUES (70002, 1, 81, true, 'guessed', 'a test')",
    )
    .execute(db.pool())
    .await
    .unwrap();
    let error = load_content(db.pool()).await.unwrap_err();
    assert!(error.to_string().contains("70002"), "{error}");
}
