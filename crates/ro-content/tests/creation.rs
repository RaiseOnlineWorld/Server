//! Character creation rules and level-1 values (Phase 1 Task 20) on content built in memory
//! (`ContentBuilder`): the request checks, the level-1 values per class (`docs/phase-1/character-values.md`,
//! class_start.md §1c), the placement within the start radius (K98 O-3), the start template (K98 O-2,
//! K101) and its checks, and the whole creation through the in-memory repository.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::sync::Arc;

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::creation::{
    CreateRejection, CreateRequest, NO_TATTOO, derived_max_health, derived_max_mana,
    initial_character, validate, validate_name,
};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    AppearanceList, AppearanceOption, CharacterClass, CharacterNewItem, CharacterNewShortcut,
    CharacterNewValue, ClassCoefficient, ClassStart, Content, ContentError, Item, LevelSelection,
    MorphLimit, Nation, PlayerClass, Race, StartPoint, StartTemplateProblem, TattooOption,
    ValueStatus, ZoneDefinition, ZoneLevel,
};
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo,
    PasswordHash, valid_character_name,
};
use ro_protocol::enums::{
    ELogTimingProcessSourceType, EMorfKey, EPremiumType, ItemFlag, RoomType, ServerEconomyReason,
    ZoneAbilityType,
};
use ro_util::{AccountId, ClientBuild, ItemId, ManualClock, ZoneId};

const DORION: i32 = 7000;
const KARUS_CENTER: Vec3 = Vec3::new(-103_610.45, -2891.3936, -56.871857);
const KARUS_RADIUS: f32 = 1880.2515;
const ELMORAD_CENTER: Vec3 = Vec3::new(-103_930.125, -2871.0452, -65.7056);
const ELMORAD_RADIUS: f32 = 1236.185;
/// Options per creator list and race in the test content: positions 0..LIST_LEN.
const LIST_LEN: i32 = 3;

/// Real factors of `live_ram_COEFFICIENT.jsonl` (build 2026-12-04): (class, hp, mp, SP).
const COEFFICIENTS: [(i32, f32, f32, f32); 9] = [
    (106, 0.0026, 0.0, 0.003),
    (108, 0.0015, 0.0, 0.003),
    (110, 0.001, 0.0018, 0.0),
    (112, 0.0015, 0.0015, 0.0),
    // Kurian: a COEFFICIENT row exists (copy of a warrior row), no class_start row (K45).
    (113, 0.0015, 0.0, 0.0015),
    (206, 0.0026, 0.0, 0.003),
    (208, 0.0015, 0.0, 0.003),
    (210, 0.001, 0.0018, 0.0),
    (212, 0.0015, 0.0015, 0.0),
];

fn coefficient(class_code: i32, hp: f32, mp: f32, sp: f32) -> ClassCoefficient {
    ClassCoefficient {
        class_code,
        short_sword: 0.0,
        sword: 0.0,
        axe: 0.0,
        club: 0.0,
        spear: 0.0,
        pole: 0.0,
        staff: 0.0,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: hp,
        intelligence_mana_factor: mp,
        stamina_mana_factor: sp,
        defense_factor: 1.0,
        hit_rate: 0.0,
        evasion_rate: 0.0,
    }
}

/// Stats, points, HP, MP and status per class family as `content.class_start` holds them
/// (class_start.md §1c table): STR, STA, DEX, INT, CHA, points, HP, MP, stat status, vital status.
type Family = (
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    ValueStatus,
    ValueStatus,
);
const WARRIOR: Family = (
    70,
    70,
    60,
    50,
    40,
    10,
    41,
    21,
    ValueStatus::Observed,
    ValueStatus::Observed,
);
const ROGUE: Family = (
    60,
    55,
    70,
    55,
    50,
    10,
    36,
    16,
    ValueStatus::Guessed,
    ValueStatus::Observed,
);
const MAGE: Family = (
    50,
    40,
    50,
    75,
    75,
    10,
    32,
    62,
    ValueStatus::Guessed,
    ValueStatus::Guessed,
);
const PRIEST: Family = (
    50,
    60,
    55,
    75,
    50,
    10,
    38,
    62,
    ValueStatus::Guessed,
    ValueStatus::Guessed,
);

fn start(
    race: Race,
    nation: Nation,
    character_class: CharacterClass,
    class: PlayerClass,
    f: Family,
) -> ClassStart {
    let (center, radius) = match nation {
        Nation::Elmorad => (ELMORAD_CENTER, ELMORAD_RADIUS),
        _ => (KARUS_CENTER, KARUS_RADIUS),
    };
    ClassStart {
        race,
        nation,
        character_class,
        class,
        strength: f.0,
        stamina: f.1,
        dexterity: f.2,
        intelligence: f.3,
        charisma: f.4,
        stat_points: f.5,
        stat_status: f.8,
        maximum_health: f.6,
        maximum_mana: f.7,
        vital_status: f.9,
        zone_id: ZoneId(DORION),
        location_cm: center,
        rotation_yaw_deg: 0.0,
        random_radius_cm: radius,
    }
}

/// The creatable rows of the test content: the four Karus classes and the Elmorad warrior.
fn starts() -> Vec<ClassStart> {
    vec![
        start(
            Race::OrcWarriorMale,
            Nation::Karus,
            CharacterClass::Warrior,
            PlayerClass::Warlord,
            WARRIOR,
        ),
        start(
            Race::OrcRogueMale,
            Nation::Karus,
            CharacterClass::Rogue,
            PlayerClass::BountyHunter,
            ROGUE,
        ),
        start(
            Race::OrcMageFemale,
            Nation::Karus,
            CharacterClass::Mage,
            PlayerClass::Archmage,
            MAGE,
        ),
        start(
            Race::OrcPriestFemale,
            Nation::Karus,
            CharacterClass::Priest,
            PlayerClass::Paladin,
            PRIEST,
        ),
        start(
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            CharacterClass::Warrior,
            PlayerClass::ProteanKnight,
            WARRIOR,
        ),
    ]
}

fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ZoneId(DORION),
        zone_name: "Dorion".to_owned(),
        zone_packet_name: "New_Dorion".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: DORION,
        trade_chat_id: DORION,
        loyalty_source: 50,
        loyalty_target: -50,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: false,
        is_attack_same_nation: false,
        is_attack_other_nation: false,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: false,
        is_blink_enabled: true,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Observed,
    }
}

const POTION: ItemId = ItemId(389_020_000);
const ARMOR: ItemId = ItemId(281_001_006);
const COIN: ItemId = ItemId(900_000_000);

fn item(item_id: ItemId, countable: i32, duration: i32) -> Item {
    Item {
        item_id,
        extension_number: 0,
        name: String::new(),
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
        duration,
        countable,
    }
}

/// The test content without the start template rows (the builder adds the seeded empty rows).
fn builder() -> ContentBuilder {
    let mut b = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(DORION),
            level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
            map_name: Some("Dorion".to_owned()),
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
        .item(item(POTION, 1, 0))
        .item(item(ARMOR, 0, 12_000))
        .item(item(COIN, 2, 0));
    // Real limits of build 2026-12-04 (prototype rules `appearance.MorfArray.perKey`): position 0
    // `Abdomen_Depth` -0.1..0.6 (_00) and -0.8..0.6 (_01), union bytes -8..=6; position 1 `Ankle_Tone`
    // -1.0..1.0 in both, bytes -10..=10. The other positions have no limit in this content.
    for (set, index, minimum, maximum) in [
        ("DT_MorphSliderGroupDB_00", 0_u8, -0.1, 0.6),
        ("DT_MorphSliderGroupDB_01", 0, -0.8, 0.6),
        ("DT_MorphSliderGroupDB_00", 1, -1.0, 1.0),
        ("DT_MorphSliderGroupDB_01", 1, -1.0, 1.0),
    ] {
        b = b.morph_limit(
            set,
            MorphLimit {
                morph_key: String::new(),
                morph_index: EMorfKey::try_from(index).unwrap(),
                minimum_value: minimum,
                maximum_value: maximum,
                default_value: 0.0,
            },
        );
    }
    for (class, hp, mp, sp) in COEFFICIENTS {
        b = b.class_coefficient(coefficient(class, hp, mp, sp));
    }
    for s in starts() {
        for position in 0..LIST_LEN {
            for list in [
                AppearanceList::SkinColor,
                AppearanceList::EyeTexture,
                AppearanceList::HairMesh,
            ] {
                b = b.appearance_option(
                    s.race,
                    list,
                    AppearanceOption {
                        position,
                        color: None,
                        asset_path: None,
                    },
                );
            }
            b = b.tattoo(
                s.race,
                TattooOption {
                    position,
                    base_color_image: String::new(),
                },
            );
        }
        b = b.class_start(s);
    }
    b
}

fn content() -> Content {
    builder().build().unwrap()
}

fn appearance() -> Appearance {
    Appearance {
        skin_color_index: 0,
        eye_index: 1,
        hair_index: 2,
        hair_color: -16_711_936,
        eye_color: 1,
        lip_edge_color: 2,
        lip_center_color: 3,
        eye_shadow_color: 4,
        eyelash_color: 5,
        head_tattoo_image_index: NO_TATTOO,
        tattoo_color: 6,
        mask_scalar: 16,
        fade_distance: 1,
        morph_array: vec![0; MORPH_ARRAY_LEN],
    }
}

fn request(race: Race, nation: Nation, character_class: CharacterClass) -> CreateRequest {
    CreateRequest {
        name: "Dabrin_1".to_owned(),
        nation,
        race,
        character_class,
        appearance: appearance(),
    }
}

fn warrior() -> CreateRequest {
    request(Race::OrcWarriorMale, Nation::Karus, CharacterClass::Warrior)
}

fn rng(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed)
}

#[test]
fn warrior_level1_vitals_match_the_verified_capture() {
    // 41 HP / 21 SP: class_start.md §1c, three level-1 warrior actors of the capture (observed).
    let c = content();
    for req in [
        warrior(),
        request(
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            CharacterClass::Warrior,
        ),
    ] {
        let new = initial_character(AccountId(1), &req, &c, &mut rng(1)).unwrap();
        assert_eq!((new.health, new.mana), (41, 21), "{:?}", req.race);
        assert_eq!(
            (
                new.strength,
                new.stamina,
                new.dexterity,
                new.intelligence,
                new.charisma
            ),
            (70, 70, 60, 50, 40)
        );
        assert_eq!(new.stat_points, 10, "10 unspent points (K98 O-1)");
        assert_eq!((new.level, new.experience), (1, 0));
        assert_eq!(new.skill_points, [0; 11]);
        assert_eq!(new.zone_id, DORION);
        assert_eq!(new.name, "Dabrin_1");
        assert_eq!(new.appearance, appearance());
        // Observed stats and vitals are not flagged; zone and position always are (class_start.md 2a).
        assert_eq!(new.guessed_fields, ["zone_id", "position"]);
    }
    let karus = initial_character(AccountId(1), &warrior(), &c, &mut rng(1)).unwrap();
    assert_eq!((karus.nation, karus.race, karus.class), (1, 8, 106));
    let elmorad = initial_character(
        AccountId(1),
        &request(
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            CharacterClass::Warrior,
        ),
        &c,
        &mut rng(1),
    )
    .unwrap();
    assert_eq!((elmorad.nation, elmorad.race, elmorad.class), (2, 10, 206));
}

#[test]
fn derived_formula_reproduces_class_start_for_verified_classes() {
    // Warrior (observed HP and SP) and rogue (observed HP and SP): the formula gives the stored values.
    let c = content();
    let mut compared = 0;
    for s in c.classes.starts() {
        if s.vital_status == ValueStatus::Guessed {
            continue;
        }
        let k = c.classes.coefficient(s.class).unwrap();
        assert_eq!(
            derived_max_health(k, 1, s.stamina),
            s.maximum_health,
            "{:?}",
            s.class
        );
        assert_eq!(
            derived_max_mana(k, 1, s.stamina, s.intelligence),
            s.maximum_mana,
            "{:?}",
            s.class
        );
        compared += 1;
    }
    assert_eq!(compared, 3, "vacuum guard: two warriors and the rogue");
    // The same formulas at level 2 (class 106, STA 70): HP 48, SP 28 (class_start.md §1c table).
    let k = c.classes.coefficient(PlayerClass::Warlord).unwrap();
    assert_eq!(derived_max_health(k, 2, 70), 48);
    assert_eq!(derived_max_mana(k, 2, 70, 50), 28);
}

#[test]
fn mage_and_priest_are_creatable_with_guessed_vitals_flagged() {
    let c = content();
    for (race, class, vitals) in [
        (Race::OrcMageFemale, CharacterClass::Mage, (32, 62)),
        (Race::OrcPriestFemale, CharacterClass::Priest, (38, 62)),
    ] {
        let new = initial_character(
            AccountId(1),
            &request(race, Nation::Karus, class),
            &c,
            &mut rng(2),
        )
        .unwrap();
        assert_eq!((new.health, new.mana), vitals, "{class:?}");
        for field in [
            "strength",
            "stamina",
            "dexterity",
            "intelligence",
            "charisma",
            "stat_points",
            "health",
            "mana",
            "zone_id",
            "position",
        ] {
            assert!(new.guessed_fields.contains(&field), "{class:?} {field}");
        }
    }
    // The rogue: stats guessed, HP and SP observed.
    let rogue = initial_character(
        AccountId(1),
        &request(Race::OrcRogueMale, Nation::Karus, CharacterClass::Rogue),
        &c,
        &mut rng(2),
    )
    .unwrap();
    assert_eq!((rogue.health, rogue.mana, rogue.class), (36, 16, 108));
    assert!(rogue.guessed_fields.contains(&"stamina"));
    assert!(!rogue.guessed_fields.contains(&"health"));
}

#[test]
fn kurian_is_not_creatable() {
    // K45: no class_start row has a Kurian class, although COEFFICIENT has the Kurian rows (113).
    let c = content();
    let kurian = request(
        Race::OrcWarriorMale,
        Nation::Karus,
        CharacterClass::CharacterClassMax,
    );
    assert_eq!(
        validate(&kurian, &c),
        Err(CreateRejection::ClassNotCreatable)
    );
    assert_eq!(
        initial_character(AccountId(1), &kurian, &c, &mut rng(3)).unwrap_err(),
        CreateRejection::ClassNotCreatable
    );
    // A class without any class_start row in the content is refused the same way.
    let only_warriors = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .class_start(starts().remove(0))
        .build()
        .unwrap();
    assert_eq!(
        validate(
            &request(Race::OrcPriestFemale, Nation::Karus, CharacterClass::Priest),
            &only_warriors
        ),
        Err(CreateRejection::ClassNotCreatable)
    );
}

#[test]
fn race_not_of_nation_is_refused() {
    let c = content();
    for req in [
        // an Orc race with the Elmorad nation
        request(
            Race::OrcWarriorMale,
            Nation::Elmorad,
            CharacterClass::Warrior,
        ),
        // a Human race with Karus
        request(
            Race::HumanWarriorBarbar,
            Nation::Karus,
            CharacterClass::Warrior,
        ),
        // a race of another class
        request(Race::OrcRogueMale, Nation::Karus, CharacterClass::Warrior),
        // a race the client does not offer (Human_Warrior_Male has no class_start row)
        request(
            Race::HumanWarriorMale,
            Nation::Elmorad,
            CharacterClass::Warrior,
        ),
    ] {
        assert_eq!(
            validate(&req, &c),
            Err(CreateRejection::ComboNotAllowed),
            "{req:?}"
        );
    }
    assert_eq!(validate(&warrior(), &c), Ok(()));
}

#[test]
fn appearance_outside_race_limits_is_refused() {
    let c = content();
    type Change = fn(&mut Appearance);
    let cases: [(&str, Change); 8] = [
        ("skin_color_index", |a| a.skin_color_index = 3),
        ("eye_index", |a| a.eye_index = 3),
        ("hair_index", |a| a.hair_index = -1),
        ("head_tattoo_image_index", |a| a.head_tattoo_image_index = 3),
        ("head_tattoo_image_index", |a| {
            a.head_tattoo_image_index = 254
        }),
        ("mask_scalar", |a| a.mask_scalar = 256),
        ("fade_distance", |a| a.fade_distance = -1),
        ("morph_array", |a| a.morph_array.push(0)),
    ];
    for (field, change) in cases {
        let mut req = warrior();
        change(&mut req.appearance);
        assert_eq!(
            validate(&req, &c),
            Err(CreateRejection::AppearanceOutOfRange { field }),
            "{field}"
        );
    }
    // The last position of every list and a tattoo are fine; sliders take any byte (K65 25-A) and
    // colours any int32.
    let mut req = warrior();
    req.appearance.skin_color_index = 2;
    req.appearance.eye_index = 2;
    req.appearance.hair_index = 2;
    req.appearance.head_tattoo_image_index = 2;
    req.appearance.mask_scalar = 255;
    req.appearance.fade_distance = 0;
    // morph bytes at the edges of their bounds; a position without a limit takes any byte
    req.appearance.morph_array = vec![0x80; MORPH_ARRAY_LEN];
    req.appearance.morph_array[0] = (-8_i8).to_ne_bytes()[0];
    req.appearance.morph_array[1] = 10;
    req.appearance.eye_color = i32::MIN;
    assert_eq!(validate(&req, &c), Ok(()));
    // The lists are the race's: a race without options in the content accepts no index.
    let bare = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .class_start(starts().remove(0))
        .build()
        .unwrap();
    assert_eq!(
        validate(&warrior(), &bare),
        Err(CreateRejection::AppearanceOutOfRange {
            field: "skin_color_index"
        })
    );
}

#[test]
fn names_with_spaces_control_chars_or_too_long_are_refused() {
    let invalid = [
        "ab",
        "",
        "Dab rin",
        "Dabrin\t",
        "Dab\u{0}rin",
        "Dabrin!",
        "Dab-rin",
        "Dab.rin",
        "İbrahim",
        "Dabçin",
        "日本語",
    ];
    for name in invalid {
        assert_eq!(
            validate_name(name),
            Err(CreateRejection::NameInvalid),
            "{name:?}"
        );
    }
    let too_long = [
        "abcdefghijklmnopqrstu",
        "a b c d e f g h i j k l",
        "ççççççççççççççççççççç",
    ];
    for name in too_long {
        assert_eq!(
            validate_name(name),
            Err(CreateRejection::NameTooLong),
            "{name:?}"
        );
    }
    let valid = [
        "abc",
        "Dabrin",
        "Dab_rin_01",
        "___",
        "abcdefghijklmnopqrst",
        "007",
    ];
    for name in valid {
        assert_eq!(validate_name(name), Ok(()), "{name:?}");
    }
    // One rule (K97): the content check agrees with the table's (`character_name_check`).
    for name in invalid.iter().chain(&too_long).chain(&valid) {
        assert_eq!(
            validate_name(name).is_ok(),
            valid_character_name(name),
            "{name:?}"
        );
    }
    // The name is the request's first check.
    let mut req = warrior();
    req.name = "Dab rin".to_owned();
    req.character_class = CharacterClass::CharacterClassMax;
    assert_eq!(
        validate(&req, &content()),
        Err(CreateRejection::NameInvalid)
    );
}

#[test]
fn first_spawn_lands_within_the_random_radius_fixed_by_the_seed() {
    // K98 O-3: a random point within the start's RandomRadius; the RNG is injected (R-ARCH-8).
    let c = content();
    let a = initial_character(AccountId(1), &warrior(), &c, &mut rng(9)).unwrap();
    let b = initial_character(AccountId(1), &warrior(), &c, &mut rng(9)).unwrap();
    assert_eq!(a.position, b.position, "same seed, same point");
    let rounding = 2.0 * KARUS_CENTER.abs().max_element() * f32::EPSILON;
    let mut distinct = std::collections::BTreeSet::new();
    for seed in 0..50 {
        let new = initial_character(AccountId(1), &warrior(), &c, &mut rng(seed)).unwrap();
        let horizontal = (new.position - KARUS_CENTER).truncate().length();
        assert!(horizontal <= KARUS_RADIUS + rounding, "{horizontal}");
        assert_eq!(new.position.z, KARUS_CENTER.z);
        distinct.insert((new.position.x.to_bits(), new.position.y.to_bits()));
    }
    assert!(distinct.len() > 1, "the point depends on the RNG");
}

/// K306: with the ground grid of L_Dorion of build 2026-12-17 (client 17.0.0) a new character stands
/// on the ground of the start point's level, its 95 cm above a layer of the cell under it (or on the
/// point's own ground), never at the point's own height (232 cm above the Karus terrain).
#[test]
fn a_new_character_stands_on_the_ground_of_dorion_17() {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/zones/2026-12-17");
    let (grids, report) =
        ro_content::GroundGrids::load_dir(&dir, &ClientBuild::new("2026-12-17").unwrap()).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    let dorion = grids
        .level("/Game/Maps/Dorion/L_Dorion")
        .unwrap()
        .grid()
        .clone();
    let c = builder().ground(grids).build().unwrap();
    let half = ro_content::ground::PLAYER_HALF_HEIGHT_CM;
    let elmorad = request(
        Race::HumanWarriorBarbar,
        Nation::Elmorad,
        CharacterClass::Warrior,
    );
    let mut on_ground = 0;
    for (req, center, radius) in [
        (warrior(), KARUS_CENTER, KARUS_RADIUS),
        (elmorad, ELMORAD_CENTER, ELMORAD_RADIUS),
    ] {
        for seed in 0..50 {
            let new = initial_character(AccountId(1), &req, &c, &mut rng(seed)).unwrap();
            let p = new.position;
            let rounding = 2.0 * center.abs().max_element() * f32::EPSILON;
            assert!((p - center).truncate().length() <= radius + rounding, "{p}");
            let layers: Vec<i32> = dorion
                .layers_at(f64::from(p.x), f64::from(p.y))
                .unwrap()
                .iter()
                .collect();
            #[allow(clippy::cast_possible_truncation, reason = "whole cm")]
            let surface = (p.z - half) as i32;
            assert_eq!(f64::from(surface), f64::from(p.z - half), "{p}");
            assert!(layers.contains(&surface), "{p}: {layers:?}");
            assert_ne!(p.z, center.z, "{p}");
            on_ground += 1;
        }
    }
    assert_eq!(on_ground, 100, "vacuum guard");
}

/// K343: a new character (level 1) starts at its nation's camp, not on the castle town, whose points carry
/// `PlayerLevelCap` 25; within the camp point's radius (guessed: the recordings show the camp from level 1).
#[test]
fn a_new_character_starts_at_its_nations_camp() {
    const CAMP: Vec3 = Vec3::new(-197_900.0, 75_900.0, 400.0);
    const CAMP_RADIUS: f32 = 586.0;
    let point =
        |actor: &str, at: Vec3, radius: f32, level_number: i32, gate: &str, cap: i32| StartPoint {
            level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
            actor_name: actor.to_owned(),
            location_cm: at,
            rotation_pitch_deg: 0.0,
            rotation_yaw_deg: 0.0,
            rotation_roll_deg: 0.0,
            town_nation: Nation::Karus,
            random_radius_cm: radius,
            nation: Nation::Karus,
            minimum_level: 1,
            maximum_level: 83,
            level_number,
            gate_name: gate.to_owned(),
            player_level_cap: cap,
        };
    let c = builder()
        .start_point(point(
            "LunaskarCastleTown1_0",
            KARUS_CENTER,
            KARUS_RADIUS,
            DORION,
            "Dorion",
            25,
        ))
        .start_point(point("LunaskarTown1", CAMP, CAMP_RADIUS, 0, "OrcCamp", 0))
        .build()
        .unwrap();
    for seed in 0..20 {
        let new = initial_character(AccountId(1), &warrior(), &c, &mut rng(seed)).unwrap();
        let p = new.position;
        assert!((p - CAMP).truncate().length() <= CAMP_RADIUS + 1.0, "{p}");
    }
}

#[test]
fn the_seeded_empty_template_gives_nothing() {
    let new = initial_character(AccountId(1), &warrior(), &content(), &mut rng(4)).unwrap();
    assert_eq!(new.start, nothing_given());
}

/// A start grant that gives nothing: the default, with the gift's reason every grant of the
/// content carries (P9-306).
fn nothing_given() -> ro_db::StartGrant {
    ro_db::StartGrant {
        gift_reason: Some(gift_reason()),
        ..ro_db::StartGrant::default()
    }
}

/// `ServerEconomyReason::NewCharacterGift`, the reason of the gift's economy log rows (P9-306).
fn gift_reason() -> ro_db::ReasonCode {
    let reason = ro_db::ReasonCode::new(u16::from(ServerEconomyReason::NewCharacterGift)).unwrap();
    assert_eq!(reason.get(), 1009);
    reason
}

fn karus_warrior_value() -> CharacterNewValue {
    CharacterNewValue {
        gold: 1000,
        bank_money: 700,
        loyalty: 20,
        loyalty_monthly: 5,
        action_points: 3,
        ..CharacterNewValue::empty(Nation::Karus, CharacterClass::Warrior)
    }
}

fn new_item(
    container: ELogTimingProcessSourceType,
    slot_number: i32,
    item_id: ItemId,
    amount: i32,
) -> CharacterNewItem {
    CharacterNewItem {
        nation: Nation::Karus,
        character_class: CharacterClass::Warrior,
        container,
        slot_number,
        item_id,
        amount,
        duration: None,
        item_flag: ItemFlag::ItemFlagNone,
        expiration_hours: None,
    }
}

fn templated() -> Content {
    builder()
        .character_new_value(karus_warrior_value())
        .character_new_item(CharacterNewItem {
            item_flag: ItemFlag::ItemFlagBound,
            expiration_hours: Some(24),
            ..new_item(ELogTimingProcessSourceType::Inventory, 0, POTION, 30)
        })
        // Equipment rows are accepted unchecked (K101): any item in any equipment slot 0..=39.
        .character_new_item(CharacterNewItem {
            duration: Some(500),
            ..new_item(ELogTimingProcessSourceType::Equipment, 39, ARMOR, 1)
        })
        .character_new_item(new_item(ELogTimingProcessSourceType::Bag, 99, ARMOR, 1))
        .character_new_shortcut(CharacterNewShortcut {
            nation: Nation::Karus,
            character_class: CharacterClass::Warrior,
            bar: 7,
            slot: 9,
            magic_id: 101_001,
        })
        .build()
        .unwrap()
}

#[test]
fn the_start_template_of_nation_and_class_is_carried_into_the_new_character() {
    let c = templated();
    assert_eq!(c.counts().character_new_items, 3);
    let new = initial_character(AccountId(1), &warrior(), &c, &mut rng(5)).unwrap();
    let s = &new.start;
    assert_eq!(
        (
            s.gold,
            s.bank_money,
            s.loyalty,
            s.loyalty_monthly,
            s.action_points
        ),
        (1000, 700, 20, 5, 3)
    );
    // The repository logs the gold and the items under this reason (P9-306, K284).
    assert_eq!(s.gift_reason, Some(gift_reason()));
    let placed: Vec<PlacedItem> = s
        .items
        .iter()
        .map(|i| {
            (
                i.container,
                i.slot_number,
                i.item_id,
                i.amount,
                i.duration,
                i.item_flag,
                i.expiration_hours,
            )
        })
        .collect();
    assert_eq!(
        placed,
        [
            (2, 0, POTION.0, 30, 0, 5, Some(24)),
            // the template's duration
            (3, 39, ARMOR.0, 1, 500, 0, None),
            // no duration in the template: the item's full duration
            (4, 99, ARMOR.0, 1, 12_000, 0, None),
        ]
    );
    assert!(s.items.iter().all(|i| i.serial > 0));
    let serials: std::collections::BTreeSet<i64> = s.items.iter().map(|i| i.serial).collect();
    assert_eq!(serials.len(), 3, "a serial per item");
    assert_eq!(s.shortcuts.len(), 1);
    assert_eq!(
        (
            s.shortcuts[0].bar,
            s.shortcuts[0].slot,
            s.shortcuts[0].magic_id
        ),
        (7, 9, 101_001)
    );
    // Other classes and nations keep the seeded empty template.
    let elmorad = initial_character(
        AccountId(1),
        &request(
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            CharacterClass::Warrior,
        ),
        &c,
        &mut rng(5),
    )
    .unwrap();
    assert_eq!(elmorad.start, nothing_given());
}

/// container, slot, item, amount, duration, flag, lifetime hours
type PlacedItem = (i16, i32, i32, i32, i32, i16, Option<i32>);

fn refusal(b: ContentBuilder) -> (String, StartTemplateProblem) {
    match b.build().unwrap_err() {
        ContentError::StartTemplate { table, problem, .. } => (table.to_owned(), problem),
        other => panic!("{other}"),
    }
}

#[test]
fn a_start_template_that_breaks_its_rules_stops_the_content() {
    use StartTemplateProblem as P;
    let value = |change: fn(&mut CharacterNewValue)| {
        let mut v = karus_warrior_value();
        change(&mut v);
        builder().character_new_value(v)
    };
    let row = |r: CharacterNewItem| builder().character_new_item(r);
    let inventory = ELogTimingProcessSourceType::Inventory;
    let cases = [
        (
            value(|v| {
                v.premium_type = EPremiumType::ElitePremium;
                v.premium_hours = 24;
            }),
            ("character_new_value", P::PremiumNotAvailable),
        ),
        (
            value(|v| v.premium_hours = 24),
            ("character_new_value", P::PremiumTypeAndHoursDisagree),
        ),
        (
            value(|v| v.premium_type = EPremiumType::ElitePremium),
            ("character_new_value", P::PremiumTypeAndHoursDisagree),
        ),
        (
            value(|v| v.clan_id = Some(1)),
            ("character_new_value", P::ClanNotAvailable),
        ),
        (
            row(new_item(ELogTimingProcessSourceType::Bank, 0, POTION, 1)),
            (
                "character_new_item",
                P::ContainerNotForStart(ELogTimingProcessSourceType::Bank),
            ),
        ),
        (
            row(new_item(
                ELogTimingProcessSourceType::Equipment,
                40,
                ARMOR,
                1,
            )),
            (
                "character_new_item",
                P::SlotOutOfRange {
                    container: ELogTimingProcessSourceType::Equipment,
                    slot_number: 40,
                },
            ),
        ),
        (
            row(new_item(inventory, 32, POTION, 1)),
            (
                "character_new_item",
                P::SlotOutOfRange {
                    container: inventory,
                    slot_number: 32,
                },
            ),
        ),
        (
            row(new_item(ELogTimingProcessSourceType::Bag, 100, POTION, 1)),
            (
                "character_new_item",
                P::SlotOutOfRange {
                    container: ELogTimingProcessSourceType::Bag,
                    slot_number: 100,
                },
            ),
        ),
        (
            row(new_item(inventory, 0, ItemId(1), 1)),
            ("character_new_item", P::UnknownItem(ItemId(1))),
        ),
        (
            row(new_item(inventory, 0, ARMOR, 2)),
            (
                "character_new_item",
                P::SingleItemAmount {
                    item_id: ARMOR,
                    amount: 2,
                },
            ),
        ),
        (
            row(new_item(inventory, 0, COIN, 1000)),
            ("character_new_item", P::CurrencyItem(COIN)),
        ),
        (
            row(CharacterNewItem {
                duration: Some(12_001),
                ..new_item(inventory, 0, ARMOR, 1)
            }),
            (
                "character_new_item",
                P::DurationAboveItem {
                    item_id: ARMOR,
                    duration: 12_001,
                    maximum: 12_000,
                },
            ),
        ),
        (
            row(CharacterNewItem {
                item_flag: ItemFlag::ItemFlagDuplicate,
                ..new_item(inventory, 0, POTION, 1)
            }),
            (
                "character_new_item",
                P::ForbiddenItemFlag(ItemFlag::ItemFlagDuplicate),
            ),
        ),
        (
            row(CharacterNewItem {
                item_flag: ItemFlag::ItemFlagWaitingprocess,
                ..new_item(inventory, 0, POTION, 1)
            }),
            (
                "character_new_item",
                P::ForbiddenItemFlag(ItemFlag::ItemFlagWaitingprocess),
            ),
        ),
        (
            row(CharacterNewItem {
                item_flag: ItemFlag::ItemFlagNosaveitem,
                ..new_item(inventory, 0, POTION, 1)
            }),
            (
                "character_new_item",
                P::ForbiddenItemFlag(ItemFlag::ItemFlagNosaveitem),
            ),
        ),
    ];
    let mut refused = 0;
    for (b, (table, problem)) in cases {
        assert_eq!(refusal(b), (table.to_owned(), problem));
        refused += 1;
    }
    assert_eq!(refused, 15, "vacuum guard");
    // The error names table, nation and class.
    let err = value(|v| v.clan_id = Some(1)).build().unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.character_new_value: nation 1, class 0: a clan is set, but clans do not exist yet (Phase 6, K101)"
    );
}

#[test]
fn an_item_row_of_a_pair_that_cannot_be_created_is_not_checked() {
    // The K284 seed (content 0179) has item rows for all 8 pairs; before the first import no pair is
    // creatable and content.item is empty. Only the rows creation can read are checked.
    let unknown = ItemId(1);
    let inventory = ELogTimingProcessSourceType::Inventory;
    let without_starts = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .character_new_item(new_item(inventory, 0, unknown, 1))
        .build()
        .unwrap();
    assert_eq!(without_starts.counts().character_new_items, 1);
    assert_eq!(without_starts.classes.starts().count(), 0);
    // vacuum guard: the same row of a creatable pair is refused
    assert_eq!(
        refusal(builder().character_new_item(new_item(inventory, 0, unknown, 1))),
        (
            "character_new_item".to_owned(),
            StartTemplateProblem::UnknownItem(unknown)
        )
    );
}

#[tokio::test]
async fn creation_through_the_memory_repository_applies_the_template_once_per_account() {
    let c = templated();
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = MemCharacterRepo::new(accounts.clone(), clock);
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let ali = accounts.create("Ali", &hash).await.unwrap();
    let mut random = rng(6);
    let first = initial_character(ali.id, &warrior(), &c, &mut random).unwrap();
    let row = characters.create(&first).await.unwrap();
    assert_eq!(
        (row.level, row.health, row.mana, row.class),
        (1, 41, 21, 106)
    );
    assert_eq!((row.gold, row.loyalty, row.action_points), (1000, 20, 3));
    assert_eq!(characters.items(row.id).len(), 3);
    assert_eq!(characters.shortcuts(row.id).len(), 1);
    let bank = accounts
        .find_by_login("Ali")
        .await
        .unwrap()
        .unwrap()
        .bank_money;
    assert_eq!(bank, 700);
    let mut second_request = warrior();
    second_request.name = "Second".to_owned();
    let second = initial_character(ali.id, &second_request, &c, &mut random).unwrap();
    let second_row = characters.create(&second).await.unwrap();
    assert_eq!(second_row.gold, 1000);
    assert_eq!(
        accounts
            .find_by_login("Ali")
            .await
            .unwrap()
            .unwrap()
            .bank_money,
        700,
        "bank money only on the first character ever (K101)"
    );
}

#[test]
fn morph_sliders_outside_the_client_bounds_are_refused() {
    // K105: the union of the _00/_01 limits; FTrunc(value * 10) as the client stores it.
    let c = content();
    let morph = |position: usize, value: i8| {
        let mut req = warrior();
        req.appearance.morph_array[position] = value.to_ne_bytes()[0];
        validate(&req, &c)
    };
    let refused = Err(CreateRejection::AppearanceOutOfRange {
        field: "morph_array",
    });
    let cases = [
        (0, -9, refused.clone()),
        (0, -8, Ok(())),
        (0, 6, Ok(())),
        (0, 7, refused.clone()),
        (1, -11, refused.clone()),
        (1, -10, Ok(())),
        (1, 10, Ok(())),
        (1, 11, refused.clone()),
        (1, i8::MIN, refused),
        // no limit known for the position (morph_slider_limit.md open question 2)
        (115, i8::MAX, Ok(())),
    ];
    let mut checked = 0;
    for (position, value, expected) in cases {
        assert_eq!(morph(position, value), expected, "{position} {value}");
        checked += 1;
    }
    assert_eq!(checked, 10, "vacuum guard");
}

#[test]
fn morph_values_of_the_creators_random_and_preset_buttons_are_accepted() {
    // G-P2-21 (user, 2026-12-10, guessed): the union also covers `content.morph_random_limit`: the
    // range a random button rolls and the value a preset button sets.
    let value = |index: u8, minimum: f32, maximum: f32, default: f32| MorphLimit {
        morph_key: String::new(),
        morph_index: EMorfKey::try_from(index).unwrap(),
        minimum_value: minimum,
        maximum_value: maximum,
        default_value: default,
    };
    let c = builder()
        // position 1: slider bounds -10..=10, the random button rolls -2.0..1.5 (bytes -20..=15)
        .creator_value("DT_Male_RandomMorphSliderBaseDB", value(1, -2.0, 1.5, 0.0))
        // position 0: slider bounds -8..=6, a preset sets 1.25 (byte 12) with a zero range (values
        // exact in f32, so the byte does not depend on rounding)
        .creator_value(
            "DT_StrongFemale_RandomMorphSliderBaseDB",
            value(0, 0.0, 0.0, 1.25),
        )
        .build()
        .unwrap();
    let morph = |position: usize, value: i8| {
        let mut req = warrior();
        req.appearance.morph_array[position] = value.to_ne_bytes()[0];
        validate(&req, &c)
    };
    let refused = Err(CreateRejection::AppearanceOutOfRange {
        field: "morph_array",
    });
    let cases = [
        (1, -20, Ok(())),
        (1, 15, Ok(())),
        (1, -21, refused.clone()),
        (1, 16, refused.clone()),
        (0, 12, Ok(())),
        (0, 9, Ok(())),
        (0, 13, refused.clone()),
        (0, -9, refused),
    ];
    let mut checked = 0;
    for (position, value, expected) in cases {
        assert_eq!(morph(position, value), expected, "{position} {value}");
        checked += 1;
    }
    assert_eq!(checked, 8, "vacuum guard");
}
