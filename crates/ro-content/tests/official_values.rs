//! The official values of our recordings (K238, K239): the tracked files of `data/official-values/`
//! against a migrated database, and what a generated migration does to rows an operator changed.
//! The generator's own tests: `tools/capture-content/test_generate.py`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test"
)]

use std::fs;
use std::path::{Path, PathBuf};

use ro_db::PgPool;
use ro_db::test_support::TestDb;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The first cells of each row of a tracked file; no quoted cell stands among them.
fn rows(name: &str, cells: usize) -> Vec<Vec<String>> {
    fs::read_to_string(repository().join("data/official-values").join(name))
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| line.split(',').take(cells).map(str::to_owned).collect())
        .collect()
}

fn migration(name: &str) -> String {
    fs::read_to_string(repository().join("migrations/content").join(name)).unwrap()
}

async fn text(pool: &PgPool, sql: &str) -> String {
    sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(pool)
        .await
        .unwrap()
        .unwrap_or_else(|| "NULL".to_owned())
}

/// Runs a script as the migrator does: in one transaction.
async fn run(pool: &PgPool, sql: &str) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// A measured value carries K238 (or the rule of K244, a family estimate of K355, or the calibration of K400) in its
/// basis, a decided one (decided-values.csv, K268, K362) its decision, with its point where it names one
/// (`decided: K242 (5): ...`).
#[tokio::test]
async fn a_migrated_database_holds_every_official_monster_value_with_its_evidence() {
    let db = TestDb::pooled().await;
    let mut compared = 0;
    for row in rows("monster-values.csv", 4) {
        let [npc, column, value, status] = &row[..] else {
            panic!("{row:?}");
        };
        if !["observed", "guessed"].contains(&status.as_str()) {
            continue;
        }
        let stored = text(
            db.pool(),
            &format!(
                "SELECT ((to_jsonb(s) ->> '{column}')::numeric = {value}) || ' ' || v.value_status || ' ' \
                     || (v.value_basis ~ '^(K2(38|44) |K355 |K400 |decided: K[23][0-9]{{2}}( \\([0-9]+\\))?:)') \
                 FROM content.npc_stat s JOIN content.npc_stat_value_status v USING (npc_id) \
                 WHERE npc_id = {npc} AND v.column_name = '{column}'"
            ),
        )
        .await;
        assert_eq!(
            stored,
            format!("true {status} true"),
            "monster {npc} {column}"
        );
        compared += 1;
    }
    // vacuum guard: level, HP and MP of the Dorion monsters alone are more
    assert!(compared >= 40, "{compared}");
    // three of them by hand: Ogre, Kobold, Turtle (official session of 2026-12-22)
    for (npc, wanted) in [(52018, "22 1850"), (52015, "16 850"), (52001, "2 18")] {
        let sql = format!(
            "SELECT level || ' ' || maximum_health FROM content.npc_stat WHERE npc_id = {npc}"
        );
        assert_eq!(text(db.pool(), &sql).await, wanted, "monster {npc}");
    }
}

/// Spider's table and two others as the copy of K172 left them, two slots changed by an operator, and
/// three monsters: untouched, changed by an operator, already at the official value.
const BEFORE: &str = "
    INSERT INTO content.monster_drop_group (drop_group_id) VALUES (3), (8001), (11002), (9002);
    INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, drop_group_id, drop_rate, rune_type) VALUES
        (50036, 1, 3, 5000, 0), (50036, 3, 11002, 5000, 0), (50036, 4, 8001, 700, 0),
        (30003, 4, 9002, 5000, 0), (99, 1, 3, 5000, 0), (99, 2, 3, NULL, 0), (99, 3, 3, 900, 0);
    UPDATE content.npc_stat SET level = 24, maximum_health = 365 WHERE npc_id = 52018;
    UPDATE content.npc_stat SET maximum_health = 777 WHERE npc_id = 52015;
    UPDATE content.npc_stat_value_status SET value_status = 'guessed', value_basis = 'before'
        WHERE npc_id IN (52018, 52015, 52001);
";
const SLOTS: &str = "SELECT string_agg(concat_ws(' ', drop_table_id, slot_number, coalesce(drop_rate::text, 'NULL'), verified_on), ', ' \
     ORDER BY drop_table_id, slot_number) FROM content.monster_drop_slot";
const MONSTERS: &str = "SELECT string_agg(concat_ws(' ', s.npc_id, s.maximum_health, v.value_status, left(v.value_basis, 6)), ', ' \
     ORDER BY s.npc_id) FROM content.npc_stat s JOIN content.npc_stat_value_status v USING (npc_id) \
     WHERE s.npc_id IN (52018, 52015, 52001) AND v.column_name = 'maximum_health'";

#[tokio::test]
async fn the_migration_takes_placeholders_down_and_keeps_what_an_operator_entered() {
    let db = TestDb::pooled().await;
    run(db.pool(), BEFORE).await;
    // a second run changes nothing: every row already holds what it brings
    for _ in 0..2 {
        run(db.pool(), &migration("9001_official_values.sql")).await;
        assert_eq!(
            text(db.pool(), SLOTS).await,
            "99 1 0, 99 2 NULL, 99 3 900, 30003 4 5000, 50036 1 300 2026-12-12, 50036 3 0, 50036 4 700"
        );
        assert_eq!(
            text(db.pool(), MONSTERS).await,
            "52001 18 observed K238 g, 52015 777 guessed before, 52018 1850 observed K238 g"
        );
    }
}

#[tokio::test]
async fn the_level_limits_and_the_harpies_change_only_where_the_old_guess_stands() {
    let db = TestDb::pooled().await;
    // Ogre as content 0035 left it, Kobold with an operator's limit, Mountain Harpie with an operator's
    // experience, Cunning Harpie untouched
    run(
        db.pool(),
        "UPDATE content.npc_stat SET maximum_gold_drop_level = 34, maximum_experience_drop_level = 34 WHERE npc_id = 52018;
         UPDATE content.npc_stat SET maximum_gold_drop_level = 50, maximum_experience_drop_level = 29 WHERE npc_id = 52015;
         UPDATE content.npc_stat SET experience = 5000 WHERE npc_id = 70002;
         UPDATE content.npc_stat_value_status SET value_status = 'observed', value_basis = 'before'
             WHERE npc_id IN (52018, 52015) AND column_name LIKE 'maximum_%_drop_level'
                OR npc_id IN (70002, 70003) AND column_name = 'experience';",
    )
    .await;
    for _ in 0..2 {
        run(db.pool(), &migration("0161_drop_level_limits.sql")).await;
        let values = "SELECT string_agg(concat_ws(' ', npc_id, maximum_gold_drop_level, maximum_experience_drop_level), ', ' ORDER BY npc_id) \
             FROM content.npc_stat WHERE npc_id IN (52018, 52015, 40039)";
        assert_eq!(
            text(db.pool(), values).await,
            "40039 81 81, 52015 50 29, 52018 0 0"
        );
        let experience = "SELECT string_agg(concat_ws(' ', s.npc_id, s.experience, v.value_status, left(v.value_basis, 8)), ', ' ORDER BY s.npc_id) \
             FROM content.npc_stat s JOIN content.npc_stat_value_status v USING (npc_id) \
             WHERE npc_id IN (70002, 70003) AND v.column_name = 'experience'";
        assert_eq!(
            text(db.pool(), experience).await,
            "70002 5000 observed before, 70003 11956 guessed K242 (5)"
        );
        let evidence = "SELECT string_agg(npc_id || ' ' || left(value_basis, 8), ', ' ORDER BY npc_id) \
             FROM content.npc_stat_value_status WHERE npc_id IN (52018, 52015) AND column_name = 'maximum_gold_drop_level'";
        assert_eq!(
            text(db.pool(), evidence).await,
            "52015 before, 52018 K242 (5)"
        );
    }
}

/// The stone slots: every slot that names one of the rare-stone tier groups 15001..15005.
const STONE_SLOTS: &str = "SELECT string_agg(concat_ws(' ', drop_table_id, slot_number, drop_group_id, drop_rate, \
     coalesce(verified_on::text, 'NULL')), ', ' ORDER BY drop_table_id) \
     FROM content.monster_drop_slot WHERE drop_group_id BETWEEN 15001 AND 15005";
/// The member weights of the five tier groups.
const STONE_WEIGHTS: &str = "SELECT string_agg(concat_ws(' ', drop_group_id, member_number, weight), ', ' \
     ORDER BY drop_group_id, member_number) FROM content.monster_drop_group_item WHERE drop_group_id BETWEEN 15001 AND 15005";

/// K411 (6): the 2023 rare-stone boss chances of the official forum (F 17981 / F 17980, content 1002,
/// `docs/phase-11/rare-stone-boss-chances.md`). The client's lists name no stone group for a boss, so the
/// migration adds one slot per boss to a database the copy filled (it finds the boss's drop table and the
/// group) and sets the tier shares (S+A: half S, half A, K412 (4)) where a whole group still holds the copy's
/// placeholder. A database the copy never filled gets nothing; an operator's slot or weights stay.
#[tokio::test]
async fn the_rare_stone_slots_reach_a_copied_database_and_spare_what_an_operator_set() {
    // drop_table_id, slot_number, drop_group_id, tier, chance_10000
    let slots = rows("research-stone-slots.csv", 5);
    // drop_group_id, member_number, item_id, stone, copy_weight, weight
    let weights = rows("research-stone-weights.csv", 6);
    assert_eq!(
        slots.len(),
        15,
        "the vacuum guard: the bosses of the table with a list"
    );
    assert_eq!(
        weights.len(),
        26,
        "the vacuum guard: the members of the five tier groups"
    );
    let chance_of = |npc: &str| {
        slots
            .iter()
            .find(|s| s[0] == npc)
            .map(|s| s[4].clone())
            .unwrap()
    };
    // K412 (4): Bloodstone (S) and Agility Stone (A) of group 15001
    let weight_of = |group: &str, item: &str| {
        weights
            .iter()
            .find(|w| w[0] == group && w[2] == item)
            .map(|w| w[5].clone())
            .unwrap()
    };
    assert_eq!(
        [
            weight_of("15001", "650007320"),
            weight_of("15001", "650007160")
        ],
        ["1667", "1000"]
    );
    // F 17981: Overlord S+A 8 %, Naiad (C) 4 %, Razorclaw (D) 4 %, the kingdoms' Revenant (C) 3 %
    assert_eq!(
        [
            chance_of("20104"),
            chance_of("20208"),
            chance_of("20008"),
            chance_of("21011")
        ],
        ["800", "400", "400", "300"]
    );
    let db = TestDb::pooled().await;
    // the migration ran with the others on a database the copy never filled: no group, no slot
    assert_eq!(text(db.pool(), STONE_SLOTS).await, "NULL");
    // as the copy leaves them, except: Razorclaw (20008) has no drop table, Phoenix (20106) holds an operator's
    // slot 12, an operator changed Stone of XP (group 15004, member 2)
    let (no_table, operator_slot, operator_group, operator_member) =
        ("20008", "20106", "15004", "2");
    let mut seed = vec![
        "INSERT INTO content.monster_drop_group (drop_group_id) VALUES (15001), (15002), (15003), (15004), (15005);"
            .to_owned(),
        format!(
            "INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, drop_group_id, drop_rate, rune_type) \
             VALUES ({operator_slot}, 12, 15005, 123, 0);"
        ),
    ];
    for slot in slots.iter().filter(|s| s[0] != no_table) {
        seed.push(zero_row("npc_template", "npc_id", &slot[0]));
        seed.push(format!(
            "INSERT INTO content.monster_drop_table (npc_id, drop_table_id) VALUES ({0}, {0});",
            slot[0]
        ));
    }
    let operator_weight = |w: &Vec<String>| w[0] == operator_group && w[1] == operator_member;
    for w in &weights {
        let [group, member, item, _, copy, _] = &w[..] else {
            panic!("{w:?}");
        };
        let start = if operator_weight(w) {
            "4000"
        } else {
            copy.as_str()
        };
        seed.push(zero_row("item", "item_id", item));
        seed.push(format!(
            "INSERT INTO content.monster_drop_group_item (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight) \
             VALUES ({group}, {member}, {item}, 1, 0, 0, {start});"
        ));
    }
    run(db.pool(), &seed.join("\n")).await;
    let mut want_slots: Vec<(i32, String)> = slots
        .iter()
        .filter(|s| s[0] != no_table)
        .map(|s| {
            let line = if s[0] == operator_slot {
                format!("{operator_slot} 12 15005 123 NULL")
            } else {
                format!("{} {} {} {} NULL", s[0], s[1], s[2], s[4])
            };
            (s[0].parse().unwrap(), line)
        })
        .collect();
    want_slots.sort();
    let want_slots: Vec<String> = want_slots.into_iter().map(|(_, line)| line).collect();
    let mut want_weights: Vec<(i32, i32, String)> = weights
        .iter()
        .map(|w| {
            let weight = if w[0] == operator_group {
                if operator_weight(w) {
                    "4000".to_owned()
                } else {
                    w[4].clone()
                }
            } else {
                w[5].clone()
            };
            (w[0].parse().unwrap(), w[1].parse().unwrap(), weight)
        })
        .collect();
    want_weights.sort();
    let want_weights: Vec<String> = want_weights
        .iter()
        .map(|(g, m, w)| format!("{g} {m} {w}"))
        .collect();
    // a second run changes nothing
    for _ in 0..2 {
        run(db.pool(), &migration("1002_rare_stone_boss_chances.sql")).await;
        assert_eq!(text(db.pool(), STONE_SLOTS).await, want_slots.join(", "));
        assert_eq!(
            text(db.pool(), STONE_WEIGHTS).await,
            want_weights.join(", ")
        );
    }
}

/// The rows of one `INSERT INTO <table> VALUES` block of a generated migration, cell by cell.
fn generated_rows(sql: &str, table: &str) -> Vec<Vec<String>> {
    let head = format!("INSERT INTO {table} VALUES\n");
    let Some((_, rest)) = sql.split_once(&head) else {
        return Vec::new();
    };
    let block = rest.split_once(";\n").map_or(rest, |(block, _)| block);
    block
        .lines()
        .map(|line| {
            let line = line.trim().trim_end_matches(',');
            let inner = line
                .strip_prefix('(')
                .and_then(|l| l.strip_suffix(')'))
                .unwrap();
            inner
                .split(", ")
                .map(|c| c.trim_matches('\'').to_owned())
                .collect()
        })
        .collect()
}

/// Inserts a `content.<table>` row with `key` = `value` and every other NOT NULL column at its zero
/// value, unless one stands there already.
fn zero_row(table: &str, key: &str, value: &str) -> String {
    format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = '{key}' THEN '{value}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = '{table}' AND is_nullable = 'NO' AND column_default IS NULL; \
         EXECUTE format('INSERT INTO content.{table} (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); END $$;"
    )
}

/// A chance an operator entered: neither the copy's nor the measured one.
fn operator_rate(old: &str, new: &str) -> i32 {
    old.parse::<i32>().unwrap().max(new.parse().unwrap()) + 1
}

/// The measured chances of the lists of client build 2026-12-17 (`tools/drop-list-chances`): the
/// migration that comes with the switch to that build changes a slot only where the imported list row is
/// the build's own and the slot still holds the copy's chance, and a whole measured group's weights.
#[tokio::test]
async fn the_measured_list_chances_change_only_the_builds_own_rows_that_hold_the_copys_value() {
    let sql =
        fs::read_to_string(repository().join("migrations/content/9004_measured_list_chances.sql"))
            .unwrap();
    let rows = generated_rows(&sql, "measured_list_chance");
    let weights = generated_rows(&sql, "measured_member_weight");
    let measured: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| {
            r.last()
                .is_some_and(|c| c == "measured from the recordings")
        })
        .collect();
    let moved: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| r.iter().any(|c| c.starts_with("moved from slot")))
        .collect();
    assert!(measured.len() >= 3, "the vacuum guard: {}", measured.len());
    assert_eq!(
        moved.len(),
        20,
        "K266 (3): the hand-set chances whose slots moved"
    );
    let chances = [measured[0], measured[1], measured[2], moved[0]];
    assert!(!weights.is_empty(), "the vacuum guard");
    let db = TestDb::tx().await;
    let mut seed = Vec::new();
    // row 0 the build's own at the copy's chance; row 1 changed by an operator; row 2 of another list; row 3 a
    // hand-set chance whose slot moved, at the copy's 0
    for (index, row) in chances.iter().enumerate() {
        let [table, slot, item, group, entry, old, new, ..] = &row[..] else {
            panic!("{row:?}");
        };
        seed.push(zero_row("npc_template", "npc_id", table));
        if item == "NULL" {
            seed.push(format!(
                "INSERT INTO content.monster_drop_group (drop_group_id) VALUES ({group}) ON CONFLICT DO NOTHING;"
            ));
        } else {
            seed.push(zero_row("item", "item_id", item));
        }
        let listed = if item == "NULL" { group } else { item };
        let listed = if index == 2 {
            format!("{listed} + 1")
        } else {
            listed.clone()
        };
        let rate = if index == 1 {
            operator_rate(old, new)
        } else {
            old.parse().unwrap()
        };
        seed.push(format!(
            "INSERT INTO content.monster_drop_info VALUES ({entry}, {table}, {listed}, 1, 1, 0, '0');
             INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type)
             VALUES ({table}, {slot}, {item}, {group}, {rate}, 0);"
        ));
    }
    let group = &weights[0][0];
    let members: Vec<&Vec<String>> = weights.iter().filter(|w| &w[0] == group).collect();
    seed.push(format!(
        "INSERT INTO content.monster_drop_group (drop_group_id) VALUES ({group}) ON CONFLICT DO NOTHING;"
    ));
    for m in &members {
        let [_, number, item, pool_entry, old, ..] = &m[..] else {
            panic!("{m:?}");
        };
        seed.push(zero_row("item", "item_id", item));
        seed.push(format!(
            "INSERT INTO content.monster_drop_pool_item VALUES ({pool_entry}, {group}, {item}, 1, 0, 0, '0');
             INSERT INTO content.monster_drop_group_item (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight)
             VALUES ({group}, {number}, {item}, 1, 0, 0, {old});"
        ));
    }
    for sql in [seed.join("\n"), sql.clone()] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(db.pool())
            .await
            .unwrap();
    }
    let slot = |row: &Vec<String>| {
        format!(
            "SELECT concat_ws(' ', drop_rate, coalesce(verified_on::text, 'NULL'), coalesce(measured_kills::text, 'NULL'), \
             coalesce(measured_boxes::text, 'NULL'), coalesce(measured_finds::text, 'NULL')) FROM content.monster_drop_slot \
             WHERE drop_table_id = {} AND slot_number = {}",
            row[0], row[1]
        )
    };
    let [own, operator, other, shifted] = chances;
    // the evidence: this monster's kills, the pooled boxes and finds (K266 (1))
    assert_eq!(
        text(db.pool(), &slot(own)).await,
        format!("{} {} {} {} {}", own[6], own[7], own[11], own[15], own[16])
    );
    assert_eq!(
        text(db.pool(), &slot(operator)).await,
        format!(
            "{} NULL NULL NULL NULL",
            operator_rate(&operator[5], &operator[6])
        )
    );
    assert_eq!(
        text(db.pool(), &slot(other)).await,
        format!("{} NULL NULL NULL NULL", other[5])
    );
    assert_ne!(shifted[6], "0");
    assert_eq!(
        text(db.pool(), &slot(shifted)).await,
        format!("{} {} NULL NULL NULL", shifted[6], shifted[7])
    );
    let measured = format!(
        "SELECT string_agg(weight || ' ' || coalesce(verified_on::text, 'NULL'), ' ' ORDER BY member_number) \
         FROM content.monster_drop_group_item WHERE drop_group_id = {group}"
    );
    let want: Vec<String> = members
        .iter()
        .map(|m| format!("{} {}", m[5], m[6]))
        .collect();
    assert_eq!(text(db.pool(), &measured).await, want.join(" "));
}

/// K410 (14) (user, 2026-12-29) on the official forum thread 20957 (100 % with Farm Premium, 50 % without): each of
/// the three lists of the Titan's Arena boss Balrog 21005 (slot 3 group 56000, the 22 jewellery; slot 4 group 501 and
/// slot 5 group 56002, the weapons) drops at 50 % without premium; Farm Premium's DropPercent 100 doubles it. Guessed
/// until a recording. Both chance files hold it, so the copy of either build gives it (a copied database gets it from
/// the generated migration, whose own tests are the generators').
/// Vacuum guard: the boss's other slots (blueprints, bars) are not the forum's lists and keep another chance.
#[test]
fn the_titans_arena_lists_drop_at_half_without_premium() {
    let titan = |name: &str| -> Vec<(String, String, String)> {
        let mut found: Vec<(String, String, String)> = rows(name, 5)
            .into_iter()
            .filter(|row| row[0] == "21005")
            .map(|row| (row[1].clone(), row[3].clone(), row[4].clone()))
            .collect();
        found.sort();
        found
    };
    for name in ["drop-chances.csv", "build-2026-12-17/drop-chances.csv"] {
        let found = titan(name);
        for (slot, group) in [("3", "56000"), ("4", "501"), ("5", "56002")] {
            assert!(
                found.contains(&(slot.to_owned(), group.to_owned(), "5000".to_owned())),
                "{name}: slot {slot} group {group}: {found:?}"
            );
        }
    }
    assert!(
        titan("build-2026-12-17/drop-chances.csv")
            .iter()
            .any(|(slot, _, chance)| slot == "6" && chance != "5000"),
        "vacuum guard: the bars are no list of the forum"
    );
}

/// WP-6.1 (forum topic 31190, 2026-12-14): Ayaz Ata, and Santa Claus with its list, drop only the six published items:
/// the Present, the four cosmetic boxes and the Candy Cane. The scroll slot the client's window shows has no chance.
#[test]
fn ayaz_ata_drops_only_the_six_published_items() {
    let served = rows("build-2026-12-17/drop-chances.csv", 5);
    for monster in ["62001", "62018", "62020"] {
        let dropping: Vec<&str> = served
            .iter()
            .filter(|row| row[0] == monster && row[4] != "0")
            .map(|row| row[1].as_str())
            .collect();
        assert_eq!(dropping, ["1", "3", "4", "5", "6", "7"], "{monster}");
        let scroll = served
            .iter()
            .find(|row| row[0] == monster && row[1] == "2")
            .unwrap();
        assert_eq!(
            (scroll[3].as_str(), scroll[4].as_str()),
            ("300", "0"),
            "{monster}"
        );
    }
}
