//! What every field of a client's content block passes before it is served: it reads, the client is within
//! its number of calls ([`crate::pace`]), and it calls an actor it owns.

use std::time::Instant;

use ro_bitstream::BitReader;
use ro_net_ue::Bits;
use ro_net_ue::rpc::{FieldHeader, read_field_header};
use ro_protocol::rpcs::character_helper_component_c as component;
use ro_protocol::tables::ClassInfo;
use ro_protocol::wire_dump::{Flow, Outcome, RpcObject};

use super::{Received, UdpSession, pawn, pc, take_bits, violation};
use crate::gm::{GmCall, is_gm_rpc};
use crate::instance::InboundRpc;
use crate::violation::{Severity, ViolationKind};

/// The calls the limit never skips ([`crate::pace`]): the ends of a trade and of its question, the switch of
/// the player helper (it stops the helper too, and has a pace of its own, [`crate::helper::pace`]), the
/// question for an NPC of the level and the abandon of a quest.
fn is_never_skipped(class: &str, name: &str) -> bool {
    [
        (
            pawn::ServerTradeCancelParams::CLASS,
            pawn::ServerTradeCancelParams::NAME,
        ),
        (
            pawn::ServerTradeCancelWaitParams::CLASS,
            pawn::ServerTradeCancelWaitParams::NAME,
        ),
        (
            component::StartHelperServerParams::CLASS,
            component::StartHelperServerParams::NAME,
        ),
        (
            pc::ServerGetNpcClinetParams::CLASS,
            pc::ServerGetNpcClinetParams::NAME,
        ),
        // The abandon of a quest gives something up (Phase 5 Task 8).
        (
            pawn::ServerGiveQuestParams::CLASS,
            pawn::ServerGiveQuestParams::NAME,
        ),
    ]
    .contains(&(class, name))
}

impl UdpSession {
    /// The next field of a block of `class` and its parameters; `None` ends the block, and the reason is a
    /// violation of the client.
    pub(super) fn next_field(
        &self,
        r: &mut BitReader<'_>,
        class: &ClassInfo,
        received: &mut Received,
    ) -> Option<(FieldHeader, Bits)> {
        let mut malformed = |detail| {
            received.violations.push(violation(
                self.character,
                ViolationKind::MalformedPacket,
                Severity::Medium,
                detail,
            ));
        };
        let field = match read_field_header(r, class) {
            Ok(field) => field,
            Err(error) => {
                tracing::debug!(%error, "client field header refused");
                malformed("client field header");
                return None;
            }
        };
        let Ok(params) = take_bits(r, field.payload_bits) else {
            malformed("client field beyond its block");
            return None;
        };
        Some((field, params))
    }

    /// Whether the client may still call at `now` ([`crate::pace::CALLS`]); a call over it is counted.
    pub(super) fn admits_call(
        &mut self,
        class: &str,
        name: &str,
        now: Instant,
        received: &mut Received,
    ) -> bool {
        if is_never_skipped(class, name) || self.calls.admit(now) {
            return true;
        }
        received.skipped_calls = received.skipped_calls.saturating_add(1);
        false
    }

    /// A call the client sent over the channel of an actor it does not own (R-SEC-3): its parameters are
    /// not read, nothing is served. A GM call still meets the authority gate, as a malformed one does.
    pub(super) fn refuse_foreign_call(
        &self,
        (class, name, index): (&ClassInfo, &'static str, u32),
        object: RpcObject,
        params: &Bits,
        received: &mut Received,
    ) {
        self.wire.rpc(
            Flow::In,
            class.name,
            name,
            Some(index),
            object,
            Outcome::Refused,
            params.as_bytes(),
            params.len(),
        );
        tracing::debug!(
            character_id = self.character.0,
            class = class.name,
            rpc = name,
            "client call on an actor it does not own refused"
        );
        received.violations.push(violation(
            self.character,
            ViolationKind::UnexpectedMessage,
            Severity::Medium,
            "client call on an actor it does not own",
        ));
        if is_gm_rpc(class.name, name) {
            received.rpcs.push(InboundRpc::Gm(GmCall::Unserved(name)));
        }
    }
}
