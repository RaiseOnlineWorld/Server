//! The end of a login session on the side services (Phase 8 Task 19, "a kick closes every link"): World ended
//! the session against the player's will (a kick, a changed password, a GM's key from elsewhere, a ban), and
//! every Socket.IO connection bound to the session's character closes.
//!
//! - **Clan sockets** join the room of their character when their `handshake_login` verified them
//!   (`companions::Seat::verified`); the friends, the party board, the tickets, the item windows and the clan
//!   windows ride on them, so they close with them.
//! - **Auction sockets** join the same room on the chat+auction listener once their `pazarItems` named the
//!   session's own character.
//! - **Subevent sockets** join the same room on the subevent listener once their `Server_SubEventAuth` was
//!   accepted (P9-499).
//! - **The chat socket** bound to the character closes in the chat task's turn ([`crate::chat::EndSink`]).
//!
//! A socket that never proved its session (an unverified clan socket, an auction socket without
//! `pazarItems`, a subevent socket without an accepted sign-in, a chat socket not bound yet) names nobody and
//! stays open; the game-event sockets bind no session at all. Each closed connection ends with its disconnect handler, as when the client
//! leaves.
//!
//! ro-social knows no game crate (R-ARCH-5): the server wiring hands World's announcements to
//! [`SessionSockets::close`] by character id.

use socketioxide::SocketIo;

use crate::chat::EndSink;
use crate::companions::room;

const SERVICE: &str = "social";

/// The side-service sockets as the end of a login session reaches them.
#[derive(Clone)]
pub struct SessionSockets {
    clan: SocketIo,
    chat_auction: SocketIo,
    subevent: SocketIo,
    chat: EndSink,
}

impl std::fmt::Debug for SessionSockets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionSockets").finish_non_exhaustive()
    }
}

impl SessionSockets {
    pub(crate) fn new(
        clan: SocketIo,
        chat_auction: SocketIo,
        subevent: SocketIo,
        chat: EndSink,
    ) -> Self {
        Self {
            clan,
            chat_auction,
            subevent,
            chat,
        }
    }

    /// Closes every side-service connection bound to `character`: its verified clan sockets, its bound
    /// auction sockets and its signed-in subevent sockets (P9-499) here, its bound chat socket in the chat task's
    /// turn. Returns how many clan, auction and subevent connections were closed here. Waits only for room in the
    /// chat task's queue.
    pub async fn close(&self, character: i64) -> usize {
        let mut closed = 0_usize;
        for io in [&self.clan, &self.chat_auction, &self.subevent] {
            for socket in io.within(room(character)).sockets() {
                if socket.connected() {
                    socket.close_connection();
                    closed = closed.saturating_add(1);
                }
            }
        }
        self.chat.close(character).await;
        tracing::debug!(
            service = SERVICE,
            character_id = character,
            closed,
            "session ended: the side-service sockets of the character are closed"
        );
        closed
    }
}
