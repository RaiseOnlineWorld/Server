//! Which skills a player may cast at all (K221): the active ones. The skill bar plays no part.
//!
//! **A class skill** is active by the client's own rule, `MMO_Native_Player.IsOpenSkill`
//! (`0x145799DB0`), which its skill window shows as `isSkillActive?` and asks before a skill can be
//! dragged to the bar: the skill's page is the player's class; a tree skill has its points in the tree, a
//! free skill the player's level, an awakening skill (`Etc` 106) the awakening level; and a skill with
//! `TargetAction` 1 stands in the list its skill quest fills. The level a tree skill needs as well is this
//! server's (points above the level cannot be had).
//!
//! **A skill without a class** (page 0, 1 or 10) is outside that rule; what holds it is this server's own:
//! an item's skill (page 0 with `UseItem`) needs the item (gate 11 of [`super::cast::validate`]), a mount
//! or pet skill the living entry of the "Pets & Mounts" list, and every other one (a monster's, a tower's,
//! a weapon's proc, an event's) is no player's. In build 2026-12-04 no item names a skill of page 0
//! without `UseItem`, except the mount race's `Blink`.

use ro_content::{Content, MagicBase, MagicDef, MagicEffect, SkillPointCategory};
use ro_protocol::enums::EMagicEtcTypes;

use super::refusal::CastRefusal;
use super::type18::{ACTION_EMOTE, ACTION_MOUNT, ACTION_PET};
use crate::player::Player;

/// Category 8 (master) needs the level `required_skill_points + 60` (`magic.md` 4.2: client code
/// 0x1457C24B0 and the 18 master skill quests).
const MASTER_LEVEL_OFFSET: i32 = 60;
/// The page of the items' skills (`magic.md` 4.2).
const ITEM_SKILL_PAGE: i32 = 0;
/// The category digit of a page id.
const PAGE_CATEGORY_DIVISOR: i32 = 10;

/// The level a tree skill needs: its points, and [`MASTER_LEVEL_OFFSET`] more in category 8 (a free skill
/// needs its points as the level too). [`active`] asks it, and the skill matrix reads it ([`crate::audit`],
/// K224).
pub fn required_level(base: &MagicBase) -> i32 {
    if base.category == Some(SkillPointCategory::SkillPointMaster) {
        base.required_skill_points
            .saturating_add(MASTER_LEVEL_OFFSET)
    } else {
        base.required_skill_points
    }
}

/// Whether the class skill `magic` is active for `owner` (module documentation); a skill without a class
/// passes, [`castable`] judges it.
pub(super) fn active(owner: &Player, magic: &MagicDef) -> Result<(), CastRefusal> {
    let base = &magic.base;
    let Some(class) = base.class else {
        return Ok(());
    };
    if class != owner.class {
        return Err(CastRefusal::OtherClass);
    }
    let needed = base.required_skill_points;
    if base.special_type == EMagicEtcTypes::AwakeningLevelSkill {
        if owner.awake_level < needed {
            return Err(CastRefusal::AwakeningTooLow);
        }
    } else if base.category == Some(SkillPointCategory::SkillPointFree) {
        if owner.level < needed {
            return Err(CastRefusal::LevelTooLow);
        }
    } else {
        if owner.level < required_level(base) {
            return Err(CastRefusal::LevelTooLow);
        }
        // Category 9 has no enum name and gets no points, so its skills stay closed, as the client's.
        let held = usize::try_from(base.skill_page_id % PAGE_CATEGORY_DIVISOR)
            .ok()
            .and_then(|category| owner.skill_points.get(category))
            .copied()
            .unwrap_or(0);
        if held < needed {
            return Err(CastRefusal::NotLearned);
        }
    }
    if base.needs_unlock && !owner.unlocked_skills.contains(&base.magic_id) {
        return Err(CastRefusal::NotUnlocked);
    }
    Ok(())
}

/// Whether a request of `owner`'s client may name `magic` at all: an operator skill is a full game
/// master's, a skill a charge trigger executes (`Fatal Arrow`'s free second shot) is the trigger's alone,
/// and a skill without a class has its source (module documentation).
pub(super) fn castable(
    owner: &Player,
    content: &Content,
    magic: &MagicDef,
    now_unix_s: i64,
) -> Result<(), CastRefusal> {
    let base = &magic.base;
    if base.setting.is_operator_skill == Some(true) && !crate::gm::is_full_gm(owner.authority) {
        return Err(CastRefusal::NotAPlayerSkill);
    }
    if content.magic_triggers.is_executed(base.magic_id) {
        return Err(CastRefusal::NotAPlayerSkill);
    }
    if base.class.is_some() {
        return Ok(());
    }
    // The fixed skill bar of an event level (the mount race's nine race skills, Blink among them; K390 (3)): its
    // riders may name them; the eight that need an item still need it, the cost gate takes it.
    if is_event_skill(owner, content, base.magic_id) {
        return Ok(());
    }
    if base.skill_page_id != ITEM_SKILL_PAGE {
        return Err(CastRefusal::NotAPlayerSkill);
    }
    if base.required_item.is_some() {
        return Ok(());
    }
    let registered = matches!(
        &magic.first,
        Some(MagicEffect::Actor(row))
            if [ACTION_MOUNT, ACTION_PET, ACTION_EMOTE].contains(&row.action_type)
    );
    if !registered {
        return Err(CastRefusal::NotAPlayerSkill);
    }
    crate::animal::entry_of_skill(owner, content, base.magic_id, now_unix_s)
        .map(|_| ())
        .ok_or(CastRefusal::NoEntry)
}

/// Whether `magic` is on the fixed skill bar of the event level `owner`'s room runs
/// (`content.event_default_skill`).
fn is_event_skill(owner: &Player, content: &Content, magic: ro_content::MagicId) -> bool {
    owner
        .room
        .as_ref()
        .and_then(|seat| content.events.definition(seat.event))
        .and_then(|definition| definition.level_path.as_deref())
        .is_some_and(|level| content.events.default_skills(level).contains(&magic))
}
