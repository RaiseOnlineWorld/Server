//! The GM panel's helpers in the instance (Phase 2 Task 29; split from `gm` under R-RUST-12,
//! Phase 3 Task 32 fix round 1): the authority gate's violation records, the lookup of a named
//! player, the hand-over of a call to World and the GM mode.

use tokio::sync::mpsc::error::TrySendError;

use super::Instance;
use crate::gm::{GmAudit, GmCall, GmForward};
use crate::unit::{PlayerId, UnitRef};
use ro_protocol::enums::EGmModeType;

/// The most audit rows one instance keeps while the queue is full (P9-590). Guessed: a person clicks, so
/// this many waiting rows means the writer has stopped; the queue itself holds 1024 (`ro-server` `gm_audit`).
const GM_AUDIT_WAITING: usize = 4096;

impl Instance {
    /// Records one violation per call of `calls` from player `gm`, `UnauthorizedGm` (High) but for a typed
    /// command ([`GmCall::refusal_of_a_player`]).
    pub(in crate::instance) fn refuse_gm_calls(&mut self, gm: PlayerId, calls: &[GmCall]) {
        for call in calls {
            let (kind, severity) = call.refusal_of_a_player();
            self.record_client_violation(gm, kind, severity, call.rpc());
        }
    }

    /// Notes what the full GM `gm` did in this instance itself, to `target` if it was done to somebody
    /// (Phase 8 Task 21). What goes to World is noted there. Never waits: a row the full queue cannot take
    /// waits in the instance (P9-590).
    pub(super) fn note_gm_call(
        &mut self,
        gm: PlayerId,
        call: &GmCall,
        target: Option<PlayerId>,
        result: &str,
    ) {
        let (Some(_), Some(placed)) = (&self.gm_audit, self.players.get(gm)) else {
            return;
        };
        let character = placed.player.character;
        let whom = target.and_then(|id| self.players.get(id));
        let row = GmAudit::new(
            Some(placed.player.account),
            whom.map(|p| (p.player.account, p.player.character)),
            &call.audit_text(),
            result,
        );
        self.send_waiting_gm_audit();
        if !self.gm_audit_waiting.is_empty() {
            self.keep_gm_audit(row, character, call.rpc());
            return;
        }
        let Some(audit) = &self.gm_audit else {
            return;
        };
        match audit.try_send(row) {
            Ok(()) => {}
            Err(TrySendError::Full(row)) => self.keep_gm_audit(row, character, call.rpc()),
            Err(TrySendError::Closed(_)) => tracing::error!(
                character_id = character.0,
                rpc = call.rpc(),
                "GM: the audit is closed; the call is only in the log"
            ),
        }
    }

    /// Keeps `row` until the queue takes it; beyond [`GM_AUDIT_WAITING`] rows (the writer stopped for long)
    /// the row is only in the log.
    fn keep_gm_audit(&mut self, row: GmAudit, character: ro_util::CharacterId, rpc: &str) {
        if self.gm_audit_waiting.len() < GM_AUDIT_WAITING {
            self.gm_audit_waiting.push_back(row);
        } else {
            tracing::error!(
                character_id = character.0,
                rpc,
                waiting = self.gm_audit_waiting.len(),
                "GM: the audit has waited too long; the call is only in the log"
            );
        }
    }

    /// Sends the audit rows that wait, oldest first, as far as the queue takes them. Never waits.
    pub(super) fn send_waiting_gm_audit(&mut self) {
        let Some(audit) = &self.gm_audit else {
            return;
        };
        while let Some(row) = self.gm_audit_waiting.pop_front() {
            match audit.try_send(row) {
                Ok(()) => {}
                Err(TrySendError::Full(row)) => {
                    self.gm_audit_waiting.push_front(row);
                    return;
                }
                Err(TrySendError::Closed(_)) => {
                    tracing::error!(
                        waiting = self.gm_audit_waiting.len() + 1,
                        "GM: the audit is closed; the waiting rows are only in the log"
                    );
                    self.gm_audit_waiting.clear();
                    return;
                }
            }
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
