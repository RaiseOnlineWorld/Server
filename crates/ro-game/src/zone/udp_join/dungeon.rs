//! The dungeon calls of a player's UDP session (Phase 7 Tasks 10 and 11a): decoded once here, served by the
//! instance ([`crate::event::dungeon::wire`]), and the records the server writes.

use super::{ActorKey, PS_CLASS, SessionError, UdpSession, ZoneNet, params, pawn, pc, rpc_block};
use crate::event::dungeon::wire::{DungeonCall, DungeonRpc, DungeonRpcName};
use ro_net_ue::Bits;
use ro_net_ue::replication::ContentObject;
use ro_protocol::DecodeError;
use ro_protocol::enums::{EDungeonDifficulty, EDungeonType};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::ue::ObjectRef;
use ro_util::ZoneId;

/// The parameters of a dungeon call. An absent number or enum is 0: the engine does not send a zero
/// parameter.
pub(super) fn decode_dungeon_rpc(
    which: DungeonRpcName,
    payload: &Bits,
) -> Result<DungeonRpc, DecodeError> {
    let zone = |port: Option<i32>| ZoneId(port.unwrap_or(0));
    Ok(match which {
        DungeonRpcName::Remaining => {
            let p = params::<pawn::ServerGetDungoenRemainingEntranceParams>(payload)?;
            DungeonRpc::Remaining {
                zone: zone(p.dungeon_port),
            }
        }
        DungeonRpcName::Register => {
            let p = params::<pawn::ServerRegisterIntoDungeonMapParams>(payload)?;
            DungeonRpc::Register {
                zone: zone(p.dungeon_port),
                kind: p.dungeon_type.unwrap_or(EDungeonType::Solo),
                difficulty: p.dungeon_difficulty.unwrap_or(EDungeonDifficulty::Normal),
            }
        }
        DungeonRpcName::Pool => {
            let p = params::<pawn::ServerGroupDungeonPoolRegParams>(payload)?;
            DungeonRpc::Pool {
                zone: zone(p.dungeon_port),
                difficulty: p.dungeon_difficulty.unwrap_or(EDungeonDifficulty::Normal),
            }
        }
        DungeonRpcName::Reset => {
            params::<pawn::ServerResetGroupDungeonParams>(payload)?;
            DungeonRpc::Reset
        }
        DungeonRpcName::ResetByItem => {
            params::<pawn::ServerDungeonResetItemParams>(payload)?;
            DungeonRpc::ResetByItem
        }
        DungeonRpcName::CountedEntry => {
            params::<pc::ReducePlayerHakParams>(payload)?;
            DungeonRpc::CountedEntry
        }
        DungeonRpcName::UseObject => {
            let p = params::<pc::ServerRecvObjeTriggerParams>(payload)?;
            DungeonRpc::UseObject(p.trigger_actor.unwrap_or_else(|| ObjectRef::new(0)))
        }
    })
}

impl UdpSession {
    /// Writes one dungeon record.
    pub(super) fn write_dungeon_call(
        &mut self,
        call: DungeonCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            DungeonCall::Remaining(p) => self.write_pawn_call(&p, zone),
            DungeonCall::Pool(p) => self.write_player_state_call(&p, zone),
            DungeonCall::Poison(p) => self.write_player_state_call(&p, zone),
            DungeonCall::Light => self.write_player_state_call(&ps::FireTheLightParams {}, zone),
            DungeonCall::SourceDefeated(p) => self.write_player_state_call(&p, zone),
            DungeonCall::Loading(p) => self.write_player_state_call(&*p, zone),
            DungeonCall::Loaded => {
                self.write_player_state_call(&ps::KalebWidgetRemoveParams {}, zone)
            }
        }
    }

    fn write_player_state_call<R: Rpc>(
        &mut self,
        rpc: &R,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let wire = self.wire.clone();
        self.write_calls(ActorKey::State, reliable, zone, |ctx, w| {
            rpc_block(&wire, rpc, &ContentObject::Actor, PS_CLASS, ctx, w)
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use ro_bitstream::BitWriter;

    fn bits(bits: &[bool]) -> Bits {
        let mut w = BitWriter::new();
        for bit in bits {
            w.write_bit(*bit);
        }
        Bits::from_writer(w)
    }

    /// The presence bit, then `width` bits of `value`, lowest first.
    fn present(value: i32, width: u32) -> impl Iterator<Item = bool> {
        std::iter::once(true).chain((0..width).map(move |bit| (value >> bit) & 1 == 1))
    }

    fn register(kind: i32, difficulty: i32) -> Vec<bool> {
        present(9000, 32)
            .chain(present(kind, 3))
            .chain(present(difficulty, 4))
            .chain(present(8, 32))
            .collect()
    }

    // covers: rpc:ModularPlayerCharacter_C.Server_RegisterIntoDungeonMap
    #[test]
    fn a_registration_names_dungeon_kind_and_difficulty() {
        let decode =
            |payload: &[bool]| decode_dungeon_rpc(DungeonRpcName::Register, &bits(payload));
        assert_eq!(
            decode(&register(1, 2)).unwrap(),
            DungeonRpc::Register {
                zone: ZoneId(9000),
                kind: EDungeonType::Group,
                difficulty: EDungeonDifficulty::Hell,
            }
        );
        // Every parameter left out: zone 0, which no dungeon has.
        assert_eq!(
            decode(&[false; 4]).unwrap(),
            DungeonRpc::Register {
                zone: ZoneId(0),
                kind: EDungeonType::Solo,
                difficulty: EDungeonDifficulty::Normal,
            }
        );
        // No such kind, no such difficulty, too short, too long.
        assert!(decode(&register(4, 0)).is_err());
        assert!(decode(&register(0, 10)).is_err());
        assert!(decode(&register(1, 2)[..50]).is_err());
        let mut long = register(1, 2);
        long.push(false);
        assert!(decode(&long).is_err());
    }

    // covers: rpc:ModularPlayerCharacter_C.ServerGetDungoenRemainingEntrance
    // covers: rpc:ModularPlayerCharacter_C.ServerGroupDungeonPoolReg
    #[test]
    fn the_other_requests_with_numbers() {
        let zone: Vec<bool> = present(17_000, 32).collect();
        assert_eq!(
            decode_dungeon_rpc(DungeonRpcName::Remaining, &bits(&zone)).unwrap(),
            DungeonRpc::Remaining {
                zone: ZoneId(17_000)
            }
        );
        let pool: Vec<bool> = present(9000, 32)
            .chain(present(3, 4))
            .chain([false])
            .collect();
        assert_eq!(
            decode_dungeon_rpc(DungeonRpcName::Pool, &bits(&pool)).unwrap(),
            DungeonRpc::Pool {
                zone: ZoneId(9000),
                difficulty: EDungeonDifficulty::Death,
            }
        );
        assert!(decode_dungeon_rpc(DungeonRpcName::Pool, &bits(&zone)).is_err());
    }

    // covers: rpc:ModularPlayerCharacter_C.ServerResetGroupDungeon
    // covers: rpc:MMOPlayerController_C.reducePlayerHak
    #[test]
    fn requests_without_parameters_refuse_extra_bits() {
        for (which, expected) in [
            (DungeonRpcName::Reset, DungeonRpc::Reset),
            (DungeonRpcName::CountedEntry, DungeonRpc::CountedEntry),
        ] {
            assert_eq!(decode_dungeon_rpc(which, &bits(&[])).unwrap(), expected);
            assert!(decode_dungeon_rpc(which, &bits(&[true])).is_err());
        }
    }
}
