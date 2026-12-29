//! The Socket.IO side of the chat+auction listener (P9-411: moved from `chat/mod.rs`): the router, the attach
//! of the handlers, the links the clan service and the session ends use, and the way of an event into the chat
//! task's queue ([`offer`] for client lines, [`deliver`] for lifecycle commands).

use std::sync::OnceLock;

use super::*;

/// The chat+auction router: the Socket.IO layer only.
pub(crate) fn router(layer: SocketIoLayer) -> Router {
    Router::new().layer(layer)
}

/// What the clan service tells the chat task: which session-verified clan socket plays which
/// character from which address (the chat socket's binding, Phase 2 Task 18). Both are lifecycle
/// commands: they wait for room in the queue, never dropped.
#[derive(Debug, Clone)]
pub(crate) struct ClanLink {
    tx: mpsc::Sender<Command>,
}

impl ClanLink {
    /// The clan socket `clan` from `peer` got its `handshake_login` for `character` (its session
    /// selected that character).
    /// `tap` is the clan socket's wire log: the chat task emits its server notices on it.
    pub(crate) async fn verified(
        &self,
        clan: SocketRef,
        tap: SioTap,
        peer: IpAddr,
        character: i64,
    ) {
        deliver(
            &self.tx,
            Command::ClanVerified {
                clan,
                tap,
                peer,
                character,
            },
        )
        .await;
    }

    /// The clan socket `clan` disconnected.
    pub(crate) async fn gone(&self, clan: Sid) {
        deliver(&self.tx, Command::ClanGone { clan }).await;
    }
}

/// The ways into the chat task besides its sockets.
pub(crate) struct ChatLinks {
    /// The clan service reports its verified sockets through it.
    pub clan: ClanLink,
    /// The server wiring hands World's presence updates through it.
    pub presence: PresenceSink,
    /// The server wiring hands the GM notices for the clan sockets through it.
    pub notices: NoticeSink,
    /// The server wiring hands the mutes of the players through it.
    pub mutes: MuteSink,
    /// The end of a login session closes the chat socket of its character through it (Phase 8 Task 19).
    pub ends: EndSink,
}

/// Where the end of a login session reaches the chat task (Phase 8 Task 19): the chat socket bound to the
/// session's character closes. Waits for room in the queue (a lifecycle command, never dropped); after the
/// chat task ended it does nothing.
#[derive(Debug, Clone)]
pub(crate) struct EndSink {
    tx: mpsc::WeakSender<Command>,
}

impl EndSink {
    /// Closes the chat socket bound to `character`, if one is.
    pub(crate) async fn close(&self, character: i64) {
        if let Some(tx) = self.tx.upgrade() {
            deliver(&tx, Command::SessionEnded { character }).await;
        }
    }
}

/// Starts the chat task and registers the shared namespace on `io`; each socket is routed by its
/// `Host` header ([`HostKind`]). Returns the clan service's link and the presence sink.
pub(crate) fn attach(io: &SocketIo, settings: ChatSettings) -> ChatLinks {
    let (tx, rx) = mpsc::channel(CHAT_QUEUE);
    let wire = settings.wire.clone();
    let auction_state = settings.auction.clone();
    let link = ChatLinks {
        clan: ClanLink { tx: tx.clone() },
        presence: PresenceSink { tx: tx.downgrade() },
        notices: NoticeSink { tx: tx.downgrade() },
        mutes: MuteSink { tx: tx.downgrade() },
        ends: EndSink { tx: tx.downgrade() },
    };
    // The task keeps only a weak sender for its own asks, so it ends once the handlers are gone.
    tokio::spawn(ChatTask::new(settings, tx.downgrade()).run(rx));
    io.ns("/", move |socket: SocketRef| {
        let tap = SioTap::new(&wire, Service::ChatAuction, &socket);
        let tx = tx.clone();
        let auction_state = auction_state.clone();
        async move {
            let query = sio::query(&socket);
            let presence = sio::query_presence(Service::ChatAuction, &query);
            let host = host_kind(&socket);
            if host == HostKind::Auction {
                tracing::debug!(service = auction::SERVICE, sid = %socket.id, query = %presence, "connected");
                let seat = Arc::new(AuctionSeat::new(auction_state));
                socket.on_fallback(
                    move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
                        let tap = tap.clone();
                        let seat = Arc::clone(&seat);
                        async move {
                            let payload = sio::payload(auction::SERVICE, &event, data);
                            seat.on_event(&tap, &socket, &event, payload).await;
                        }
                    },
                );
                return;
            }
            tracing::debug!(service = SERVICE, sid = %socket.id, query = %presence, "connected");
            let Some(PeerAddr(peer)) = socket.req_parts().extensions.get::<PeerAddr>().copied()
            else {
                tracing::debug!(service = SERVICE, sid = %socket.id, "no peer address, socket not served");
                return;
            };
            let handshake = ChatHandshake::new(
                peer,
                query.get("GUID").cloned(),
                query.get("RND").cloned(),
                query.get("TKN").cloned(),
            );
            deliver(
                &tx,
                Command::Connected {
                    sid: socket.id,
                    socket: socket.clone(),
                    tap: tap.clone(),
                    handshake,
                },
            )
            .await;
            let gone = tx.clone();
            socket.on_disconnect(move |socket: SocketRef| {
                let gone = gone.clone();
                async move { deliver(&gone, Command::Gone { sid: socket.id }).await }
            });
            // A socket that closed before its disconnect handler was registered: no handler will
            // report it.
            if !socket.connected() {
                deliver(&tx, Command::Gone { sid: socket.id }).await;
                return;
            }
            let intake = Arc::new(Mutex::new(Limiter::new(&INTAKE_RATE, Instant::now())));
            let role = Arc::new(if host == HostKind::Chat {
                OnceLock::from(Role::Chat)
            } else {
                OnceLock::new()
            });
            socket.on_fallback(
                move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
                    let tap = tap.clone();
                    let tx = tx.clone();
                    let intake = Arc::clone(&intake);
                    let role = Arc::clone(&role);
                    let auction_state = auction_state.clone();
                    async move {
                        let mut is_first = false;
                        let role = role.get_or_init(|| {
                            is_first = true;
                            if auction::is_window_event(&event) {
                                Role::Auction(Arc::new(AuctionSeat::new(auction_state)))
                            } else {
                                Role::Chat
                            }
                        });
                        if let Role::Auction(seat) = role {
                            if is_first {
                                tracing::debug!(
                                    service = auction::SERVICE,
                                    sid = %socket.id,
                                    "a socket whose host names no service opened with the marketplace's event: an auction socket"
                                );
                                // The chat task forgets it: it never registers for chat.
                                deliver(&tx, Command::Gone { sid: socket.id }).await;
                            }
                            let payload = sio::payload(auction::SERVICE, &event, data);
                            seat.on_event(&tap, &socket, &event, payload).await;
                            return;
                        }
                        if !admits(&intake, Instant::now()) {
                            SocialViolation::Flood.record(
                                SERVICE,
                                &socket.id,
                                "client events over the intake rate",
                            );
                            return;
                        }
                        let payload = sio::payload(SERVICE, &event, data);
                        on_event(&tap, &tx, socket.id, &event, payload);
                    }
                },
            );
        }
    });
    link
}

/// What the handshake's `Host` header (port removed, case ignored) says about the service of a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostKind {
    /// The auction host: the marketplace's window.
    Auction,
    /// The chat host.
    Chat,
    /// Neither catalog host (an address, another name, none): the first client event decides. A client that
    /// is sent to the server by address reaches both services at one `address:port`, so its `Host` tells them
    /// apart no more (live 2026-12-28: the marketplace's socket came with an address and its events were
    /// ignored as chat). The window opens with `pazarItems` and `pazarMessage`
    /// (`docs/phase-6/re-market.md`), a chat socket with its `ClientRegistration`.
    Unnamed,
}

/// What a chat-routed socket serves, once its host or its first event told.
enum Role {
    /// The chat task's.
    Chat,
    /// The marketplace's window, on a socket whose host named no service ([`HostKind::Unnamed`]).
    Auction(Arc<AuctionSeat>),
}

/// The [`HostKind`] of `socket`.
fn host_kind(socket: &SocketRef) -> HostKind {
    let host = socket
        .req_parts()
        .headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok());
    host.map_or(HostKind::Unnamed, kind_of_host)
}

/// The [`HostKind`] of the `Host` header `host`.
fn kind_of_host(host: &str) -> HostKind {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    if name.eq_ignore_ascii_case(facts::SOCKETIO_AUCTION_HOST) {
        HostKind::Auction
    } else if name.eq_ignore_ascii_case(facts::SOCKETIO_CHAT_HOST) {
        HostKind::Chat
    } else {
        HostKind::Unnamed
    }
}

/// Whether a socket's next event may enter the chat task's queue ([`INTAKE_RATE`]).
pub(super) fn admits(intake: &Mutex<Limiter>, now: Instant) -> bool {
    intake
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take(&INTAKE_RATE, now)
}

/// Decodes a chat event and offers it to the chat task (a client line: dropped when the queue is
/// full).
fn on_event(tap: &SioTap, tx: &mpsc::Sender<Command>, sid: Sid, event: &str, payload: Value) {
    match event {
        ClientRegistration::EVENT => {
            if let Some(registration) =
                sio::decode::<ClientRegistration>(tap, SERVICE, ClientRegistration::EVENT, payload)
            {
                offer(tx, Command::Registration { sid, registration });
            }
        }
        ChatMessage::EVENT => {
            let shape = crate::shape::shape(&payload);
            // Every chat line that reaches the handler is logged by type and shape (never its
            // text), so none can vanish without a line (E2E round 3).
            tracing::debug!(
                service = SERVICE,
                %sid,
                message_type = payload.get("MessageType").and_then(serde_json::Value::as_f64),
                %shape,
                "chat line received"
            );
            match sio::decode::<ChatMessage>(tap, SERVICE, ChatMessage::EVENT, payload) {
                Some(message) => {
                    offer(
                        tx,
                        Command::Message {
                            sid,
                            message,
                            at: Instant::now(),
                        },
                    );
                }
                None => SocialViolation::Malformed.record(SERVICE, &sid, &shape),
            }
        }
        PmBlock::EVENT => {
            if let Some(block) = sio::decode::<PmBlock>(tap, SERVICE, PmBlock::EVENT, payload) {
                offer(tx, Command::PmBlock { sid, block });
            }
        }
        other => sio::ignored(
            tap,
            SERVICE,
            Service::ChatAuction.client_events(),
            other,
            &payload,
        ),
    }
}

/// Hands a lifecycle command to the chat task: waits for room (bounded, never dropped). Only a
/// stopped task loses it.
pub(super) async fn deliver(tx: &mpsc::Sender<Command>, command: Command) {
    if tx.send(command).await.is_err() {
        tracing::debug!(
            service = SERVICE,
            "chat task stopped, lifecycle command not delivered"
        );
    }
}

/// Offers a client line to the chat task; a full queue drops it and counts it. Whether it was
/// queued.
pub(super) fn offer(tx: &mpsc::Sender<Command>, command: Command) -> bool {
    match tx.try_send(command) {
        Ok(()) => true,
        Err(_) => {
            metrics::counter!(CHAT_DROPPED_TOTAL).increment(1);
            tracing::debug!(
                service = SERVICE,
                "chat queue full or closed, client line dropped"
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_catalog_hosts_name_a_service() {
        assert_eq!(
            kind_of_host("auction.riseonlineworld.com:8443"),
            HostKind::Auction
        );
        assert_eq!(
            kind_of_host("Auction.RiseOnlineWorld.com"),
            HostKind::Auction
        );
        assert_eq!(
            kind_of_host("chat.riseonlineworld.com:8443"),
            HostKind::Chat
        );
        // An address, another name, a port that is no number: the first event decides.
        for host in [
            "203.0.113.7:8443",
            "[::1]:8443",
            "localhost",
            "auction.riseonlineworld.com.example:8443",
            "chat.riseonlineworld.com:x",
            "",
        ] {
            assert_eq!(kind_of_host(host), HostKind::Unnamed, "{host}");
        }
    }
}
