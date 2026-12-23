//! The skills (`content.magic`, Rise `MAGIC_TABLE`) with their effect rows (`magic_type_*`,
//! [`crate::MagicEffect`]) and operator settings, the movement speed effects of the buffs, the
//! charge triggers (`content.magic_trigger`) and the skill points a skill needs.
//!
//! Units are converted once, here (R-RUST-4; `blk3` R3-06 as corrected in ee0f7661): `ReCastTime` is
//! seconds (verified), `Range` is metres with 0 = self or weapon range and 10000 / 300000 = any
//! distance, the radius columns of the effect rows are centimetres. `CastTime` has no resolved unit
//! (15.0 took 1.44 s and 20.0 took 1.36 s on the wire: the client divides it by a cast-speed factor),
//! so it stays the table number in [`RawCastTime`] and only Task 25's registered guess reads it.
//! `SuccessRate` is loaded and never used as a cast chance (`magst` finding 7).
//!
//! A skill names a first and a second effect type; a named row that does not exist (44 first, 15
//! second, and the two skills of type 25, which has no table) loads as `None`, is listed by
//! [`MagicTable::missing_effect_rows`] and is refused at cast by Task 25, never a boot failure
//! (`magst` §2.2 steps a, c, g).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use ro_protocol::enums::{EMagicEtcTypes, SkillMoral, SkillPointCategory};
use ro_util::ItemId;

use crate::PlayerClass;
use crate::magic_effect::{
    EffectRows, MagicEffect, MagicType2, MagicType3, MagicType4, MagicType5, SkillActorDef,
};

/// A skill number as Rise stores it (`content.magic.magic_id`: the XOR-obfuscated form used on the
/// wire and in every `MAGIC*` key; `magic.md` 4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MagicId(pub i32);

/// A buff's movement speed effect (`content.magic_type_4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicSpeedEffect {
    /// `Duration`, in seconds.
    pub duration_seconds: u32,
    /// `Speed`: 100 = unchanged, 150 = "+50%".
    pub movement_speed_percent: i32,
}

/// `MAGIC_TYPE4.Speed` (`content.magic_type_4.movement_speed_percent`) of an unchanged speed.
pub const SPEED_PERCENT_NEUTRAL: i32 = 100;

impl MagicSpeedEffect {
    /// `true` for a speed-up (`Speed` above 100); a slow or a freeze is not.
    pub fn speeds_up(&self) -> bool {
        self.movement_speed_percent > SPEED_PERCENT_NEUTRAL
    }
}

/// `Range` (`content.magic.cast_range`) in its meaning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CastRange {
    /// 0: the caster itself or the weapon's range.
    SelfOrWeapon,
    /// A distance in metres.
    Metres(f32),
    /// 10000 or 300000: any distance.
    Any,
}

/// The two stored numbers that mean "any distance" (`magic.md` §2).
const ANY_DISTANCE: [f32; 2] = [10_000.0, 300_000.0];

impl CastRange {
    /// Reads the stored number; `None` for a negative or non-finite one.
    pub fn from_stored(value: f32) -> Option<Self> {
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        Some(if value == 0.0 {
            Self::SelfOrWeapon
        } else if ANY_DISTANCE.contains(&value) {
            Self::Any
        } else {
            Self::Metres(value)
        })
    }
}

/// `CastTime` (`content.magic.cast_time`) as stored: 0 = instant; the unit of other values is open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawCastTime(pub f32);

impl RawCastTime {
    /// Whether the skill is instant (0).
    pub fn is_instant(self) -> bool {
        self.0 == 0.0
    }
}

/// `SuccessRate` as stored: not a cast success chance (`magst` finding 7); unit open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawSuccessRate(pub i32);

/// `ItemGroup` (`content.magic.item_group`) as stored: the weapon the skill needs, by the table's
/// guess (`magic.md` 2a: it equals `EItemClass / 10`, so 1 dagger, 7 bow, 11 staff; 0 and 9 are
/// open). The values are exact, the meaning is a guess: only Task 25's weapon gate reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawItemGroup(pub i32);

/// The operator settings of a skill (`content.magic_server_setting`, K52); `None` = Rise behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MagicServerSetting {
    /// `ice_lightning_status_rate`.
    pub ice_lightning_status_rate: Option<i32>,
    /// `is_operator_skill`.
    pub is_operator_skill: Option<bool>,
}

/// The width of a skill page id: class number × 10 + category (`magic.md` 4.2).
pub(crate) const SKILL_PAGES_PER_CLASS: i32 = 10;

/// The `content.magic` columns of a skill, typed. Not loaded (meaning unresolved, `magic.md` 2a):
/// `before_action`, `target_action`, `health_cost` (always 0), `use_standing`,
/// `stamina_cost`, `animation_break_success_rate`; the other texts and the visual effects are the client's.
#[derive(Debug, Clone, PartialEq)]
pub struct MagicBase {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `english_name`: with the category and the points it tells a skill of the tree apart, and the two
    /// nations' copies of one skill carry the same ([`MagicTable::tree_counterparts`]).
    pub english_name: String,
    /// `skill_page_id`: class number × 10 + category; 0, 1 and 10 = not a class skill.
    pub skill_page_id: i32,
    /// The class of the skill (`skill_page_id / 10`), if it is a class skill.
    pub class: Option<PlayerClass>,
    /// The skill point category (`skill_page_id % 10`), if it has an enum name (9 has none).
    pub category: Option<SkillPointCategory>,
    /// `required_skill_points` (`SkillLevel`): points needed in the category.
    pub required_skill_points: i32,
    /// `target_action` (`TargetAction`) 1: the skill is closed until the character unlocks it, by its
    /// skill quest (the client's `IsOpenSkill`, `0x145799DB0`).
    pub needs_unlock: bool,
    /// `mana_cost` (`Msp`).
    pub mana_cost: i32,
    /// `required_item_id` (`UseItem`): the item used up; `None` for 0 (none) and 1 (not an item).
    pub required_item: Option<ItemId>,
    /// `cast_time`, unit open.
    pub cast_time: RawCastTime,
    /// `cooldown_seconds` (`ReCastTime`, verified seconds).
    pub cooldown: Duration,
    /// `cast_range` (`Range`, metres).
    pub cast_range: CastRange,
    /// `target_type` (`Moral`).
    pub target: SkillMoral,
    /// `special_type` (`Etc`).
    pub special_type: EMagicEtcTypes,
    /// `first_effect_type` (`Type1`): n of `MAGIC_TYPEn`; 0 = none.
    pub first_effect_type: u8,
    /// `second_effect_type` (`Type2`); 0 = none.
    pub second_effect_type: u8,
    /// `success_rate`, never a cast chance.
    pub success_rate: RawSuccessRate,
    /// `item_group` (`ItemGroup`), meaning guessed ([`RawItemGroup`]).
    pub item_group: RawItemGroup,
    /// The operator settings.
    pub setting: MagicServerSetting,
}

/// A skill: its base row and the effect rows it names.
#[derive(Debug, Clone, PartialEq)]
pub struct MagicDef {
    /// The `content.magic` row.
    pub base: MagicBase,
    /// The row of `first_effect_type`; `None` for type 0 or a missing row.
    pub first: Option<MagicEffect>,
    /// The row of `second_effect_type`; `None` for type 0 or a missing row.
    pub second: Option<MagicEffect>,
}

impl MagicDef {
    /// Whether the skill names a first effect whose row does not exist (a cast is refused).
    pub fn lacks_first_row(&self) -> bool {
        self.base.first_effect_type != 0 && self.first.is_none()
    }

    /// Whether the skill names a second effect whose row does not exist.
    pub fn lacks_second_row(&self) -> bool {
        self.base.second_effect_type != 0 && self.second.is_none()
    }
}

/// Which effect slot of a skill names a missing row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectSlot {
    /// `first_effect_type`.
    First,
    /// `second_effect_type`.
    Second,
}

/// A report line: a skill that names an effect row that does not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingEffectRow {
    /// The skill.
    pub magic_id: MagicId,
    /// The slot.
    pub slot: EffectSlot,
    /// The type number it names.
    pub type_number: u8,
}

/// Every skill of the build, its effect rows and the speed effects of its buffs.
#[derive(Debug, Clone, Default)]
pub struct MagicTable {
    ids: BTreeSet<i32>,
    pub(crate) defs: BTreeMap<MagicId, MagicDef>,
    type2_rows: BTreeMap<MagicId, MagicType2>,
    pub(crate) type4_rows: BTreeMap<MagicId, MagicType4>,
    pub(crate) type3_rows: BTreeMap<MagicId, MagicType3>,
    pub(crate) type5_rows: BTreeMap<MagicId, MagicType5>,
    speed_effects: BTreeMap<i32, MagicSpeedEffect>,
    /// `content.skill_actor` by `action_id`.
    pub(crate) skill_actors: BTreeMap<i32, SkillActorDef>,
    /// The effect skill of each placed skill (`skill_actor::link`).
    pub(crate) actor_effects: BTreeMap<MagicId, MagicId>,
}

impl MagicTable {
    /// A table of bare ids and speed effects (tests and the start-template checks).
    pub(crate) fn new(
        ids: impl IntoIterator<Item = i32>,
        speed_effects: impl IntoIterator<Item = (i32, MagicSpeedEffect)>,
    ) -> Self {
        Self {
            ids: ids.into_iter().collect(),
            speed_effects: speed_effects.into_iter().collect(),
            ..Self::default()
        }
    }

    /// The table of the skills `bases` with their effect rows (`effects`, every type table).
    pub(crate) fn build(
        bases: Vec<MagicBase>,
        effects: &EffectRows,
        speed_effects: impl IntoIterator<Item = (i32, MagicSpeedEffect)>,
    ) -> Self {
        Self::build_with_ids(Vec::new(), bases, effects, speed_effects)
    }

    /// [`Self::build`] that also holds the bare ids `ids` (test content).
    pub(crate) fn build_with_ids(
        ids: Vec<i32>,
        bases: Vec<MagicBase>,
        effects: &EffectRows,
        speed_effects: impl IntoIterator<Item = (i32, MagicSpeedEffect)>,
    ) -> Self {
        let mut table = Self::new(
            ids.into_iter()
                .chain(bases.iter().map(|b| b.magic_id.0))
                .collect::<Vec<_>>(),
            speed_effects,
        );
        table.type2_rows = effects.arrow.iter().map(|r| (r.magic_id, *r)).collect();
        table.type4_rows = effects.buff.iter().map(|r| (r.magic_id, *r)).collect();
        table.type3_rows = effects.vital.iter().map(|r| (r.magic_id, *r)).collect();
        table.type5_rows = effects.cure.iter().map(|r| (r.magic_id, *r)).collect();
        table.skill_actors = effects
            .skill_actor
            .iter()
            .map(|r| (r.action_id, *r))
            .collect();
        for base in bases {
            let first = effects.find(base.first_effect_type, base.magic_id);
            let second = effects.find(base.second_effect_type, base.magic_id);
            table.defs.insert(
                base.magic_id,
                MagicDef {
                    base,
                    first,
                    second,
                },
            );
        }
        table.actor_effects = crate::skill_actor::link(&table.defs);
        table
    }

    /// `true` if `magic_id` is a magic of the build.
    pub fn contains(&self, magic_id: i32) -> bool {
        self.ids.contains(&magic_id)
    }

    /// The skill `magic_id` with its effect rows.
    pub fn get(&self, magic_id: MagicId) -> Option<&MagicDef> {
        self.defs.get(&magic_id)
    }

    /// Every skill that uses `item` up (`UseItem`), in id order: a scroll's or a potion's own magic, and
    /// the skills that take it as their ammunition or reagent.
    pub fn using_item(&self, item: ItemId) -> impl Iterator<Item = &MagicDef> {
        self.defs
            .values()
            .filter(move |def| def.base.required_item == Some(item))
    }

    /// The type-2 row of `magic_id`, found by the id alone: the six arrow-area skills whose `Type1`
    /// is 3 take the type-2 leg of the damage core with their `MAGIC_TYPE2` row (`fsd` §5.2, §6.3).
    pub fn type2_row_of(&self, magic_id: MagicId) -> Option<&MagicType2> {
        self.type2_rows.get(&magic_id)
    }

    /// The type-4 row of `magic_id`, found by the id alone: 146 type-4 rows belong to skills whose
    /// `Type1` and `Type2` do not name type 4 (74 of them hold a stun; `magic.md` 4.3).
    pub fn type4_row_of(&self, magic_id: MagicId) -> Option<&MagicType4> {
        self.type4_rows.get(&magic_id)
    }

    /// The movement speed effect of the buff `magic_id`, if it has one.
    pub fn speed_effect(&self, magic_id: i32) -> Option<&MagicSpeedEffect> {
        self.speed_effects.get(&magic_id)
    }

    /// Every skill that names an effect row that does not exist, in id order.
    pub fn missing_effect_rows(&self) -> Vec<MissingEffectRow> {
        let mut lines = Vec::new();
        for def in self.defs.values() {
            if def.lacks_first_row() {
                lines.push(MissingEffectRow {
                    magic_id: def.base.magic_id,
                    slot: EffectSlot::First,
                    type_number: def.base.first_effect_type,
                });
            }
            if def.lacks_second_row() {
                lines.push(MissingEffectRow {
                    magic_id: def.base.magic_id,
                    slot: EffectSlot::Second,
                    type_number: def.base.second_effect_type,
                });
            }
        }
        lines
    }

    /// The skills of the class `from`, each with its counterpart of the class `to`, when both classes have
    /// the same skill tree: the same skills by category, needed points and name. `None` when a skill of
    /// one class is missing in the other, and for a class without skills.
    pub fn tree_counterparts(
        &self,
        from: PlayerClass,
        to: PlayerClass,
    ) -> Option<Vec<(MagicId, MagicId)>> {
        let tree = |class| {
            let mut skills: Vec<_> = self
                .defs()
                .map(|def| &def.base)
                .filter(|base| base.class == Some(class))
                .map(|base| {
                    let place = (
                        base.skill_page_id % SKILL_PAGES_PER_CLASS,
                        base.required_skill_points,
                    );
                    ((place, base.english_name.as_str()), base.magic_id)
                })
                .collect();
            skills.sort_unstable();
            skills
        };
        let (old, new) = (tree(from), tree(to));
        let told_apart = old.windows(2).all(|pair| match pair {
            [(one, _), (other, _)] => one != other,
            _ => true,
        });
        let same = old.len() == new.len() && old.iter().zip(&new).all(|(a, b)| a.0 == b.0);
        (same && told_apart && !old.is_empty())
            .then(|| old.iter().zip(&new).map(|(a, b)| (a.1, b.1)).collect())
    }

    /// Every skill with its rows, in id order.
    pub fn defs(&self) -> impl Iterator<Item = &MagicDef> {
        self.defs.values()
    }

    /// Number of type-4 rows.
    pub fn type4_row_count(&self) -> usize {
        self.type4_rows.len()
    }

    /// Number of magic ids.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// `true` if no magic is loaded.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loaded_ids_are_magic() {
        let sprint = MagicSpeedEffect {
            duration_seconds: 10,
            movement_speed_percent: 150,
        };
        let table = MagicTable::new([30_019_901, 30_019_902, 30_019_901], [(30_019_902, sprint)]);
        assert!(table.contains(30_019_901));
        assert!(!table.contains(0));
        assert!(!table.contains(30_019_903));
        assert_eq!(table.len(), 2);
        assert!(!table.is_empty());
        assert_eq!(table.speed_effect(30_019_902), Some(&sprint));
        assert_eq!(table.speed_effect(30_019_901), None);
        assert!(MagicTable::default().is_empty());
    }

    #[test]
    fn cast_range_reads_metres_self_and_any() {
        assert_eq!(CastRange::from_stored(0.0), Some(CastRange::SelfOrWeapon));
        assert_eq!(CastRange::from_stored(25.0), Some(CastRange::Metres(25.0)));
        assert_eq!(
            CastRange::from_stored(2500.0),
            Some(CastRange::Metres(2500.0))
        );
        assert_eq!(CastRange::from_stored(10_000.0), Some(CastRange::Any));
        assert_eq!(CastRange::from_stored(300_000.0), Some(CastRange::Any));
        assert_eq!(CastRange::from_stored(-1.0), None);
        assert_eq!(CastRange::from_stored(f32::NAN), None);
    }
}

#[cfg(test)]
mod tree_tests {
    #![allow(clippy::unwrap_used, reason = "test code")]

    use ro_util::ClientBuild;

    use super::*;
    use crate::test_support::ContentBuilder;

    /// A skill `id` of the page `page`: `points` needed, called `name`.
    fn skill(id: i32, page: i32, points: i32, name: &str) -> MagicBase {
        MagicBase {
            magic_id: MagicId(id),
            english_name: name.to_owned(),
            skill_page_id: page,
            class: PlayerClass::try_from(u8::try_from(page / SKILL_PAGES_PER_CLASS).unwrap()).ok(),
            category: None,
            required_skill_points: points,
            needs_unlock: false,
            mana_cost: 0,
            required_item: None,
            cast_time: RawCastTime(0.0),
            cooldown: Duration::ZERO,
            cast_range: CastRange::SelfOrWeapon,
            target: SkillMoral::MoralSelf,
            special_type: EMagicEtcTypes::None,
            first_effect_type: 0,
            second_effect_type: 0,
            success_rate: RawSuccessRate(100),
            item_group: RawItemGroup(0),
            setting: MagicServerSetting::default(),
        }
    }

    fn counterparts(skills: &[(i32, i32, i32, &str)]) -> Option<Vec<(i32, i32)>> {
        let builder = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap());
        let content = skills
            .iter()
            .fold(builder, |builder, (id, page, points, name)| {
                builder.magic_def(skill(*id, *page, *points, name), [])
            })
            .build()
            .unwrap();
        let pairs = content
            .magic
            .tree_counterparts(PlayerClass::Warlord, PlayerClass::ProteanKnight)?;
        Some(pairs.into_iter().map(|(a, b)| (a.0, b.0)).collect())
    }

    #[test]
    fn only_equal_skill_trees_have_counterparts() {
        let both = [
            (1, 1065, 10, "Rage"),
            (2, 1066, 10, "Rage"),
            (3, 1065, 10, "Guard"),
            (11, 2066, 10, "Rage"),
            (12, 2065, 10, "Guard"),
            (13, 2065, 10, "Rage"),
            (20, 1085, 10, "Another class"),
        ];
        assert_eq!(counterparts(&both), Some(vec![(3, 12), (1, 13), (2, 11)]));
        for (what, change) in [
            ("a skill less", None),
            ("another page", Some((13, 2067, 10, "Rage"))),
            ("other points", Some((13, 2065, 11, "Rage"))),
            ("another name", Some((13, 2065, 10, "Fury"))),
        ] {
            let mut skills = both.to_vec();
            skills.retain(|skill| skill.0 != 13);
            skills.extend(change);
            assert_eq!(counterparts(&skills), None, "{what}");
        }
        let twice = [
            both[0],
            (4, 1065, 10, "Rage"),
            both[5],
            (14, 2065, 10, "Rage"),
        ];
        assert_eq!(counterparts(&twice), None, "two skills not told apart");
        assert_eq!(counterparts(&[]), None, "no tree");
    }
}
