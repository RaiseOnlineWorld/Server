//! The daily sign-in requests of a player's UDP session (Phase 7 Task 27): the two calls on the
//! controller's `SocialSystemComponent`, decoded once here and served by the instance
//! ([`crate::daily::sign_in`]).

use super::{
    Flow, InboundRpc, Outcome, Received, RpcObject, Severity, Stage, UdpSession, ViolationKind,
    params, social, violation,
};
use crate::daily::sign_in::{SignInRpc, SignInRpcName};
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::tables::ClassInfo;

/// The parameters of a sign-in call; an absent `RewardID` is 0, the first gift (the engine does not send
/// a zero parameter).
fn decode_sign_in_rpc(which: SignInRpcName, payload: &Bits) -> Result<SignInRpc, DecodeError> {
    Ok(match which {
        SignInRpcName::Details => {
            params::<social::ServerGetDailySignInRewardDataParams>(payload)?;
            SignInRpc::Details
        }
        SignInRpcName::Claim => SignInRpc::Claim {
            reward: params::<social::ServerGetDailySignInRewardItemParams>(payload)?
                .reward_id
                .unwrap_or(0),
        },
    })
}

impl UdpSession {
    /// Whether a call on the controller's `SocialSystemComponent` reaches the client: the join is written
    /// and the client is in the world (the component got its NetGUID at `AuthorizeEnterGame`).
    pub(crate) fn reaches_social_component(&self) -> bool {
        self.stage == Stage::Joined
            && self
                .actors
                .as_ref()
                .is_some_and(|actors| actors.social.is_some())
    }

    /// A sign-in call on the controller's `SocialSystemComponent`: served once the join is written;
    /// malformed parameters are a client violation (R-PROTO-7).
    pub(super) fn on_sign_in_sub_call(
        &self,
        which: SignInRpcName,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let outcome = match decode_sign_in_rpc(which, payload) {
            Ok(request) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::SignIn(request));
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
                tracing::debug!(rpc = name, %error, "sign-in call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "sign-in call parameters",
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use ro_bitstream::BitWriter;

    fn claim(bits: &[bool]) -> Result<SignInRpc, DecodeError> {
        let mut w = BitWriter::new();
        for bit in bits {
            w.write_bit(*bit);
        }
        decode_sign_in_rpc(SignInRpcName::Claim, &Bits::from_writer(w))
    }

    /// The presence bit, then 32 bits of `value`.
    fn reward(value: i32) -> Vec<bool> {
        let bits = (0..32).map(|bit| (value >> bit) & 1 == 1);
        std::iter::once(true).chain(bits).collect()
    }

    #[test]
    fn a_claim_without_an_index_is_the_first_gift() {
        assert_eq!(claim(&[false]).unwrap(), SignInRpc::Claim { reward: 0 });
        assert_eq!(claim(&reward(27)).unwrap(), SignInRpc::Claim { reward: 27 });
        // Any number arrives as it is: the instance judges it.
        assert_eq!(claim(&reward(-1)).unwrap(), SignInRpc::Claim { reward: -1 });
    }

    #[test]
    fn a_malformed_claim_is_refused() {
        assert!(claim(&[]).is_err());
        assert!(claim(&reward(1)[..20]).is_err());
        let mut long = reward(1);
        long.push(true);
        assert!(claim(&long).is_err());
        let extra = decode_sign_in_rpc(SignInRpcName::Details, &{
            let mut w = BitWriter::new();
            w.write_bit(true);
            Bits::from_writer(w)
        });
        assert!(extra.is_err());
    }
}
