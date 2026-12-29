//! The passives: skills with no effect type, which work through the points of their category. A probe
//! runs the engine's own bodies with the points just below the skill and with the skill's points; what
//! differs is what the passive does.

use ro_content::{Content, MagicDef};
use ro_db::SKILL_POINT_COLUMNS;

use super::{Part, PartKind, Support, required_level};
use crate::combat::CombatSettings;
use crate::combat::hp_change::{DamageKind, HpSource, apply_damage};
use crate::combat::stats::{CombatFields, HpInputs};
use crate::player::{recalc_terms, write_passives};
use crate::random_stream::FRandomStream;

/// The damage of the probe's hit and the HP it meets.
const HIT: i32 = -1_000;
const HEALTH: i32 = 100_000;
/// The percent base.
const PERCENT: i32 = 100;

/// The one part of the passive `def`; `None` for a skill that is no class skill.
pub(super) fn part(content: &Content, def: &MagicDef) -> Option<Part> {
    let class = def.base.class?;
    let category = usize::from(u8::from(def.base.category?));
    let needed = def.base.required_skill_points;
    let level = u8::try_from(required_level(def).clamp(1, i32::from(u8::MAX))).unwrap_or(u8::MAX);
    let points = |held: i32| {
        let mut points = [0_i32; SKILL_POINT_COLUMNS];
        if let Some(column) = points.get_mut(category) {
            *column = held;
        }
        points
    };
    let without = points(needed.saturating_sub(1).max(0));
    let with = points(needed);
    let taken = |points: &[i32; SKILL_POINT_COLUMNS]| {
        let fields = CombatFields {
            class_id: u8::from(class),
            level,
            hp: HEALTH,
            max_hp: HEALTH,
            hp_inputs: HpInputs::with_points(points),
            ..CombatFields::default()
        };
        let source = Some(HpSource {
            is_player: false,
            is_self: false,
        });
        let settings = CombatSettings::from_mechanics(&content.mechanics);
        let mut stream = FRandomStream::with_seed(1);
        apply_damage(
            &fields,
            HIT,
            source,
            DamageKind::Basic,
            &mut stream,
            &settings,
        )
        .map(|change| change.shown)
        .ok()
    };
    if let (Some(before), Some(after)) = (taken(&without), taken(&with))
        && before != after
    {
        // The damage of the hit is a round thousand, so the percent is exact.
        let kept = i64::from(after) * i64::from(PERCENT) / i64::from(HIT);
        return Some(Part::new(
            PartKind::PassiveDamageTaken,
            Support::Built,
            format!("takes {kept}% of the damage"),
        ));
    }
    let terms = |points: &[i32; SKILL_POINT_COLUMNS]| {
        let mut terms = recalc_terms(content);
        write_passives(points, &mut terms);
        terms
    };
    if terms(&without) != terms(&with) {
        return Some(Part::new(
            PartKind::PassiveStats,
            Support::Built,
            "moves an input of the recalc",
        ));
    }
    // An event (a kill, low HP) puts its row on the player, or the critical chance reads it learned.
    if let Some(what) = content
        .magic
        .type4_row_of(def.base.magic_id)
        .and_then(|row| crate::magic::passive::trigger(def, row))
    {
        return Some(Part::new(PartKind::Passive, Support::Built, what));
    }
    Some(Part::new(
        PartKind::Passive,
        Support::Inert,
        "its points change neither the damage taken nor an input of the recalc",
    ))
}
