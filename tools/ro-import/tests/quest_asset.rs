//! Extractor `quest_asset` (`docs/data/tables/quest.md` section 7) on small hand-written records, read
//! through the real mappings of group 14d: every part, the class defaults, the value conversions, the
//! dropped list and the refusals. No database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::Fixture;
use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::ident::TableName;
use ro_import::mapping::{Mapping, parse_mapping};
use ro_import::source::{IdMaps, SourceFacts, read_table};
use ro_import::value::Cell;

const FILE: &str = "data/quests/pak_quest_assets.jsonl";
const PATH_A: &str = "/Game/MMO/Quests/T/A.A";
const PATH_B: &str = "/Game/MMO/Quests/T/B.B";
const PATH_S: &str = "/Game/MMO/Quests/PlayerSkillQuest/S.S";

fn text(value: &str) -> String {
    format!(r#"{{"Namespace":"","Key":"K","SourceString":"{value}","LocalizedString":"{value}"}}"#)
}

fn quest_record(name: &str, properties: &str) -> String {
    format!(
        r#"{{"path":"RiseOnline/Content/MMO/Quests/T/{name}.uasset","exports":[{{"Type":"Quest","Name":"{name}","Flags":"RF_Public","Class":"UScriptClass'Quest'","Package":"/Game/MMO/Quests/T/{name}","Properties":{{{properties}}}}}]}}"#
    )
}

/// Quest A with every list, Quest B with only the required properties, a skill quest and a widget.
fn records() -> Vec<String> {
    let kill_task = format!(
        r#"{{"CharacterToKillID":2,"SecondaryAlternativeCharacterToKillID":0,"TertiaryAlternativeCharacterToKillID":0,"QuaternaryAlternativeCharacterToKillID":0,"FifthAlternateCharacterToKillID":0,"SixthAlternateCharacterToKillID":0,"KillName":{},"NumberOfKills":20,"NumberOfKillsMageClassShield":20,"NumberOfKillsMageClassStaff":20,"NumberOfKillsRogueClassArcher":20,"NumberOfKillsRogueClassAssassin":16,"SlotName":[{},{}],"NpcName":{{"CultureInvariantString":null}},"HourLimitlyTask":false,"MinHourLimit":0,"MaxHourLimit":0}}"#,
        text("Protean"),
        text("SlotOne"),
        text("SlotTwo")
    );
    let bring_task = format!(
        r#"{{"ItemToBringItemID":910253000,"AmountToBring":7,"SlotName":[{{"CultureInvariantString":null}}],"NpcName":{}}}"#,
        text("Merchant")
    );
    let a = format!(
        r#""AssetPath":"{PATH_A}","Name":{},"TextOffered":{},"QuestHash":7,"QuestNation":1,"RegionalLimit":"EQuestAreaType::MonsterKillArea","LockQuest":{{"ObjectName":"Quest'B'","ObjectPath":"/Game/MMO/Quests/T/B.0"}},"AllItemGive":false,"KillTasks":[{kill_task}],"BringTasks":[{bring_task}],"RewardsItemList":[{{"ItemId":385070000,"Amount":1,"Duration":0,"PlayerClassType":0,"GiveFlag":10,"GiveHours":0,"ExpirationTime":1440}}],"NeedEquipments":[{{"EquipmentSlots":[21],"ItemIDs":[620012034,620012035]}}],"NeedPremiums":["EPremiumType::XPPremium"],"NeedZones":[5000]"#,
        text("Quest A"),
        text("Offer A")
    );
    let b = format!(
        r#""AssetPath":"{PATH_B}","Name":{},"QuestHash":8"#,
        text("Quest B")
    );
    let skill = r#"{"path":"RiseOnline/Content/MMO/Quests/PlayerSkillQuest/S.uasset","exports":[{"Type":"SkillQuest","Name":"S","Flags":"RF_Public","Class":"UScriptClass'SkillQuest'","Package":"/Game/MMO/Quests/PlayerSkillQuest/S","Properties":{"SkillId":30162744,"QuestNation":"Nation::KARUS","QuestClassPlayer":"EPlayerClass::Archmage","GoldReward":20000000,"RewardItem":[{"ItemId":389044000,"Amount":20}],"SecondaryRewardItem":[{"ItemId":389045000,"Amount":1}]}}]}"#;
    let widget = r#"{"path":"RiseOnline/Content/MMO/UI/W.uasset","exports":[{"Type":"CanvasPanel","Name":"C","Anything":{"x":[1,2]}},{"Type":"Image","Name":"I"}]}"#;
    // B before A in the file: the output follows the byte order of the paths
    vec![
        widget.to_owned(),
        quest_record("B", &b),
        skill.to_owned(),
        quest_record("A", &a),
    ]
}

fn fixture(records: &[String]) -> Fixture {
    let mut fixture = Fixture::new();
    let mut text = records.join("\n");
    text.push('\n');
    fixture.file(FILE, text);
    fixture
}

fn mapping(table: &str) -> Mapping {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/data/mapping")
        .join(format!("{table}.toml"));
    let text = fs::read_to_string(path).unwrap();
    parse_mapping(table, &text, &ExtractorRegistry::builtin()).unwrap_or_else(|e| panic!("{e:?}"))
}

fn id_maps() -> IdMaps {
    IdMaps::default().with(
        &TableName::parse("content.quest_map").unwrap(),
        [(PATH_A.to_owned(), 1), (PATH_B.to_owned(), 2)],
    )
}

fn read(fixture: &Fixture, table: &str) -> Result<(Vec<Vec<Cell>>, SourceFacts), ImportError> {
    let registry = ExtractorRegistry::builtin();
    let mut rows = Vec::new();
    let facts = read_table(
        &mapping(table),
        &fixture.snapshot(),
        &registry,
        &id_maps(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok((rows, facts))
}

/// The rows of a table as `column=value` texts, in mapping order.
fn rows(table: &str) -> Vec<Vec<String>> {
    let mapping = mapping(table);
    let (rows, _) = read(&fixture(&records()), table).unwrap();
    rows.iter()
        .map(|row| {
            mapping
                .columns
                .iter()
                .zip(row)
                .map(|(c, cell)| format!("{}={cell}", c.target))
                .collect()
        })
        .collect()
}

fn texts(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

#[test]
fn the_quest_part_converts_values_and_fills_class_defaults() {
    let rows = rows("quest");
    assert_eq!(rows.len(), 2);
    let a = &rows[0];
    let b = &rows[1];
    // ordered by pak path: A before B
    assert_eq!(a[0], "quest_id=1");
    assert_eq!(b[0], "quest_id=2");
    let pick = |row: &Vec<String>, names: &[&str]| -> Vec<String> {
        names
            .iter()
            .map(|n| {
                row.iter()
                    .find(|v| v.split('=').next() == Some(*n))
                    .unwrap()
                    .clone()
            })
            .collect()
    };
    let columns = [
        "name",
        "text_offered",
        "text_dialog",
        "lock_quest_id",
        "quest_nation",
        "regional_limit",
        "quest_system_type",
        "is_party",
        "is_all_item_give",
        "slot_teleport_add_cooldown",
        "quest_hash",
        "friend_quest_hash",
        "quest_zones",
    ];
    assert_eq!(
        pick(a, &columns),
        texts(&[
            "name=Quest A",
            "text_offered=Offer A",
            "text_dialog=",
            "lock_quest_id=2",
            "quest_nation=1",
            "regional_limit=2",
            "quest_system_type=1",
            "is_party=true",
            "is_all_item_give=false",
            "slot_teleport_add_cooldown=30",
            "quest_hash=7",
            "friend_quest_hash=0",
            "quest_zones=",
        ])
    );
    assert_eq!(
        pick(b, &columns),
        texts(&[
            "name=Quest B",
            "text_offered=",
            "text_dialog=",
            "lock_quest_id=NULL",
            "quest_nation=0",
            "regional_limit=0",
            "quest_system_type=1",
            "is_party=true",
            "is_all_item_give=true",
            "slot_teleport_add_cooldown=30",
            "quest_hash=8",
            "friend_quest_hash=0",
            "quest_zones=",
        ])
    );
    // vacuum guard: all 43 columns of both rows
    assert_eq!(a.len() + b.len(), 86);
}

#[test]
fn every_list_part_explodes_its_list() {
    assert_eq!(
        rows("quest_kill_task"),
        [texts(&[
            "quest_id=1",
            "task_number=0",
            "character_to_kill_id=2",
            "secondary_alternative_character_to_kill_id=0",
            "tertiary_alternative_character_to_kill_id=0",
            "quaternary_alternative_character_to_kill_id=0",
            "fifth_alternate_character_to_kill_id=0",
            "sixth_alternate_character_to_kill_id=0",
            "kill_name=Protean",
            "number_of_kills=20",
            "number_of_kills_mage_class_shield=20",
            "number_of_kills_mage_class_staff=20",
            "number_of_kills_rogue_class_archer=20",
            "number_of_kills_rogue_class_assassin=16",
            "npc_name=",
            "is_hour_limited=false",
            "minimum_hour_limit=0",
            "maximum_hour_limit=0",
        ])]
    );
    assert_eq!(
        rows("quest_kill_task_slot"),
        [
            texts(&[
                "quest_id=1",
                "task_number=0",
                "slot_number=0",
                "slot_name=SlotOne"
            ]),
            texts(&[
                "quest_id=1",
                "task_number=0",
                "slot_number=1",
                "slot_name=SlotTwo"
            ]),
        ]
    );
    assert_eq!(
        rows("quest_bring_task"),
        [texts(&[
            "quest_id=1",
            "task_number=0",
            "item_id=910253000",
            "amount_to_bring=7",
            "npc_name=Merchant",
        ])]
    );
    assert_eq!(
        rows("quest_bring_task_slot"),
        [texts(&[
            "quest_id=1",
            "task_number=0",
            "slot_number=0",
            "slot_name="
        ])]
    );
    assert_eq!(
        rows("quest_reward_item"),
        [texts(&[
            "quest_id=1",
            "reward_number=0",
            "item_id=385070000",
            "amount=1",
            "duration=0",
            "player_class_type=0",
            "give_flag=10",
            "give_hours=0",
            "expiration_time=1440",
        ])]
    );
    assert_eq!(
        rows("quest_required_equipment"),
        [
            texts(&[
                "quest_id=1",
                "requirement_number=0",
                "equipment_slot=21",
                "item_id=620012034"
            ]),
            texts(&[
                "quest_id=1",
                "requirement_number=0",
                "equipment_slot=21",
                "item_id=620012035"
            ]),
        ]
    );
    assert_eq!(
        rows("quest_required_premium"),
        [texts(&["quest_id=1", "premium_type=4"])]
    );
    assert_eq!(
        rows("quest_required_zone"),
        [texts(&["quest_id=1", "zone_id=5000"])]
    );
}

#[test]
fn skill_quests_give_their_skill_and_both_ways_of_paying() {
    assert_eq!(
        rows("skill_quest"),
        [texts(&[
            "magic_id=30162744",
            &format!("asset_path={PATH_S}"),
            "quest_nation=1",
            "quest_class_player=110",
            "quest_player_level=80",
            "gold_cost=20000000",
            "secondary_gold_cost=0",
        ])]
    );
    assert_eq!(
        rows("skill_quest_cost_item"),
        [
            texts(&[
                "magic_id=30162744",
                "item_group=1",
                "item_number=0",
                "item_id=389044000",
                "amount=20"
            ]),
            texts(&[
                "magic_id=30162744",
                "item_group=2",
                "item_number=0",
                "item_id=389045000",
                "amount=1"
            ]),
        ]
    );
}

#[test]
fn the_dropped_list_names_every_path_that_is_not_imported() {
    let (_, facts) = read(&fixture(&records()), "quest").unwrap();
    let dropped: Vec<(&str, u64)> = facts
        .dropped
        .iter()
        .map(|d| (d.path.as_str(), d.count))
        .collect();
    assert_eq!(
        dropped,
        [
            ("exports[*]", 2),
            ("exports[*].Class", 3),
            ("exports[*].Flags", 3),
            ("exports[*].Properties.BringTasks[*].NpcName.Key", 1),
            (
                "exports[*].Properties.BringTasks[*].NpcName.LocalizedString",
                1
            ),
            ("exports[*].Properties.BringTasks[*].NpcName.Namespace", 1),
            (
                "exports[*].Properties.BringTasks[*].SlotName[*].CultureInvariantString",
                1
            ),
            ("exports[*].Properties.KillTasks[*].KillName.Key", 1),
            (
                "exports[*].Properties.KillTasks[*].KillName.LocalizedString",
                1
            ),
            ("exports[*].Properties.KillTasks[*].KillName.Namespace", 1),
            (
                "exports[*].Properties.KillTasks[*].NpcName.CultureInvariantString",
                1
            ),
            ("exports[*].Properties.KillTasks[*].SlotName[*].Key", 2),
            (
                "exports[*].Properties.KillTasks[*].SlotName[*].LocalizedString",
                2
            ),
            (
                "exports[*].Properties.KillTasks[*].SlotName[*].Namespace",
                2
            ),
            ("exports[*].Properties.Name.Key", 2),
            ("exports[*].Properties.Name.LocalizedString", 2),
            ("exports[*].Properties.Name.Namespace", 2),
            ("exports[*].Properties.TextOffered.Key", 1),
            ("exports[*].Properties.TextOffered.LocalizedString", 1),
            ("exports[*].Properties.TextOffered.Namespace", 1),
        ]
    );
}

/// The error of reading `table` from the records with `change` applied to quest A.
fn refusal(table: &str, change: impl Fn(&str) -> String) -> String {
    let mut records = records();
    records[3] = change(&records[3]);
    match read(&fixture(&records), table) {
        Err(error) => error.to_string(),
        Ok((rows, _)) => panic!("accepted: {rows:?}"),
    }
}

#[test]
fn values_the_extractor_cannot_handle_are_row_errors() {
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "an unknown property",
            refusal("quest", |r| {
                r.replace("\"QuestHash\":7", "\"QuestHash\":7,\"NewThing\":1")
            }),
            "unknown property `NewThing`",
        ),
        (
            "a missing struct key",
            refusal("quest_reward_item", |r| r.replace("\"GiveHours\":0,", "")),
            "missing [\"GiveHours\"]",
        ),
        (
            "an unknown enum member",
            refusal("quest", |r| r.replace("MonsterKillArea", "SkyArea")),
            "EQuestAreaType::SkyArea",
        ),
        (
            "another enum's member",
            refusal("quest_required_premium", |r| {
                r.replace("EPremiumType::XPPremium", "Nation::KARUS")
            }),
            "not a member name of enum EPremiumType",
        ),
        (
            "an integer where text is expected",
            refusal("quest", |r| {
                r.replace("\"QuestHash\":7", "\"QuestHash\":\"7\"")
            }),
            "expected an integer",
        ),
        (
            "a localized string that differs",
            refusal("quest", |r| {
                r.replacen(
                    "\"LocalizedString\":\"Quest A\"",
                    "\"LocalizedString\":\"Gorev A\"",
                    1,
                )
            }),
            "differs from SourceString",
        ),
        (
            "an unknown text shape",
            refusal("quest", |r| {
                r.replace("\"TextOffered\":{", "\"TextOffered\":{\"TableId\":1,")
            }),
            "unknown text shape",
        ),
        (
            "an asset path other than the object path",
            refusal("quest", |r| {
                r.replace(
                    "\"AssetPath\":\"/Game/MMO/Quests/T/A.A\"",
                    "\"AssetPath\":\"/Game/X.X\"",
                )
            }),
            "AssetPath differs from the object path",
        ),
        (
            "a reference whose name and path disagree",
            refusal("quest", |r| r.replace("Quest'B'", "Quest'C'")),
            "disagree",
        ),
        (
            "a missing required property",
            refusal("quest", |r| {
                r.replace("\"QuestHash\":7,", "")
                    .replace(&format!("\"Name\":{},", text("Quest A")), "")
            }),
            "property `Name` is missing",
        ),
        (
            "an empty item list of a required equipment",
            refusal("quest_required_equipment", |r| {
                r.replace("[620012034,620012035]", "[]")
            }),
            "counts as fulfilled",
        ),
        (
            "more than five kill tasks",
            refusal("quest_kill_task", |r| {
                let start = r.find("\"KillTasks\":[").unwrap() + "\"KillTasks\":[".len();
                let end = r.find("],\"BringTasks\"").unwrap();
                let task = &r[start..end];
                let six = [task; 6].join(",");
                format!("{}{six}{}", &r[..start], &r[end..])
            }),
            "6 kill tasks",
        ),
        (
            "a quest package with two exports",
            refusal("quest", |r| r.replace("}]}", "},{\"Type\":\"Image\"}]}")),
            "exactly one is expected",
        ),
        (
            "a path that occurs twice",
            refusal("quest", |r| r.replace("T/A.uasset", "T/B.uasset")),
            "occurs twice",
        ),
    ];
    for (case, message, expected) in &cases {
        assert!(message.contains(expected), "{case}: {message}");
    }
    assert_eq!(cases.len(), 14);
}

#[test]
fn an_unknown_part_is_refused() {
    let quest = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mapping/quest.toml"),
    )
    .unwrap()
    .replace("part = \"quest\"", "part = \"quests\"");
    let registry = ExtractorRegistry::builtin();
    let mapping = parse_mapping("quest", &quest, &registry).unwrap();
    let result = read_table(
        &mapping,
        &fixture(&records()).snapshot(),
        &registry,
        &id_maps(),
        &mut |_| Ok(()),
    );
    match result {
        Err(ImportError::Extractor { problem, .. }) => {
            assert!(problem.contains("unknown part `quests`"), "{problem}");
        }
        other => panic!("{other:?}"),
    }
}
