//! The values of one target and the attack added to a player (Phase 8 Task 22c): the GM panel's
//! `GetTargetAttackRateDeffence`, `SetTargetAttackRateDeffence`, `GetTargetResistances`, `SetTargetResistances`
//! and `Server_UpdateForceAttackDamageGMEvent`.
//!
//! **Evidence.** The client's thunks only read the parameters and call the server's own function (RE P9-024,
//! `docs/phase-9/re-p9-live-2026-12-24-batch1.md`, `re-p9-static-batch8.md`): the object, then six or seven
//! 32-bit values, and `(FString, int32)` for the added attack, as the catalog has them. What the official
//! server does with them is behind that function, so every meaning here is read from the names (guessed,
//! R-PROTO-10, `docs/phase-8/guessed-values.md`):
//! - a read answers the target's values as the damage bodies read them ([`CombatFields`]): `fHitRate`
//!   `m_fTotalHitrate`, `fEvadeRate` `m_fTotalEvasionrate`, `sDamage` `m_sTotalHit`, `sAC` `m_sTotalAc`,
//!   `iHPPoint` the HP now, `byFamily` and `byRank` the monster's family and rank, `Ssid` its NPC number; a
//!   player has 0 for the last three;
//! - a set lies over the monster's stat row in memory until its body dies (the respawn clears it); it is
//!   never saved (plan Task 22 decision). `iHPPoint` sets the HP now. A player's values come from its stats
//!   and items, so a set on a player is refused with a line;
//! - the added attack is added to the named player's `m_sTotalHit` until it leaves; 0 takes it away.
//!
//! **Bounds** (guessed, from the Hungarian prefixes of the names): the two rates finite and above 0 (a
//! hit chance divides by the evasion), attack and defence from 0, HP from 1 to the unit's maximum, family
//! and rank a byte (`by`), a resistance a short (`s`; the `f32` of the record is rounded to a whole
//! number, as the server keeps it), the added attack from 0.

use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::FString;
use ro_protocol::rpcs::social_system_component_c as ssc;
use ro_protocol::ue::ObjectRef;

use super::GmError;
use super::rpc::params;
use crate::combat::arith::to_f32;
use crate::combat::stats::CombatFields;

/// The calls of this module on the panel's component: GM calls, looked at only for a full GM.
pub const TARGET_RPCS: [&str; 5] = [
    ssc::GetTargetAttackRateDeffenceParams::NAME,
    ssc::SetTargetAttackRateDeffenceParams::NAME,
    ssc::GetTargetResistancesParams::NAME,
    ssc::SetTargetResistancesParams::NAME,
    ssc::ServerUpdateForceAttackDamageGmEventParams::NAME,
];

/// The seven values of `SetTargetAttackRateDeffence` as sent; an absent one is 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackValues {
    /// `fHitRate`.
    pub hit_rate: f32,
    /// `fEvadeRate`.
    pub evasion_rate: f32,
    /// `sDamage`.
    pub damage: i32,
    /// `sAC`.
    pub defence: i32,
    /// `iHPPoint`.
    pub health: i32,
    /// `byFamily`.
    pub family: i32,
    /// `byRank`.
    pub rank: i32,
}

impl AttackValues {
    /// What lies over the stat row; the HP is the unit's own and is set apart.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`] for a value out of its bounds (module documentation).
    pub fn check(&self) -> Result<AttackOverride, GmError> {
        let rate = |value: f32, field| {
            if value.is_finite() && value > 0.0 {
                Ok(value)
            } else {
                Err(GmError::OutOfRange(field))
            }
        };
        let at_least_zero = |value: i32, field| {
            if value >= 0 {
                Ok(value)
            } else {
                Err(GmError::OutOfRange(field))
            }
        };
        let byte = |value: i32, field| {
            u8::try_from(value)
                .map(i32::from)
                .map_err(|_| GmError::OutOfRange(field))
        };
        if self.health < 1 {
            return Err(GmError::OutOfRange("hp"));
        }
        Ok(AttackOverride {
            hit_rate: rate(self.hit_rate, "hit rate")?,
            evasion_rate: rate(self.evasion_rate, "evasion rate")?,
            total_hit: at_least_zero(self.damage, "damage")?,
            total_ac: at_least_zero(self.defence, "defence")?,
            family_type: byte(self.family, "family")?,
            rank: byte(self.rank, "rank")?,
        })
    }
}

/// The six resistances of `SetTargetResistances` as whole numbers: fire, cold, lightning, magic, disease,
/// poison.
///
/// # Errors
/// [`GmError::OutOfRange`] for a value that is not finite or beyond a short once rounded.
pub fn resistances_of(values: [f32; 6]) -> Result<[i32; 6], GmError> {
    let mut whole = [0; 6];
    for (out, value) in whole.iter_mut().zip(values) {
        *out = whole_short(value).ok_or(GmError::OutOfRange("resistance"))?;
    }
    Ok(whole)
}

/// `value` rounded to the nearest whole number, if it is finite and within `i16`.
fn whole_short(value: f32) -> Option<i32> {
    if !value.is_finite() {
        return None;
    }
    let rounded = value.round();
    if rounded < f32::from(i16::MIN) || rounded > f32::from(i16::MAX) {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a finite whole number within i16, checked just above"
    )]
    let whole = rounded as i32;
    Some(whole)
}

/// A call of this module but the added attack (that one names a player and goes to World as
/// [`super::GmCall::AddAttackDamage`]).
#[derive(Debug, Clone, PartialEq)]
pub enum TargetCall {
    /// `GetTargetAttackRateDeffence(pTarget)`: `Client_GetTargetAttackRateDeffence` answers.
    ReadAttack {
        /// `pTarget`.
        target: ObjectRef,
    },
    /// `GetTargetResistances(pTarget)`: `Client_GetTargetResistances` answers.
    ReadResistances {
        /// `pTarget`.
        target: ObjectRef,
    },
    /// `SetTargetAttackRateDeffence(pTarget, …)`.
    SetAttack {
        /// `pTarget`.
        target: ObjectRef,
        /// The seven values.
        values: AttackValues,
    },
    /// `SetTargetResistances(pTarget, sFireR, sColdR, sLightR, sMagicR, sDiseaseR, sPoisonR)`.
    SetResistances {
        /// `pTarget`.
        target: ObjectRef,
        /// The six values as sent.
        values: [f32; 6],
    },
}

impl TargetCall {
    /// The name of the RPC.
    pub const fn rpc(&self) -> &'static str {
        match self {
            Self::ReadAttack { .. } => ssc::GetTargetAttackRateDeffenceParams::NAME,
            Self::ReadResistances { .. } => ssc::GetTargetResistancesParams::NAME,
            Self::SetAttack { .. } => ssc::SetTargetAttackRateDeffenceParams::NAME,
            Self::SetResistances { .. } => ssc::SetTargetResistancesParams::NAME,
        }
    }

    /// The object the call names.
    pub const fn target(&self) -> &ObjectRef {
        match self {
            Self::ReadAttack { target }
            | Self::ReadResistances { target }
            | Self::SetAttack { target, .. }
            | Self::SetResistances { target, .. } => target,
        }
    }

    /// The bounds that do not depend on the unit (its maximum HP is the instance's).
    ///
    /// # Errors
    /// [`GmError::OutOfRange`].
    pub fn check(&self) -> Result<(), GmError> {
        match self {
            Self::SetAttack { values, .. } => values.check().map(|_| ()),
            Self::SetResistances { values, .. } => resistances_of(*values).map(|_| ()),
            Self::ReadAttack { .. } | Self::ReadResistances { .. } => Ok(()),
        }
    }

    /// The call `name` from its parameter bits; `Ok(None)` for any other name.
    ///
    /// # Errors
    /// The parameters do not decode.
    pub(super) fn decode(name: &str, payload: &Bits) -> Result<Option<Self>, DecodeError> {
        let object = |value: Option<ObjectRef>| value.unwrap_or_else(|| ObjectRef::new(0));
        let call = match name {
            ssc::GetTargetAttackRateDeffenceParams::NAME => {
                let p = params::<ssc::GetTargetAttackRateDeffenceParams>(payload)?;
                Self::ReadAttack {
                    target: object(p.p_target),
                }
            }
            ssc::GetTargetResistancesParams::NAME => {
                let p = params::<ssc::GetTargetResistancesParams>(payload)?;
                Self::ReadResistances {
                    target: object(p.p_target),
                }
            }
            ssc::SetTargetAttackRateDeffenceParams::NAME => {
                let p = params::<ssc::SetTargetAttackRateDeffenceParams>(payload)?;
                Self::SetAttack {
                    target: object(p.p_target),
                    values: AttackValues {
                        hit_rate: p.f_hit_rate.unwrap_or(0.0),
                        evasion_rate: p.f_evade_rate.unwrap_or(0.0),
                        damage: p.s_damage.unwrap_or(0),
                        defence: p.s_ac.unwrap_or(0),
                        health: p.i_hp_point.unwrap_or(0),
                        family: p.by_family.unwrap_or(0),
                        rank: p.by_rank.unwrap_or(0),
                    },
                }
            }
            ssc::SetTargetResistancesParams::NAME => {
                let p = params::<ssc::SetTargetResistancesParams>(payload)?;
                Self::SetResistances {
                    target: object(p.p_target),
                    values: [
                        p.s_fire_r,
                        p.s_cold_r,
                        p.s_light_r,
                        p.s_magic_r,
                        p.s_disease_r,
                        p.s_poison_r,
                    ]
                    .map(|value| value.unwrap_or(0.0)),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(call))
    }
}

/// What a GM set on one monster's body: it lies over the stat row until the body dies.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GmValues {
    /// The rates, attack, defence, family and rank of `SetTargetAttackRateDeffence`.
    pub attack: Option<AttackOverride>,
    /// The six resistances of `SetTargetResistances`, in the order of [`CombatFields::resistances`].
    pub resistances: Option<[i32; 6]>,
}

/// The values of `SetTargetAttackRateDeffence` that lie over the stat row, in bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackOverride {
    /// `m_fTotalHitrate`.
    pub hit_rate: f32,
    /// `m_fTotalEvasionrate`.
    pub evasion_rate: f32,
    /// `m_sTotalHit`.
    pub total_hit: i32,
    /// `m_sTotalAc`.
    pub total_ac: i32,
    /// The family type.
    pub family_type: i32,
    /// The rank.
    pub rank: i32,
}

impl GmValues {
    /// Lays the values over a monster's `fields` as its stat row filled them, before its buffs.
    pub fn apply(&self, fields: &mut CombatFields) {
        if let Some(a) = self.attack {
            fields.hit_rate = a.hit_rate;
            fields.evasion_rate = a.evasion_rate;
            fields.total_hit = a.total_hit;
            fields.total_ac = a.total_ac;
            fields.family_type = a.family_type;
            fields.rank = a.rank;
        }
        if let Some(resistances) = self.resistances {
            fields.resistances = resistances;
        }
    }
}

/// `Client_GetTargetAttackRateDeffence` of a unit with `fields`; `ssid` is the NPC number of a monster, 0
/// for a player.
pub fn attack_answer(
    fields: &CombatFields,
    ssid: i32,
) -> ssc::ClientGetTargetAttackRateDeffenceParams {
    ssc::ClientGetTargetAttackRateDeffenceParams {
        f_hit_rate: Some(fields.hit_rate),
        f_evade_rate: Some(fields.evasion_rate),
        s_damage: Some(fields.total_hit),
        s_ac: Some(fields.total_ac),
        i_hp_point: Some(fields.hp),
        by_family: Some(fields.family_type),
        by_rank: Some(fields.rank),
        ssid: Some(ssid),
    }
}

/// `Client_GetTargetResistances` of a unit with `fields`.
pub fn resistance_answer(fields: &CombatFields) -> ssc::ClientGetTargetResistancesParams {
    let [fire, cold, light, magic, disease, poison] =
        fields.resistances.map(|value| Some(to_f32(value)));
    ssc::ClientGetTargetResistancesParams {
        s_fire_r: fire,
        s_cold_r: cold,
        s_light_r: light,
        s_magic_r: magic,
        s_disease_r: disease,
        s_poison_r: poison,
    }
}

/// `Client_GMAddAttackDamageEvent(TargetUserName, nDamage)` on the GM's `SocialSystemComponent`: the
/// target's name and the attack added, as the GM asked (meanings from the names, guessed).
pub fn added_attack_event(target: &str, damage: i32) -> ssc::ClientGmAddAttackDamageEventParams {
    ssc::ClientGmAddAttackDamageEventParams {
        target_user_name: Some(FString::new(target)),
        n_damage: Some(damage),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> AttackValues {
        AttackValues {
            hit_rate: 2.5,
            evasion_rate: 3.5,
            damage: 70,
            defence: 20,
            health: 900,
            family: 4,
            rank: 255,
        }
    }

    #[test]
    fn the_bounds_of_a_set() {
        assert_eq!(
            values().check(),
            Ok(AttackOverride {
                hit_rate: 2.5,
                evasion_rate: 3.5,
                total_hit: 70,
                total_ac: 20,
                family_type: 4,
                rank: 255,
            })
        );
        let out = |change: fn(&mut AttackValues)| {
            let mut v = values();
            change(&mut v);
            v.check().is_err()
        };
        assert!(out(|v| v.hit_rate = f32::NAN));
        assert!(out(|v| v.evasion_rate = 0.0));
        assert!(out(|v| v.evasion_rate = -1.0));
        assert!(out(|v| v.damage = -1));
        assert!(out(|v| v.defence = -1));
        assert!(out(|v| v.health = 0));
        assert!(out(|v| v.family = 256));
        assert!(out(|v| v.rank = -1));
        assert_eq!(
            resistances_of([12.4, -0.6, 60.5, 32_767.0, -32_768.0, 0.0]),
            Ok([12, -1, 61, 32_767, -32_768, 0])
        );
        assert!(resistances_of([32_767.6, 0.0, 0.0, 0.0, 0.0, 0.0]).is_err());
        assert!(resistances_of([f32::INFINITY, 0.0, 0.0, 0.0, 0.0, 0.0]).is_err());
    }

    #[test]
    fn the_values_lie_over_the_fields_and_the_answer_reads_them() {
        let mut fields = CombatFields {
            hp: 900,
            ..CombatFields::default()
        };
        let set = GmValues {
            attack: values().check().ok(),
            resistances: Some([1, 2, 3, 4, 5, 6]),
        };
        set.apply(&mut fields);
        assert_eq!(
            attack_answer(&fields, 52_021),
            ssc::ClientGetTargetAttackRateDeffenceParams {
                f_hit_rate: Some(2.5),
                f_evade_rate: Some(3.5),
                s_damage: Some(70),
                s_ac: Some(20),
                i_hp_point: Some(900),
                by_family: Some(4),
                by_rank: Some(255),
                ssid: Some(52_021),
            }
        );
        assert_eq!(
            resistance_answer(&fields),
            ssc::ClientGetTargetResistancesParams {
                s_fire_r: Some(1.0),
                s_cold_r: Some(2.0),
                s_light_r: Some(3.0),
                s_magic_r: Some(4.0),
                s_disease_r: Some(5.0),
                s_poison_r: Some(6.0),
            }
        );
        let mut untouched = CombatFields::default();
        GmValues::default().apply(&mut untouched);
        assert_eq!(untouched, CombatFields::default());
    }
}
