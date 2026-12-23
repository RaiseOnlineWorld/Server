//! The effect skill of a placed skill (type 18 action 1; `docs/phase-4/re-sk1-skill-actors.md`).
//!
//! A placed skill's own rows hold only its actor (`MAGIC_TYPE18`: the actor number, its lifetime and
//! radius) and `DT_SkillActorInfo` only the blueprint and its `ActorType`; what the actor does to a unit
//! is a second skill that no column names: `Fire Trail` (plain 110574) burns by the rows of `Fire Trail`
//! 300510, `Icy Trail` slows by 300511, `Freezing Aura` by 210679, `Poisonous Mushroom` by 300505,
//! `Vital Touch` raises the maximum HP by 300508, `Dispelling Aura` cures by 300512, and each of the four
//! `Shocking Footsteps` pins by its `Actor Shocking Footsteps` (its `action_id` is that skill's plain
//! number). The client's apply is a stub (`re-skill-engine-type4.md`), so the link is the server's.
//!
//! **The link** ([`link`], `guessed`, registered in `docs/phase-3/guessed-values.md`): the one other
//! skill that places no actor itself and is named either [`ACTOR_SKILL_PREFIX`] + the placed skill's
//! name on the same skill page, or the placed skill's name on no class page. Every one of the 20 placed
//! class skills that has such a skill finds exactly one in both builds (2026-12-04, 2026-12-17); a name
//! that two skills carry links none.

use std::collections::BTreeMap;

use crate::magic::{MagicDef, MagicId, MagicTable};
use crate::magic_effect::{MagicEffect, MagicType18, SkillActorDef};

/// The name prefix of the effect skill a placed skill's actor casts (`Actor Shocking Footsteps`).
pub const ACTOR_SKILL_PREFIX: &str = "Actor ";

/// Whether `def` places an actor (its first effect is a type-18 row of action 1).
fn places_actor(def: &MagicDef) -> bool {
    matches!(&def.first, Some(MagicEffect::Actor(row)) if row.action_type == MagicType18::ACTION_PLACED_ACTOR)
}

/// The effect skill of every placed skill of `defs` that has one (module documentation).
pub(crate) fn link(defs: &BTreeMap<MagicId, MagicDef>) -> BTreeMap<MagicId, MagicId> {
    let mut links = BTreeMap::new();
    for placed in defs.values().filter(|d| places_actor(d)) {
        let name = placed.base.english_name.as_str();
        if name.is_empty() {
            continue;
        }
        let actor_name = format!("{ACTOR_SKILL_PREFIX}{name}");
        let mut found = defs.values().filter(|other| {
            let base = &other.base;
            base.magic_id != placed.base.magic_id
                && !places_actor(other)
                && ((base.english_name == actor_name
                    && base.skill_page_id == placed.base.skill_page_id)
                    || (base.english_name == name && base.class.is_none()))
        });
        if let (Some(effect), None) = (found.next(), found.next()) {
            links.insert(placed.base.magic_id, effect.base.magic_id);
        }
    }
    links
}

impl MagicTable {
    /// The `content.skill_actor` row `action_id`: the actor a placed skill spawns.
    pub fn skill_actor(&self, action_id: i32) -> Option<&SkillActorDef> {
        self.skill_actors.get(&action_id)
    }

    /// The skill whose rows the actor of the placed skill `magic_id` lands (matched by name).
    pub fn actor_effect_of(&self, magic_id: MagicId) -> Option<MagicId> {
        self.actor_effects.get(&magic_id).copied()
    }

    /// The effect rows of `magic_id`: the rows it names, or, when it names none, its type-3, type-4
    /// and type-5 rows found by its id (the effect skills of the placed actors name none).
    pub fn effect_rows_of(&self, magic_id: MagicId) -> Vec<MagicEffect> {
        let Some(def) = self.defs.get(&magic_id) else {
            return Vec::new();
        };
        let named: Vec<MagicEffect> = [&def.first, &def.second]
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        if !named.is_empty() || def.base.first_effect_type != 0 {
            return named;
        }
        let vital = self
            .type3_rows
            .get(&magic_id)
            .copied()
            .map(MagicEffect::Vital);
        let buff = self
            .type4_rows
            .get(&magic_id)
            .copied()
            .map(MagicEffect::Buff);
        let cure = self
            .type5_rows
            .get(&magic_id)
            .copied()
            .map(MagicEffect::Cure);
        [vital, buff, cure].into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerClass;
    use crate::magic::{
        CastRange, MagicBase, MagicServerSetting, RawCastTime, RawItemGroup, RawSuccessRate,
    };
    use crate::magic_effect::{MagicType4, RawActorLifetime, RawActorRadius};
    use ro_protocol::enums::{EMagicEtcTypes, SkillMoral};
    use std::time::Duration;

    fn def(id: i32, name: &str, page: i32, actor: bool) -> MagicDef {
        let class = u8::try_from(page / 10)
            .ok()
            .and_then(|c| PlayerClass::try_from(c).ok());
        MagicDef {
            base: MagicBase {
                magic_id: MagicId(id),
                english_name: name.to_owned(),
                skill_page_id: page,
                class,
                category: None,
                required_skill_points: 0,
                needs_unlock: false,
                mana_cost: 0,
                required_item: None,
                cast_time: RawCastTime(0.0),
                cooldown: Duration::ZERO,
                cast_range: CastRange::SelfOrWeapon,
                target: SkillMoral::MoralSelf,
                special_type: EMagicEtcTypes::None,
                first_effect_type: if actor { 18 } else { 4 },
                second_effect_type: 0,
                success_rate: RawSuccessRate(100),
                item_group: RawItemGroup(0),
                setting: MagicServerSetting::default(),
            },
            first: if actor {
                Some(MagicEffect::Actor(MagicType18 {
                    magic_id: MagicId(id),
                    action_id: 1,
                    action_type: MagicType18::ACTION_PLACED_ACTOR,
                    lifetime: RawActorLifetime(5.0),
                    radius: RawActorRadius(1.0),
                }))
            } else {
                Some(MagicEffect::Buff(MagicType4::neutral(MagicId(id), 40)))
            },
            second: None,
        }
    }

    fn table(defs: Vec<MagicDef>) -> BTreeMap<MagicId, MagicDef> {
        defs.into_iter().map(|d| (d.base.magic_id, d)).collect()
    }

    #[test]
    fn a_placed_skill_links_its_actor_skill_by_name_and_page() {
        let defs = table(vec![
            def(1, "Shocking Footsteps", 1097, true),
            def(2, "Shocking Footsteps", 2097, true),
            def(3, "Actor Shocking Footsteps", 1097, false),
            def(4, "Actor Shocking Footsteps", 2097, false),
            def(5, "Icy Trail", 1106, true),
            def(6, "Icy Trail", 0, false),
            def(7, "Healing Circle", 1125, true),
            // A class skill of the same name is no effect skill.
            def(8, "Healing Circle", 1125, false),
            def(9, "Aura", 1125, true),
            def(10, "Aura", 0, false),
            def(11, "Aura", 0, false),
        ]);
        let links = link(&defs);
        assert_eq!(links.get(&MagicId(1)), Some(&MagicId(3)));
        assert_eq!(links.get(&MagicId(2)), Some(&MagicId(4)));
        assert_eq!(links.get(&MagicId(5)), Some(&MagicId(6)));
        assert_eq!(links.get(&MagicId(7)), None, "no effect skill");
        assert_eq!(links.get(&MagicId(9)), None, "two candidates: none");
        assert_eq!(links.len(), 3);
    }
}
