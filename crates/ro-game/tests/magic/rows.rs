//! The skills of the tests, with the rows of build 2026-12-04 (`data/builds/2026-12-04/
//! dump_ram_MAGIC*.jsonl`) for the columns the engine reads.

use std::time::Duration;

use ro_content::{
    CastRange, DamagePercentSetting, MagicBase, MagicEffect, MagicId, MagicServerSetting,
    MagicType1, MagicType2, MagicType3, MagicType4, PerClass, PlayerClass, RawAreaRange,
    RawCastTime, RawItemGroup, RawSuccessRate, SkillPointCategory,
};
use ro_protocol::enums::{EMagicEtcTypes, SkillMoral};
use ro_util::ItemId;

pub const SUPERIOR_IMPACT: i32 = 30_156_912;
pub const TOXIC_DAGGER: i32 = 30_160_043;
pub const RAPID_ARROW: i32 = 30_154_407;
pub const TRIPPLE_SHOT: i32 = 30_159_652;
pub const SPECTRAL_SPEAR: i32 = 30_158_995;
pub const ARROW_SHOWER: i32 = 30_326_349;
pub const SPRINT_112: i32 = 30_156_120;
pub const CHOSEN: i32 = 30_156_993;
pub const HEALING_SPRING: i32 = 30_156_624;
pub const HOLY_SHOCK_II: i32 = 30_156_119;
pub const GREAT_HEALTH_POTION: i32 = 30_019_902;
pub const EARTHSHAKER_STRIKE: i32 = 30_159_308;
pub const MINOR_SACRIFICE: i32 = 30_159_974;
pub const BLOOD_SACRIFICE: i32 = 30_158_949;
pub const BLOODLUST: i32 = 30_159_965;
pub const TOXIC_TOUCH: i32 = 30_159_657;
/// The item `Great health potion` uses (`UseItem`).
pub const HEALTH_POTION_ITEM: i32 = 889_014_000;
/// The item `Great mana potion` 30075643 uses (`UseItem`; `official-session-mining.md` "Potion
/// refusals re-examined").
pub const MANA_POTION_ITEM: i32 = 389_020_000;
/// The item `Superior Rejuvenation Potion` 30029196 uses (`UseItem`).
pub const REJUVENATION_ITEM: i32 = 650_012_271;
/// The item `Catfish` 30029262 uses (`UseItem`).
pub const CATFISH_ITEM: i32 = 650_004_190;
/// The item `Great HP Recovery Potion` 30029867 uses (`UseItem`).
pub const HP_RECOVERY_ITEM: i32 = 650_012_180;
/// The arrow item of the archer skills.
pub const ARROW_ITEM: i32 = 391_010_000;
/// The Quiver of Eternity, one piece of `Kind` 255.
pub const QUIVER_ITEM: i32 = 391_010_101;
/// The free page of the caster's class (Paladin), for a synthetic skill of its own.
pub const PALADIN_PAGE: i32 = 1120;
/// The item of a synthetic food or potion: a consumable always names its item.
pub const FOOD_ITEM: i32 = 389_099_000;
/// The spear item of `Spectral Spear`.
pub const SPEAR_ITEM: i32 = 370_008_000;

/// The items that hold several uses in one piece (`Kind` 255) and are used up by a magic, with the uses
/// (`Duration`) of their rows, by number.
pub const PACKS: [(i32, i32); 31] = [
    (379_129_000, 30),
    (800_010_000, 30),
    (800_013_000, 30),
    (800_014_000, 30),
    (800_016_000, 30),
    (800_017_000, 30),
    (800_020_000, 30),
    (800_021_000, 30),
    (800_022_000, 30),
    (800_023_000, 20),
    (800_024_000, 30),
    (800_025_000, 30),
    (800_026_000, 50),
    (800_027_000, 10),
    (800_031_000, 30),
    (800_032_000, 30),
    (800_033_000, 30),
    (800_034_000, 30),
    (800_035_000, 30),
    (800_036_000, 30),
    (800_037_000, 30),
    (800_038_000, 30),
    (800_039_000, 30),
    (800_040_000, 2),
    (810_410_700, 1000),
    (810_410_800, 1000),
    (810_415_500, 1000),
    (810_415_600, 1000),
    (810_415_700, 1000),
    (810_415_800, 1000),
    (810_417_000, 20),
];

/// A `content.magic` row.
#[allow(clippy::too_many_arguments)]
pub fn base(
    id: i32,
    page: i32,
    points: i32,
    mana: i32,
    item: i32,
    cast_time: f32,
    cooldown_s: f32,
    range: f32,
    moral: SkillMoral,
    types: (u8, u8),
    success: i32,
    item_group: i32,
) -> MagicBase {
    let class = u8::try_from(page / 10)
        .ok()
        .and_then(|c| PlayerClass::try_from(c).ok());
    let category = u8::try_from(page % 10)
        .ok()
        .and_then(|c| SkillPointCategory::try_from(c).ok());
    MagicBase {
        magic_id: MagicId(id),
        english_name: String::new(),
        skill_page_id: page,
        class,
        category: class.and(category),
        required_skill_points: points,
        needs_unlock: false,
        mana_cost: mana,
        required_item: (item != 0 && item != 1).then_some(ItemId(item)),
        cast_time: RawCastTime(cast_time),
        cooldown: Duration::from_secs_f32(cooldown_s),
        cast_range: CastRange::from_stored(range).unwrap(),
        target: moral,
        special_type: EMagicEtcTypes::None,
        first_effect_type: types.0,
        second_effect_type: types.1,
        success_rate: RawSuccessRate(success),
        item_group: RawItemGroup(item_group),
        setting: MagicServerSetting::default(),
    }
}

/// The same value against every class.
pub fn all(v: i32) -> PerClass {
    PerClass {
        warriors: v,
        rogues: v,
        mages: v,
        priests: v,
        kurians: v,
    }
}

/// A `MAGIC_TYPE1` row.
pub fn melee(id: i32, attack_type: u8, hit_rate: i32, hit: i32, against: PerClass) -> MagicEffect {
    MagicEffect::Melee(MagicType1 {
        magic_id: MagicId(id),
        attack_type,
        hit_rate,
        hit_percent: hit,
        hit_against: against,
        hit_against_attacker_priests: against.priests,
        area_range: RawAreaRange(0),
        additional_damage: 0,
        additional_damage_against: all(0),
        additional_damage_against_attacker_priests: 0,
        combo_damage: 0,
        combo_type: 0,
        setting: DamagePercentSetting::default(),
    })
}

/// A `MAGIC_TYPE2` row.
pub fn arrow(id: i32, hit_type: i32, need: i32, against: PerClass) -> MagicEffect {
    MagicEffect::Arrow(MagicType2 {
        magic_id: MagicId(id),
        hit_type,
        hit_rate: 100,
        additional_range: 100,
        required_arrow_count: need,
        additional_damage_against: against,
        setting: DamagePercentSetting::default(),
    })
}

/// A `MAGIC_TYPE3` row.
pub fn vital(
    id: i32,
    direct: i32,
    first: i32,
    over_time: i32,
    radius: u32,
    duration: u32,
    element: i32,
) -> MagicEffect {
    MagicEffect::Vital(MagicType3 {
        magic_id: MagicId(id),
        direct_type: direct,
        first_damage: first,
        damage_over_time: over_time,
        radius_cm: radius,
        duration_seconds: duration,
        element,
        end_damage: 0,
        setting: DamagePercentSetting::default(),
    })
}

/// A `MAGIC_TYPE4` row with a buff type, a speed and a duration.
pub fn buff(id: i32, buff_type: i32, speed: i32, duration: u32) -> MagicEffect {
    MagicEffect::Buff(MagicType4 {
        magic_id: MagicId(id),
        buff_type,
        radius_cm: 0,
        duration_seconds: duration,
        attack_speed_percent: 100,
        movement_speed_percent: speed,
        defense: 0,
        defense_percent: 100,
        maximum_health: 0,
        maximum_health_percent: 100,
        maximum_mana: 0,
        maximum_mana_percent: 100,
        strength: 0,
        stamina: 0,
        dexterity: 0,
        intelligence: 0,
        charisma: 0,
        resistances: ro_content::BuffResistances {
            fire: 0,
            cold: 0,
            lightning: 0,
            magic: 0,
            disease: 0,
            poison: 0,
        },
        attack: 100,
        magic_attack: 100,
        special_amount: 0,
        hit_rate: 100,
        avoid_rate: 0,
        experience_percent: 0,
        is_passive_ability: None,
    })
}

/// `Superior Impact`: type 1, `Type` 1, `Hitrate` 100, `hit` 290, 300 against every class; `Msp` 280,
/// `ReCastTime` 0.5, enemy, page 1128 (Paladin, master, 10 points).
pub fn superior_impact() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            SUPERIOR_IMPACT,
            1128,
            10,
            280,
            0,
            0.0,
            0.5,
            0.0,
            SkillMoral::MoralEnemy,
            (1, 0),
            100,
            0,
        ),
        vec![melee(SUPERIOR_IMPACT, 1, 100, 290, all(300))],
    )
}

/// `Toxic Dagger`: type 1 `Type` 2, `hit` 24; page 1076 (Bounty Hunter).
pub fn toxic_dagger() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            TOXIC_DAGGER,
            1076,
            36,
            85,
            0,
            0.0,
            25.0,
            0.0,
            SkillMoral::MoralEnemy,
            (1, 0),
            100,
            9,
        ),
        vec![melee(TOXIC_DAGGER, 2, 100, 24, all(24))],
    )
}

/// `Rapid Arrow`: type 2, `HitType` 0, `NeedArrow` 1, 125 against players, 100 (`sAddDamageKurians`)
/// against a monster; 7 MP, item 391010000, no cooldown, `CastTime` 13.
pub fn rapid_arrow() -> (MagicBase, Vec<MagicEffect>) {
    let against = PerClass {
        warriors: 125,
        rogues: 125,
        mages: 125,
        priests: 125,
        kurians: 100,
    };
    (
        base(
            RAPID_ARROW,
            1020,
            5,
            7,
            ARROW_ITEM,
            13.0,
            0.0,
            0.0,
            SkillMoral::MoralEnemy,
            (2, 0),
            10,
            7,
        ),
        vec![arrow(RAPID_ARROW, 0, 1, against)],
    )
}

/// `Tripple Shot`: type 2, `NeedArrow` 3, 35 MP.
pub fn tripple_shot() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            TRIPPLE_SHOT,
            1075,
            24,
            35,
            ARROW_ITEM,
            13.0,
            0.0,
            10.0,
            SkillMoral::MoralEnemy,
            (2, 0),
            40,
            7,
        ),
        vec![arrow(TRIPPLE_SHOT, 0, 3, all(100))],
    )
}

/// `Spectral Spear`: type 2, `NeedArrow` 0, item 370008000, 150 MP, 60 s.
pub fn spectral_spear() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            SPECTRAL_SPEAR,
            1065,
            72,
            150,
            SPEAR_ITEM,
            13.0,
            60.0,
            30.0,
            SkillMoral::MoralEnemy,
            (2, 0),
            15,
            9,
        ),
        vec![arrow(SPECTRAL_SPEAR, 2, 0, all(400))],
    )
}

/// `Arrow Shower` 30326349: `Type1` 3 (direct 26, radius 650), forced into the arrow leg with its
/// type-2 row (273); area enemy, `Range` 30, 45 MP, item 391010000, 90 s.
pub fn arrow_shower() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            ARROW_SHOWER,
            2085,
            30,
            45,
            ARROW_ITEM,
            13.0,
            90.0,
            30.0,
            SkillMoral::MoralAreaEnemy,
            (3, 0),
            10,
            7,
        ),
        vec![
            vital(ARROW_SHOWER, 26, -1000, 0, 650, 0, 1),
            arrow(ARROW_SHOWER, 0, 1, all(273)),
        ],
    )
}

/// `Sprint` of class 112: type 4 (`BuffType` 6, `Speed` 150, 10 s), self, 2 MP, 6 s, page 1120.
pub fn sprint() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            SPRINT_112,
            1120,
            1,
            2,
            0,
            0.0,
            6.0,
            0.0,
            SkillMoral::MoralSelf,
            (4, 0),
            100,
            9,
        ),
        vec![buff(SPRINT_112, 6, 150, 10)],
    )
}

/// `Chosen`: type 4 (`BuffType` 1, 900 s), party, `CastTime` 15, 480 MP, `Range` 300000, page 1126
/// (category 6, 68 points).
pub fn chosen() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            CHOSEN,
            1126,
            68,
            480,
            0,
            15.0,
            0.0,
            300_000.0,
            SkillMoral::MoralParty,
            (4, 0),
            47,
            9,
        ),
        vec![buff(CHOSEN, 1, 100, 900)],
    )
}

/// `Healing Spring`: type 3 direct 1, +1000; friend with me, `CastTime` 15, 90 MP, `Range` 25.
pub fn healing_spring() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            HEALING_SPRING,
            1125,
            35,
            90,
            0,
            15.0,
            0.0,
            25.0,
            SkillMoral::MoralFriendWithme,
            (3, 0),
            80,
            9,
        ),
        vec![vital(HEALING_SPRING, 1, 1000, 0, 0, 0, 0)],
    )
}

/// `Holy Shock II` of class 112: type 3 direct 1, −77 (element 4, magic); enemy, `CastTime` 15, 10 MP,
/// `ReCastTime` 5.4, `Range` 25, page 1120.
pub fn holy_shock_ii() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            HOLY_SHOCK_II,
            1120,
            8,
            10,
            0,
            15.0,
            5.4,
            25.0,
            SkillMoral::MoralEnemy,
            (3, 0),
            50,
            9,
        ),
        vec![vital(HOLY_SHOCK_II, 1, -77, 0, 0, 0, 4)],
    )
}

/// `Great health potion`: type 3 direct 111, +800; self, item 889014000, `CastTime` 5, 2 s, page 0.
pub fn great_health_potion() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            GREAT_HEALTH_POTION,
            0,
            0,
            0,
            HEALTH_POTION_ITEM,
            5.0,
            2.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(GREAT_HEALTH_POTION, 111, 800, 0, 0, 0, 0)],
    )
}

/// `Earthshaker Strike` 30159308: type 1 (`Type` 1, `Hitrate` 100, `hit` 345, 400 against warriors,
/// 328 rogues, 300 mages, 345 priests and kurians), `Range` (`area_range`) 500 "around the target",
/// `Moral` 35, 350 MP, `ReCastTime` 15, instant. On the Paladin's page (1125) so that the class gate
/// passes (its own page is 1067).
pub fn earthshaker_strike() -> (MagicBase, Vec<MagicEffect>) {
    let MagicEffect::Melee(mut row) = melee(
        EARTHSHAKER_STRIKE,
        1,
        100,
        345,
        PerClass {
            warriors: 400,
            rogues: 328,
            mages: 300,
            priests: 345,
            kurians: 345,
        },
    ) else {
        unreachable!()
    };
    row.area_range = RawAreaRange(500);
    (
        base(
            EARTHSHAKER_STRIKE,
            1125,
            1,
            350,
            0,
            0.0,
            15.0,
            0.0,
            SkillMoral::MoralAreaEnemyTargetBased,
            (1, 0),
            100,
            9,
        ),
        vec![MagicEffect::Melee(row)],
    )
}

/// `Minor Sacrifice` 30159974: type 3 direct 113, `FirstDamage` 120 ("Sacrifices 185 mana points to
/// recover 120 health points"), `Moral` 2, 185 MP, `ReCastTime` 0.2, `Range` 25; on the Paladin's
/// page (its own is 1077).
pub fn minor_sacrifice() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            MINOR_SACRIFICE,
            1125,
            1,
            185,
            0,
            0.0,
            0.2,
            25.0,
            SkillMoral::MoralFriendWithme,
            (3, 0),
            100,
            9,
        ),
        vec![vital(MINOR_SACRIFICE, 113, 120, 0, 0, 0, 0)],
    )
}

/// `Blood Sacrifice` 30158949: type 3 direct 115, `FirstDamage` 80, `EndDamage` 50 ("Sacrifices 80% of
/// max HP and heals the selected party member with the half of it"), `Moral` 4, 320 MP,
/// `ReCastTime` 45; `Type2` 25 has no table. On the Paladin's page (its own is 1066).
pub fn blood_sacrifice() -> (MagicBase, Vec<MagicEffect>) {
    let MagicEffect::Vital(mut row) = vital(BLOOD_SACRIFICE, 115, 80, 0, 0, 0, 0) else {
        unreachable!()
    };
    row.end_damage = 50;
    (
        base(
            BLOOD_SACRIFICE,
            1125,
            1,
            320,
            0,
            0.0,
            45.0,
            0.0,
            SkillMoral::MoralParty,
            (3, 25),
            100,
            9,
        ),
        vec![MagicEffect::Vital(row)],
    )
}

/// An arrow skill of the Paladin's page (1125, no bow requirement: `ItemGroup` 9) with `need` arrows
/// of [`ARROW_ITEM`], `HitType` 2 and `Hitrate` `hit_rate` (the fixed roll: 100 never misses), 120 %
/// against every class, `mana` MP, `CastTime` 13 and `cooldown_s`.
pub fn paladin_arrow(
    id: i32,
    need: i32,
    hit_rate: i32,
    mana: i32,
    cooldown_s: f32,
) -> (MagicBase, Vec<MagicEffect>) {
    let MagicEffect::Arrow(mut row) = arrow(id, 2, need, all(120)) else {
        unreachable!()
    };
    row.hit_rate = hit_rate;
    (
        base(
            id,
            1125,
            1,
            mana,
            ARROW_ITEM,
            13.0,
            cooldown_s,
            0.0,
            SkillMoral::MoralEnemy,
            (2, 0),
            100,
            9,
        ),
        vec![MagicEffect::Arrow(row)],
    )
}

/// `Bloodlust` 30159965: type 3 direct 9, `FirstDamage` 10, `Moral` 7, 120 MP, 60 s, `Range` 5; on the
/// Paladin's page and without its cast bar and dagger (its own is 1076).
pub fn bloodlust() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            BLOODLUST,
            1125,
            1,
            120,
            0,
            0.0,
            60.0,
            5.0,
            SkillMoral::MoralEnemy,
            (3, 0),
            100,
            9,
        ),
        vec![vital(BLOODLUST, 9, 10, 0, 0, 0, 0)],
    )
}
