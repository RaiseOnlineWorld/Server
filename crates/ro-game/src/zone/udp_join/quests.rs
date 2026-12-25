//! The quest requests and records of a player's UDP session (Phase 5 Task 9a, [`crate::quest`]): the
//! parameters of the pawn's quest RPCs, decoded once here and served by the instance, and the records it
//! queues ([`QuestCall`]). A reference is handed on as it came: the instance reads what it names.

use super::{SessionError, UdpSession, ZoneNet, params, pawn};
use crate::quest::QuestRpc;
use crate::quest::wire::QuestCall;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::enums::EQuestSystemType;
use ro_protocol::rpcs::mmo_player_controller_c as pc;

/// The quest request of the pawn RPC `name`; `Ok(None)` for another RPC.
pub(super) fn decode_quest_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<QuestRpc>, DecodeError> {
    if class == pc::ServerGetRandomDynamicQuestParams::CLASS {
        return decode_wheel_rpc(name, payload);
    }
    if class != pawn::AcceptQuestParams::CLASS {
        return Ok(None);
    }
    Ok(Some(match name {
        pawn::AcceptQuestParams::NAME => {
            let p = params::<pawn::AcceptQuestParams>(payload)?;
            QuestRpc::Accept {
                quest: p.quest,
                npc: p.quest_npc,
            }
        }
        pawn::ServerGiveQuestParams::NAME => QuestRpc::Abandon {
            quest: params::<pawn::ServerGiveQuestParams>(payload)?.quest,
        },
        pawn::TurnInQuestParams::NAME => {
            let p = params::<pawn::TurnInQuestParams>(payload)?;
            QuestRpc::TurnIn {
                quest: p.quest,
                reward: p.reward_index.unwrap_or(0),
                npc: p.quest_npc,
                is_remote: p.is_remote,
            }
        }
        pawn::ServerTeleportQuestSlotParams::NAME => {
            // An absent number is 0: the engine does not send a zero parameter.
            let p = params::<pawn::ServerTeleportQuestSlotParams>(payload)?;
            QuestRpc::TeleportToSlot {
                quest: p.quest_data,
                task: p.quest_index.unwrap_or(0),
                monster: p.monster_id.unwrap_or(0),
            }
        }
        _ => return Ok(None),
    }))
}

/// The wheel's requests, which the client calls on its controller. An absent system is 0, which the engine
/// leaves out.
fn decode_wheel_rpc(name: &str, payload: &Bits) -> Result<Option<QuestRpc>, DecodeError> {
    Ok(Some(match name {
        pc::ServerCanSpinRandomDynamicQuestParams::NAME => {
            let p = params::<pc::ServerCanSpinRandomDynamicQuestParams>(payload)?;
            QuestRpc::CanSpin {
                system: p.quest_system_type.unwrap_or(EQuestSystemType::None),
            }
        }
        pc::ServerGetRandomDynamicQuestParams::NAME => {
            let p = params::<pc::ServerGetRandomDynamicQuestParams>(payload)?;
            QuestRpc::Spin {
                is_party: p.b_is_party,
                system: p.quest_system_type.unwrap_or(EQuestSystemType::None),
            }
        }
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// Writes one quest record, reliable as its catalog record says.
    pub(super) fn write_quest_call(
        &mut self,
        call: QuestCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            QuestCall::Accepted(p) => self.write_pawn_call(p.as_ref(), zone),
            QuestCall::GivenUp(p) => self.write_pawn_call(&p, zone),
            QuestCall::Finished(p) => self.write_pawn_call(&p, zone),
            QuestCall::Lists(p) => self.write_pawn_call(p.as_ref(), zone),
            QuestCall::Task(p) => self.write_pawn_call(p.as_ref(), zone),
            QuestCall::Changed(p) => self.write_pawn_call(p.as_ref(), zone),
            QuestCall::Completed(p) => self.write_pawn_call(p.as_ref(), zone),
            QuestCall::BagFull(p) => self.write_pawn_call(&p, zone),
            QuestCall::Refused(p) => self.write_pawn_call(p.as_ref(), zone),
            QuestCall::Say(p) => self.write_social_call(&p, zone),
            QuestCall::MaySpin(p) => self.write_controller_call(&p, zone),
            QuestCall::Spun(p) => self.write_controller_call(&p, zone),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::zone::udp_join::ClientRefs;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Rpc;
    use ro_protocol::ue::ObjectRef;

    fn bits(rpc: &impl Rpc) -> Bits {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ClientRefs).unwrap();
        Bits::from_writer(w)
    }

    /// Both requests keep the references they came with; an absent one stays absent, another class or RPC
    /// is none of ours, and a payload longer than its parameters is refused.
    #[test]
    fn the_quest_rpcs_of_the_pawn_become_requests() {
        let class = pawn::AcceptQuestParams::CLASS;
        let (accept, give_up) = (
            pawn::AcceptQuestParams::NAME,
            pawn::ServerGiveQuestParams::NAME,
        );
        let both = bits(&pawn::AcceptQuestParams {
            quest: Some(ObjectRef::new(41)),
            quest_npc: Some(ObjectRef::new(43)),
        });
        assert_eq!(
            decode_quest_rpc(class, accept, &both).unwrap(),
            Some(QuestRpc::Accept {
                quest: Some(ObjectRef::new(41)),
                npc: Some(ObjectRef::new(43)),
            })
        );
        let empty = bits(&pawn::ServerGiveQuestParams { quest: None });
        assert_eq!(
            decode_quest_rpc(class, give_up, &empty).unwrap(),
            Some(QuestRpc::Abandon { quest: None })
        );
        let teleport = pawn::ServerTeleportQuestSlotParams::NAME;
        let asked = |quest_index, monster_id| {
            let request = bits(&pawn::ServerTeleportQuestSlotParams {
                quest_data: Some(ObjectRef::new(41)),
                quest_index,
                monster_id,
            });
            decode_quest_rpc(class, teleport, &request).unwrap()
        };
        let slot = |task, monster| {
            Some(QuestRpc::TeleportToSlot {
                quest: Some(ObjectRef::new(41)),
                task,
                monster,
            })
        };
        assert_eq!(asked(Some(2), Some(70_033)), slot(2, 70_033));
        assert_eq!(asked(None, None), slot(0, 0), "a zero is not sent");
        assert!(
            decode_quest_rpc(
                class,
                give_up,
                &bits(&pawn::ServerTeleportQuestSlotParams {
                    quest_data: None,
                    quest_index: Some(1),
                    monster_id: Some(1),
                })
            )
            .is_err()
        );
        assert_eq!(decode_quest_rpc("NPC_C", accept, &both).unwrap(), None);
        assert_eq!(
            decode_quest_rpc(class, "GetServerQuest", &empty).unwrap(),
            None
        );
        assert!(decode_quest_rpc(class, give_up, &both).is_err());
    }

    /// A turn-in keeps every field; the engine leaves out a reward index of 0.
    #[test]
    fn a_turn_in_becomes_a_request() {
        let class = pawn::TurnInQuestParams::CLASS;
        let name = pawn::TurnInQuestParams::NAME;
        for (reward_index, reward) in [(Some(2), 2), (None, 0), (Some(-1), -1)] {
            for is_remote in [false, true] {
                let payload = bits(&pawn::TurnInQuestParams {
                    quest: Some(ObjectRef::new(41)),
                    reward_index,
                    quest_npc: Some(ObjectRef::new(43)),
                    is_remote,
                });
                assert_eq!(
                    decode_quest_rpc(class, name, &payload).unwrap(),
                    Some(QuestRpc::TurnIn {
                        quest: Some(ObjectRef::new(41)),
                        reward,
                        npc: Some(ObjectRef::new(43)),
                        is_remote,
                    })
                );
            }
        }
        let accept = bits(&pawn::AcceptQuestParams {
            quest: None,
            quest_npc: None,
        });
        assert!(decode_quest_rpc(class, name, &accept).is_err(), "too short");
    }

    #[test]
    fn the_wheel_rpcs_of_the_controller_become_requests() {
        let class = pc::ServerGetRandomDynamicQuestParams::CLASS;
        let wheel = EQuestSystemType::DynamicWheelQuest;
        let ask = bits(&pc::ServerCanSpinRandomDynamicQuestParams {
            quest_system_type: Some(wheel),
        });
        assert_eq!(
            decode_quest_rpc(class, pc::ServerCanSpinRandomDynamicQuestParams::NAME, &ask).unwrap(),
            Some(QuestRpc::CanSpin { system: wheel })
        );
        for is_party in [false, true] {
            let spin = bits(&pc::ServerGetRandomDynamicQuestParams {
                b_is_party: is_party,
                quest_system_type: Some(wheel),
            });
            assert_eq!(
                decode_quest_rpc(class, pc::ServerGetRandomDynamicQuestParams::NAME, &spin)
                    .unwrap(),
                Some(QuestRpc::Spin {
                    is_party,
                    system: wheel
                })
            );
        }
        assert_eq!(
            decode_quest_rpc(class, "ServerShortTimeout", &ask).unwrap(),
            None
        );
    }
}
