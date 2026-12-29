//! The buffs that raise what a kill gives (Phase 4 Task 37, K222): the experience boosts (`BuffType` 11,
//! the foods of 213), the gold foods (16) and the battle point items (`BuffType` 55, `Scroll of Valor`, the valor potions, `Baked Lobster`).
//!
//! The body that adds them to a kill is not in the client (`fpl` §1.2: the amount of `RecvUserExpServer`
//! is stripped), so where they are added is guessed after the bodies that are: the gold of a pick-up
//! (`0x1457CAC60`) adds premium, worn gear, event and buff each as a truncated percent of the base.
//!
//! **The levels.** An experience boost names its levels ("Increases XP gained by 100% between Lv1-50");
//! they are the item's own `required_level` and `required_maximum_level` (7 of 7 items). An item outside
//! them is not used ([`item_admits`]), and a boost whose player grew out of them keeps running and adds
//! nothing (guessed).

use ro_content::{Content, ItemDef, MagicBase, MagicDef};

use super::{Buff, BuffType};
use crate::player::Player;

/// Whether `level` lies in the levels of `item`.
fn admits(item: &ItemDef, level: i32) -> bool {
    (item.item.required_level..=item.required_maximum_level).contains(&level)
}

/// Whether the item `base` uses up admits `level`; `true` for a skill without an item the content knows.
fn item_admits(base: &MagicBase, level: i32, content: &Content) -> bool {
    base.required_item
        .and_then(|item| content.items.get(item))
        .is_none_or(|item| admits(item, level))
}

/// Whether a player of `level` may use the item of `magic`: an item's own magic (a scroll, a potion, a
/// food) asks the item's levels; `true` for every other skill. The columns are the client's test for worn
/// items (`0x14579EDD0`) and the levels the boosts' texts name; that the official server asks them at a
/// use too is guessed (Phase 4 Task 38c).
pub fn level_admits(magic: &MagicDef, level: i32, content: &Content) -> bool {
    magic.base.class.is_some() || item_admits(&magic.base, level, content)
}

/// The levels of the item `magic` uses up, `(ReqLevel, ReqLevelMax)`: what the line of a refused use
/// names ([`crate::magic::CastRefusal::ItemLevel`]); `None` for a skill without an item the content
/// knows.
pub fn item_levels(magic: &MagicDef, content: &Content) -> Option<(i32, i32)> {
    let item = magic
        .base
        .required_item
        .and_then(|item| content.items.get(item))?;
    Some((item.item.required_level, item.required_maximum_level))
}

impl Player {
    /// The running buff of `kind` whose item admits the player's level.
    pub(super) fn gain_buff(&self, kind: BuffType, content: &Content) -> Option<&Buff> {
        self.unit.buffs.get(kind).filter(|buff| {
            content
                .magic
                .get(buff.magic)
                .is_none_or(|magic| item_admits(&magic.base, self.level, content))
        })
    }

    /// The percent the running experience boosts add to the player's share of a monster's experience: the
    /// scroll (11) and the food (213) run side by side and add up (guessed; percents add officially).
    pub fn boosted_experience_percent(&self, content: &Content) -> u16 {
        let percent = [BuffType::EXPERIENCE, BuffType::FOOD_EXPERIENCE]
            .into_iter()
            .filter_map(|kind| self.gain_buff(kind, content))
            .fold(0i32, |sum, buff| {
                sum.saturating_add(buff.applied.experience_percent.max(0))
            });
        u16::try_from(percent).unwrap_or(u16::MAX)
    }

    /// The percent a running buff adds to the gold of a loot box entry (the buff term of the client's
    /// pick-up body `0x1457CAC60`).
    pub fn boosted_gold_percent(&self, content: &Content) -> u16 {
        self.gain_buff(BuffType::GOLD, content).map_or(0, |buff| {
            u16::try_from(buff.applied.gold_percent.max(0)).unwrap_or(u16::MAX)
        })
    }

    /// The battle points a running buff adds to a rewarded kill of a player.
    pub fn boosted_battle_points(&self, content: &Content) -> i64 {
        self.gain_buff(BuffType::BATTLE_POINTS, content)
            .map_or(0, |buff| i64::from(buff.applied.battle_points.max(0)))
    }
}
