//! The pure decisions of a think pass (plan Phase 3 Task 21): who counts as a target, keep or
//! switch, and when a chase ends.
//!
//! - **One hostility test** ([`is_target`]) for keeping and acquiring a target: HDKO lost a target
//!   one pass after taking it because retention asked another question than acquisition
//!   (`hdko/game/unit/Monster.cpp:182-194`, `npcst` §2 "Traps").
//! - **Keep or switch** ([`keep_or_switch`], taken from HDKO, `Monster.cpp:967-990`): one seeded
//!   roll picks one comparison arm; ties switch. The thresholds are mechanic keys (K146, guessed).
//! - **Give-up** ([`Limits`], Rise, study S11): the target beyond the AttackMelee configuration's
//!   beyond-distance trigger, or the body beyond its own `idle_maximum_slot_distance` from the spawn
//!   point; `AiLeashCm` only for a profile with neither (controller ruling on the Task 14
//!   re-review). A beyond trigger that leads to AttackRanged is a switch to the ranged distance,
//!   not a give-up (`tables/npc_ai_trigger.md` 2c); the AttackRanged configuration's own beyond
//!   trigger then ends the chase. HDKO's trace-start anchor, its "+5 m undamaged" bonus and its
//!   no-damage clocks are not taken (`npcst` §9 item 4).

use ro_content::{AiProfile, DamageReaction, EnumBehaviorType, GiveUp};

use super::AiSettings;
use super::scan::{UnitFacts, answers_attacks};

/// Whether a unit may be a monster's target, for acquiring and for keeping alike: alive, not
/// invisible, not a GM in GM mode, not blinking (its spawn protection, K111) and attackable. The
/// filter list is HDKO's (`Monster.cpp:431-447`; "transformed" not taken) with ours added.
pub fn is_target(unit: &UnitFacts) -> bool {
    unit.alive && !unit.invisible && !unit.gm && !unit.blinking && unit.attackable
}

/// What a strike from `striker_cm` away does to a monster that holds no target (K205): the reaction
/// of the Idle configuration's `Damage` trigger; a row without one (none of the 64 `PawnAtack` rows
/// has one) attacks a striker inside its `PawnAtack` trigger's distance when it is `hostile` to
/// players ([`super::hostile_to_players`]).
pub fn strike_reaction(profile: &AiProfile, hostile: bool, striker_cm: f32) -> DamageReaction {
    match profile.on_damage {
        DamageReaction::None
            if hostile
                && profile
                    .aggro
                    .as_ref()
                    .is_some_and(|a| answers_attacks(a) && striker_cm <= a.distance_cm) =>
        {
            DamageReaction::Attack
        }
        reaction => reaction,
    }
}

/// Whether a monster fights its attackers: its `Damage` trigger leads to an attack, or it has a
/// `PawnAtack` trigger and is `hostile` to players. Such a monster that lost its target takes again
/// the nearest attacker of its ledger (HDKO's re-take, `Monster.cpp:406-452`).
pub fn fights_back(profile: &AiProfile, hostile: bool) -> bool {
    profile.on_damage == DamageReaction::Attack
        || (hostile && profile.aggro.as_ref().is_some_and(answers_attacks))
}

/// What keep-or-switch compares of one unit, from the monster's point of view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetFacts {
    /// Its last hit on the monster (the current target's last ledger hit, the striker's strike); 0
    /// for none.
    pub last_hit: i32,
    /// Its horizontal distance from the monster, cm.
    pub distance_cm: f32,
    /// Its defence.
    pub defence: i32,
}

/// The cumulative thresholds of the keep-or-switch roll (`0 ..= 100`): below `harder_hit` the
/// first arm decides, below `farther_striker` the second, below `lower_defence` the third, else the
/// monster switches. `AiKeepHarderHitPercent`, `AiKeepFartherStrikerPercent`,
/// `AiKeepLowerDefencePercent` (50 / 80 / 95, K146, guessed: HDKO `constants/Npc.h:86-97`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchArms {
    /// The first arm: keep when the current target's last hit was harder than the strike.
    pub harder_hit: u8,
    /// The second arm: keep when the striker is farther away than the current target.
    pub farther_striker: u8,
    /// The third arm: keep when the current target's defence is lower than the striker's.
    pub lower_defence: u8,
}

/// The upper end of the keep-or-switch roll (`0 ..= 100`, HDKO's `RandInt(0, 100)`).
pub const SWITCH_ROLL_MAX: u8 = 100;

/// What keep-or-switch decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetChoice {
    /// The monster keeps its current target.
    Keep,
    /// The monster switches to the striker.
    Switch,
}

/// Keep or switch, when a monster that is engaged is struck by another unit (taken from HDKO,
/// `Monster.cpp:967-990`): `roll` (`0 ..= 100`, from the seeded stream) picks one arm; each arm keeps
/// only when its comparison strictly favours the current target, so a tie switches.
pub fn keep_or_switch(
    current: &TargetFacts,
    striker: &TargetFacts,
    roll: u8,
    arms: &SwitchArms,
) -> TargetChoice {
    let keep = if roll < arms.harder_hit {
        current.last_hit > striker.last_hit
    } else if roll < arms.farther_striker {
        striker.distance_cm > current.distance_cm
    } else if roll < arms.lower_defence {
        current.defence < striker.defence
    } else {
        false
    };
    if keep {
        TargetChoice::Keep
    } else {
        TargetChoice::Switch
    }
}

/// Why a chase ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiveUpReason {
    /// The target is beyond the give-up distance of the current mode.
    TargetBeyond,
    /// The monster is beyond its slot distance (or the fallback leash) from its spawn point.
    Leash,
}

/// A profile's distances as the think pass reads them, in cm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The AttackMelee give-up: its beyond trigger back to Idle.
    pub melee_give_up_cm: Option<f32>,
    /// The AttackMelee beyond trigger to AttackRanged: beyond it the monster fights from its ranged
    /// distance (26 rows; the served levels hold 1 in Dorion, 5 in Lunaskar, Task 14's report).
    pub ranged_switch_cm: Option<f32>,
    /// The AttackRanged configuration's own give-up; only with a ranged switch, without which the
    /// monster never fights in ranged mode and the trigger is unreachable (Cunning Harpie 11026).
    pub ranged_give_up_cm: Option<f32>,
    /// The leash from the spawn point: `idle_maximum_slot_distance`, or `AiLeashCm` for a profile
    /// with neither a reachable give-up distance nor a slot distance.
    pub leash_cm: Option<f32>,
    /// The radius of the activity gate (D-6): the larger of the aggro and give-up distances plus
    /// `AiActivityMarginCm`.
    pub activity_radius_cm: f32,
}

/// A beyond trigger that ends a behaviour (to Idle or anything but an attack behaviour); one to an
/// attack behaviour is a switch.
fn disengages(give_up: GiveUp) -> Option<f32> {
    (!matches!(
        give_up.to,
        EnumBehaviorType::AttackMelee | EnumBehaviorType::AttackRanged
    ))
    .then_some(give_up.distance_cm)
}

impl Limits {
    /// The limits of `profile` with the fallback and the margin of `settings`.
    pub fn of(profile: &AiProfile, settings: &AiSettings) -> Self {
        let melee_give_up_cm = profile.give_up.and_then(disengages);
        let ranged_switch_cm = profile.ranged_switch.map(|g| g.distance_cm);
        let ranged_give_up_cm = profile
            .ranged_give_up
            .and_then(disengages)
            .filter(|_| ranged_switch_cm.is_some());
        let has_give_up = melee_give_up_cm.is_some() || ranged_give_up_cm.is_some();
        let leash_cm = match profile.leash_cm {
            Some(slot) => Some(cm_of(slot)),
            None if !has_give_up => Some(settings.leash_fallback_cm),
            None => None,
        };
        let aggro_cm = profile.aggro.as_ref().map_or(0.0, |a| a.distance_cm);
        let widest = [melee_give_up_cm, ranged_give_up_cm]
            .into_iter()
            .flatten()
            .fold(aggro_cm, f32::max);
        Self {
            melee_give_up_cm,
            ranged_switch_cm,
            ranged_give_up_cm,
            leash_cm,
            activity_radius_cm: widest + settings.activity_margin_cm,
        }
    }

    /// Whether the monster fights from its ranged distance with its target at `target_cm`: beyond the
    /// switch distance it does, within it it fights in melee again (the switch read both ways,
    /// registered).
    pub fn ranged_at(&self, target_cm: f32) -> bool {
        self.ranged_switch_cm
            .is_some_and(|switch| target_cm > switch)
    }

    /// Whether the chase ends: first the profile's own give-up distance of the current mode, then
    /// its leash from the spawn point.
    pub fn give_up(
        &self,
        ranged: bool,
        target_cm: f32,
        from_anchor_cm: f32,
    ) -> Option<GiveUpReason> {
        let limit = if ranged {
            self.ranged_give_up_cm
        } else {
            self.melee_give_up_cm
        };
        if limit.is_some_and(|limit| target_cm > limit) {
            return Some(GiveUpReason::TargetBeyond);
        }
        if self.leash_cm.is_some_and(|leash| from_anchor_cm > leash) {
            return Some(GiveUpReason::Leash);
        }
        None
    }
}

/// A whole number of centimetres as `f32` (every Rise distance is far below 2^24, where `f32` holds
/// whole numbers exactly).
pub(crate) fn cm_of(value: u32) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "AI distances are far below 2^24 cm, where f32 is exact"
    )]
    let cm = value as f32;
    cm
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARMS: SwitchArms = SwitchArms {
        harder_hit: 50,
        farther_striker: 80,
        lower_defence: 95,
    };

    fn facts(last_hit: i32, distance_cm: f32, defence: i32) -> TargetFacts {
        TargetFacts {
            last_hit,
            distance_cm,
            defence,
        }
    }

    #[test]
    fn each_arm_keeps_only_on_a_strict_advantage() {
        let current = facts(100, 300.0, 10);
        let weaker_far_tough = facts(50, 900.0, 20);
        for roll in 0..=SWITCH_ROLL_MAX {
            let expected = if roll < 95 {
                TargetChoice::Keep
            } else {
                TargetChoice::Switch
            };
            assert_eq!(
                keep_or_switch(&current, &weaker_far_tough, roll, &ARMS),
                expected,
                "roll {roll}"
            );
        }
        // A tie in the rolled arm switches.
        let tie = facts(100, 300.0, 10);
        for roll in [0, 49, 50, 79, 80, 94] {
            assert_eq!(
                keep_or_switch(&current, &tie, roll, &ARMS),
                TargetChoice::Switch,
                "roll {roll}"
            );
        }
    }
}
