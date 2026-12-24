//! The effect skill of a placed skill (type 18 action 1; `docs/phase-4/re-sk1-skill-actors.md`) and the
//! collision of its actor's blueprint ([`blueprint_shape`], SK-1b: `docs/phase-4/re-sk1b-skill-actor-defaults.md`).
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

/// The collision of a skill actor's blueprint: where its effect reaches, around its place, cm (UE units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActorShape {
    /// A sphere (`SphereComponent.SphereRadius`); the server reads it on the ground.
    Sphere {
        /// The radius.
        radius_cm: f32,
    },
    /// A box (`BoxComponent.BoxExtent`, half sizes) turned with the actor; the server reads it on the
    /// ground.
    Box {
        /// The half size along the actor's forward axis (X).
        forward_cm: f32,
        /// The half size along the actor's right axis (Y).
        right_cm: f32,
    },
}

/// The collisions of the skill actors' blueprints, by class name: the class defaults of build 17
/// (`docs/phase-4/re-sk1b-skill-actor-defaults.md`, SK-1b; status `verified`). `Mantar` has two
/// spheres, 132.5 and 228.9: the outer one is taken (which ring does what is not read, guessed).
/// `GateSkill` has a second, thinner box (48.3) beside the one taken. `Shield_FX_BP` has no collision
/// (a visual effect); the blueprints not listed (`Aura`, `Posion`, `LunaskarShield`, `MageLR`, `ZAr`,
/// `MagicAura`) were not read.
const BLUEPRINT_SHAPES: [(&str, ActorShape); 10] = [
    (
        "FireTrap_C",
        ActorShape::Box {
            forward_cm: 44.7,
            right_cm: 685.7,
        },
    ),
    (
        "MageIceTrap_C",
        ActorShape::Box {
            forward_cm: 44.3,
            right_cm: 688.4,
        },
    ),
    ("Mantar_C", ActorShape::Sphere { radius_cm: 228.9 }),
    ("AuraHP_C", ActorShape::Sphere { radius_cm: 320.0 }),
    ("HealShield_C", ActorShape::Sphere { radius_cm: 640.0 }),
    ("AlanDispel_C", ActorShape::Sphere { radius_cm: 600.0 }),
    ("AlanICE_C", ActorShape::Sphere { radius_cm: 850.0 }),
    ("DonerekVurma_C", ActorShape::Sphere { radius_cm: 160.0 }),
    (
        "GateSkill_C",
        ActorShape::Box {
            forward_cm: 115.4,
            right_cm: 100.0,
        },
    ),
    (
        "ProteanGate_C",
        ActorShape::Box {
            forward_cm: 115.4,
            right_cm: 100.0,
        },
    ),
];

/// The collision of the blueprint `actor_class` (`content.skill_actor.actor_class`, a soft class path
/// such as `/Game/…/FireTrap.FireTrap_C`); `None` for one without a collision or not read.
pub fn blueprint_shape(actor_class: &str) -> Option<ActorShape> {
    let class = actor_class.rsplit('.').next()?;
    BLUEPRINT_SHAPES
        .iter()
        .find(|(name, _)| *name == class)
        .map(|(_, shape)| *shape)
}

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

    #[test]
    fn the_blueprint_collisions_are_the_class_defaults_of_build_17() {
        let yeni =
            |name: &str| format!("/Game/Blueprints/PuzzleActors/YeniSkiller/{name}.{name}_C");
        assert_eq!(
            blueprint_shape(&yeni("FireTrap")),
            Some(ActorShape::Box {
                forward_cm: 44.7,
                right_cm: 685.7
            })
        );
        assert_eq!(
            blueprint_shape("/Game/MMO/Blueprints/SkillActor/MageIceTrap.MageIceTrap_C"),
            Some(ActorShape::Box {
                forward_cm: 44.3,
                right_cm: 688.4
            })
        );
        for (name, radius_cm) in [
            ("Mantar", 228.9),
            ("AuraHP", 320.0),
            ("HealShield", 640.0),
            ("AlanDispel", 600.0),
            ("AlanICE", 850.0),
            ("DonerekVurma", 160.0),
        ] {
            assert_eq!(
                blueprint_shape(&yeni(name)),
                Some(ActorShape::Sphere { radius_cm }),
                "{name}"
            );
        }
        for name in ["GateSkill", "ProteanGate"] {
            assert_eq!(
                blueprint_shape(&yeni(name)),
                Some(ActorShape::Box {
                    forward_cm: 115.4,
                    right_cm: 100.0
                }),
                "{name}"
            );
        }
        // A visual effect and a blueprint not read have none.
        assert_eq!(
            blueprint_shape("/Game/Blueprints/Priest_Shield_FX/Shield_FX_BP.Shield_FX_BP_C"),
            None
        );
        assert_eq!(blueprint_shape(&yeni("Aura")), None);
        assert_eq!(blueprint_shape(""), None);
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
