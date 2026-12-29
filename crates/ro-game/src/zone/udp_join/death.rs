//! The death and revive RPCs of a player's UDP session (Phase 3 Task 26, [`crate::death`]): the
//! parameters of the client's revive requests on its pawn, decoded once here and served by the
//! instance, and the death calls the instance queues in apply ([`DeathCall`]), written in the
//! replicate phase once the join is written: on the own pawn, on another player's pawn channel or on
//! a spawned NPC's channel, each reliable as its catalog record says. A call on a channel the
//! connection does not hold is not written (a multicast reaches the connections with the channel).

use super::{
    ActorKey, ContentObject, PAWN_CLASS, SessionError, Stage, UdpSession, ZoneNet, params, pawn,
    rpc_block,
};
use crate::death::DeathCall;
use crate::death::revive::{ReviveRpc, ReviveRpcName};
use crate::npc::replicated::RPC_NET_CACHE_CLASS;
use crate::unit::UnitRef;
use crate::zone::dynamic_actors::DynamicActor;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::rep::Rpc;
use ro_protocol::tables::ClassInfo;

/// The parameters of a revive request; every bit must be used (R-PROTO-7).
pub(super) fn decode_revive_rpc(
    which: ReviveRpcName,
    payload: &Bits,
) -> Result<ReviveRpc, DecodeError> {
    Ok(match which {
        ReviveRpcName::Regene => {
            params::<pawn::RegeneServerParams>(payload)?;
            ReviveRpc::Regene
        }
        ReviveRpcName::ReviveReady => {
            params::<pawn::ServerClientReviveReadyParams>(payload)?;
            ReviveRpc::ReviveReady
        }
        ReviveRpcName::QuickStand => {
            params::<pawn::HizliKalkParams>(payload)?;
            ReviveRpc::QuickStand
        }
        ReviveRpcName::SkillReviveAnswer => ReviveRpc::SkillReviveAnswer {
            accept: params::<pawn::ServerRegeneSkillIsOkeyParams>(payload)?.succes,
        },
    })
}

impl UdpSession {
    /// Apply phase (Phase 3 Task 26): queues a death call, written in the next replicate phase.
    /// Before the join is written the pawn has no channel, so the call is dropped: the queue never
    /// grows on a session that does not join.
    pub(crate) fn queue_death_call(&mut self, call: DeathCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "death rpc before the udp join dropped"
            );
            return;
        }
        self.death_calls.push(call);
    }

    /// Writes one death call.
    pub(super) fn write_death_call(
        &mut self,
        call: DeathCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            DeathCall::OwnDeath(p) => self.write_call_on(ActorKey::Pawn, &p, PAWN_CLASS, zone),
            DeathCall::RemoteDeath(player, p) => {
                self.write_call_on(ActorKey::Remote(player), &p, PAWN_CLASS, zone)
            }
            DeathCall::NpcDeath(npc, p) => {
                let unit = UnitRef::Npc(npc);
                // A castle gate's channel carries the records with the door's cache size (CW-DOOR).
                let class = zone
                    .dynamic
                    .get(unit)
                    .and_then(DynamicActor::npc_rpc_class)
                    .unwrap_or(RPC_NET_CACHE_CLASS);
                self.write_call_on(ActorKey::Dynamic(unit), &p, class, zone)
            }
            DeathCall::Respawn => self.write_call_on(
                ActorKey::Pawn,
                &pawn::RespawnClientParams {},
                PAWN_CLASS,
                zone,
            ),
            DeathCall::LoyaltyChange(p) => self.write_call_on(ActorKey::Pawn, &p, PAWN_CLASS, zone),
            DeathCall::Notice(p) => {
                self.write_call_on(ActorKey::Pawn, p.as_ref(), PAWN_CLASS, zone)
            }
            DeathCall::ReviveOffer(p) => self.write_call_on(ActorKey::Pawn, &p, PAWN_CLASS, zone),
            DeathCall::AngerGauge(p) => self.write_call_on(ActorKey::Pawn, &p, PAWN_CLASS, zone),
        }
    }

    /// One RPC on the actor of `key` (of `class`'s net cache), reliable as its catalog record says;
    /// nothing when the connection holds no channel for it.
    pub(super) fn write_call_on<R: Rpc>(
        &mut self,
        key: ActorKey,
        rpc: &R,
        class: &'static ClassInfo,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let wire = self.wire.clone();
        self.write_calls(key, reliable, zone, |ctx, w| {
            rpc_block(&wire, rpc, &ContentObject::Actor, class, ctx, w)
        })
    }
}
