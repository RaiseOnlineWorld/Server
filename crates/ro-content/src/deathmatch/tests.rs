use super::*;
use crate::item::{Item, ItemDef};

const SWORD: i32 = 120_250_009;
const POTION: i32 = 389_020_000;

fn items() -> ItemTable {
    let item = |id: i32| {
        ItemDef::from_item(Item {
            item_id: ItemId(id),
            extension_number: 0,
            name: format!("item {id}"),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 0,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 10_000,
            countable: 0,
        })
    };
    ItemTable::new(vec![item(SWORD), item(POTION)], Vec::new())
}

/// One entry of an item document, in the client's own spelling.
fn entry(item: i32, slot: i32, amount: u32) -> String {
    let lock = r#"{"isSlotEmpty": true,"isSlotOpen": false,"slotType": "LOCK","slotValue": 0}"#;
    format!(
        r#"{{"itemNum": {item},"amount": {amount},"slotNumber": {slot},"duration": 17000,"remainingRentalTime": 0,"expirationTime": 0,"ruin":{{"slot1":{{"isSlotEmpty": false,"isSlotOpen": true,"slotType": "ATTACKBONUS","slotValue": 2}},"slot2":{lock},"slot3":{lock},"slot4":{lock}}},"serialNum": "3301791363606759235","bFlag": 0}}"#
    )
}

fn document(entries: &[String]) -> String {
    format!(r#"{{"slots": [{}]}}"#, entries.join(","))
}

/// A record of the hex form.
fn record(bar: u8, slot: u8, skill: i32) -> String {
    let [a, b, c, d] = skill.to_le_bytes();
    format!("{bar:02X}{slot:02X}0000{a:02X}{b:02X}{c:02X}{d:02X}")
}

fn row() -> DeathmatchRow {
    DeathmatchRow {
        set: 1,
        job: 1001,
        name: "Warrior Attack".to_owned(),
        level: 85,
        awake_level: 10,
        skill_points: [0, 0, 0, 0, 0, 85, 50, 0, 17, 0, 0],
        strength: 255,
        stamina: 197,
        dexterity: 60,
        intelligence: 50,
        charisma: 40,
        skill_bar: format!("0x{}{}", record(0, 0, 30_075_584), record(0, 1, 0)),
        inventory: document(&[entry(POTION, 3, 500)]),
        equipment: document(&[entry(SWORD, 6, 1)]),
        bags: String::new(),
    }
}

fn table(rows: Vec<DeathmatchRow>) -> DeathmatchTable {
    DeathmatchTable::new(rows, &items()).unwrap()
}

/// The column and the text of the refusal of a row changed by `change`.
fn refused(change: impl FnOnce(&mut DeathmatchRow)) -> (&'static str, String) {
    let mut row = row();
    change(&mut row);
    match DeathmatchTable::new(vec![row], &items()).unwrap_err() {
        ContentError::InvalidValue {
            table: TABLE,
            column,
            value: InvalidValue::Text(text),
        } => (column, text),
        other => panic!("{other}"),
    }
}

#[test]
fn a_row_becomes_a_character() {
    let table = table(vec![row()]);
    let character = table.get(1, 1001, 85).unwrap();
    assert_eq!(character.class, CharacterClass::Warrior);
    assert_eq!((character.level, character.awake_level), (85, 10));
    assert_eq!(character.skill_points[5], 85);
    assert_eq!((character.strength, character.charisma), (255, 40));
    assert_eq!(
        character.skill_bar,
        [PreparedShortcut {
            bar: 0,
            slot: 0,
            skill: MagicId(30_075_584),
        }],
        "skill 0 is an empty place"
    );
    let lock = PreparedRune {
        is_empty: true,
        is_open: false,
        kind: ERuinType::Lock,
        value: 0,
    };
    let attack = PreparedRune {
        is_empty: false,
        is_open: true,
        kind: ERuinType::Attackbonus,
        value: 2,
    };
    assert_eq!(
        character.equipment,
        [PreparedItem {
            slot: 6,
            item: ItemId(SWORD),
            amount: 1,
            duration: 17_000,
            runes: [attack, lock, lock, lock],
        }]
    );
    assert_eq!(
        (character.inventory[0].slot, character.inventory[0].amount),
        (3, 500)
    );
}

#[test]
fn hex_and_json_bars_read_the_same_shape() {
    // The client's order is by bar and slot; the reader does not count on it.
    let hex = format!(
        "0x{}{}{}{}",
        record(7, 9, 30_324_267),
        record(0, 0, 30_075_584),
        record(0, 1, 0),
        record(2, 3, 30_028_174),
    );
    let json = r#"{"eventSkillBar":[{"colum":7,"slot":9,"skillNo":30324267},{"colum":0,"slot":0,"skillNo":30075584},{"colum":0,"slot":1,"skillNo":0},{"colum":2,"slot":3,"skillNo":30028174}]}"#;
    let place = |bar, slot, skill| PreparedShortcut {
        bar,
        slot,
        skill: MagicId(skill),
    };
    let expected = vec![
        place(0, 0, 30_075_584),
        place(2, 3, 30_028_174),
        place(7, 9, 30_324_267),
    ];
    assert_eq!(read_skill_bar(&hex), Ok(expected.clone()));
    assert_eq!(read_skill_bar(&hex.to_lowercase()), Ok(expected.clone()));
    assert_eq!(read_skill_bar(json), Ok(expected));
}

/// The first record of a stored bar, byte for byte: 0 0 0 0, then 30320524 little endian.
#[test]
fn a_skill_is_little_endian() {
    assert_eq!(record(0, 0, 30_320_524), "000000008CA7CE01");
    assert_eq!(
        read_skill_bar("0x000000008CA7CE01").unwrap()[0].skill,
        MagicId(30_320_524)
    );
}

#[test]
fn a_broken_bar_is_refused() {
    for (bar, why) in [
        (String::new(), "no hex text"),
        ("0x0000".to_owned(), "no whole records"),
        ("0x0".to_owned(), "no whole records"),
        (format!("0x{}", "+0".repeat(8)), "no hex digit"),
        (format!("0x{}", record(8, 0, 1)), "bar 8 slot 0"),
        (format!("0x{}", record(0, 10, 1)), "bar 0 slot 10"),
        (
            format!("0x{}{}", record(1, 1, 5), record(1, 1, 0)),
            "bar 1 slot 1",
        ),
        (format!("0x{}", record(0, 0, -1)), "skill -1"),
        (
            r#"{"eventSkillBar":[{"colum":-1,"slot":0,"skillNo":1}]}"#.to_owned(),
            "bar -1 slot 0",
        ),
        (
            r#"{"eventSkillBar":[{"column":0,"slot":0,"skillNo":1}]}"#.to_owned(),
            "unknown field",
        ),
    ] {
        let (column, text) = refused(|row| row.skill_bar = bar.clone());
        assert_eq!(column, "skill_bar_data", "{bar}");
        assert!(text.contains(why), "{bar}: {text}");
        assert!(text.starts_with("set 1, job 1001, level 85: "), "{text}");
    }
}

#[test]
fn a_broken_item_is_refused() {
    let good = entry(SWORD, 6, 1);
    for (items, why) in [
        (String::new(), "no item document"),
        (document(&[entry(1, 6, 1)]), "item 1 is not"),
        (document(&[entry(SWORD, -1, 1)]), "slot -1"),
        (document(&[good.clone(), good.clone()]), "slot 6"),
        (document(&[entry(SWORD, 6, 0)]), "no pieces"),
        (
            document(&[good.replace(r#""bFlag": 0"#, r#""bFlag": 1"#)]),
            "flag",
        ),
        (
            document(&[good.replace(r#""expirationTime": 0"#, r#""expirationTime": 9"#)]),
            "expires",
        ),
        (
            document(&[good.replace("ATTACKBONUS", "LUCK")]),
            "unknown rune type LUCK",
        ),
    ] {
        let (column, text) = refused(|row| row.equipment = items.clone());
        assert_eq!(column, "equipment_slots");
        assert!(text.contains(why), "{why}: {text}");
    }
    assert_eq!(
        refused(|row| row.inventory = document(&[entry(1, 0, 1)])).0,
        "inventory_slots"
    );
    assert_eq!(refused(|row| row.bags = "[]".to_owned()).0, "bag_slots");
}

#[test]
fn a_job_names_a_class_and_a_level_fits() {
    let class = |job| {
        table(vec![DeathmatchRow { job, ..row() }])
            .get(1, job, 85)
            .unwrap()
            .class
    };
    assert_eq!(class(2002), CharacterClass::Rogue);
    assert_eq!(class(3006), CharacterClass::Mage);
    assert_eq!(class(4007), CharacterClass::Priest);
    for job in [0, 999, 5001, -1001] {
        assert_eq!(refused(|row| row.job = job).0, "job_id", "{job}");
    }
    for level in [0, -1, 256] {
        assert_eq!(refused(|row| row.level = level).0, "level", "{level}");
    }
}

#[test]
fn a_choice_is_of_one_set_and_one_level() {
    let of = |set, job, level| DeathmatchRow {
        set,
        job,
        level,
        ..row()
    };
    let table = table(vec![
        of(1, 2001, 85),
        of(1, 1001, 85),
        of(2, 1001, 65),
        of(0, 4005, 85),
        of(0, 4005, 65),
    ]);
    let jobs = |set, level| -> Vec<i32> { table.choices(set, level).map(|c| c.job).collect() };
    assert_eq!(jobs(1, 85), [1001, 2001]);
    assert_eq!(jobs(1, 65), [0_i32; 0]);
    assert_eq!(jobs(2, 65), [1001]);
    assert_eq!(jobs(0, 65), [4005]);
    assert_eq!(table.len(), 5);
}
