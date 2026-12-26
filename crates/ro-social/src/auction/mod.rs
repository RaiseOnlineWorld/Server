//! The auction half of the chat+auction listener (routed here by the `Host` header, see [`crate::chat`]):
//! what the window of the marketplace lists (Phase 6 Task 17; `docs/phase-6/re-market.md`). It only reads.
//! Orders, purchases and gifts go over the zone connection.
//!
//! **Who may look.** `pazarItems` names a character and the session key of its login; the socket belongs to
//! that character once the directory says that the session plays it. Until then no list is sent: a request
//! that comes first waits (the client sends both at once), the last one only. The `hash` beside the key is
//! not judged, it is made of things the client knows anyway.
//!
//! **How much.** The window empties itself when it asks and shows a few hundred rows at the most, so an
//! answer holds [`wire::LINES_MAX`] lines, the newest sellers first; who wants something else searches. The
//! service hands out what was built when the market changed, not once per viewer.

mod wire;

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use ro_protocol::socketio::{PazarItems, PazarMessage, PazarMessageReply, PazarSearch, Service};
use serde_json::Value;
use socketioxide::extract::SocketRef;

pub use self::wire::{MarketGood, MarketList, MarketSeller};
use crate::actor::{ActorDirectory, SessionKey};
use crate::chat::limit::{ChatLimits, Limiter};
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

/// The fewest letters of a search; the client's window sends none with less.
const SEARCH_MIN: usize = 3;
/// The most letters of a search (ours); no item has such a long name.
const SEARCH_MAX: usize = 64;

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
#[derive(Debug)]
enum Holder {
    /// Nobody's yet, with the request that waits.
    Unknown(Option<Request>),
    /// Bound to its session (the character is in the log line of the binding; nothing reads it later).
    Known,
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
                    self.answer(tap, socket, request);
                }
            }
            PazarSearch::EVENT => {
                let message = sio::decode(tap, SERVICE, PazarSearch::EVENT, payload);
                match message.as_ref().map(searched) {
                    Some(Some(request)) => self.answer(tap, socket, request),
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
        let key = SessionKey::new(claim.session_key);
        let lookup = self.state.directory.session_character(&key);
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
            std::mem::replace(&mut *holder, Holder::Known)
        };
        // The end of the session closes it with the character's other sockets (Phase 8 Task 19).
        socket.join(crate::companions::room(character));
        tracing::debug!(service = SERVICE, sid = %socket.id, character_id = character, "bound");
        if let Holder::Unknown(Some(request)) = before {
            self.send(tap, socket, &request);
        }
    }

    fn answer(&self, tap: &SioTap, socket: &SocketRef, request: Request) {
        {
            let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
            if let Holder::Unknown(waiting) = &mut *holder {
                *waiting = Some(request);
                tracing::debug!(service = SERVICE, sid = %socket.id, "list asked before the session");
                return;
            }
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

    #[test]
    fn search_with_two_letters_is_refused() {
        let search = |text: &str, list: i32| {
            let payload = json!({"PazarType": list, "ItemName": text, "IsSearchFullName": false});
            searched(&serde_json::from_value(payload).unwrap())
        };
        assert_eq!(search("ab", 2), None);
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
