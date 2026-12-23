//! The landing of a type-4 row on one victim: its chance, whom it cannot touch, and where it goes when
//! the victim sends debuffs back (Phase 4 Task 38c). Every type-4 row of a skill lands through here,
//! named by an effect type ([`super::row_effects`]) or not ([`super::riders`]); what it then writes is
//! [`crate::buff::plan`]'s.
//!
//! - **The chance** is the skill's `success_rate` as a percent, rolled for each victim of an enemy skill
//!   whose rate is 1 to 99. The rates of build 2026-12-04 fit the texts: the slows hold 2 to 30 ("It has
//!   a chance to slow down the enemy"), `TP Block` 50, `Blinding` 20; the damage of these skills does
//!   not depend on it. That one roll decides the row, against players and monsters alike, is guessed. A
//!   rate of 0 is no chance: the official `Snowball Explosion` holds 0 and landed 2 of 2.
//! - **Not on bosses:** a lower maximum HP (`Curse`, `Great Cause`: "Doesn't work on bosses").
//! - **Not on monsters:** blind (`Blinding Thrust`, `Critical Bolt`, `Smoke Bomb`: "doesn't work on
//!   monsters"), the pin of `Skewer` (the same text; a slow to [`PIN_PERCENT`] is taken for a pin,
//!   guessed), and the teleport block ("Blocks players").
//! - **No debuff at all** on a monster of the rank `DisableDebuffSkill` (the client's enum; no row of the
//!   build holds it), nor on the holder of a debuff immunity (`BuffType` 29, `Zealot`: "Protects the
//!   selected party member from having debuffs"). A damage over time is no type-4 row and still lands
//!   (guessed).
//! - **Debuff reflection** (`BuffType` 30, `Reflective Shield`: "reflects debuff to the attacker"): the
//!   debuff lands on its caster instead, as often as one comes while the shield runs (guessed), and never
//!   goes back a second time.
//! - **Blind again:** a player blinded within [`BLIND_IMMUNITY`] is not blinded again (patch 14.0.0).

use std::time::Duration;

use ro_content::MagicType4;
use ro_protocol::enums::EMonsterRankTypes;

use super::landing::LandingInputs;
use super::row_effects::target_fields;
use crate::buff::plan::{self, Source, Victim, VictimRefusal};
use crate::buff::{BuffType, is_debuff};
use crate::combat::CombatFields;
use crate::effect::Effect;
use crate::random_stream::UnitStreams;
use crate::unit::{Unit, UnitRef};

/// The roll of a chance in percent.
const CHANCE_ROLL: (i32, i32) = (1, 100);
/// A `Speed` up to this percent holds the victim in place (`Skewer`: "pin the enemy to the ground").
const PIN_PERCENT: i32 = 1;
/// How long a blinded player cannot be blinded again (official patch notes 14.0.0; that it counts from
/// the landing is guessed).
pub const BLIND_IMMUNITY: Duration = Duration::from_secs(15);

/// The effect that puts `row` of the skill in `source` on `to` for `duration` (module documentation):
/// on `to`, or on the caster when `to` sends debuffs back.
///
/// # Errors
/// [`VictimRefusal`] when nobody gets it.
pub(super) fn land(
    inputs: &LandingInputs<'_, '_>,
    source: &Source,
    row: &MagicType4,
    chance: i32,
    to: UnitRef,
    duration: Duration,
    streams: &mut UnitStreams,
) -> Result<Effect, VictimRefusal> {
    if source.offensive && (CHANCE_ROLL.0..CHANCE_ROLL.1).contains(&chance) {
        let roll = streams.a.rand_range(CHANCE_ROLL.0, CHANCE_ROLL.1);
        if roll > chance {
            return Err(VictimRefusal::Resisted);
        }
    }
    let caster = inputs.caster;
    let mut to = to;
    let mut unit = if to == caster.who {
        caster.unit
    } else {
        inputs.view.unit(to).ok_or(VictimRefusal::Gone)?
    };
    let harms = source.offensive && is_debuff(row);
    if harms && unit.holds_buff(BuffType::DEBUFF_REFLECTION, inputs.now) {
        tracing::debug!(magic_id = source.magic.0, ?to, "debuff sent back");
        to = caster.who;
        unit = caster.unit;
    }
    let fields = target_fields(inputs, to);
    if harms && is_immune(inputs, row, to, unit, fields.as_ref()) {
        return Err(VictimRefusal::Immune);
    }
    let victim = Victim {
        who: to,
        unit,
        fields: fields.as_ref(),
    };
    plan::victim(source, row, &victim, duration, inputs.now, &mut streams.a)
        .map(|buff| Effect::ApplyBuff { to, buff })
}

/// Whether the debuff `row` cannot touch `to` (module documentation). That a monster's `npc_rank` holds
/// the client's rank enum is by value, guessed (`tables/npc_template.md`).
fn is_immune(
    inputs: &LandingInputs<'_, '_>,
    row: &MagicType4,
    to: UnitRef,
    unit: &Unit,
    fields: Option<&CombatFields>,
) -> bool {
    let kind = BuffType(row.buff_type);
    if unit.holds_buff(BuffType::DEBUFF_IMMUNITY, inputs.now) {
        return true;
    }
    if !matches!(to, UnitRef::Npc(_)) {
        return kind == BuffType::BLIND
            && unit.combat.blind_free_at.is_some_and(|at| at > inputs.now);
    }
    let is_rank = |rank: EMonsterRankTypes| fields.is_some_and(|f| f.rank == rank as i32);
    is_rank(EMonsterRankTypes::DisableDebuffSkill)
        || match kind {
            BuffType::BLIND | BuffType::NO_TELEPORT => true,
            BuffType::SLOW => row.movement_speed_percent <= PIN_PERCENT,
            BuffType::MAX_HEALTH => is_rank(EMonsterRankTypes::BossMonster),
            _ => false,
        }
}
