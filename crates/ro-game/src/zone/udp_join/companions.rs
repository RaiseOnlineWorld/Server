//! The requests about the party board and the away mark on a player's UDP session, and what the server
//! writes back (Phase 6 Tasks 8 and 14, [`crate::social::companions`]). The board and the friend list
//! themselves go over the clan socket; the RPCs of an older way, which no shipped client sends, are
//! refused by name.

use super::{
    ActorKey, ContentObject, Flow, InboundRpc, Outcome, Received, RpcObject, SessionError,
    Severity, Stage, UdpSession, ViolationKind, ZoneNet, params, ps, social, udp, violation,
};
use crate::social::companions::{CompanionCall, CompanionRpc, WhisperTo};
use ro_net_ue::Bits;
use ro_net_ue::replication::write_content_block;
use ro_protocol::rep::FieldMask;
use ro_protocol::tables::ClassInfo;
use ro_protocol::{DecodeError, FString};

/// The friend and board RPCs on the `SocialSystemComponent` that no asset of the client calls
/// (`docs/phase-6/re-friends.md`, `docs/phase-6/re-party.md`). Their parameters are not read.
const UNSENT: [&str; 7] = [
    social::ServerFriendAddRequestParams::NAME,
    social::ServerInsertFriendVerificationParams::NAME,
    social::ServerRefreshFriendListRequestParams::NAME,
    social::ServerRemoveFriendParams::NAME,
    social::ServerRefreshSeekingPartyByFilterParams::NAME,
    social::ServerRemoveSeekingPartyParams::NAME,
    // The list of the PvP servers comes over the clan socket (Phase 6 Task 18).
    social::ServerGetServerListParams::NAME,
];

/// Whether `name` of `class` is one of the calls [`UdpSession::on_companion_sub_call`] takes.
pub(super) fn is_companion_rpc(class: &str, name: &str) -> bool {
    class == udp::SOCIAL_SYSTEM_COMPONENT_C.name
        && (UNSENT.contains(&name)
            || name == social::ServerSeekPartyCanYouAddMeRequestParams::NAME
            || name == social::ServerSetStatusParams::NAME
            || name == social::ServerIsOnlineParams::NAME)
}

/// The most letters of a name or a text a client may ask to have back (ours, `guessed`): its chat line
/// takes fewer.
const LINE_LETTERS: usize = 255;

/// A text of a client, cut to [`LINE_LETTERS`]; one that is no text is empty.
fn line(text: Option<&FString>) -> String {
    let text = text
        .and_then(|text| text.to_text().ok())
        .unwrap_or_default();
    text.chars().take(LINE_LETTERS).collect()
}

/// The request `name` on the component; `None` for one no client sends. An absent number is 0 (the engine
/// does not send a zero).
fn decode_sub_call(name: &str, payload: &Bits) -> Result<Option<CompanionRpc>, DecodeError> {
    Ok(match name {
        social::ServerSeekPartyCanYouAddMeRequestParams::NAME => {
            let p = params::<social::ServerSeekPartyCanYouAddMeRequestParams>(payload)?;
            Some(CompanionRpc::AskLeader(p.party_leader_id.unwrap_or(0)))
        }
        social::ServerSetStatusParams::NAME => {
            let p = params::<social::ServerSetStatusParams>(payload)?;
            Some(CompanionRpc::Away(p.is_away))
        }
        social::ServerIsOnlineParams::NAME => {
            let p = params::<social::ServerIsOnlineParams>(payload)?;
            Some(CompanionRpc::Whisper(Box::new(WhisperTo {
                id: p.player_id.unwrap_or(0),
                name: line(p.name.as_ref()),
                text: line(p.message.as_ref()),
            })))
        }
        _ => None,
    })
}

/// `ServerChangeSeekParty` on the PlayerState; `None` for another RPC.
pub(super) fn decode_state_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<CompanionRpc>, DecodeError> {
    if (class, name)
        != (
            ps::ServerChangeSeekPartyParams::CLASS,
            ps::ServerChangeSeekPartyParams::NAME,
        )
    {
        return Ok(None);
    }
    let p = params::<ps::ServerChangeSeekPartyParams>(payload)?;
    Ok(Some(CompanionRpc::Seeking(p.seek_party_state.unwrap_or(0))))
}

impl UdpSession {
    /// A friend, board or away call on the controller's `SocialSystemComponent`: served once the join is
    /// written; malformed parameters and a call no client sends are violations (R-PROTO-7).
    pub(super) fn on_companion_sub_call(
        &self,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let mut refuse = |kind, severity, detail| {
            received
                .violations
                .push(violation(self.character, kind, severity, detail));
            Outcome::Refused
        };
        let outcome = match decode_sub_call(name, payload) {
            Ok(Some(request)) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Companion(request));
                Outcome::Handled
            }
            Ok(Some(_)) => refuse(
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "client call before the join",
            ),
            Ok(None) => refuse(
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "client call no shipped client sends",
            ),
            Err(error) => {
                tracing::debug!(rpc = name, %error, "party board call parameters refused");
                refuse(
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "party board call parameters",
                )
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

    /// Apply phase: queues a call on the `SocialSystemComponent`, written in the next replicate phase;
    /// dropped before the join is written.
    pub(crate) fn queue_companion_call(&mut self, call: CompanionCall) {
        if self.stage == Stage::Joined {
            self.companion_calls.push(call);
        }
    }

    /// Writes the queued calls in order.
    pub(super) fn write_companion_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for call in std::mem::take(&mut self.companion_calls) {
            match call {
                CompanionCall::Asks(p) => self.write_social_call(p.as_ref(), zone)?,
                CompanionCall::Whisper(p) => self.write_social_call(p.as_ref(), zone)?,
                CompanionCall::Away(is_away) => self.write_away(is_away, zone)?,
            }
        }
        Ok(())
    }

    /// The property `IsAway` of the component. It is the component's only property that ever changes, so
    /// it goes out by itself in a reliable bunch and needs no shadow state.
    fn write_away(&mut self, is_away: bool, zone: &ZoneNet) -> Result<(), SessionError> {
        let Some(component) = self.actors.as_ref().and_then(|a| a.social) else {
            return Ok(());
        };
        let target = ContentObject::StablyNamed(component);
        let mut values = udp::SocialSystemComponentCRep::default();
        values.is_away.set(is_away);
        let mut mask = FieldMask::empty();
        mask.insert(udp::SocialSystemComponentCRep::IS_AWAY_INDEX);
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            write_content_block(&values, &target, &mask, ctx, w).map(|_| ())
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::zone::udp_join::ClientRefs;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Rpc;

    fn bits(rpc: &impl Rpc) -> Bits {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ClientRefs).unwrap();
        Bits::from_writer(w)
    }

    #[test]
    fn the_live_calls_become_requests_and_the_others_none() {
        let class = udp::SOCIAL_SYSTEM_COMPONENT_C.name;
        let ask = social::ServerSeekPartyCanYouAddMeRequestParams {
            party_leader_id: Some(41),
        };
        let away = social::ServerSetStatusParams { is_away: true };
        for (name, payload, expected) in [
            (
                social::ServerSeekPartyCanYouAddMeRequestParams::NAME,
                bits(&ask),
                Some(CompanionRpc::AskLeader(41)),
            ),
            (
                social::ServerSetStatusParams::NAME,
                bits(&away),
                Some(CompanionRpc::Away(true)),
            ),
            (UNSENT[0], bits(&away), None),
        ] {
            assert!(is_companion_rpc(class, name), "{name}");
            assert_eq!(decode_sub_call(name, &payload).unwrap(), expected);
        }
        let long = "a".repeat(LINE_LETTERS + 1);
        let whisper = social::ServerIsOnlineParams {
            name: Some(FString::new("Bea")),
            message: Some(FString::new(&long)),
            player_id: Some(41),
        };
        let name = social::ServerIsOnlineParams::NAME;
        assert!(is_companion_rpc(class, name));
        let expected = CompanionRpc::Whisper(Box::new(WhisperTo {
            id: 41,
            name: "Bea".to_owned(),
            text: "a".repeat(LINE_LETTERS),
        }));
        assert_eq!(
            decode_sub_call(name, &bits(&whisper)).unwrap(),
            Some(expected)
        );
        assert!(!is_companion_rpc("NPC_C", UNSENT[0]));
        // More bits than the parameters have.
        let name = social::ServerSetStatusParams::NAME;
        assert!(decode_sub_call(name, &bits(&ask)).is_err());
    }

    #[test]
    fn the_state_of_the_client_is_read_from_the_player_state_only() {
        let state = ps::ServerChangeSeekPartyParams {
            seek_party_state: None,
        };
        let (class, name) = (
            ps::ServerChangeSeekPartyParams::CLASS,
            ps::ServerChangeSeekPartyParams::NAME,
        );
        let payload = bits(&state);
        let read = decode_state_rpc(class, name, &payload).unwrap();
        assert_eq!(read, Some(CompanionRpc::Seeking(0)));
        assert_eq!(decode_state_rpc("NPC_C", name, &payload).unwrap(), None);
    }
}
