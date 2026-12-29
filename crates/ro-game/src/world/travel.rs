//! A database outage closes travel (Phase 8 Task 11, G-P8-29): while it holds, World refuses every zone
//! transfer and channel change with [`TransferRefusal::DatabaseOutage`] before it reserves a seat,
//! draws a TeleportHash or starts a cooldown, and hands the moving player a banner.
//!
//! **Why.** An issued move ends the old zone with a final save, and the destination admits the player
//! only after that save committed (the handover barrier). With the database away the save waits, so the
//! client would wait at "Teleport Wait" for as long as the outage lasts. Refused, the player stays where
//! it is and plays on; its saves wait like everybody's.
//!
//! **Who decides.** The server's outage rule (`ro_server::outage`) tells World by a message whenever the
//! outage begins or ends ([`WorldHandle::close_travel`]); World keeps no handle of the database's state
//! itself (R-ARCH-3). The refusal reaches the player's instance as World's answer to its request, as
//! every other refusal does ([`crate::instance::InstanceInput::Transfer`]): a gate is answered with
//! s2c 0x38, a channel change with nothing (no refusal message of it is known).
//!
//! **A move issued before the outage began** (K387): it keeps waiting at "Teleport Wait" until its final
//! save is written; nothing of it is undone. When travel closes, every player whose move World issued
//! and whose arrival it has not admitted yet (a live TeleportHash, or a zone login of a move under way) gets
//! the busy notice [`TravelClosed::waiting_notice`] once. s2c 0x38 keeps reason 11 for a refused gate.

use std::collections::BTreeSet;

use ro_db::CharacterRepo;
use ro_util::CharacterId;
use tokio::sync::mpsc;

use super::handle::Request;
use super::{World, WorldError, WorldHandle};
use crate::gm::{GmNotice, GmNoticeScope};

/// What World does while a database outage closes travel.
#[derive(Debug, Clone)]
pub struct TravelClosed {
    /// The banner a player gets when its move is refused (the server's text, K300 (1)).
    pub notice: String,
    /// The busy notice of a player whose move was issued before travel closed and still waits for its
    /// final save (K387; the server's text).
    pub waiting_notice: String,
    /// Where the banners go (the side services' clan sockets); `None` sends none.
    pub notices: Option<mpsc::Sender<GmNotice>>,
}

impl WorldHandle {
    /// Closes travel while `closed` is `Some`, opens it again with `None` ([`TravelClosed`]). Either
    /// may be sent again: the last one holds.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn close_travel(&self, closed: Option<TravelClosed>) -> Result<(), WorldError> {
        self.ask(|reply| Request::CloseTravel { closed, reply })
            .await
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    pub(super) fn set_travel_closed(&mut self, closed: Option<TravelClosed>) {
        match (&self.travel_closed, &closed) {
            (None, Some(new)) => {
                tracing::warn!("database outage: zone and channel changes are refused");
                self.tell_moves_waiting(new);
            }
            (Some(_), None) => {
                tracing::info!("zone and channel changes are open again");
            }
            _ => {}
        }
        self.travel_closed = closed;
    }

    /// Travel closes: every player whose move was issued and is not admitted at its destination yet gets the
    /// busy notice, one banner each, in the order of the characters (K387, module documentation). Never
    /// waits: a full banner queue drops the banner with a `warn` line.
    fn tell_moves_waiting(&self, closed: &TravelClosed) {
        let Some(tx) = &closed.notices else {
            return;
        };
        let now = self.clock.now();
        let mut moving: BTreeSet<CharacterId> = self
            .teleport_hashes
            .live(now)
            .filter(|ticket| !ticket.is_fresh_entry)
            .map(|ticket| ticket.character)
            .collect();
        moving.extend(
            self.joining
                .values()
                .filter(|joining| !joining.ticket.is_fresh_entry)
                .map(|joining| joining.ticket.character),
        );
        for character in moving {
            let banner = GmNotice {
                to: GmNoticeScope::Characters(vec![character]),
                text: closed.waiting_notice.clone(),
                top: true,
                shout: None,
            };
            if tx.try_send(banner).is_err() {
                tracing::warn!(
                    character_id = character.0,
                    "the notice queue is full or closed; the busy notice of a waiting move is dropped"
                );
            }
        }
    }

    /// Whether a database outage refuses the move of `character`; when it does, the character gets the
    /// banner. Never waits: a full banner queue drops the banner with a `warn` line.
    pub(super) fn travel_refused(&self, character: CharacterId) -> bool {
        let Some(closed) = &self.travel_closed else {
            return false;
        };
        if let Some(tx) = &closed.notices {
            let banner = GmNotice {
                to: GmNoticeScope::Characters(vec![character]),
                text: closed.notice.clone(),
                top: true,
                shout: None,
            };
            if tx.try_send(banner).is_err() {
                tracing::warn!(
                    character_id = character.0,
                    "the notice queue is full or closed; the outage banner of a refused move is dropped"
                );
            }
        }
        true
    }
}
