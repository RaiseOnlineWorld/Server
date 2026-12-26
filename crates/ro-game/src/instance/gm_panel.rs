//! The GM panel's helpers in the instance (Phase 2 Task 29; split from `gm` under R-RUST-12,
//! Phase 3 Task 32 fix round 1): the authority gate's violation records, the lookup of a named
//! player, the hand-over of a call to World and the GM mode.

use super::Instance;
use crate::gm::{GmCall, GmForward};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};
use ro_protocol::enums::EGmModeType;

impl Instance {
    /// Records one `UnauthorizedGm` violation (High) per call of `calls` from player `gm`.
    pub(in crate::instance) fn refuse_gm_calls(&mut self, gm: PlayerId, calls: &[GmCall]) {
        for call in calls {
            self.record_client_violation(
                gm,
                ViolationKind::UnauthorizedGm,
                Severity::High,
                call.rpc(),
            );
        }
    }

    /// The player of this instance named `name` (exact match).
    pub(super) fn player_named(&self, name: &str) -> Option<PlayerId> {
        self.players
            .iter()
            .find(|(_, p)| p.player.name == name)
            .map(|(id, _)| id)
    }

    /// Hands a GM call whose target is not in this instance to World; without a forwarder (test
    /// support) it is logged and dropped.
    pub(super) fn forward(&self, gm: ro_util::CharacterId, call: GmCall) {
        let Some(tx) = &self.gm_forward else {
            tracing::info!(
                character_id = gm.0,
                rpc = call.rpc(),
                "GM: the target is not in this instance and no forwarder is set"
            );
            return;
        };
        if tx.try_send(GmForward { gm, call }).is_err() {
            tracing::warn!(
                character_id = gm.0,
                "GM: the forward queue is full; call dropped"
            );
        }
    }

    /// Sets GM `gm`'s in-session GM mode (K121 U-7; the caller checked the full-GM authority) and
    /// queues `MulticatNewGmMode` to its own client and to every player that sees it.
    pub(super) fn change_gm_mode(&mut self, gm: PlayerId, mode: EGmModeType) {
        let observers = self.observers_of(UnitRef::Player(gm));
        let Some(placed) = self.players.get_mut(gm) else {
            return;
        };
        placed.player.gm_mode = mode;
        tracing::info!(
            character_id = placed.player.character.0,
            mode = ?mode,
            "GM: GM mode changed"
        );
        if let Some(session) = placed.conn.as_mut().and_then(|c| c.udp.as_mut()) {
            session.queue_gm_mode(None, mode);
        }
        for viewer in observers {
            if let Some(session) = self
                .players
                .get_mut(viewer)
                .and_then(|p| p.conn.as_mut())
                .and_then(|c| c.udp.as_mut())
            {
                session.queue_gm_mode(Some(gm), mode);
            }
        }
    }
}
