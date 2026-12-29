//! The side services' view of the game (P9-411: moved from `wiring.rs`): the session directory, the presence,
//! notice and session-end forwarding, and the side-service URLs of s2c 0x35.

use super::*;

/// The side services' view of a login session: the acting character of a clan socket, resolved
/// from the session key of its handshake (never from the client's claimed character id; ro-social
/// compares the two).
#[derive(Debug)]
pub struct SessionDirectory<R> {
    world: WorldHandle,
    characters: Arc<R>,
}

impl<R> SessionDirectory<R> {
    /// A directory over `world` that reads the character from `characters`.
    pub fn new(world: WorldHandle, characters: Arc<R>) -> Self {
        Self { world, characters }
    }
}

/// The clan socket's `handshake_login` character of a stored character. `nclan_id` = -1
/// (`tcp.player.id_none`; the prototype writes -1 too, `server/components/social-model.js:92`) holds
/// without a clan; with one the clan service names it (Phase 6 Task 11).
pub fn clan_character(row: &CharacterRow) -> ClanCharacter {
    ClanCharacter {
        id: row.id.0,
        user_id: row.account.0,
        name: row.name.clone(),
        level: row.level,
        loyalty: row.loyalty,
        loyalty_monthly: row.loyalty_monthly,
        clan_id: facts::TCP_PLAYER_ID_NONE,
        nation: row.nation,
        class: row.class,
        race: row.race,
        awake_level: row.awake_level,
    }
}

impl<R: CharacterRepo + 'static> ActorDirectory for SessionDirectory<R> {
    fn session_character(
        &self,
        key: &ro_social::SessionKey,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        self.clan_character_of(key, None)
    }

    fn session_character_from(
        &self,
        key: &ro_social::SessionKey,
        from: std::net::IpAddr,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        self.clan_character_of(key, Some(from))
    }

    /// World alone, without the character's row (P9-594): the auction socket asks at every request whether
    /// its session still plays the character it was bound to, and must not read the database each time.
    fn session_plays(
        &self,
        key: &ro_social::SessionKey,
        from: Option<std::net::IpAddr>,
    ) -> BoxFuture<'static, Option<i64>> {
        let world = self.world.clone();
        let key = SessionKey::new(key.expose().to_owned());
        Box::pin(async move {
            let found = match from {
                Some(from) => {
                    world
                        .session_character_at(&key, from, SessionDoor::Clan)
                        .await
                }
                None => world.session_character(&key).await,
            };
            match found {
                Ok(session) => session.map(|session| session.character.0),
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, %error, "session lookup failed");
                    None
                }
            }
        })
    }
}

impl<R: CharacterRepo + 'static> SessionDirectory<R> {
    /// The clan character of the session `key`, asked with the client's address when there is one: the
    /// session of a GM answers only at the address of the GM's login, and a handshake from elsewhere ends it
    /// (K309 (6), door `clan`).
    pub(super) fn clan_character_of(
        &self,
        key: &ro_social::SessionKey,
        from: Option<std::net::IpAddr>,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        let world = self.world.clone();
        let characters = Arc::clone(&self.characters);
        let key = SessionKey::new(key.expose().to_owned());
        Box::pin(async move {
            let found = match from {
                Some(from) => {
                    world
                        .session_character_at(&key, from, SessionDoor::Clan)
                        .await
                }
                None => world.session_character(&key).await,
            };
            let session = match found {
                Ok(Some(session)) => session,
                Ok(None) => return None,
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, %error, "session lookup failed");
                    return None;
                }
            };
            match characters.load(session.character).await {
                Ok(Some(row)) if row.account == session.account => Some(clan_character(&row)),
                Ok(_) => None,
                Err(error) => {
                    tracing::warn!(
                        target: subsystem::SOCIAL,
                        character_id = session.character.0,
                        %error,
                        "character load for the clan socket failed"
                    );
                    None
                }
            }
        })
    }
}

/// The chat task's form of a World presence update (Phase 2 Task 30).
pub fn social_presence(update: &PresenceUpdate) -> ro_social::PresenceUpdate {
    ro_social::PresenceUpdate {
        character: update.character.0,
        presence: match update.presence {
            Presence::Online {
                zone_number,
                instance,
                peer,
                ..
            } => ro_social::Presence::Online {
                zone_number: zone_number.0,
                instance: instance.0,
                // The chat listener compares canonical addresses (an IPv4-mapped IPv6 address is
                // its IPv4 form).
                peer: peer.map(|ip| ip.to_canonical()),
            },
            Presence::Offline => ro_social::Presence::Offline,
        },
    }
}

/// How many GM notices may wait for the side services at once; a fuller queue drops the notice
/// (logged by the instance).
pub const GM_NOTICE_QUEUE: usize = 64;

/// The side services' form of a GM notice: the clan-socket banner for the instance's players, or
/// for every verified clan socket.
pub fn social_notice(notice: ro_game::gm::GmNotice) -> ro_social::ServerNotice {
    ro_social::ServerNotice {
        to: match notice.to {
            ro_game::gm::GmNoticeScope::Characters(characters) => {
                ro_social::NoticeScope::Characters(characters.iter().map(|c| c.0).collect())
            }
            ro_game::gm::GmNoticeScope::Everyone => ro_social::NoticeScope::Everyone,
        },
        text: notice.text,
        top: notice.top,
        shout: notice.shout.map(|shout| ro_social::ItemShout {
            player_name: shout.player_name,
            item: shout.item.0,
            kind: i32::from(u8::from(shout.kind)),
            target_name: shout.target_name,
            zone: shout.zone.0,
            zone_number: shout.zone_number.0,
            zone_name: shout.zone_name,
        }),
    }
}

/// Starts the task that hands the instances' GM notices to the side services (the clan-socket
/// `notice-message` banner); returns where the instances send them.
pub fn spawn_gm_notices(
    sink: ro_social::NoticeSink,
) -> tokio::sync::mpsc::Sender<ro_game::gm::GmNotice> {
    let (tx, mut rx) = tokio::sync::mpsc::channel(GM_NOTICE_QUEUE);
    tokio::spawn(async move {
        while let Some(notice) = rx.recv().await {
            sink.send(social_notice(notice)).await;
        }
    });
    tx
}

/// Where [`forward_presence`] hands World's updates: the chat task's [`PresenceSink`] (a recorder
/// in the tests).
pub trait PresenceTarget {
    /// Hands one update on.
    fn update(
        &self,
        update: ro_social::PresenceUpdate,
    ) -> impl std::future::Future<Output = ()> + Send;
    /// Tells the receiver that updates were lost.
    fn resync(&self) -> impl std::future::Future<Output = ()> + Send;
}

impl PresenceTarget for PresenceSink {
    fn update(
        &self,
        update: ro_social::PresenceUpdate,
    ) -> impl std::future::Future<Output = ()> + Send {
        PresenceSink::update(self, update)
    }

    fn resync(&self) -> impl std::future::Future<Output = ()> + Send {
        PresenceSink::resync(self)
    }
}

/// Hands World's presence updates to the chat task (Phase 2 Task 30) until `stop` resolves or
/// World is gone. Updates lost because the task fell behind make the chat task check every binding
/// again.
pub async fn forward_presence<T: PresenceTarget>(
    mut updates: broadcast::Receiver<PresenceUpdate>,
    sink: T,
    stop: impl std::future::Future<Output = ()>,
) {
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            update = updates.recv() => match update {
                Ok(update) => sink.update(social_presence(&update)).await,
                Err(broadcast::error::RecvError::Lagged(lost)) => {
                    tracing::warn!(target: subsystem::SOCIAL, lost, "presence updates lost; the chat bindings are checked again");
                    sink.resync().await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// Hands the login sessions World ends against the player's will (Phase 8 Task 19: a kick, a changed
/// password, a GM's key from elsewhere, a ban) to the side services, which close every socket bound to the
/// session's character, until `stop` resolves or World is gone. Ends lost because this task fell behind leave
/// their sockets open: logged at `error`, since a kicked player's sockets then outlive its session.
pub async fn forward_session_ends(
    mut ends: broadcast::Receiver<ro_game::world::SessionEnded>,
    sockets: ro_social::SessionSockets,
    stop: impl std::future::Future<Output = ()>,
) {
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            end = ends.recv() => match end {
                Ok(end) => {
                    let closed = sockets.close(end.character.0).await;
                    tracing::info!(target: subsystem::SOCIAL, account_id = end.account.0, character_id = end.character.0, cause = end.cause, closed, "session ended: its side-service sockets are closed");
                }
                Err(broadcast::error::RecvError::Lagged(lost)) => {
                    tracing::error!(target: subsystem::SOCIAL, lost, "session ends lost; their side-service sockets stay open");
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// `https://<host>:<port>/`: the form of the side-service URLs the zone announces in s2c 0x35
/// (catalog `socketio.url_source`: `https://chat.riseonlineworld.com:8443/`).
pub(super) fn service_url(host: &str, port: u16) -> String {
    format!("https://{host}:{port}/")
}

/// The side-service URLs of s2c 0x35: the catalog hosts of chat and auction and `clan_host` (the
/// clan listener's advertised host, by default the catalog host) with the first port each service
/// listens on (a server of our own announces its own ports, `catalog/socketio/facts.toml`).
///
/// # Errors
/// [`BootError::GameServer`] when chat+auction or clan has no listener.
pub fn social_ports(server: &SocialServer, clan_host: &str) -> Result<SocialPorts, BootError> {
    let first = |service: Service, kind: &str| {
        server
            .local_addrs(service)
            .first()
            .map(SocketAddr::port)
            .ok_or_else(|| {
                BootError::GameServer(format!(
                    "no {kind} listener is bound: the zone announces this service in s2c 0x35"
                ))
            })
    };
    let chat = first(Service::ChatAuction, "chat_auction")?;
    let clan = first(Service::Clan, "clan")?;
    Ok(SocialPorts {
        chat_url: service_url(facts::SOCKETIO_CHAT_HOST, chat),
        auction_url: service_url(facts::SOCKETIO_AUCTION_HOST, chat),
        clan_url: service_url(clan_host, clan),
    })
}
