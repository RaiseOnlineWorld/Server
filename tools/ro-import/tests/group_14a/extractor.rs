//! The extractor `class_start` (`class_start.md` 1d) on the real input files, without a database: its
//! rows, and the refusals of parameters and inputs that contradict each other.

use std::fs;
use std::io::{BufRead, BufReader};

use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::Mapping;
use ro_import::snapshot::Snapshot;
use ro_import::source::{IdMaps, read_table};
use ro_import::value::Cell;
use serde_json::Value;

use super::common::{BUILD, Fixture, build, parse};
use super::{repository, snapshot_dir};

const TABLES: &str = "data/database/pak_mmo_datatables.jsonl";
const LEVELS: &str = "data/levels/level-actors.jsonl";
const COEFFICIENT: &str = "dump_ram_COEFFICIENT.jsonl";

const RACE_TABLE: &str =
    "RiseOnline/Content/MMO/DataTables/Character/DT_CharacterGenderDefineGroupDB.uasset";
const START_LEVEL: &str = "RiseOnline/Content/Maps/Dorion/L_Dorion.umap";

fn mapping_text() -> String {
    fs::read_to_string(repository().join("docs/data/mapping/class_start.toml")).unwrap()
}

fn read(mapping: &Mapping, snapshot: &Snapshot) -> Result<Vec<Vec<Cell>>, ImportError> {
    let mut rows = Vec::new();
    read_table(
        mapping,
        snapshot,
        &ExtractorRegistry::builtin(),
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok(rows)
}

fn real_snapshot() -> Snapshot {
    Snapshot::open(&snapshot_dir(), &build(BUILD)).unwrap()
}

/// The error text of reading with the mapping changed by `edit`.
fn refusal_of_mapping(edit: impl Fn(String) -> String) -> String {
    let text = edit(mapping_text());
    assert_ne!(text, mapping_text(), "the edit changed nothing");
    let mapping = parse(&text, &ExtractorRegistry::builtin());
    match read(&mapping, &real_snapshot()) {
        Ok(rows) => panic!("accepted {} rows", rows.len()),
        Err(e) => e.to_string(),
    }
}

/// The exports of the record of `path` in a file of the real snapshot.
fn exports_of(file: &str, path: &str) -> Vec<Value> {
    let start = format!("{{\"path\":\"{path}\",");
    let reader = BufReader::new(fs::File::open(snapshot_dir().join(file)).unwrap());
    let line = reader
        .lines()
        .map(Result::unwrap)
        .find(|line| line.starts_with(&start))
        .unwrap_or_else(|| panic!("{file} has no {path}"));
    match serde_json::from_str::<Value>(&line).unwrap()["exports"].take() {
        Value::Array(exports) => exports,
        other => panic!("{other}"),
    }
}

/// A record as the exporter writes it: `path` first.
fn record(path: &str, exports: &[Value]) -> String {
    let exports = serde_json::to_string(exports).unwrap();
    format!("{{\"path\":\"{path}\",\"exports\":{exports}}}\n")
}

/// The parts of the three inputs the extractor reads, taken from the real snapshot, for changing them.
struct Inputs {
    /// The exports of the race DataTable: one.
    races: Vec<Value>,
    /// The start actors of the start level and their components.
    start_level: Vec<Value>,
    coefficient: Vec<Value>,
}

impl Inputs {
    fn real() -> Self {
        let mut start_level = exports_of(LEVELS, START_LEVEL);
        let actors: Vec<Value> = start_level
            .iter()
            .filter(|e| e["class"] == "PlayerTown_C")
            .map(|e| e["index"].clone())
            .collect();
        start_level.retain(|e| actors.contains(&e["index"]) || actors.contains(&e["outerIndex"]));
        Self {
            races: exports_of(TABLES, RACE_TABLE),
            start_level,
            coefficient: fs::read_to_string(snapshot_dir().join(COEFFICIENT))
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect(),
        }
    }

    /// The rows of the race DataTable by row key.
    fn race_rows(&mut self) -> &mut serde_json::Map<String, Value> {
        self.races[0]["Rows"].as_object_mut().unwrap()
    }

    /// The properties of a start actor.
    fn actor(&mut self, name: &str) -> &mut Value {
        let export = self.start_level.iter_mut().find(|e| e["name"] == name);
        &mut export.unwrap()["properties"]
    }

    fn read(&self) -> Result<Vec<Vec<Cell>>, ImportError> {
        let mut fixture = Fixture::new();
        let other = record("RiseOnline/Content/MMO/Other.uasset", &[]);
        fixture.file(TABLES, other.clone() + &record(RACE_TABLE, &self.races));
        fixture.file(LEVELS, other + &record(START_LEVEL, &self.start_level));
        let rows: String = self.coefficient.iter().map(|r| format!("{r}\n")).collect();
        fixture.file(COEFFICIENT, rows);
        let mapping = parse(&mapping_text(), &ExtractorRegistry::builtin());
        read(&mapping, &fixture.snapshot())
    }
}

/// The error text of reading the inputs changed by `edit`.
fn refusal_of(edit: impl Fn(&mut Inputs)) -> String {
    let mut inputs = Inputs::real();
    edit(&mut inputs);
    match inputs.read() {
        Ok(rows) => panic!("accepted {} rows", rows.len()),
        Err(e) => e.to_string(),
    }
}

/// The COEFFICIENT row of `class`.
fn coefficient_row(rows: &mut [Value], class: i64) -> &mut Value {
    rows.iter_mut()
        .find(|row| row["sClassNum"] == class)
        .unwrap()
}

#[test]
fn the_parts_the_extractor_reads_give_the_same_rows_as_the_whole_files() {
    // so the refusals below are caused by their changes only
    let mapping = parse(&mapping_text(), &ExtractorRegistry::builtin());
    let rows = Inputs::real().read().unwrap();
    assert_eq!(rows.len(), 16);
    assert_eq!(rows, read(&mapping, &real_snapshot()).unwrap());
}

#[test]
fn the_extractor_builds_one_row_per_offered_race() {
    let mapping = parse(&mapping_text(), &ExtractorRegistry::builtin());
    let rows = read(&mapping, &real_snapshot()).unwrap();
    assert_eq!(rows.len(), 16);
    let races: Vec<&Cell> = rows.iter().map(|r| &r[0]).collect();
    let expected: Vec<Cell> = [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        .into_iter()
        .map(Cell::Integer)
        .collect();
    assert_eq!(races, expected.iter().collect::<Vec<_>>());
    // race 8 (class_start.md section 6), every column in mapping order
    let race_8 = rows.iter().find(|r| r[0] == Cell::Integer(8)).unwrap();
    assert_eq!(
        race_8,
        &vec![
            Cell::Integer(8),
            Cell::Integer(1),
            Cell::Integer(0),
            Cell::Integer(106),
            Cell::Integer(70),
            Cell::Integer(70),
            Cell::Integer(60),
            Cell::Integer(50),
            Cell::Integer(40),
            Cell::Integer(10),
            Cell::Text("observed".to_owned()),
            Cell::Integer(41),
            Cell::Integer(21),
            Cell::Text("observed".to_owned()),
            Cell::Integer(7000),
            Cell::Double(-103_610.45),
            Cell::Double(-2_891.393_6),
            Cell::Double(-56.871_857),
            Cell::Real(0.0),
            Cell::Real(1_880.251_5),
        ]
    );
}

/// The level-1 values the official server sent (`class_start.md` 1c; captures of 2026-12-04 and
/// 2026-12-06), per class: STR, STA, DEX, INT, CHA, maximum HP, maximum MP or SP. `None`: never seen.
type Captured = (i32, [Option<i32>; 7]);
const CAPTURED: [Captured; 4] = [
    (
        0,
        [
            None,
            Some(70),
            Some(60),
            Some(50),
            Some(40),
            Some(41),
            Some(21),
        ],
    ),
    (
        1,
        [Some(60), None, None, Some(55), Some(50), Some(36), Some(16)],
    ),
    (2, [None, None, Some(50), None, None, None, None]),
    (3, [None, None, Some(55), None, Some(50), None, None]),
];

/// How many captured values the rows hold, or the first that differs.
fn compare_with_captures(rows: &[Vec<Cell>], mapping: &Mapping) -> Result<usize, String> {
    let column = |name: &str| {
        let found = mapping.columns.iter().position(|c| c.target == name);
        found.unwrap_or_else(|| panic!("no column {name}"))
    };
    let family = column("character_class");
    let columns = [
        "strength",
        "stamina",
        "dexterity",
        "intelligence",
        "charisma",
        "maximum_health",
        "maximum_mana",
    ];
    let mut compared = 0;
    for row in rows {
        let (_, captured) = CAPTURED
            .iter()
            .find(|(f, _)| row[family] == Cell::Integer(*f))
            .unwrap();
        for (name, value) in columns.into_iter().zip(captured) {
            let Some(value) = value else { continue };
            if row[column(name)] != Cell::Integer(*value) {
                return Err(format!(
                    "{name}: captured {value}, row {:?}",
                    row[column(name)]
                ));
            }
            compared += 1;
        }
    }
    Ok(compared)
}

#[test]
fn the_start_values_agree_with_everything_the_official_server_sent() {
    let mapping = parse(&mapping_text(), &ExtractorRegistry::builtin());
    let compare = |text: &str| {
        let mapping = parse(text, &ExtractorRegistry::builtin());
        compare_with_captures(&read(&mapping, &real_snapshot()).unwrap(), &mapping)
    };
    assert_eq!(mapping.columns.len(), 20);
    // vacuum guard: 6 + 5 + 1 + 2 captured values, each in four rows (two nations, two races)
    assert_eq!(compare(&mapping_text()), Ok(56));
    // red cases: a warrior's stamina, and a rogue whose stamina gives other HP
    let text = mapping_text()
        .replace("warrior_stamina = 70", "warrior_stamina = 71")
        .replace("warrior_charisma = 40", "warrior_charisma = 39");
    assert!(
        compare(&text)
            .unwrap_err()
            .starts_with("stamina: captured 70")
    );
    let text = mapping_text()
        .replace("rogue_stamina = 55", "rogue_stamina = 60")
        .replace("rogue_dexterity = 70", "rogue_dexterity = 65");
    let error = compare(&text).unwrap_err();
    assert!(error.starts_with("maximum_health: captured 36"), "{error}");
}

#[test]
fn parameters_that_contradict_the_stat_total_or_have_another_type_are_refused() {
    // nothing captured for the mage's strength, but the stat total of level 1 is 300
    let error = refusal_of_mapping(|t| t.replace("mage_strength = 50", "mage_strength = 51"));
    assert!(
        error.contains("mage: stats and stat points add up to Some(301), stat_total is 300"),
        "{error}"
    );
    let error = refusal_of_mapping(|t| {
        t.replace(
            "priest_vital_status = \"guessed\"",
            "priest_vital_status = \"likely\"",
        )
    });
    assert!(
        error.contains("`priest_vital_status` is `likely`"),
        "{error}"
    );
    let error = refusal_of_mapping(|t| t.replace("stat_points = 10", "stat_points = \"10\""));
    assert!(
        error.contains("`stat_points` must be an integer"),
        "{error}"
    );
    // no start actor of L_Dorion belongs to zone 7001
    let error = refusal_of_mapping(|t| t.replace("start_zone = 7000", "start_zone = 7001"));
    assert!(error.contains("has no start location"), "{error}");
}

#[test]
fn a_missing_or_unknown_parameter_is_refused_with_the_mapping() {
    let registry = ExtractorRegistry::builtin();
    for text in [
        mapping_text().replace("mage_charisma = 75\n", ""),
        mapping_text().replace("stat_total = 300\n", ""),
        mapping_text().replace(
            "stat_points = 10\n",
            "stat_points = 10\nkurian_strength = 70\n",
        ),
    ] {
        assert!(
            ro_import::mapping::parse_mapping("class_start", &text, &registry).is_err(),
            "{text}"
        );
    }
}

#[test]
fn inputs_that_changed_are_refused() {
    // a second start actor for nation 1, and none for nation 2
    let error = refusal_of(|i| {
        i.actor("LunaskarCastleTown1")["LevelNumber"] = Value::from(7000);
    });
    assert!(
        error.contains("nation 1 has two start locations"),
        "{error}"
    );
    let error = refusal_of(|i| {
        i.actor("ProteanCastleTown1_1")["LevelNumber"] = Value::from(0);
    });
    assert!(error.contains("nation 2 has no start location"), "{error}");
    // a column of the race table nobody has looked at
    let error = refusal_of(|i| {
        i.race_rows()["3"]["IsDefault"] = Value::Bool(true);
    });
    assert!(error.contains("IsDefault"), "{error}");
    // a race that is not in the catalog enum, and one that is there twice
    let error = refusal_of(|i| {
        i.race_rows()["3"]["Race"] = Value::from("ClassRace::Dwarf");
    });
    assert!(error.contains("ClassRace::Dwarf"), "{error}");
    let error = refusal_of(|i| {
        let row = i.race_rows()["3"].clone();
        i.race_rows().insert("99".to_owned(), row);
    });
    assert!(error.contains("race 3 has two rows"), "{error}");
    // an empty race table must not look like a client without races
    let error = refusal_of(|i| i.race_rows().clear());
    assert!(error.contains("found 1 records and 0 rows"), "{error}");
}

#[test]
fn coefficient_rows_that_do_not_fit_the_formulas_are_refused() {
    // both mana factors zero, and both non-zero: the formula would be ambiguous
    let error = refusal_of(|i| {
        let rows = &mut i.coefficient;
        coefficient_row(rows, 106)["Sp"] = Value::from(0.0);
    });
    assert!(
        error.contains("class 106: exactly one of Mp and Sp must be non-zero"),
        "{error}"
    );
    let error = refusal_of(|i| {
        let rows = &mut i.coefficient;
        coefficient_row(rows, 110)["Sp"] = Value::from(0.003);
    });
    assert!(
        error.contains("class 110: exactly one of Mp and Sp must be non-zero"),
        "{error}"
    );
    // a start class without its row
    let error = refusal_of(|i| i.coefficient.retain(|row| row["sClassNum"] != 210));
    assert!(
        error.contains("class 210 has no COEFFICIENT row"),
        "{error}"
    );
    // a start class with two rows
    let error = refusal_of(|i| {
        let rows = &mut i.coefficient;
        let second = coefficient_row(rows, 112).clone();
        rows.push(second);
    });
    assert!(
        error.contains("class 112 has a second COEFFICIENT row"),
        "{error}"
    );
}
