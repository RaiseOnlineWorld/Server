//! The auction half of the chat+auction listener (routed here by the `Host` header, or by the first event when
//! the `Host` names neither service, see [`crate::chat`]):
//! what the window of the marketplace lists (Phase 6 Task 17; `docs/phase-6/re-market.md`). It only reads.
//! Orders, purchases and gifts go over the zone connection.
//!
//! **Who may look.** `pazarItems` names a character and the session key of its login; the socket belongs to
//! that character once the directory says that the session plays it. Until then no list is sent: a request
//! that comes first waits (the client sends both at once), the last one only. The `hash` beside the key must be
//! the client's own ([`registration_hash`], P9-592): a claim whose hash differs binds nothing, before any lookup
//! (R-PROTO-7). It is made of a salt every client holds, so it proves a well-formed claim, not the session; the
//! session key decides. The salt is a secret setting, `RO_CHAT_SALT` ([`ChatSalt`], K417); without it the hash is
//! not looked at, as the secret of `/pre-login` without `RO_PRELOGIN_SALT`. The binding looks the session up with the
//! client's address (a GM's session answers only at its login's address, K309 (6)) and at most as often per
//! address as the clan socket allows (P9-594); each later request asks the session again, never the whole
//! character (P9-439, P9-594).
//!
//! **How much.** The window empties itself when it asks and shows a few hundred rows at the most, so an
//! answer holds [`wire::LINES_MAX`] lines, the newest sellers first; who wants something else searches. The
//! service hands out what was built when the market changed, not once per viewer.

mod wire;

use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use std::fmt;
use std::fmt::Write as _;

use md5::{Digest, Md5};
use ro_protocol::socketio::{PazarItems, PazarMessage, PazarMessageReply, PazarSearch, Service};
use ro_util::source_limit::SourceRate;
use ro_util::source_places::SOURCE_REFUSED_TOTAL;
use serde_json::Value;
use socketioxide::extract::SocketRef;

pub use self::wire::{MarketGood, MarketList, MarketSeller};
use crate::actor::{ActorDirectory, SessionKey};
use crate::chat::limit::{ChatLimits, Limiter};
use crate::listener::PeerAddr;
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The service name of auction log lines.
pub(crate) const SERVICE: &str = "auction";

/// How long the directory may take to resolve a session (ours).
const DIRECTORY_TIMEOUT: Duration = Duration::from_secs(5);

/// The requests of a socket (ours, `guessed`): 2 a second on average, bursts of 12. Only the rate fields are
/// used.
const RATE: ChatLimits = ChatLimits {
    messages_per_s: 2,
    burst: 12,
    max_text_chars: 0,
};

/// The fewest letters of a search: 3, as the client's window says ("Item Name (min. 3 char.)") and patch notes 9.5.0;
/// the user kept it over the 4 of the guide F 20464 (K413 (2)).
const SEARCH_MIN: usize = 3;
/// The most letters of a search (ours); no item has such a long name.
const SEARCH_MAX: usize = 64;

/// The salt every client holds for the hashes of its chat and auction sockets (P9-592), a secret setting of the
/// operator, `RO_CHAT_SALT` (K417): its value stands in no code, catalog, document, test or log (R-SEC-1). `Debug`
/// never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct ChatSalt(String);

impl ChatSalt {
    /// The salt `salt`; `None` for an empty one, which is an unset setting.
    pub fn new(salt: &str) -> Option<Self> {
        (!salt.is_empty()).then(|| Self(salt.to_owned()))
    }
}

impl fmt::Debug for ChatSalt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChatSalt(<redacted>)")
    }
}

/// The registration hash the client sends in `pazarItems` for `character` and `session_key`: the MD5 of the client
/// salt, the character id as a decimal number and the session key, joined in that order, as 32 lower-case
/// hexadecimal digits (catalog `socketio/events.toml` `pazar_items.hash`; `docs/phase-9/re-p9-592-chat-socket-identity-token.md`).
pub fn registration_hash(salt: &ChatSalt, character: i64, session_key: &str) -> String {
    let input = format!("{}{character}{session_key}", salt.0);
    let mut hash = String::with_capacity(32);
    for byte in Md5::digest(input.as_bytes()) {
        // Writing into a String cannot fail.
        let _ = write!(hash, "{byte:02x}");
    }
    hash
}

/// Whether the claim's hash is the one its character id and session key make under `salt` (either case of the
/// digits). Without a salt the hash is not looked at (K417): the session key decides alone, as it does anyway.
fn hash_fits(salt: Option<&ChatSalt>, claim: &PazarItems) -> bool {
    let Some(salt) = salt else {
        return true;
    };
    claim.character_id.as_i64().is_some_and(|character| {
        registration_hash(salt, character, &claim.session_key).eq_ignore_ascii_case(&claim.hash)
    })
}

/// The market as its window reads it. The server implements it over the market's owner.
pub trait MarketService: Send + Sync + 'static {
    /// Who has something in `list` now, the newest first. Never waits.
    fn sellers(&self, list: MarketList) -> Arc<[Arc<MarketSeller>]>;

    /// The items nobody may order.
    fn not_ordered(&self) -> Arc<[i32]>;
}

/// The market, once the server has one: its owner may start after the sockets are bound. Until then nobody
/// sells anything.
#[derive(Clone, Default)]
pub struct MarketSlot(Arc<OnceLock<Arc<dyn MarketService>>>);

impl std::fmt::Debug for MarketSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MarketSlot").finish_non_exhaustive()
    }
}

impl MarketSlot {
    /// Lets `service` answer from now on. Only the first one counts.
    pub fn open(&self, service: Arc<dyn MarketService>) {
        if self.0.set(service).is_err() {
            tracing::error!(service = SERVICE, "a second market is ignored");
        }
    }

    fn sellers(&self, list: MarketList) -> Arc<[Arc<MarketSeller>]> {
        let service = self.0.get();
        service.map_or_else(|| Arc::from([]), |service| service.sellers(list))
    }

    /// The items nobody may order.
    pub(crate) fn not_ordered(&self) -> Arc<[i32]> {
        let service = self.0.get();
        service.map_or_else(|| Arc::from([]), |service| service.not_ordered())
    }
}

/// What the auction sockets share.
#[derive(Clone)]
pub(crate) struct AuctionState {
    /// The market.
    pub market: MarketSlot,
    /// Resolves the character of a socket.
    pub directory: Arc<dyn ActorDirectory>,
    /// The session lookups of the bindings of each client address (P9-594): anybody can invent a key, and the
    /// lookup goes through World's queue, which every login shares. Shared by every auction socket.
    pub lookups: Arc<Mutex<SourceRate>>,
    /// The salt of the registration hash (`RO_CHAT_SALT`, K417); `None`: the hash is not looked at.
    pub salt: Option<ChatSalt>,
}

impl AuctionState {
    /// Whether the client at `peer` may have one more session looked up now.
    fn may_look_up(&self, peer: Option<IpAddr>) -> bool {
        let Some(peer) = peer else {
            return true;
        };
        self.lookups
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .admit(peer, tokio::time::Instant::now().into_std())
    }
}

/// Whether `event` is one the marketplace's window sends on its socket. A socket whose `Host` names neither
/// service decides by its first event ([`crate::chat`]).
pub(crate) fn is_window_event(event: &str) -> bool {
    matches!(
        event,
        PazarItems::EVENT | PazarMessage::EVENT | PazarSearch::EVENT
    )
}

/// The address of the client of `socket`, when the listener knows it.
fn peer_of(socket: &SocketRef) -> Option<IpAddr> {
    let peer = socket.req_parts().extensions.get::<PeerAddr>().copied();
    peer.map(|PeerAddr(peer)| peer.ip())
}

/// What a window asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    /// A list, of one character's things alone with a number.
    List(MarketList, Option<i64>),
    /// A search.
    Search(MarketList, wire::Search),
}

impl Request {
    fn list(&self) -> MarketList {
        match self {
            Self::List(list, _) | Self::Search(list, _) => *list,
        }
    }
}

/// Whose socket it is.
enum Holder {
    /// Nobody's yet, with the request that waits.
    Unknown(Option<Request>),
    /// Bound to the session `key`, which played the character: every request asks again whether it still
    /// does (P9-439).
    Known(SessionKey, i64),
}

/// One auction socket.
pub(crate) struct AuctionSeat {
    state: AuctionState,
    holder: Mutex<Holder>,
    pace: Mutex<Limiter>,
}

impl AuctionSeat {
    /// The seat of a new socket.
    pub(crate) fn new(state: AuctionState) -> Self {
        Self {
            state,
            holder: Mutex::new(Holder::Unknown(None)),
            pace: Mutex::new(Limiter::new(&RATE, Instant::now())),
        }
    }

    /// Handles one auction event.
    pub(crate) async fn on_event(
        &self,
        tap: &SioTap,
        socket: &SocketRef,
        event: &str,
        payload: Value,
    ) {
        let is_in_time = self
            .pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&RATE, Instant::now());
        if !is_in_time {
            SocialViolation::Flood.record(SERVICE, &socket.id, "marketplace requests");
            return;
        }
        match event {
            PazarItems::EVENT => {
                // The shape names the session_key key, never its value (R-SEC-1).
                let shape = payload.clone();
                let claim = sio::decode::<PazarItems>(tap, SERVICE, PazarItems::EVENT, payload);
                if let Some(claim) = claim {
                    sio::accepted(SERVICE, PazarItems::EVENT, &shape);
                    self.bind(tap, socket, claim).await;
                }
            }
            PazarMessage::EVENT => {
                let message = sio::decode(tap, SERVICE, PazarMessage::EVENT, payload);
                if let Some(request) = message.as_ref().and_then(wanted) {
                    self.answer(tap, socket, request).await;
                }
            }
            PazarSearch::EVENT => {
                let message = sio::decode(tap, SERVICE, PazarSearch::EVENT, payload);
                match message.as_ref().map(searched) {
                    Some(Some(request)) => self.answer(tap, socket, request).await,
                    // The window sends none like it.
                    Some(None) => {
                        SocialViolation::Malformed.record(SERVICE, &socket.id, "search");
                    }
                    None => {}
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

    /// The socket belongs to the character of `claim`, if its session plays it; then the request that waited
    /// is answered.
    async fn bind(&self, tap: &SioTap, socket: &SocketRef, claim: PazarItems) {
        if !hash_fits(self.state.salt.as_ref(), &claim) {
            SocialViolation::BindingMismatch.record(
                SERVICE,
                &socket.id,
                "the registration hash does not fit its character and session",
            );
            return;
        }
        let key = SessionKey::new(claim.session_key);
        let peer = peer_of(socket);
        if !self.state.may_look_up(peer) {
            metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => "auction_sessions").increment(1);
            tracing::debug!(
                service = SERVICE,
                sid = %socket.id,
                "too many session lookups of the address, not bound"
            );
            return;
        }
        // The session of a GM answers only at the address of the GM's login (K309 (6)), as on the clan socket.
        let lookup = match peer {
            Some(peer) => self.state.directory.session_character_from(&key, peer),
            None => self.state.directory.session_character(&key),
        };
        let found = tokio::time::timeout(DIRECTORY_TIMEOUT, lookup).await;
        let character = match found {
            Ok(Some(character)) => character.id,
            Ok(None) | Err(_) => {
                tracing::debug!(service = SERVICE, sid = %socket.id, "no such session");
                return;
            }
        };
        if claim.character_id.as_i64() != Some(character) {
            SocialViolation::BindingMismatch.record(
                SERVICE,
                &socket.id,
                "the session plays another character",
            );
            return;
        }
        let before = {
            let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *holder, Holder::Known(key, character))
        };
        // The end of the session closes it with the character's other sockets (Phase 8 Task 19).
        socket.join(crate::companions::room(character));
        tracing::debug!(service = SERVICE, sid = %socket.id, character_id = character, "bound");
        if let Holder::Unknown(Some(request)) = before {
            self.send(tap, socket, &request);
        }
    }

    async fn answer(&self, tap: &SioTap, socket: &SocketRef, request: Request) {
        let bound = {
            let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
            match &mut *holder {
                Holder::Unknown(waiting) => {
                    *waiting = Some(request);
                    tracing::debug!(service = SERVICE, sid = %socket.id, "list asked before the session");
                    return;
                }
                Holder::Known(key, character) => (key.clone(), *character),
            }
        };
        // The session may have ended since the binding: then the socket is nobody's again (P9-439). Only the
        // session is asked, not the whole character (P9-594).
        let (key, character) = bound;
        let lookup = self.state.directory.session_plays(&key, peer_of(socket));
        let found = tokio::time::timeout(DIRECTORY_TIMEOUT, lookup).await;
        let still = matches!(found, Ok(Some(now)) if now == character);
        if !still {
            let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
            *holder = Holder::Unknown(None);
            tracing::debug!(service = SERVICE, sid = %socket.id, "session ended, the socket is unbound");
            return;
        }
        self.send(tap, socket, &request);
    }

    fn send(&self, tap: &SioTap, socket: &SocketRef, request: &Request) {
        let list = request.list();
        let sellers = self.state.market.sellers(list);
        let entries = match request {
            Request::List(_, owner) => wire::list(&sellers, *owner),
            Request::Search(_, search) => wire::search(&sellers, search),
        };
        let reply = PazarMessageReply::new(entries, list.number());
        sio::emit(tap, socket, SERVICE, PazarMessageReply::EVENT, &reply);
    }
}

/// The list `message` asks for; `None` for the word that the window closes, and for what is none.
fn wanted(message: &PazarMessage) -> Option<Request> {
    if message.message_type != PazarMessage::MESSAGE_TYPE_OPEN {
        return None;
    }
    let list = MarketList::of(message.pazar_type?)?;
    let clicked = message.right_clicked_player_id.as_ref();
    let owner = clicked.and_then(ro_protocol::sio::StringOrNumber::as_i64);
    Some(Request::List(list, owner.filter(|owner| *owner > 0)))
}

fn searched(message: &PazarSearch) -> Option<Request> {
    let list = MarketList::of(message.pazar_type)?;
    let text = message.item_name.trim();
    (SEARCH_MIN..=SEARCH_MAX)
        .contains(&text.chars().count())
        .then(|| Request::Search(list, wire::Search::new(text, message.is_search_full_name)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use serde_json::json;

    /// A made-up salt, not the client's (K417: the real one is `RO_CHAT_SALT` alone).
    const SALT: &str = "made-up-chat-salt";

    fn claim(hash: &str) -> PazarItems {
        serde_json::from_value(json!({
            "character_id": "170647",
            "session_key": "ABCDEF0123456789ABCD",
            "hash": hash,
        }))
        .unwrap()
    }

    /// P9-592: the recipe of the RE, salt + character id + session key, against an MD5 computed apart from it
    /// (of `made-up-chat-salt170647ABCDEF0123456789ABCD`).
    #[test]
    fn the_registration_hash_is_the_clients_recipe() {
        let salt = ChatSalt::new(SALT).unwrap();
        assert_eq!(
            registration_hash(&salt, 170_647, "ABCDEF0123456789ABCD"),
            "3c8b62d2a064c352b56055799090b761"
        );
        assert!(
            hash_fits(Some(&salt), &claim("3C8B62D2A064C352B56055799090B761")),
            "either case"
        );
        assert!(!hash_fits(Some(&salt), &claim("h")));
        assert!(!hash_fits(Some(&salt), &claim("")));
    }

    /// K417: without `RO_CHAT_SALT` the hash is not looked at, as the secret of `/pre-login` without its salt;
    /// the session key still decides.
    #[test]
    fn without_a_salt_the_hash_is_not_looked_at() {
        assert!(hash_fits(None, &claim("h")));
        assert!(hash_fits(None, &claim("")));
        // Vacuum guard: the same claims are refused once a salt is set.
        let salt = ChatSalt::new(SALT).unwrap();
        assert!(!hash_fits(Some(&salt), &claim("h")));
    }

    /// K417, R-SEC-1: an empty setting is no salt, and `Debug` never shows a set one.
    #[test]
    fn the_salt_is_never_shown_and_empty_is_unset() {
        assert_eq!(ChatSalt::new(""), None);
        let salt = ChatSalt::new(SALT).unwrap();
        let shown = format!("{salt:?} {:?}", Some(&salt));
        assert!(!shown.contains(SALT), "{shown}");
        assert!(shown.contains("redacted"), "vacuum guard: {shown}");
    }

    #[test]
    fn search_with_two_letters_is_refused_and_three_are_enough() {
        let search = |text: &str, list: i32| {
            let payload = json!({"PazarType": list, "ItemName": text, "IsSearchFullName": false});
            searched(&serde_json::from_value(payload).unwrap())
        };
        assert_eq!(search("ab", 2), None);
        // K413 (2): 3 letters, as the client's window says ("min. 3 char.").
        assert_eq!(
            search("abc", 2).map(|request| request.list()),
            Some(MarketList::Sales)
        );
        // The blanks around it are no letters.
        assert_eq!(search(" ab ", 2), None);
        assert_eq!(search("kılıç".repeat(20).as_str(), 2), None);
        assert_eq!(search("abc", 4), None);
        let request = search("Kılı", 3).unwrap();
        assert_eq!(request.list(), MarketList::BuyOrders);
    }

    #[test]
    fn a_window_asks_for_a_list() {
        let ask = |payload| wanted(&serde_json::from_value(payload).unwrap());
        assert_eq!(ask(json!({"MessageType": 0})), None);
        assert_eq!(ask(json!({"MessageType": 1})), None);
        assert_eq!(ask(json!({"MessageType": 1, "PazarType": 9})), None);
        let everybody = Some(Request::List(MarketList::Merchants, None));
        let all = json!({"MessageType": 1, "PazarType": 1, "ZoneId": 7000});
        assert_eq!(ask(all), everybody);
        for (clicked, owner) in [(json!(-1), None), (json!(0), None), (json!("77"), Some(77))] {
            let payload =
                json!({"MessageType": 1, "PazarType": 2, "RightClickedPlayerId": clicked});
            let expected = Request::List(MarketList::Sales, owner);
            assert_eq!(ask(payload), Some(expected));
        }
    }
}
