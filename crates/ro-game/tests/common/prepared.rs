//! Prepared characters of the death match for the tests (`content.deathmatch_character_data`, Phase 7
//! Task 17): the shape and the points of the client's rows, with items of the test content.
#![allow(dead_code)]

use ro_content::deathmatch::DeathmatchRow;

/// Level 85, set 1.
pub const WARRIOR: i32 = 1001;
/// Level 85, set 1.
pub const MAGE: i32 = 3001;

/// One entry of an item document.
fn entry(item: i32, slot: u16, amount: u32) -> String {
    let lock = r#"{"isSlotEmpty": false,"isSlotOpen": false,"slotType": "LOCK","slotValue": 0}"#;
    format!(
        r#"{{"itemNum": {item},"amount": {amount},"slotNumber": {slot},"duration": 1,"remainingRentalTime": 0,"expirationTime": 0,"ruin":{{"slot1":{{"isSlotEmpty": false,"isSlotOpen": true,"slotType": "STRSTAT","slotValue": 4}},"slot2":{lock},"slot3":{lock},"slot4":{lock}}},"serialNum": "3301791363606759235","bFlag": 0}}"#
    )
}

/// The document of `(item, slot, pieces)`; every entry has the same serial, as the client's rows share
/// theirs.
fn document(items: &[(i32, u16, u32)]) -> String {
    let entries: Vec<String> = items.iter().map(|(i, s, n)| entry(*i, *s, *n)).collect();
    format!(r#"{{"slots": [{}]}}"#, entries.join(","))
}

fn bar(skills: &[i32]) -> String {
    let entries: Vec<String> = skills
        .iter()
        .enumerate()
        .map(|(slot, skill)| format!(r#"{{"colum":0,"slot":{slot},"skillNo":{skill}}}"#))
        .collect();
    format!(r#"{{"eventSkillBar":[{}]}}"#, entries.join(","))
}

/// "Warrior Attack" of level 85 with `worn` on the weapon hand (slot 6) and `carried` in the inventory.
pub fn warrior(worn: i32, carried: &[(i32, u16, u32)], skills: &[i32]) -> DeathmatchRow {
    DeathmatchRow {
        set: 1,
        job: WARRIOR,
        name: "Warrior Attack".to_owned(),
        level: 85,
        awake_level: 10,
        skill_points: [0, 0, 0, 0, 0, 85, 50, 0, 17, 0, 0],
        strength: 255,
        stamina: 197,
        dexterity: 60,
        intelligence: 50,
        charisma: 40,
        skill_bar: bar(skills),
        inventory: document(carried),
        equipment: document(&[(worn, 6, 1)]),
        bags: String::new(),
    }
}

/// "Mage Offensive (Flame + Ice)" of level 85, without items.
pub fn mage(skills: &[i32]) -> DeathmatchRow {
    DeathmatchRow {
        job: MAGE,
        name: "Mage Offensive (Flame + Ice)".to_owned(),
        skill_points: [0, 0, 0, 0, 0, 85, 42, 0, 25, 0, 0],
        strength: 50,
        stamina: 107,
        dexterity: 50,
        intelligence: 140,
        charisma: 255,
        skill_bar: bar(skills),
        inventory: document(&[]),
        equipment: document(&[]),
        ..warrior(0, &[], &[])
    }
}
