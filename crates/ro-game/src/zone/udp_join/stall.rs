//! The stall requests and records of a player's UDP session (Phase 6 Task 16a, [`crate::stall`]): the
//! parameters of the pawn's stall RPCs, decoded once here and served by the instance, and the records it
//! queues ([`StallCall`]), each reliable as its catalog record says.

use super::{
    ActorKey, ContentObject, Flow, InboundRpc, Outcome, PAWN_CLASS, Received, RpcObject,
    SessionError, Severity, Stage, UdpSession, ViolationKind, ZoneNet, params, pawn, rpc_block,
    social, violation,
};
use crate::item::ItemCall;
use crate::progression::PawnTarget;
use crate::social::market::{MerchantKey, MerchantKind};
use crate::stall::StallRpc;
use crate::stall::marketplace::MarketDeal;
use crate::stall::wire::StallCall;
use crate::unit::UnitRef;
use crate::zone::dynamic_actors::DynamicKind;
use ro_db::market::ListingId;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::rep::Rpc;
use ro_protocol::tables::ClassInfo;

/// The stall request of the pawn RPC `class.name`; `Ok(None)` for another RPC. An absent parameter is 0
/// (the engine does not send a zero).
///
/// # Errors
/// [`DecodeError`] for parameters that do not read.
pub(super) fn decode_stall_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<StallRpc>, DecodeError> {
    if class == social::ServerOflinePazarCloseParams::CLASS
        && name == social::ServerOflinePazarCloseParams::NAME
    {
        params::<social::ServerOflinePazarCloseParams>(payload)?;
        return Ok(Some(StallRpc::Dismiss));
    }
    if class != pawn::AskServerIfPazarCreationAllowedParams::CLASS {
        return Ok(None);
    }
    Ok(Some(match name {
        pawn::AskServerIfPazarCreationAllowedParams::NAME => {
            params::<pawn::AskServerIfPazarCreationAllowedParams>(payload)?;
            StallRpc::MayOpen
        }
        pawn::ServerPazarKurNativeV2Params::NAME => {
            let p = params::<pawn::ServerPazarKurNativeV2Params>(payload)?;
            StallRpc::set_up(true, p.is_offline, p.new_pazar_itemler.unwrap_or_default())
        }
        pawn::ServerPazarKurNativeParams::NAME => {
            let p = params::<pawn::ServerPazarKurNativeParams>(payload)?;
            StallRpc::set_up(false, p.is_offline, p.new_pazar_itemler.unwrap_or_default())
        }
        pawn::AuctionHouseBuyItemsParams::NAME => {
            let p = params::<pawn::AuctionHouseBuyItemsParams>(payload)?;
            let entry = p.item_to_buy.as_ref();
            StallRpc::Deal(MarketDeal::read(false, p.seller_id, p.adet, entry))
        }
        pawn::AuctionHouseGiveItemsParams::NAME => {
            let p = params::<pawn::AuctionHouseGiveItemsParams>(payload)?;
            let entry = p.item_to_sell.as_ref();
            StallRpc::Deal(MarketDeal::read(true, p.requester_id, p.adet, entry))
        }
        pawn::AuctionHouseRemoveItemsParams::NAME => {
            let entry = params::<pawn::AuctionHouseRemoveItemsParams>(payload)?.removed_item;
            StallRpc::TakeBack {
                listing: ListingId(entry.map_or(0, |entry| entry.serial_num)),
            }
        }
        pawn::AuctionHouseRemoveBuyPazarItemsParams::NAME => {
            let p = params::<pawn::AuctionHouseRemoveBuyPazarItemsParams>(payload)?;
            StallRpc::TakeBack {
                listing: ListingId(p.removed_item.map_or(0, |entry| entry.serial_num)),
            }
        }
        pawn::ServerGetAuctionMyOrdersParams::NAME => {
            params::<pawn::ServerGetAuctionMyOrdersParams>(payload)?;
            StallRpc::MyOrders
        }
        pawn::ServerGetPazarItemParams::NAME => {
            params::<pawn::ServerGetPazarItemParams>(payload)?;
            StallRpc::Own
        }
        pawn::GetPazarPlayerServerParams::NAME => StallRpc::View {
            owner: params::<pawn::GetPazarPlayerServerParams>(payload)?.target_pazar_player,
        },
        pawn::CloseMerhantBakanParams::NAME => {
            params::<pawn::CloseMerhantBakanParams>(payload)?;
            StallRpc::StopViewing
        }
        pawn::CloseMerhantKuranParams::NAME => {
            params::<pawn::CloseMerhantKuranParams>(payload)?;
            StallRpc::Close
        }
        pawn::ServerPazarSatinAlNativeParams::NAME => {
            let p = params::<pawn::ServerPazarSatinAlNativeParams>(payload)?;
            StallRpc::Buy {
                line: p.slot.unwrap_or(0),
                count: p.adet.unwrap_or(0),
            }
        }
        pawn::GetPazarOflineServerParams::NAME => StallRpc::ViewHired {
            merchant: params::<pawn::GetPazarOflineServerParams>(payload)?.target_pazar_player,
        },
        pawn::ServerBuyPazarKurNativeParams::NAME => StallRpc::Order {
            goods: params::<pawn::ServerBuyPazarKurNativeParams>(payload)?
                .new_pazar_itemler
                .unwrap_or_default(),
        },
        pawn::ServerGetofflineinventoryParams::NAME => {
            params::<pawn::ServerGetofflineinventoryParams>(payload)?;
            StallRpc::Box
        }
        pawn::ServerGetOfflineInventorySlotItemParams::NAME => {
            let p = params::<pawn::ServerGetOfflineInventorySlotItemParams>(payload)?;
            StallRpc::TakeFromBox {
                npc: p.npc,
                place: p.itemslot.unwrap_or(0),
                item: p.item_id.unwrap_or(0),
                amount: p.amount.unwrap_or(0),
                is_marketplace: p.is_action_house,
            }
        }
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// A stall call on a sub-object (`ServerOflinePazarClose` on the controller's `SocialSystemComponent`):
    /// served once the join is written. `false`: another call.
    pub(super) fn on_stall_sub_call(
        &self,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) -> bool {
        let outcome = match decode_stall_rpc(class.name, name, payload) {
            Ok(None) => return false,
            Ok(Some(request)) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Stall(request));
                Outcome::Handled
            }
            Ok(Some(_)) => {
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "client call before the join",
                ));
                Outcome::Refused
            }
            Err(error) => {
                tracing::debug!(rpc = name, %error, "stall call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "stall call parameters",
                ));
                Outcome::Refused
            }
        };
        self.wire.rpc(
            Flow::In,
            class.name,
            name,
            Some(index),
            RpcObject::SubObject,
            outcome,
            payload.as_bytes(),
            payload.len(),
        );
        true
    }

    /// Writes one stall record. The list of a stall the player looks at is remembered: a purchase counts
    /// only once the client has it ([`Self::stall_list_seen`]).
    pub(super) fn write_stall_call(
        &mut self,
        call: StallCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let own = PawnTarget::Own;
        match call {
            StallCall::Shown(p) => {
                let wire = self.wire.clone();
                let target = ContentObject::Actor;
                let sent = self.write_calls_sent(ActorKey::Pawn, true, zone, |ctx, w| {
                    rpc_block(&wire, &p, &target, PAWN_CLASS, ctx, w)
                })?;
                if let Some(sent) = sent {
                    self.stall_sent = Some(sent);
                }
                Ok(())
            }
            StallCall::NotAllowed => {
                self.write_progression_on(own, &pawn::ClientPazarCreationNotAllowedParams {}, zone)
            }
            StallCall::OpenFailed => {
                self.write_progression_on(own, &pawn::PazarKurmaFailedParams {}, zone)
            }
            StallCall::Own(p) => self.write_progression_on(own, &p, zone),
            StallCall::Watched(p) => self.write_progression_on(own, &p, zone),
            StallCall::ViewEnded => {
                self.write_progression_on(own, &pawn::PazarItemlerBittiSatinAlanParams {}, zone)
            }
            StallCall::Ended => {
                self.write_progression_on(own, &pawn::PazarItemlerBittiParams {}, zone)
            }
            StallCall::Bag(p) => self.write_progression_on(own, &p, zone),
            StallCall::Bought(p) => self.write_progression_on(own, p.as_ref(), zone),
            StallCall::BuyFailed(p) => self.write_progression_on(own, &p, zone),
            StallCall::Taken(p) => self.write_progression_on(own, &p, zone),
            StallCall::Preview(on, p) => self.write_progression_on(on, &p, zone),
            StallCall::Box(p) => self.write_progression_on(own, &p, zone),
            StallCall::BoxTaken(p) => self.write_progression_on(own, &p, zone),
            StallCall::Orders(p) => self.write_progression_on(own, p.as_ref(), zone),
            StallCall::Refresh => {
                self.write_progression_on(own, &pawn::ClientRefreshAuctionHouseParams {}, zone)
            }
            StallCall::OrdersPreview(owner, p) => {
                let kind = MerchantKind::Orders;
                self.write_merchant_call(MerchantKey { owner, kind }, &p, zone)
            }
            StallCall::HiredPreview(owner, p) => {
                let kind = MerchantKind::Hired;
                self.write_merchant_call(MerchantKey { owner, kind }, &p, zone)
            }
        }
    }

    /// One call on the actor of the merchant `key`. Nothing for a viewer whose channel is not open yet: the
    /// open carries the goods.
    fn write_merchant_call(
        &mut self,
        key: MerchantKey,
        call: &impl Rpc,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let Some(kind) = DynamicKind::of(UnitRef::Merchant(key)) else {
            return Ok(());
        };
        let wire = self.wire.clone();
        let actor = ActorKey::Dynamic(UnitRef::Merchant(key));
        self.write_calls(actor, true, zone, |ctx, w| {
            rpc_block(&wire, call, &ContentObject::Actor, kind.class(), ctx, w)
        })
    }

    /// Whether the client has received every list of a stall queued for it, with every reliable bunch
    /// before it.
    pub fn stall_list_seen(&self) -> bool {
        let queued = self.item_calls.iter().any(
            |call| matches!(call, ItemCall::Stall(call) if matches!(**call, StallCall::Shown(_))),
        );
        !queued
            && self
                .stall_sent
                .is_none_or(|(channel, bunch)| self.conn.is_delivered(channel, bunch))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::zone::udp_join::ClientRefs;
    use ro_bitstream::BitWriter;
    use ro_protocol::ue::ObjectRef;

    fn bits(rpc: &impl Rpc) -> Bits {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ClientRefs).unwrap();
        Bits::from_writer(w)
    }

    fn decoded(name: &str, payload: &Bits) -> Option<StallRpc> {
        decode_stall_rpc(pawn::ServerPazarSatinAlNativeParams::CLASS, name, payload).unwrap()
    }

    #[test]
    fn the_pawn_stall_rpcs_become_requests() {
        let buy = pawn::ServerPazarSatinAlNativeParams {
            slot: None,
            adet: Some(12),
        };
        let name = pawn::ServerPazarSatinAlNativeParams::NAME;
        assert_eq!(
            decoded(name, &bits(&buy)),
            Some(StallRpc::Buy { line: 0, count: 12 })
        );
        let view = pawn::GetPazarPlayerServerParams {
            target_pazar_player: Some(ObjectRef::new(41)),
        };
        assert_eq!(
            decoded(pawn::GetPazarPlayerServerParams::NAME, &bits(&view)),
            Some(StallRpc::View {
                owner: Some(ObjectRef::new(41))
            })
        );
        let open = pawn::ServerPazarKurNativeV2Params {
            is_offline: true,
            new_pazar_itemler: Some(Vec::new()),
        };
        assert_eq!(
            decoded(pawn::ServerPazarKurNativeV2Params::NAME, &bits(&open)),
            Some(StallRpc::Open {
                hired: true,
                goods: Vec::new()
            })
        );
        let nothing = Bits::from_writer(BitWriter::new());
        for (name, request) in [
            (pawn::CloseMerhantKuranParams::NAME, StallRpc::Close),
            (pawn::CloseMerhantBakanParams::NAME, StallRpc::StopViewing),
            (pawn::ServerGetPazarItemParams::NAME, StallRpc::Own),
            (pawn::ServerGetofflineinventoryParams::NAME, StallRpc::Box),
            (
                pawn::AskServerIfPazarCreationAllowedParams::NAME,
                StallRpc::MayOpen,
            ),
        ] {
            assert_eq!(decoded(name, &nothing), Some(request));
            // More than its parameters is refused.
            let class = pawn::ServerPazarSatinAlNativeParams::CLASS;
            assert!(
                decode_stall_rpc(class, name, &bits(&buy)).is_err(),
                "{name}"
            );
        }
        let taken = pawn::ServerGetOfflineInventorySlotItemParams {
            npc: Some(ObjectRef::new(77)),
            itemslot: Some(3),
            item_id: Some(41),
            amount: Some(6),
            is_action_house: false,
        };
        assert_eq!(
            decoded(
                pawn::ServerGetOfflineInventorySlotItemParams::NAME,
                &bits(&taken)
            ),
            Some(StallRpc::TakeFromBox {
                npc: Some(ObjectRef::new(77)),
                place: 3,
                item: 41,
                amount: 6,
                is_marketplace: false
            })
        );
        // The one call on the social component; the pawn has none of that name.
        let away = social::ServerOflinePazarCloseParams::NAME;
        let class = social::ServerOflinePazarCloseParams::CLASS;
        assert_eq!(
            decode_stall_rpc(class, away, &nothing).unwrap(),
            Some(StallRpc::Dismiss)
        );
        assert_eq!(decoded(away, &nothing), None);
        assert_eq!(decoded("ServerTradeReady", &nothing), None);
        assert_eq!(decode_stall_rpc("NPC_C", name, &bits(&buy)).unwrap(), None);
    }
}
