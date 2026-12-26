//! The values of the one unit a GM targets (Phase 8 Task 22c, [`crate::gm::target`]): a read answers the
//! values the damage bodies read; a set lies over a monster's stat row in memory until its body dies. Carried
//! out in the apply phase (R-ARCH-2) for the GM panel's calls, after the authority and the bounds were checked
//! ([`Instance::on_gm_calls`]).

use super::Instance;
use crate::combat::attack::fields_of;
use crate::gm::target::{self, TargetCall};
use crate::gm::{GmClientCall, GmRefusal, GmReply};
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// Apply phase: the call `call` of the full GM `gm`.
    pub(super) fn gm_target(&mut self, gm: PlayerId, call: &TargetCall) -> GmReply {
        let object = call.target();
        let Some(unit) = self.unit_of_object(object) else {
            return GmReply::Refused(GmRefusal::NoSuchNpc(object.net_guid));
        };
        match call {
            TargetCall::ReadAttack { .. } | TargetCall::ReadResistances { .. } => {
                let Some(fields) = fields_of(&self.view(), unit) else {
                    return GmReply::Refused(GmRefusal::NoSuchNpc(object.net_guid));
                };
                let answer = if matches!(call, TargetCall::ReadAttack { .. }) {
                    // A player has no NPC number (guessed: 0).
                    let ssid = match unit {
                        UnitRef::Npc(key) => self.npcs.get(key).map_or(0, |npc| npc.template.0),
                        _ => 0,
                    };
                    GmClientCall::TargetAttack(target::attack_answer(&fields, ssid))
                } else {
                    GmClientCall::TargetResistances(target::resistance_answer(&fields))
                };
                self.gm_tell(gm, answer)
            }
            TargetCall::SetAttack { values, .. } => {
                let key = match self.set_target(unit) {
                    Ok(key) => key,
                    Err(reply) => return reply,
                };
                let over = match values.check() {
                    Ok(over) => over,
                    Err(_) => return GmReply::Refused(GmRefusal::OutOfBounds),
                };
                let Some(npc) = self.npcs.get_mut(key) else {
                    return GmReply::NotHere;
                };
                if values.health > npc.unit.max_health {
                    return GmReply::Refused(GmRefusal::AboveMaximumHealth {
                        asked: values.health,
                        maximum: npc.unit.max_health,
                    });
                }
                npc.gm_values.attack = Some(over);
                // `iHPPoint`: the HP now (guessed), 1 to the maximum.
                npc.unit.health = values.health;
                GmReply::Done
            }
            TargetCall::SetResistances { values, .. } => {
                let key = match self.set_target(unit) {
                    Ok(key) => key,
                    Err(reply) => return reply,
                };
                let Ok(resistances) = target::resistances_of(*values) else {
                    return GmReply::Refused(GmRefusal::OutOfBounds);
                };
                let Some(npc) = self.npcs.get_mut(key) else {
                    return GmReply::NotHere;
                };
                npc.gm_values.resistances = Some(resistances);
                GmReply::Done
            }
        }
    }

    /// The monster a set may change: a living spawned NPC. A player's values come from its stats and items.
    fn set_target(&self, unit: UnitRef) -> Result<crate::npc::NpcKey, GmReply> {
        let UnitRef::Npc(key) = unit else {
            return Err(GmReply::Refused(GmRefusal::NotAMonster));
        };
        match self.npcs.get(key) {
            Some(npc) if npc.is_alive() => Ok(key),
            Some(_) => Err(GmReply::Refused(GmRefusal::Dead)),
            None => Err(GmReply::NotHere),
        }
    }
}
