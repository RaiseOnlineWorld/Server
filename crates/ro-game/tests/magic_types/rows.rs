//! The skills of the tests, with the rows of build 2026-12-04 (`data/builds/2026-12-04/
//! dump_ram_MAGIC*.jsonl`) for the columns the engine reads. Two skills are synthetic, because no Rise
//! skill names their row: the type-6 row 30056957 and the type-5 kind-5 row 29979226 (each table
//! document's §3 names the row as one without a skill).

use std::time::Duration;

use ro_content::{
    CastRange, DamagePercentSetting, MagicBase, MagicEffect, MagicId, MagicServerSetting,
    MagicType3, MagicType5, MagicType6, MagicType7, MagicType8, MagicType9, MagicType18,
    PlayerClass, RawActorLifetime, RawActorRadius, RawCastTime, RawDetectionRadius, RawItemGroup,
    RawSuccessRate, RawWarpDistance, SkillPointCategory,
};
use ro_protocol::enums::{EMagicEtcTypes, SkillMoral};
use ro_util::ItemId;

/// A skill: its `content.magic` row and its effect rows.
pub type Skill = (MagicBase, Vec<MagicEffect>);

pub const DISPEL_ITEM: i32 = 29_960_742;
pub const DISPEL_ITEM_USE: i32 = 660_001_270;
pub const RESURRECTION_SCROLL: i32 = 30_065_628;
pub const RESURRECTION_SCROLL_USE: i32 = 810_410_900;
pub const RESURRECT: i32 = 30_156_973;
/// `Resurrection Cube`, the stone of the resurrection skills (`ITEMBASE` 379006000).
pub const RESURRECTION_CUBE: i32 = 379_006_000;
/// The type-5 row of kind 5 that no skill names.
pub const CURE_KIND_5_ROW: i32 = 29_979_226;
pub const SLEEPING_POTION: i32 = 30_029_282;
pub const SLEEPING_POTION_USE: i32 = 650_012_560;
pub const TAUNT: i32 = 30_149_697;
pub const BLINK_MOUNT: i32 = 29_960_744;
pub const SWAP_ITEM: i32 = 29_960_747;
pub const SWAP_ITEM_USE: i32 = 660_001_140;
pub const FRIEND_TELEPORT: i32 = 30_028_185;
pub const FRIEND_TELEPORT_USE: i32 = 810_411_100;
pub const STEALTH_POTION: i32 = 30_075_636;
pub const STEALTH_POTION_USE: i32 = 650_012_705;
/// `Vanish` of page 1077 (type 9 state 1): the skill of the tests' stealth entries.
pub const VANISH: i32 = 30_159_979;
/// `Sharp Eye` of page 1077 (type 9 state 4): the skill of the tests' detection.
pub const SHARP_EYE: i32 = 30_159_880;
pub const AURA: i32 = 29_951_237;
pub const ANIM_83: i32 = 30_040_832;
/// The free page of the caster's class (Paladin), for a synthetic skill of its own.
pub const PALADIN_PAGE: i32 = 1120;
/// The free page of the Warlord.
pub const WARLORD_PAGE: i32 = 1060;
/// `UseItem` of `Sigil of Monster Summon`.
pub const MONSTER_SUMMON_USE: i32 = 800_028_000;
pub const DINO_MOUNT: i32 = 30_076_815;
pub const RAE_PET: i32 = 30_076_197;
pub const MONSTER_SUMMON: i32 = 30_076_814;
/// `Mark the Weakling` (MAGIC 30161359).
pub const MARK_WEAKLING: i32 = 30_161_359;
/// Its page, `Skill` 1088 of the MAGIC row (build 2026-12-23): the Rogue master's (class 108, category 8).
pub const MARK_WEAKLING_PAGE: i32 = 1088;
/// The one type-6 row (`Harpy Queen`), named by no skill.
pub const TRANSFORM_ROW: i32 = 30_056_957;
/// `Lightning Meteor` of page 1107: an enemy area of type 3 (fix round 1 I-3).
pub const LIGHTNING_METEOR: i32 = 30_154_860;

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
        required_item: (item != 0).then_some(ItemId(item)),
        cast_time: RawCastTime(cast_time),
        cooldown: Duration::from_secs_f32(cooldown_s),
        cast_range: CastRange::from_stored(range).unwrap(),
        target: moral,
        special_type: EMagicEtcTypes::None,
        first_effect_type: types.0,
        second_effect_type: types.1,
        success_rate: RawSuccessRate(success),
        item_group: RawItemGroup(9),
        setting: MagicServerSetting::default(),
    }
}

fn cure(id: i32, kind: i32, recovery: i32) -> MagicEffect {
    MagicEffect::Cure(MagicType5 {
        magic_id: MagicId(id),
        recover_type: kind,
        experience_recovery_percent: recovery,
        required_stone_count: stones_of(kind, recovery),
    })
}

/// `NeedStone` of the build's type-5 rows: 30 for `Resurrect` (recovery 75), 4 for `Revive` (50),
/// 1 on the kind-5 row without a skill, else 0.
fn stones_of(kind: i32, recovery: i32) -> i32 {
    match (kind, recovery) {
        (3, 75) => 30,
        (3, 50) => 4,
        (5, _) => 1,
        _ => 0,
    }
}

fn control(id: i32, target_change: i32, radius: u32, duration: u32) -> MagicEffect {
    MagicEffect::Control(MagicType7 {
        magic_id: MagicId(id),
        target_change,
        radius_cm: radius,
        duration_seconds: duration,
    })
}

pub fn warp(id: i32, warp_type: i32, distance: i32) -> MagicEffect {
    MagicEffect::Warp(MagicType8 {
        magic_id: MagicId(id),
        warp_type,
        distance: RawWarpDistance(distance),
    })
}

fn stealth(id: i32, state: i32, duration: u32) -> MagicEffect {
    MagicEffect::Stealth(MagicType9 {
        magic_id: MagicId(id),
        state_change: state,
        radius: RawDetectionRadius(if state == 4 { 25 } else { 0 }),
        vision: 100,
        duration_seconds: duration,
    })
}

fn actor(id: i32, action_id: i32, action_type: i32, lifetime: f32) -> MagicEffect {
    MagicEffect::Actor(MagicType18 {
        magic_id: MagicId(id),
        action_id,
        action_type,
        lifetime: RawActorLifetime(lifetime),
        // The placed actors' `radius` 1.0; 0 on every other action.
        radius: RawActorRadius(if action_type == 1 { 1.0 } else { 0.0 }),
    })
}

/// `Dispel` (the item skill): type 5 kind 7, self, item 660001270, `Range` 30.
pub fn dispel_item() -> Skill {
    let b = base(
        DISPEL_ITEM,
        0,
        0,
        0,
        DISPEL_ITEM_USE,
        0.0,
        0.0,
        30.0,
        SkillMoral::MoralSelf,
        (5, 0),
        100,
    );
    (b, vec![cure(DISPEL_ITEM, 7, 0)])
}

/// `Resurrection Scroll`: type 5 kind 4 (recovery 99), self, item 810410900, `ReCastTime` 2.
pub fn resurrection_scroll() -> Skill {
    let b = base(
        RESURRECTION_SCROLL,
        0,
        0,
        0,
        RESURRECTION_SCROLL_USE,
        0.0,
        2.0,
        0.0,
        SkillMoral::MoralSelf,
        (5, 0),
        100,
    );
    (b, vec![cure(RESURRECTION_SCROLL, 4, 99)])
}

/// `Resurrect` of page 1127: type 5 kind 3 (recovery 75), the corpse of a friend, 750 MP, the stone
/// 379006000, `CastTime` 15, `ReCastTime` 25, `Range` 2, level 52.
pub fn resurrect() -> Skill {
    let b = base(
        RESURRECT,
        1127,
        52,
        750,
        RESURRECTION_CUBE,
        15.0,
        25.0,
        2.0,
        SkillMoral::MoralCorpseFriend,
        (5, 0),
        50,
    );
    (b, vec![cure(RESURRECT, 3, 75)])
}

/// A synthetic self skill naming the type-5 row of kind 5 (no Rise skill names it).
pub fn cure_kind_5() -> Skill {
    let b = base(
        CURE_KIND_5_ROW,
        PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (5, 0),
        100,
    );
    (b, vec![cure(CURE_KIND_5_ROW, 5, 0)])
}

/// `Sleeping Potion`: type 7 sleep, 60 s, an enemy, item 650012560, `Range` 25.
pub fn sleeping_potion() -> Skill {
    let b = base(
        SLEEPING_POTION,
        0,
        0,
        0,
        SLEEPING_POTION_USE,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (7, 0),
        100,
    );
    (b, vec![control(SLEEPING_POTION, 2, 0, 60)])
}

/// `Taunt` of page 1056: type 7 taunt, 9 s, an enemy, 30 MP, `ReCastTime` 60, `Range` 10, level 24.
pub fn taunt() -> Skill {
    let b = base(
        TAUNT,
        1056,
        24,
        30,
        0,
        0.0,
        60.0,
        10.0,
        SkillMoral::MoralEnemy,
        (7, 0),
        100,
    );
    (b, vec![control(TAUNT, 1, 0, 9)])
}

/// `Blink` of the mount race, here on the free page of the caster's class: type 8 warp 20 (20 m forward), self, `ReCastTime` 20, `Range` 100.
pub fn blink_mount() -> Skill {
    let b = base(
        BLINK_MOUNT,
        PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        20.0,
        100.0,
        SkillMoral::MoralSelf,
        (8, 0),
        100,
    );
    (b, vec![warp(BLINK_MOUNT, 20, 20)])
}

/// `Swap` (the item skill): type 8 warp 26, an enemy, item 660001140, `CastTime` 5, `Range` 100.
pub fn swap_item() -> Skill {
    let b = base(
        SWAP_ITEM,
        0,
        0,
        0,
        SWAP_ITEM_USE,
        5.0,
        0.0,
        100.0,
        SkillMoral::MoralEnemy,
        (8, 0),
        100,
    );
    (b, vec![warp(SWAP_ITEM, 26, 25)])
}

/// `Friend Teleport Scroll`: type 8 warp 25, a friend, item 810411100, `Range` 10000.
pub fn friend_teleport() -> Skill {
    let b = base(
        FRIEND_TELEPORT,
        0,
        0,
        0,
        FRIEND_TELEPORT_USE,
        0.0,
        1.0,
        10_000.0,
        SkillMoral::MoralFriendExceptme,
        (8, 0),
        100,
    );
    (b, vec![warp(FRIEND_TELEPORT, 25, 10_000)])
}

/// `Stealth Potion`: type 9 state 2 (until attacking), 30 s, self, item 650012705, `CastTime` 5.
pub fn stealth_potion() -> Skill {
    let b = base(
        STEALTH_POTION,
        0,
        0,
        0,
        STEALTH_POTION_USE,
        5.0,
        60.0,
        0.0,
        SkillMoral::MoralSelf,
        (9, 0),
        100,
    );
    (b, vec![stealth(STEALTH_POTION, 2, 30)])
}

/// `Vanish`: type 9 `state_change` 1 for 40 s, self, `CastTime` 15 as every `Vanish` of the build: a cast
/// bar (here on the free page of the Warlord, the class of the test characters).
pub fn vanish() -> Skill {
    let b = base(
        VANISH,
        WARLORD_PAGE,
        0,
        0,
        0,
        15.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (9, 0),
        100,
    );
    (b, vec![stealth(VANISH, 1, 40)])
}

/// `Aura` of page 1125: type 18 placed actor 300506, 10 s, an enemy area, 160 MP, `CastTime` 15,
/// `ReCastTime` 15, `Range` 30, level 56.
pub fn aura() -> Skill {
    let b = base(
        AURA,
        1125,
        56,
        160,
        0,
        15.0,
        15.0,
        30.0,
        SkillMoral::MoralAreaEnemy,
        (18, 0),
        50,
    );
    (b, vec![actor(AURA, 300_506, 1, 10.0)])
}

/// `Anim83`: type 18 emote, self.
pub fn anim_83() -> Skill {
    let b = base(
        ANIM_83,
        0,
        0,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (18, 0),
        100,
    );
    (b, vec![actor(ANIM_83, 521_183, 4, 0.0)])
}

/// `Dino (Xmas)`: type 18 mount 491344, self, `ReCastTime` 2.
pub fn dino_mount() -> Skill {
    let b = base(
        DINO_MOUNT,
        0,
        0,
        0,
        0,
        0.0,
        2.0,
        0.0,
        SkillMoral::MoralSelf,
        (18, 0),
        0,
    );
    (b, vec![actor(DINO_MOUNT, 491_344, 2, 5.0)])
}

/// `Rae`: type 18 pet 491001, self, `ReCastTime` 2.
pub fn rae_pet() -> Skill {
    let b = base(
        RAE_PET,
        0,
        0,
        0,
        0,
        0.0,
        2.0,
        0.0,
        SkillMoral::MoralSelf,
        (18, 0),
        0,
    );
    (b, vec![actor(RAE_PET, 491_001, 3, 5.0)])
}

/// `Sigil of Monster Summon`: type 18 summon (`action_id` 1), self, no item for the test.
pub fn monster_summon() -> Skill {
    let b = base(
        MONSTER_SUMMON,
        0,
        0,
        0,
        MONSTER_SUMMON_USE,
        0.0,
        2.0,
        0.0,
        SkillMoral::MoralSelf,
        (18, 0),
        0,
    );
    (b, vec![actor(MONSTER_SUMMON, 1, 10, 0.0)])
}

/// `Mark the Weakling` 30161359: type 18 action 255 (`skillID` 108816), self, no item (K344). Its page, points
/// and success rate are the MAGIC row's (build 2026-12-23: `Skill` 1088, `SkillLevel` 15, `SuccessRate`
/// 100): a skill of page 0 without an item is no player's skill (`magic::active::castable`), so a cast of
/// the caster must name its class page. Cast time, cooldown and mana stay the test's (an instant cast).
pub fn mark_the_weakling() -> Skill {
    let b = base(
        MARK_WEAKLING,
        MARK_WEAKLING_PAGE,
        15,
        0,
        0,
        0.0,
        2.0,
        0.0,
        SkillMoral::MoralSelf,
        (18, 0),
        100,
    );
    (b, vec![actor(MARK_WEAKLING, 108_816, 255, 0.0)])
}

/// A synthetic self skill naming the one type-6 row (no Rise skill names it).
pub fn transform() -> Skill {
    let b = base(
        TRANSFORM_ROW,
        PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (6, 0),
        100,
    );
    (
        b,
        vec![MagicEffect::Transform(MagicType6 {
            magic_id: MagicId(TRANSFORM_ROW),
            name: "Harpy Queen".to_owned(),
            size_percent: 180,
            duration_seconds: 3600,
            skill_success_rate_percent: 0,
        })],
    )
}

/// `Lightning Meteor` of page 1107: type 3 direct 1, `FirstDamage` -1422, radius 1200, lightning, an
/// enemy area, 520 MP, `CastTime` 13, `ReCastTime` 18.3, `Range` 25, level 70.
pub fn lightning_meteor() -> Skill {
    let b = base(
        LIGHTNING_METEOR,
        1107,
        70,
        520,
        0,
        13.0,
        18.3,
        25.0,
        SkillMoral::MoralAreaEnemy,
        (3, 0),
        10,
    );
    (
        b,
        vec![MagicEffect::Vital(MagicType3 {
            magic_id: MagicId(LIGHTNING_METEOR),
            direct_type: 1,
            first_damage: -1422,
            damage_over_time: 0,
            radius_cm: 1200,
            duration_seconds: 0,
            element: 3,
            end_damage: 0,
            setting: DamagePercentSetting::default(),
        })],
    )
}
