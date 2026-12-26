//! The simulated characters.

use crate::content::{CHARACTER_LEVEL, STATS, Skill, ZONE};
use ro_content::{Nation, PlayerClass, Race};
use ro_db::{
    Appearance, MORPH_ARRAY_LEN, NewCharacter, SKILL_POINT_COLUMNS, StartGrant, StartShortcut,
};

/// The nation, race and class of a warrior of the first or the second nation.
pub fn warrior(second_nation: bool) -> (Nation, Race, PlayerClass) {
    if second_nation {
        (
            Nation::Elmorad,
            Race::HumanWarriorMale,
            PlayerClass::ProteanKnight,
        )
    } else {
        (Nation::Karus, Race::OrcWarriorMale, PlayerClass::Warlord)
    }
}

/// The `n`-th character: a warrior of the first or second nation with its class's three skills on its
/// bar.
pub fn new_character(n: usize, second_nation: bool) -> NewCharacter {
    let (nation, race, class) = warrior(second_nation);
    let [strength, stamina, dexterity, intelligence, charisma] = STATS;
    let shortcuts = (0_i16..)
        .zip(Skill::ALL)
        .map(|(slot, skill)| StartShortcut {
            bar: 0,
            slot,
            magic_id: skill.id(class),
        })
        .collect();
    NewCharacter {
        // Set by the caller.
        account: ro_util::AccountId(0),
        name: format!("Bench{n:05}"),
        nation: i32::from(u8::from(nation)),
        race: i32::from(u8::from(race)),
        class: i32::from(u8::from(class)),
        level: CHARACTER_LEVEL,
        experience: 0,
        // More than any character has: the entry cuts both to the computed maximum.
        health: 1_000_000,
        mana: 1_000_000,
        strength,
        stamina,
        dexterity,
        intelligence,
        charisma,
        stat_points: 0,
        skill_points: [0; SKILL_POINT_COLUMNS],
        zone_id: ZONE.0,
        position: glam::Vec3::ZERO,
        rotation_yaw: 90.0,
        appearance: Appearance {
            skin_color_index: 0,
            eye_index: 2,
            hair_index: 1,
            hair_color: -16_777_216,
            eye_color: -1,
            lip_edge_color: 0,
            lip_center_color: 0,
            eye_shadow_color: 0,
            eyelash_color: 0,
            head_tattoo_image_index: 255,
            tattoo_color: 0,
            mask_scalar: 10,
            fade_distance: 100,
            morph_array: vec![0; MORPH_ARRAY_LEN],
        },
        start: StartGrant {
            shortcuts,
            ..StartGrant::default()
        },
        guessed_fields: Vec::new(),
    }
}
