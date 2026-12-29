//! Who is behind a clan socket: the session key of the handshake and the directory that turns it
//! into the acting character. ro-social owns no game state and must not import ro-game
//! (R-ARCH-5); the server wiring (Task 34) implements [`ActorDirectory`] over the World and the
//! character store.

use futures::future::BoxFuture;
use std::net::IpAddr;

/// A session key as the client presented it. Never logged: `Debug` prints it redacted (R-SEC-1).
#[derive(Clone, PartialEq, Eq)]
pub struct SessionKey(String);

impl SessionKey {
    /// Wraps a key the client sent.
    pub fn new(key: String) -> Self {
        Self(key)
    }

    /// The key itself, for the session lookup only. Never pass it to a log macro.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionKey(<redacted>)")
    }
}

/// The acting character as the clan socket shows it in `handshake_login` (catalog
/// `socketio_event.handshake_login`, param `character`; key names from the capture,
/// prototype docs/auxiliary-sockets.md 6.2 and Node social-model.js:199-214).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanCharacter {
    /// `id`: the character id.
    pub id: i64,
    /// `user_id`: the id of the account that owns the character.
    pub user_id: i64,
    /// `name`: the character name.
    pub name: String,
    /// `level`: the character level.
    pub level: i32,
    /// `loyalty`: the national points of the character (sent as a decimal string, as captured).
    pub loyalty: i64,
    /// `loyaltymonthly`: the national points earned this month.
    pub loyalty_monthly: i64,
    /// `nclan_id`: the clan id as the clan service writes it (the prototype writes -1 when the
    /// character has no clan, social-model.js:92; the directory decides).
    pub clan_id: i64,
    /// `nation`: the nation of the character.
    pub nation: i32,
    /// `class`: the class of the character.
    pub class: i32,
    /// `race`: the race of the character.
    pub race: i32,
    /// `awakelevel`: the awakening level of the character.
    pub awake_level: i32,
}

/// Resolves the character a login session selected. The clan socket asks it with the session key
/// of its handshake query; the client's claimed `character_id` never reaches the directory, and
/// ro-social sends `handshake_login` only when the returned character's id equals the claim
/// (never trust the claim, R-PROTO-7; plan Task 34 controller addition 3).
pub trait ActorDirectory: Send + Sync + 'static {
    /// The character the live session of `key` selected, or `None` when the key names no live
    /// session or the session has no character yet.
    fn session_character(&self, key: &SessionKey) -> BoxFuture<'static, Option<ClanCharacter>>;

    /// [`Self::session_character`] of a client at `from` (K309 (6)): the session of a GM answers only at the
    /// address of the GM's login, and a lookup from elsewhere ends it. A directory without the binding looks
    /// the session up alone.
    fn session_character_from(
        &self,
        key: &SessionKey,
        from: IpAddr,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        let _ = from;
        self.session_character(key)
    }

    /// The id of the character the live session of `key` plays, asked again by a socket that was bound to it
    /// (P9-594): only the session, not the whole character, which the server reads from the database. With
    /// `from`, the address rule of [`Self::session_character_from`] holds. The default asks for the whole
    /// character.
    fn session_plays(
        &self,
        key: &SessionKey,
        from: Option<IpAddr>,
    ) -> BoxFuture<'static, Option<i64>> {
        let whole = match from {
            Some(from) => self.session_character_from(key, from),
            None => self.session_character(key),
        };
        Box::pin(async move { whole.await.map(|character| character.id) })
    }
}

/// A directory that knows no session: no socket gets a `handshake_login`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoActors;

impl ActorDirectory for NoActors {
    fn session_character(&self, _key: &SessionKey) -> BoxFuture<'static, Option<ClanCharacter>> {
        Box::pin(std::future::ready(None))
    }
}
