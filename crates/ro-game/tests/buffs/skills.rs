//! The buffs of the tests, with the type-4 columns of build 2026-12-04
//! (`data/builds/2026-12-04/dump_ram_MAGIC_TYPE4.jsonl`) for the skills the official session
//! 2026-12-12 measured (`official-session-mining.md` §5). The `content.magic` rows are made instant,
//! without a class, an item or a cooldown, so that the tests judge the buff, not the cast gates.

use ro_content::{MagicBase, MagicEffect, MagicId, MagicType4};
use ro_protocol::enums::SkillMoral;

use crate::rows;

/// `Chosen`: `BuffType` 1, `MaxHP` 2000, 900 s.
pub const CHOSEN: i32 = 30_156_993;
/// `Shelter`: `BuffType` 2, `AC` 300, 900 s.
pub const SHELTER: i32 = 30_157_003;
/// `Aarvad's Myth`: `BuffType` 4, `Attack` 150, 240 s.
pub const AARVAD: i32 = 30_156_107;
/// `Strength of the Beast`: `BuffType` 7, `Str` 30, 700 s.
pub const BEAST: i32 = 30_156_622;
/// `Torture`: `BuffType` 2, `ACPct` 70, 90 s, on an enemy.
pub const TORTURE: i32 = 30_157_024;
/// `Undying`: `BuffType` 176, `ACPct` 20, 10 s.
pub const UNDYING: i32 = 30_156_927;
/// A second skill of `BuffType` 2 (`300 DEF`, an item buff: `AC` 300, 3600 s).
pub const DEF_300: i32 = 30_028_186;
/// A slow of `BuffType` 40 (`Speed` 50, 5 s) on an enemy (test row).
pub const SLOW_40: i32 = 30_900_040;
/// A stun of `BuffType` 47 (3 s) on an enemy (test row).
pub const STUN_47: i32 = 30_900_047;
/// A food of Rise's own `BuffType` 209 (`Stuffed Eggplant`: crafting experience, `ExpPct` 115, 600 s).
pub const EGGPLANT: i32 = 30_029_200;
/// A maximum-HP debuff of 80 % on an enemy (test row of `BuffType` 1).
pub const WITHER: i32 = 30_900_001;
/// A short defence buff of `BuffType` 2 (`AC` 50, 10 s; test row).
pub const GUARD: i32 = 30_900_002;
/// A scroll: `BuffType` 11 (`ExpPct` 150), 3600 s, no class and using up [`SCROLL_ITEM`], so an item
/// buff (K158's rule, K323; test row).
pub const SCROLL: i32 = 30_900_011;
/// The item [`SCROLL`] uses up (test row).
pub const SCROLL_ITEM: i32 = 810_900_011;
/// An item buff: a scroll's skill outside the class pages that uses up its item (`BuffType` 7, `Str` 10,
/// 1800 s; test row; the form of `Scroll of Valor`, `UseItem` 800027000, `Skill` 0).
pub const STRENGTH_SCROLL: i32 = 30_900_007;
/// The item the scroll's skill uses up (test row).
const STRENGTH_SCROLL_ITEM: i32 = 800_900_007;

/// A type-4 row of `id` with `buff_type`, `duration` and the columns `edit` sets.
pub fn row(
    id: i32,
    buff_type: i32,
    duration: u32,
    edit: impl FnOnce(&mut MagicType4),
) -> MagicType4 {
    let MagicEffect::Buff(mut r) = rows::buff(id, buff_type, 100, duration) else {
        unreachable!()
    };
    edit(&mut r);
    r
}

/// The free page of the tests' warrior.
const WARLORD_PAGE: i32 = 1060;

/// An instant skill of that warrior, of `moral`, whose first effect is `row`.
pub fn skill(row: MagicType4, moral: SkillMoral) -> (MagicBase, Vec<MagicEffect>) {
    let mut base = rows::base(
        row.magic_id.0,
        WARLORD_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        25.0,
        moral,
        (4, 0),
        100,
        9,
    );
    base.magic_id = MagicId(row.magic_id.0);
    (base, vec![MagicEffect::Buff(row)])
}

/// Every buff of the tests.
pub fn every_buff() -> Vec<(MagicBase, Vec<MagicEffect>)> {
    vec![
        skill(
            row(CHOSEN, 1, 900, |r| r.maximum_health = 2000),
            SkillMoral::MoralSelf,
        ),
        skill(
            row(SHELTER, 2, 900, |r| r.defense = 300),
            SkillMoral::MoralSelf,
        ),
        skill(
            row(DEF_300, 2, 3600, |r| r.defense = 300),
            SkillMoral::MoralSelf,
        ),
        skill(
            row(AARVAD, 4, 240, |r| r.attack = 150),
            SkillMoral::MoralSelf,
        ),
        skill(
            row(BEAST, 7, 700, |r| r.strength = 30),
            SkillMoral::MoralSelf,
        ),
        skill(
            row(TORTURE, 2, 90, |r| r.defense_percent = 70),
            SkillMoral::MoralEnemy,
        ),
        skill(
            row(SLOW_40, 40, 5, |r| r.movement_speed_percent = 50),
            SkillMoral::MoralEnemy,
        ),
        skill(row(STUN_47, 47, 3, |_| {}), SkillMoral::MoralEnemy),
        skill(
            row(EGGPLANT, 209, 600, |r| r.experience_percent = 115),
            SkillMoral::MoralSelf,
        ),
        skill(
            row(WITHER, 1, 60, |r| r.maximum_health_percent = 80),
            SkillMoral::MoralEnemy,
        ),
        skill(
            row(UNDYING, 176, 10, |r| r.defense_percent = 20),
            SkillMoral::MoralSelf,
        ),
        skill(row(GUARD, 2, 10, |r| r.defense = 50), SkillMoral::MoralSelf),
        sprint(),
        scroll(),
        strength_scroll(row(STRENGTH_SCROLL, 7, 1800, |r| r.strength = 10)),
    ]
}

/// [`SCROLL`]: the buff of an item, outside every class page.
pub fn scroll() -> (MagicBase, Vec<MagicEffect>) {
    let (mut base, rows) = skill(
        row(SCROLL, 11, 3600, |r| r.experience_percent = 150),
        SkillMoral::MoralSelf,
    );
    base.skill_page_id = 0;
    base.class = None;
    base.category = None;
    base.required_item = Some(ro_util::ItemId(SCROLL_ITEM));
    (base, rows)
}

/// An item buff of `row` ([`STRENGTH_SCROLL`]): no class page, the item it uses up, cast at its user.
pub fn strength_scroll(row: MagicType4) -> (MagicBase, Vec<MagicEffect>) {
    let mut base = rows::base(
        row.magic_id.0,
        0,
        0,
        0,
        STRENGTH_SCROLL_ITEM,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralSelf,
        (4, 0),
        100,
        9,
    );
    base.magic_id = MagicId(row.magic_id.0);
    (base, vec![MagicEffect::Buff(row)])
}

/// `Sprint` (30156120, the captured one): `BuffType` 6, `Speed` 150, 10 s, `Msp` 2, `ReCastTime` 6,
/// self; on the page of the tests' warrior.
pub fn sprint() -> (MagicBase, Vec<MagicEffect>) {
    let (mut base, rows) = rows::sprint();
    base.skill_page_id = WARLORD_PAGE;
    base.class = Some(ro_content::PlayerClass::Warlord);
    base.category = Some(ro_content::SkillPointCategory::SkillPointFree);
    base.required_skill_points = 0;
    (base, rows)
}
