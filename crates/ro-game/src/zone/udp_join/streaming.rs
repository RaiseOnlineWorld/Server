//! The level visibility messages of a player's UDP session (Phase 5 Task 5c,
//! [`crate::zone::streaming`]).

use super::{Received, SessionError, UdpSession, ZoneNet, params, pc, violation};
use crate::violation::{Severity, ViolationKind};
use crate::zone::streaming;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::ue::LevelVisibilityInfo;

/// The entries of a visibility message; `None` for another RPC. An absent parameter is the engine's
/// zero value: no entry of a list; a single message always has one.
pub(super) fn decode_level_visibility(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<Vec<LevelVisibilityInfo>>, DecodeError> {
    Ok(match (class, name) {
        (
            pc::ServerUpdateLevelVisibilityParams::CLASS,
            pc::ServerUpdateLevelVisibilityParams::NAME,
        ) => {
            // An absent entry is the engine's default struct, which names no level (no package name): no
            // request, so it stays refused.
            let entry = params::<pc::ServerUpdateLevelVisibilityParams>(payload)?
                .level_visibility
                .ok_or(DecodeError::InvalidLength {
                    field: pc::ServerUpdateLevelVisibilityParams::NAME,
                })?;
            Some(vec![entry])
        }
        (
            pc::ServerUpdateMultipleLevelsVisibilityParams::CLASS,
            pc::ServerUpdateMultipleLevelsVisibilityParams::NAME,
        ) => Some(
            params::<pc::ServerUpdateMultipleLevelsVisibilityParams>(payload)?
                .level_visibilities
                .unwrap_or_default(),
        ),
        _ => None,
    })
}

impl UdpSession {
    /// Apply phase: queues the answers of a visibility message, or records why it is refused. Nothing
    /// else changes.
    pub(super) fn on_level_visibility(
        &mut self,
        entries: &[LevelVisibilityInfo],
        zone: &ZoneNet,
        received: &mut Received,
    ) {
        match streaming::answers(&zone.level_path, &zone.sublevels, entries) {
            Ok(acks) => {
                tracing::debug!(
                    character_id = self.character.0,
                    entries = entries.len(),
                    visible = entries.iter().filter(|e| e.is_visible).count(),
                    answered = acks.len(),
                    "client reported its sublevels"
                );
                self.level_acks.extend(acks);
            }
            Err(refusal) => received.violations.push(violation(
                self.character,
                ViolationKind::UnexpectedMessage,
                Severity::Medium,
                refusal.detail(),
            )),
        }
    }

    /// Writes the queued answers in order.
    pub(super) fn write_level_acks(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for ack in std::mem::take(&mut self.level_acks) {
            self.write_controller_call(&ack, zone)?;
        }
        Ok(())
    }
}
