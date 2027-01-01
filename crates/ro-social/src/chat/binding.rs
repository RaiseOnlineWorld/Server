//! Who is behind a chat socket (Phase 2 Task 18). ro-social owns no game state and does not import
//! ro-game (R-ARCH-5): the server wiring implements [`ChatDirectory`] over World.
//!
//! The chat socket's handshake carries nothing that names the player: the query keys `GUID`, `RND`
//! and `TKN` are per-connect anti-replay nonces (`GenerateHash` of the time and a random; peer live
//! read), and the upgrade request has only the standard WebSocket headers (the peer's read of our
//! `SIO-UPGRADE` wire lines: `generateToken` is not in the handshake). The clan socket of the same
//! client is authenticated (its `session_key` and `character_id`, the clan `handshake_login`).
//! So the chat task binds a socket by controller ruling and K128 (interim, guessed,
//! `docs/phase-2/guessed-values.md`): the candidates are the characters of the session-verified
//! clan sockets from the same peer address ([`ChatDirectory::character_identity`]) and the players
//! admitted to a zone from that address ([`ChatDirectory::candidates`]), one per character. The
//! socket binds to the one candidate whose identity the client's `ClientRegistration {clanID,
//! zoneID}` confirms ([`confirms`]); when more than one confirms it (players behind one address in
//! the same zone), nothing is bound (K128). The client's values never choose the character
//! (R-PROTO-7). The client's identity token ([`super::identity`], Phase 6 Task 5) is not used: RE 93b1b391c read
//! `GUID`, `RND` and `TKN` as pure per-connect values, so the handshake proves nothing of its own and the token path is
//! dropped (K418 (2); the boot ignores `RO_CHAT_IDENTITY_KEY`, `RO_CHAT_SALT` stays for the auction socket's hash).
//!
//! **One character, two sockets (K418 (2), option a).** A chat socket this rule binds does not replace the same
//! character's chat socket that a clan socket verified ([`BindRule::ClanSocket`]) while that one is still connected: the
//! new socket stays unbound and binds once the old one lets the character go (it closes, or loses its binding). A socket
//! bound by a zone admission alone is replaced by a newer one, as at a reconnect.
//!
//! **A player in transfer** (Phase 2 Task 30; Task 18 review M-2 and N-2): the client re-sends its
//! `ClientRegistration` at every zone or channel change, and it can arrive before World admits the
//! player to the new channel. A candidate whose transfer goes into the registered zone
//! ([`ChatIdentity::transfer_to`]) confirms the registration, so a housemate in that zone makes
//! the case ambiguous instead of being bound; when it is the only one, the socket waits
//! ([`Choice::Transferring`]: not bound, no violation) for the player's admission, which World
//! announces with a presence update ([`super::presence`]).

use std::fmt;
use std::net::SocketAddr;

use futures::future::BoxFuture;
use ro_protocol::socketio::ClientRegistration;

use super::identity::IdentityKey;

/// What a chat socket presented when it connected: the client's address and the handshake query
/// keys (opaque per-connect nonces). `GUID` and `TKN` are secrets (catalog): `Debug` prints their
/// presence only.
#[derive(Clone, PartialEq, Eq)]
pub struct ChatHandshake {
    peer: SocketAddr,
    guid: Option<String>,
    rnd: Option<String>,
    tkn: Option<String>,
}

impl ChatHandshake {
    /// The handshake of a socket from `peer` with the given query keys.
    pub fn new(
        peer: SocketAddr,
        guid: Option<String>,
        rnd: Option<String>,
        tkn: Option<String>,
    ) -> Self {
        Self {
            peer,
            guid,
            rnd,
            tkn,
        }
    }

    /// The client's address.
    pub fn peer(&self) -> SocketAddr {
        self.peer
    }

    /// The `GUID` query key (a per-connect nonce). Never pass it to a log macro.
    pub fn guid(&self) -> Option<&str> {
        self.guid.as_deref()
    }

    /// The `RND` query key (a per-connect nonce).
    pub fn rnd(&self) -> Option<&str> {
        self.rnd.as_deref()
    }

    /// The `TKN` query key (a per-connect nonce). Never pass it to a log macro.
    pub fn tkn(&self) -> Option<&str> {
        self.tkn.as_deref()
    }
}

impl fmt::Debug for ChatHandshake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let presence = |value: &Option<String>| {
            if value.is_some() {
                "<present>"
            } else {
                "<absent>"
            }
        };
        f.debug_struct("ChatHandshake")
            .field("peer", &self.peer)
            .field("guid", &presence(&self.guid))
            .field("rnd", &presence(&self.rnd))
            .field("tkn", &presence(&self.tkn))
            .finish()
    }
}

/// The character a chat socket speaks for, as the server knows it (World and the character store),
/// never as the client claims it. The s2c `chatMessage` is built from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatIdentity {
    /// The id of the account that plays the character ([`super::identity`]).
    pub account: i64,
    /// The character id (`PlayerId`).
    pub character: i64,
    /// The character name (`PlayerName`; whispers find the target by it).
    pub name: String,
    /// The character's nation (`PlayerNation`, catalog enum `Nation`).
    pub nation: i32,
    /// The account is a full game master (`isGM`: account authority 0, R-08).
    pub is_gm: bool,
    /// The wire zone number of the instance the character plays in (channel n of zone M is
    /// M + n - 1): what the client's `ClientRegistration.zoneID` must name.
    pub zone_number: i32,
    /// The instance the character plays in: the scope of Yell (K126).
    pub instance: u32,
    /// The clan id, -1 without a clan (`ClientRegistration.clanID`). For the binding only: who hears a
    /// clan line, and its `channelId`, are asked with each line ([`ChatDirectory::group`]).
    pub clan_id: i64,
    /// The wire zone number of the channel the character is being transferred into (a zone or
    /// channel change World has started but not completed), `None` otherwise. Filled by the
    /// directory from World's transfer record (plan Task 27; `None` until it exists).
    pub transfer_to: Option<i32>,
}

/// The groups whose members a line goes to, wherever they play (Phase 6 Task 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatScope {
    /// The party.
    Party,
    /// The clan.
    Clan,
    /// The clan and its ally.
    Alliance,
}

/// Who hears a group line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatGroup {
    /// The id of the party, of the clan, or of the clan that leads the alliance.
    pub id: i64,
    /// The members, the speaker among them.
    pub members: Vec<i64>,
}

/// Finds the character behind a chat socket and those that hear it.
pub trait ChatDirectory: Send + Sync + 'static {
    /// The characters the socket of `handshake` may speak for: today the players in the game
    /// whose zone TCP login was admitted from the socket's address (interim rule, K128). `None` when that is
    /// not known for every one of them: a list with a hole could leave another player of the house as the only
    /// answer.
    fn candidates(
        &self,
        handshake: &ChatHandshake,
    ) -> BoxFuture<'static, Option<Vec<ChatIdentity>>>;

    /// The identity of `character` while it plays (the character of a session-verified clan
    /// socket), or `None`.
    fn character_identity(&self, character: i64) -> BoxFuture<'static, Option<ChatIdentity>>;

    /// The characters whose players see `character` now (its instance's observer index: the
    /// in-range recipients of a Say line), or `None` when that is not known.
    fn in_range(&self, character: i64) -> BoxFuture<'static, Option<Vec<i64>>>;

    /// The group of `character` **now**, asked for each of its lines: a member that was removed before
    /// neither speaks nor hears. `None` when it is in no such group, or that is not known.
    fn group(&self, character: i64, scope: ChatScope) -> BoxFuture<'static, Option<ChatGroup>>;

    /// Tells `character` that the player it whispered to is not online. Never waits.
    fn tell_not_online(&self, character: i64);

    /// Tells `character` that a mute keeps its whisper, or its other line, from being sent. Never waits.
    fn tell_muted(&self, character: i64, is_whisper: bool);

    /// The key of the client's identity token; `None`: the sockets are told apart by address (K128).
    fn identity_key(&self) -> Option<&IdentityKey>;

    /// Whether the lines of the place spoken in the instance `instance` go out without the speaker's name (P11-100:
    /// the castle war's room, RE 195fdbf56). Never waits; `false` unless the game says so.
    fn is_nameless(&self, _instance: u32) -> bool {
        false
    }
}

/// A directory that finds nobody: no chat socket is ever bound.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoChatDirectory;

impl ChatDirectory for NoChatDirectory {
    fn candidates(
        &self,
        _handshake: &ChatHandshake,
    ) -> BoxFuture<'static, Option<Vec<ChatIdentity>>> {
        Box::pin(std::future::ready(Some(Vec::new())))
    }

    fn character_identity(&self, _character: i64) -> BoxFuture<'static, Option<ChatIdentity>> {
        Box::pin(std::future::ready(None))
    }

    fn in_range(&self, _character: i64) -> BoxFuture<'static, Option<Vec<i64>>> {
        Box::pin(std::future::ready(None))
    }

    fn group(&self, _character: i64, _scope: ChatScope) -> BoxFuture<'static, Option<ChatGroup>> {
        Box::pin(std::future::ready(None))
    }

    fn tell_not_online(&self, _character: i64) {}

    fn tell_muted(&self, _character: i64, _is_whisper: bool) {}

    fn identity_key(&self) -> Option<&IdentityKey> {
        None
    }
}

/// Which rule found a chat socket's character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BindRule {
    /// The character of a session-verified clan socket from the same address.
    ClanSocket,
    /// A zone admission from the same address.
    ZoneAdmission,
    /// The client's identity token ([`super::identity`]).
    Token,
}

/// What the candidates of a socket decide for its registration (K128).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    /// No candidate at all.
    Nobody,
    /// Exactly one candidate confirms the registration.
    Bind(ChatIdentity, BindRule),
    /// More than one candidate confirms it: nothing is bound (K128), with the count.
    Ambiguous(usize),
    /// Candidates exist, none confirms it: the first one's mismatch.
    Mismatch(Mismatch),
    /// The one confirming candidate is being transferred into the registered zone, or no
    /// candidate confirms while one is in transfer: nothing is bound and nothing is a violation;
    /// the player's admission (a presence update) checks the registration again.
    Transferring,
}

/// Chooses among the candidates of a socket (one per character, a clan-socket candidate before an
/// admission of the same character).
pub(crate) fn choose(
    candidates: &[(ChatIdentity, BindRule)],
    registration: &ClientRegistration,
) -> Choice {
    let mut unique: Vec<&(ChatIdentity, BindRule)> = Vec::new();
    for candidate in candidates {
        if !unique
            .iter()
            .any(|u| u.0.character == candidate.0.character)
        {
            unique.push(candidate);
        }
    }
    let Some(first) = unique.first() else {
        return Choice::Nobody;
    };
    let confirming: Vec<_> = unique
        .iter()
        .filter(|c| confirms(&c.0, registration).is_ok() || transfers_into(&c.0, registration))
        .collect();
    match confirming.as_slice() {
        [] if unique.iter().any(|c| c.0.transfer_to.is_some()) => Choice::Transferring,
        [] => match confirms(&first.0, registration) {
            Err(mismatch) => Choice::Mismatch(mismatch),
            Ok(()) => Choice::Nobody,
        },
        [one] if confirms(&one.0, registration).is_err() => Choice::Transferring,
        [one] => Choice::Bind(one.0.clone(), one.1),
        many => Choice::Ambiguous(many.len()),
    }
}

/// Whether `identity` is being transferred into the zone the registration names (its clan must
/// still agree).
fn transfers_into(identity: &ChatIdentity, registration: &ClientRegistration) -> bool {
    identity.transfer_to.is_some_and(|zone| {
        registration.zone_id.as_i64() == Some(i64::from(zone))
            && registration.clan_id.as_i64() == Some(identity.clan_id)
    })
}

impl BindRule {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ClanSocket => "clan_socket",
            Self::ZoneAdmission => "zone_admission",
            Self::Token => "token",
        }
    }
}

/// Why a `ClientRegistration` does not confirm the identity the directory found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mismatch {
    /// `zoneID` is not the identity's wire zone number (or not a number).
    Zone,
    /// `clanID` is not the identity's clan id (or not a number).
    Clan,
}

impl Mismatch {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Zone => "zone",
            Self::Clan => "clan",
        }
    }
}

/// Whether the client's `ClientRegistration` names the zone and clan of `identity` (T18-3: the
/// scope comes from the identity; a registration that disagrees binds nothing).
pub(crate) fn confirms(
    identity: &ChatIdentity,
    registration: &ClientRegistration,
) -> Result<(), Mismatch> {
    if registration.zone_id.as_i64() != Some(i64::from(identity.zone_number)) {
        return Err(Mismatch::Zone);
    }
    if registration.clan_id.as_i64() != Some(identity.clan_id) {
        return Err(Mismatch::Clan);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::sio::StringOrNumber;

    fn identity() -> ChatIdentity {
        ChatIdentity {
            account: 3,
            character: 7,
            name: "Dabrin".to_owned(),
            nation: 1,
            is_gm: false,
            zone_number: 7001,
            instance: 2,
            clan_id: -1,
            transfer_to: None,
        }
    }

    fn registration(clan: &str, zone: &str) -> ClientRegistration {
        ClientRegistration {
            clan_id: StringOrNumber::String(clan.to_owned()),
            zone_id: StringOrNumber::String(zone.to_owned()),
        }
    }

    #[test]
    fn a_registration_confirms_only_the_identitys_zone_and_clan() {
        assert_eq!(confirms(&identity(), &registration("-1", "7001")), Ok(()));
        assert_eq!(
            confirms(&identity(), &registration("-1", "7000")),
            Err(Mismatch::Zone)
        );
        assert_eq!(
            confirms(&identity(), &registration("12", "7001")),
            Err(Mismatch::Clan)
        );
        assert_eq!(
            confirms(&identity(), &registration("-1", "Dorion")),
            Err(Mismatch::Zone)
        );
    }

    #[test]
    fn the_choice_needs_exactly_one_confirming_character() {
        let at = |character: i64, zone: i32| ChatIdentity {
            character,
            zone_number: zone,
            ..identity()
        };
        let reg = registration("-1", "7001");
        assert_eq!(choose(&[], &reg), Choice::Nobody);
        // One candidate, also when it is found by both rules.
        let both = [
            (at(7, 7001), BindRule::ClanSocket),
            (at(7, 7001), BindRule::ZoneAdmission),
        ];
        assert_eq!(
            choose(&both, &reg),
            Choice::Bind(at(7, 7001), BindRule::ClanSocket)
        );
        // Two players behind the address in the same zone: ambiguous (K128).
        let same_zone = [
            (at(7, 7001), BindRule::ZoneAdmission),
            (at(8, 7001), BindRule::ZoneAdmission),
        ];
        assert_eq!(choose(&same_zone, &reg), Choice::Ambiguous(2));
        // In different zones, only the registered zone's player confirms.
        let other_zones = [
            (at(7, 7000), BindRule::ClanSocket),
            (at(8, 7001), BindRule::ZoneAdmission),
        ];
        assert_eq!(
            choose(&other_zones, &reg),
            Choice::Bind(at(8, 7001), BindRule::ZoneAdmission)
        );
        // Nobody confirms: the first candidate's mismatch.
        assert_eq!(
            choose(&[(at(7, 7000), BindRule::ZoneAdmission)], &reg),
            Choice::Mismatch(Mismatch::Zone)
        );
    }

    /// Phase 6 Task 5: from now on the clan is the real one, so it tells two players of one zone apart.
    #[test]
    fn two_players_of_one_address_in_other_clans_are_told_apart() {
        let at = |character: i64, clan_id: i64| {
            let who = ChatIdentity {
                character,
                clan_id,
                ..identity()
            };
            (who, BindRule::ClanSocket)
        };
        let reg = registration("12", "7001");
        assert_eq!(
            choose(&[at(7, -1), at(8, 12)], &reg),
            Choice::Bind(at(8, 12).0, BindRule::ClanSocket)
        );
        // `same_zone_and_clan_stays_unbound`.
        assert_eq!(choose(&[at(7, 12), at(8, 12)], &reg), Choice::Ambiguous(2));
    }

    /// Task 30 (Task 18 review M-2, N-2): a player transferring into the registered zone confirms
    /// it, so a housemate there is not bound; alone it makes the socket wait, never a mismatch.
    #[test]
    fn a_player_in_transfer_into_the_registered_zone_confirms_and_waits() {
        let at = |character: i64, zone: i32, transfer_to: Option<i32>| ChatIdentity {
            character,
            zone_number: zone,
            transfer_to,
            ..identity()
        };
        let reg = registration("-1", "2000");
        // Still admitted in Dorion, on its way to Lunaskar: waits, no mismatch.
        let moving = [(at(7, 7000, Some(2000)), BindRule::ZoneAdmission)];
        assert_eq!(choose(&moving, &reg), Choice::Transferring);
        // A housemate already plays in Lunaskar: ambiguous, the housemate is not bound.
        let with_housemate = [
            (at(7, 7000, Some(2000)), BindRule::ZoneAdmission),
            (at(8, 2000, None), BindRule::ZoneAdmission),
        ];
        assert_eq!(choose(&with_housemate, &reg), Choice::Ambiguous(2));
        // A transfer elsewhere: nobody confirms, and a socket in transfer is no violation.
        let elsewhere = [(at(7, 7000, Some(7001)), BindRule::ZoneAdmission)];
        assert_eq!(choose(&elsewhere, &reg), Choice::Transferring);
        // Vacuum guard: without the transfer the same registration is a zone mismatch.
        let settled = [(at(7, 7000, None), BindRule::ZoneAdmission)];
        assert_eq!(choose(&settled, &reg), Choice::Mismatch(Mismatch::Zone));
        // Once admitted in Lunaskar it binds.
        let arrived = [(at(7, 2000, None), BindRule::ZoneAdmission)];
        assert_eq!(
            choose(&arrived, &reg),
            Choice::Bind(at(7, 2000, None), BindRule::ZoneAdmission)
        );
    }

    #[test]
    fn the_handshake_debug_hides_the_secret_keys() {
        let handshake = ChatHandshake::new(
            SocketAddr::from(([127, 0, 0, 1], 5000)),
            Some("GUIDVALUE".to_owned()),
            None,
            Some("TKNVALUE".to_owned()),
        );
        let text = format!("{handshake:?}");
        assert!(
            !text.contains("GUIDVALUE") && !text.contains("TKNVALUE"),
            "{text}"
        );
        assert!(
            text.contains("<present>") && text.contains("<absent>"),
            "{text}"
        );
    }
}
