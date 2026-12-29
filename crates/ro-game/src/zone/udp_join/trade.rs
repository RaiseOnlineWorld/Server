//! The trade requests and records of a player's UDP session (Phase 4 Task 10, [`crate::trade`]): the
//! parameters of the pawn's trade RPCs, decoded once here and served by the instance, and the records it
//! queues ([`TradeCall`]), all sent reliably. The session remembers the last trade record it sent, so the
//! instance can tell whether the client has received every one ([`UdpSession::trade_records_seen`]).

use super::{
    ActorKey, ContentObject, PAWN_CLASS, SessionError, UdpSession, ZoneNet, params, pawn, rpc_block,
};
use crate::item::ItemCall;
use crate::trade::TradeRpc;
use crate::trade::wire::TradeCall;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::enums::ETradeType;

/// The trade request of the pawn RPC `name`; `Ok(None)` for another RPC. An absent parameter is 0 (the
/// engine does not send a zero).
pub(super) fn decode_trade_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<TradeRpc>, DecodeError> {
    if class != pawn::SendServerTradeTargetParams::CLASS {
        return Ok(None);
    }
    let normal = ETradeType::Normal;
    Ok(Some(match name {
        pawn::SendServerTradeTargetParams::NAME => {
            let p = params::<pawn::SendServerTradeTargetParams>(payload)?;
            TradeRpc::Request {
                target: p.trade_target_player,
                kind: p.trade_type.unwrap_or(normal),
            }
        }
        pawn::ServerTradeAgreeParams::NAME => TradeRpc::Agree {
            kind: params::<pawn::ServerTradeAgreeParams>(payload)?
                .trade_type
                .unwrap_or(normal),
        },
        pawn::ServerTradeDecideParams::NAME => TradeRpc::Decide {
            kind: params::<pawn::ServerTradeDecideParams>(payload)?
                .trade_type
                .unwrap_or(normal),
        },
        pawn::ServerTradeReadyParams::NAME => TradeRpc::Ready {
            kind: params::<pawn::ServerTradeReadyParams>(payload)?
                .trade_type
                .unwrap_or(normal),
        },
        pawn::ServerTradeItemParams::NAME => {
            let p = params::<pawn::ServerTradeItemParams>(payload)?;
            TradeRpc::Item {
                slot: p.slot.unwrap_or(0),
                count: p.count.unwrap_or(0),
            }
        }
        pawn::ServerTradeGoldParams::NAME => TradeRpc::Gold {
            amount: params::<pawn::ServerTradeGoldParams>(payload)?
                .new_exchange_gold
                .unwrap_or(0),
        },
        pawn::ServerTradeCancelParams::NAME => {
            params::<pawn::ServerTradeCancelParams>(payload)?;
            TradeRpc::Cancel
        }
        pawn::ServerTradeCancelWaitParams::NAME => {
            params::<pawn::ServerTradeCancelWaitParams>(payload)?;
            TradeRpc::CancelWait
        }
        pawn::SendServerTradeBLockParams::NAME => TradeRpc::Block {
            blocked: params::<pawn::SendServerTradeBLockParams>(payload)?.is_trade_block,
        },
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// Writes one trade record on the pawn, reliably (an offer the client lost would leave its window
    /// showing other offers than those confirmed), and remembers it.
    pub(super) fn write_trade_call(
        &mut self,
        call: TradeCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let wire = self.wire.clone();
        let target = ContentObject::Actor;
        macro_rules! send {
            ($p:expr) => {{
                let p = $p;
                self.write_calls_sent(ActorKey::Pawn, true, zone, |ctx, w| {
                    rpc_block(&wire, &p, &target, PAWN_CLASS, ctx, w)
                })?
            }};
        }
        let sent = match call {
            TradeCall::Asked(p) => send!(p),
            TradeCall::Opened(p) => send!(p),
            TradeCall::OwnItem(p) => send!(*p),
            TradeCall::PartnerItem(p) => send!(*p),
            TradeCall::ItemRefused => send!(pawn::ServerTradeItemFailedClinetParams {}),
            TradeCall::Gold(p) => send!(p),
            TradeCall::Decided(p) => send!(p),
            TradeCall::Cancelled(p) => send!(p),
            TradeCall::ReadyActivated(p) => send!(p),
            TradeCall::ReadyDecided(p) => send!(p),
            TradeCall::Ended(p) => send!(*p),
            TradeCall::NotStarted => send!(pawn::ClinetTradeBaslatilmadiParams {}),
            TradeCall::AcceptedList(p) => send!(*p),
        };
        if let Some(sent) = sent {
            self.trade_sent = Some(sent);
        }
        Ok(())
    }

    /// Whether the client has received every trade record queued for it: none waits to be written and the
    /// last one written is acknowledged, with every reliable bunch before it.
    pub fn trade_records_seen(&self) -> bool {
        let queued = self
            .item_calls
            .iter()
            .any(|call| matches!(call, ItemCall::Trade(_)));
        !queued
            && self
                .trade_sent
                .is_none_or(|(channel, bunch)| self.conn.is_delivered(channel, bunch))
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

    fn decoded(name: &str, payload: &Bits) -> Option<TradeRpc> {
        decode_trade_rpc(pawn::ServerTradeItemParams::CLASS, name, payload).unwrap()
    }

    /// Each trade RPC of the pawn becomes its request (the ready step of the event windows among them,
    /// K398 (4)); an absent value is 0, another class or RPC none, and a payload longer than its parameters
    /// is refused.
    #[test]
    fn the_pawn_trade_rpcs_become_requests() {
        let item = pawn::ServerTradeItemParams {
            slot: Some(5),
            count: Some(12),
        };
        assert_eq!(
            decoded(pawn::ServerTradeItemParams::NAME, &bits(&item)),
            Some(TradeRpc::Item { slot: 5, count: 12 })
        );
        let gold = pawn::ServerTradeGoldParams {
            new_exchange_gold: None,
        };
        assert_eq!(
            decoded(pawn::ServerTradeGoldParams::NAME, &bits(&gold)),
            Some(TradeRpc::Gold { amount: 0 })
        );
        let target = pawn::SendServerTradeTargetParams {
            trade_target_player: Some(ObjectRef::new(41)),
            trade_type: Some(ETradeType::Clan),
        };
        assert_eq!(
            decoded(pawn::SendServerTradeTargetParams::NAME, &bits(&target)),
            Some(TradeRpc::Request {
                target: Some(ObjectRef::new(41)),
                kind: ETradeType::Clan
            })
        );
        let block = pawn::SendServerTradeBLockParams {
            is_trade_block: true,
        };
        assert_eq!(
            decoded(pawn::SendServerTradeBLockParams::NAME, &bits(&block)),
            Some(TradeRpc::Block { blocked: true })
        );
        let absent = pawn::ServerTradeReadyParams { trade_type: None };
        assert_eq!(
            decoded(pawn::ServerTradeReadyParams::NAME, &bits(&absent)),
            Some(TradeRpc::Ready {
                kind: ETradeType::Normal
            })
        );
        let ready = pawn::ServerTradeReadyParams {
            trade_type: Some(ETradeType::PvP),
        };
        assert_eq!(
            decoded(pawn::ServerTradeReadyParams::NAME, &bits(&ready)),
            Some(TradeRpc::Ready {
                kind: ETradeType::PvP
            })
        );
        assert_eq!(
            decoded(
                "ServerTradeAgreeNoSuchRpc",
                &Bits::from_writer(BitWriter::new())
            ),
            None
        );
        assert_eq!(
            decode_trade_rpc("NPC_C", pawn::ServerTradeItemParams::NAME, &bits(&item)).unwrap(),
            None
        );
        assert!(
            decode_trade_rpc(
                pawn::ServerTradeCancelParams::CLASS,
                pawn::ServerTradeCancelParams::NAME,
                &bits(&item)
            )
            .is_err()
        );
    }
}
