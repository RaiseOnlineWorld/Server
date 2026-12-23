//! The shop requests of a player's UDP session (Phase 3 Task 23): the parameters of the purchase
//! and sale on the pawn and of the test shop on the controller's `SocialSystemComponent`, decoded
//! once here and served by the instance ([`crate::shop`]).

use super::{
    Flow, InboundRpc, Outcome, Received, RpcObject, Severity, Stage, UdpSession, ViolationKind,
    params, pawn, social, violation,
};
use crate::shop::{ShopRpc, ShopRpcName};
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::tables::ClassInfo;

/// The parameters of a shop request; an absent integer parameter is 0 (the engine does not send a
/// zero parameter).
pub(super) fn decode_shop_rpc(which: ShopRpcName, payload: &Bits) -> Result<ShopRpc, DecodeError> {
    Ok(match which {
        ShopRpcName::Buy => ShopRpc::Buy(Box::new(params::<pawn::SendServerShopBuyingParams>(
            payload,
        )?)),
        ShopRpcName::Sell => ShopRpc::Sell(Box::new(params::<pawn::SendServerShopSellingParams>(
            payload,
        )?)),
        ShopRpcName::GetFreeShop => {
            params::<social::ServerGetFreeShopParams>(payload)?;
            ShopRpc::GetFreeShop
        }
        ShopRpcName::TestShopGive => {
            let give = params::<social::ServerTestShopGiveRewardItemParams>(payload)?;
            ShopRpc::TestShopGive {
                item: give.item_id.unwrap_or(0),
                count: give.i_reward_count.unwrap_or(0),
            }
        }
    })
}

impl UdpSession {
    /// A test-shop call on the controller's `SocialSystemComponent`: served once the join is
    /// written; malformed parameters are a client violation (R-PROTO-7).
    pub(super) fn on_shop_sub_call(
        &self,
        which: ShopRpcName,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let outcome = match decode_shop_rpc(which, payload) {
            Ok(request) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Shop(request));
                Outcome::Handled
            }
            Ok(_) => {
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "client call before the join",
                ));
                Outcome::Refused
            }
            Err(error) => {
                tracing::debug!(rpc = name, %error, "shop call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "shop call parameters",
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
    }
}
