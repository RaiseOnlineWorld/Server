//! The friend list and the party board on the clan socket (Phase 6 Tasks 8 and 14; the client's side:
//! `docs/phase-6/re-friends.md`, `docs/phase-6/re-party.md`): the events `friends` and `party-seek`, their
//! answers, and what the server pushes. The rules are behind the [`CompanionDesk`], which the server
//! wiring implements over `ro-game` (R-ARCH-5).
//!
//! A socket speaks for the character its session was verified for ([`Seat`]); what a payload says about the
//! player itself is not passed on.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use futures::future::BoxFuture;
use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{
    FriendInvitation, FriendsChanged, FriendsInviteReply, FriendsListReply, FriendsRequest,
    PartySeek, PartySeekList, PartySeekReply, PartySeekState,
};
use serde_json::{Value, json};
use socketioxide::SocketIo;
use socketioxide::extract::SocketRef;

use crate::chat::limit::{ChatLimits, Limiter};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

const SERVICE: &str = "clan";

/// The requests of a socket about friends and the board (ours, guessed): 2 a second on average, bursts of
/// 8, as the window sends several at once when it opens. Only the rate fields are used.
const RATE: ChatLimits = ChatLimits {
    messages_per_s: 2,
    burst: 8,
    max_text_chars: 0,
};

/// What a player asks about its friends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FriendsAsk {
    /// The list.
    List,
    /// Ask the player of this name to be friends.
    Invite(String),
    /// Accept the invitation of this `hash`.
    Accept(String),
    /// Remove the entry with this `id`.
    Remove(i64),
}

/// A friend as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendEntry {
    /// The character. It is the `id` of the entry too: a friendship has no number of its own.
    pub character: i64,
    /// Its name.
    pub name: String,
    /// Its class (`EPlayerClass`).
    pub class: i32,
    /// Its level.
    pub level: i32,
    /// Whether it plays.
    pub is_online: bool,
    /// Since when, as ISO 8601 text.
    pub since: String,
}

/// The answer to a [`FriendsAsk`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FriendsAnswer {
    /// A line for the player.
    pub text: Option<String>,
    /// The list as it is now; `None` when it cannot be read.
    pub list: Option<Vec<FriendEntry>>,
}

/// What a player looks for on the board. A default filter shows everything.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoardFilter {
    /// The page, from 1.
    pub page: i64,
    /// Text to look for.
    pub search: String,
    /// The name of a zone, or "All".
    pub zone: String,
    /// Lowest level, 0 without a limit.
    pub min_level: i64,
    /// Highest level, 0 without a limit.
    pub max_level: i64,
}

/// An entry a player wants to make.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoardDraft {
    /// Its text.
    pub title: String,
    /// What the party is for (`EFindPartyType`).
    pub purpose: i64,
    /// The index of the class looked for, 0 for every class.
    pub class: i64,
    /// Lowest level, 0 without a limit.
    pub min_level: i64,
    /// Highest level, 0 without a limit.
    pub max_level: i64,
}

/// What a player asks about the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardAsk {
    /// A page.
    List(BoardFilter),
    /// Enter it.
    Enter(BoardDraft),
    /// Leave it.
    Leave,
    /// The own state.
    State,
}

/// An entry of the board as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardEntry {
    /// The player.
    pub character: i64,
    /// Its name.
    pub name: String,
    /// Its class (`EPlayerClass`).
    pub class: i32,
    /// Its level.
    pub level: i32,
    /// Its awakening level.
    pub awake_level: i32,
    /// Its nation (`Nation`).
    pub nation: i32,
    /// The zone it is in, as the wire numbers it.
    pub zone_id: i32,
    /// The name of that zone.
    pub zone: String,
    /// The text of the entry.
    pub title: String,
    /// Whether it leads a party and looks for members; otherwise it looks for a party.
    pub is_leader: bool,
    /// Its state on the board, as [`BoardAnswer::State`] tells the own one (`seek_open`): 1 it leads a party and
    /// looks for members, 2 it looks for a party. The window of the build of 2026-12-23 reads `seek_open` on every
    /// entry (`docs/phase-11/sweep-r1-r8-client-expected-shapes.md` R2); that the value is the entry's own state is
    /// `guessed` (the read does not say what the window does with it).
    pub seek_open: i32,
    /// What the party is for (`EFindPartyType`).
    pub purpose: i32,
    /// The index of the class looked for, 0 for every class.
    pub wanted_class: i32,
    /// Lowest level looked for.
    pub min_level: i32,
    /// Highest level looked for, 0 without a limit.
    pub max_level: i32,
    /// Members of its party and places in one.
    pub members: (i32, i32),
}

/// The answer to a [`BoardAsk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardAnswer {
    /// A page and how many there are.
    Page(Vec<BoardEntry>, i32),
    /// The entry stands.
    Entered,
    /// The entry is gone.
    Left,
    /// The own state (`seek_open`).
    State(i32),
    /// Not carried out, with the line for the player.
    Refused(String),
}

/// Who answers for the friends and the board. `by` is always the verified character of the socket.
pub trait CompanionDesk: Send + Sync + 'static {
    /// Carries out `ask` of `by`.
    fn friends(&self, by: i64, ask: FriendsAsk) -> BoxFuture<'static, FriendsAnswer>;

    /// Carries out `ask` of `by`.
    fn board(&self, by: i64, ask: BoardAsk) -> BoxFuture<'static, BoardAnswer>;
}

/// The desk, once the server has one: its services start after the sockets are bound. Until then the
/// requests have no answer.
#[derive(Clone, Default)]
pub(crate) struct DeskSlot(Arc<OnceLock<Arc<dyn CompanionDesk>>>);

/// The clan sockets as the friends reach them, and the place where the server puts its desk.
#[derive(Clone)]
pub struct CompanionSockets {
    io: SocketIo,
    slot: DeskSlot,
}

impl std::fmt::Debug for CompanionSockets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompanionSockets").finish_non_exhaustive()
    }
}

impl CompanionSockets {
    pub(crate) fn new(io: SocketIo, slot: DeskSlot) -> Self {
        Self { io, slot }
    }

    /// Lets `desk` answer the requests from now on. Only the first one counts.
    pub fn open(&self, desk: Arc<dyn CompanionDesk>) {
        if self.slot.0.set(desk).is_err() {
            tracing::error!(
                service = SERVICE,
                "a second desk for the friends is ignored"
            );
        }
    }

    /// Shows the player `to` that `name` asks to be friends; `false` when it has no clan socket. Never
    /// waits.
    pub fn invite(&self, to: i64, name: &str, hash: &str) -> bool {
        let message = FriendInvitation::new(name.to_owned(), hash.to_owned());
        let mut is_shown = false;
        for socket in self.of(to) {
            let event = FriendInvitation::EVENT;
            sio::emit(&SioTap::default(), &socket, SERVICE, event, &message);
            is_shown = true;
        }
        is_shown
    }

    /// Tells the player `to` that its friend list is another one now. Never waits.
    pub fn list_changed(&self, to: i64) {
        let message = FriendsChanged::new();
        for socket in self.of(to) {
            let event = FriendsChanged::EVENT;
            sio::emit(&SioTap::default(), &socket, SERVICE, event, &message);
        }
    }

    /// The connected sockets verified for `character`.
    fn of(&self, character: i64) -> Vec<SocketRef> {
        let mut sockets = self.io.within(room(character)).sockets();
        sockets.retain(|socket| socket.connected());
        sockets
    }
}

/// The room of the sockets verified for `character`.
pub(crate) fn room(character: i64) -> String {
    format!("character:{character}")
}

/// The room of every clan socket whose `handshake_login` verified it, whoever's: what is told to every player
/// goes there, never to a socket that proved no session (P9-500).
pub(crate) const VERIFIED_ROOM: &str = "verified";

/// What a clan socket is for this module: whose it is, and how fast it asks.
pub(crate) struct Seat {
    character: OnceLock<i64>,
    pace: Mutex<Limiter>,
    slot: DeskSlot,
}

impl Seat {
    /// The seat of a new socket, whose character is not known yet.
    pub(crate) fn new(slot: DeskSlot) -> Self {
        Self {
            character: OnceLock::new(),
            pace: Mutex::new(Limiter::new(&RATE, Instant::now())),
            slot,
        }
    }

    /// The socket belongs to `character` from now on: before the client hears of it, as it asks at once.
    pub(crate) fn verified(&self, socket: &SocketRef, character: i64) {
        if self.character.set(character).is_ok() {
            socket.join([room(character), VERIFIED_ROOM.to_owned()]);
        }
    }

    /// Tells the client its entry on the board, if it has one: `handshake_login` says that it has none.
    pub(crate) async fn tell_state(&self, tap: &SioTap, socket: &SocketRef) {
        let (Some(&character), Some(desk)) = (self.character.get(), self.slot.0.get()) else {
            return;
        };
        let answer = desk.board(character, BoardAsk::State).await;
        if matches!(answer, BoardAnswer::State(state) if state != 0) {
            answer_board(tap, socket, answer);
        }
    }

    /// Whether `event` is one of this module's.
    pub(crate) fn takes(event: &str) -> bool {
        event == FriendsRequest::EVENT || event == PartySeek::EVENT
    }

    /// Whether the socket's next request comes within [`RATE`]; a flood is recorded. Asked before anything else
    /// of the request, the clan socket's session check too (P9-603).
    pub(crate) fn in_time(&self, socket: &SocketRef) -> bool {
        let is_in_time = self
            .pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&RATE, Instant::now());
        if !is_in_time {
            SocialViolation::Flood.record(SERVICE, &socket.id, "friends and board requests");
        }
        is_in_time
    }

    /// Carries out the event and answers it, once [`Self::in_time`] let it in.
    pub(crate) async fn on_event(
        &self,
        tap: &SioTap,
        socket: &SocketRef,
        event: &str,
        payload: Value,
    ) {
        let (Some(&character), Some(desk)) = (self.character.get(), self.slot.0.get()) else {
            tracing::debug!(service = SERVICE, sid = %socket.id, "no verified character or no desk");
            return;
        };
        if event == FriendsRequest::EVENT {
            let request =
                sio::decode::<FriendsRequest>(tap, SERVICE, FriendsRequest::EVENT, payload);
            let Some(request) = request else { return };
            let action = request.action.clone();
            let Some(ask) = friends_ask(request) else {
                tracing::debug!(service = SERVICE, sid = %socket.id, "friends request not known");
                return;
            };
            let answer = desk.friends(character, ask).await;
            answer_friends(tap, socket, action, answer);
        } else {
            let request = sio::decode::<PartySeek>(tap, SERVICE, PartySeek::EVENT, payload);
            let Some(ask) = request.and_then(board_ask) else {
                tracing::debug!(service = SERVICE, sid = %socket.id, "board request not known");
                return;
            };
            let answer = desk.board(character, ask).await;
            answer_board(tap, socket, answer);
        }
    }
}

fn friends_ask(request: FriendsRequest) -> Option<FriendsAsk> {
    Some(match request.action.as_str() {
        "list" => FriendsAsk::List,
        "invite" => FriendsAsk::Invite(request.player_name?),
        "accept" => FriendsAsk::Accept(request.invitation?),
        "delete" => FriendsAsk::Remove(request.entry_id?.as_i64()?),
        _ => return None,
    })
}

/// A number the client wrote as text; 0 for an empty box or a word.
fn number(text: Option<&StringOrNumber>) -> i64 {
    text.and_then(StringOrNumber::as_i64).unwrap_or(0)
}

/// The one index in `jobs`: the client writes an array with one text.
fn class_index(jobs: Option<&Value>) -> i64 {
    let first = match jobs {
        Some(Value::Array(jobs)) => jobs.first(),
        other => other,
    };
    match first {
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        _ => 0,
    }
}

fn board_ask(request: PartySeek) -> Option<BoardAsk> {
    let (min_level, max_level) = (
        number(request.min_level.as_ref()),
        number(request.max_level.as_ref()),
    );
    Some(match request.action.as_str() {
        "list" => BoardAsk::List(BoardFilter {
            page: number(request.page.as_ref()),
            search: request.search.unwrap_or_default(),
            zone: request.zone.unwrap_or_default(),
            min_level,
            max_level,
        }),
        "new" => BoardAsk::Enter(BoardDraft {
            title: request.title.unwrap_or_default(),
            purpose: number(request.kind.as_ref()),
            class: class_index(request.jobs.as_ref()),
            min_level,
            max_level,
        }),
        "delete" => BoardAsk::Leave,
        "my_list" => BoardAsk::State,
        _ => return None,
    })
}

/// The text first: the client empties its list with every `friends` message, so the list comes last.
fn answer_friends(tap: &SioTap, socket: &SocketRef, action: String, answer: FriendsAnswer) {
    if let Some(text) = answer.text {
        let reply = FriendsInviteReply::new(action, text);
        sio::emit(tap, socket, SERVICE, FriendsInviteReply::EVENT, &reply);
    }
    if let Some(list) = answer.list {
        let reply = FriendsListReply::new(list.iter().map(friend_json).collect());
        sio::emit(tap, socket, SERVICE, FriendsListReply::EVENT, &reply);
    }
}

fn friend_json(friend: &FriendEntry) -> Value {
    json!({
        "id": friend.character,
        "target_character_id": friend.character,
        "name": friend.name,
        "class": friend.class,
        "level": friend.level,
        "is_online": i32::from(friend.is_online),
        "created_at": friend.since,
    })
}

fn answer_board(tap: &SioTap, socket: &SocketRef, answer: BoardAnswer) {
    let reply = match answer {
        BoardAnswer::Page(entries, pages) => {
            let page = PartySeekList::new(pages, entries.iter().map(entry_json).collect());
            sio::emit(tap, socket, SERVICE, PartySeekList::EVENT, &page);
            return;
        }
        BoardAnswer::State(seek_open) => {
            let state = PartySeekState::new(seek_open);
            sio::emit(tap, socket, SERVICE, PartySeekState::EVENT, &state);
            return;
        }
        BoardAnswer::Entered => done("new"),
        BoardAnswer::Left => done("delete"),
        BoardAnswer::Refused(text) => {
            PartySeekReply::new("refused".to_owned(), "error".to_owned(), text)
        }
    };
    sio::emit(tap, socket, SERVICE, PartySeekReply::EVENT, &reply);
}

/// The client acts on `action`; there is nothing to say with it.
fn done(action: &str) -> PartySeekReply {
    PartySeekReply::new(action.to_owned(), "success".to_owned(), String::new())
}

fn entry_json(entry: &BoardEntry) -> Value {
    let (members, places) = entry.members;
    json!({
        "character_id": entry.character,
        "character_name": entry.name,
        "title": entry.title,
        "role": i32::from(entry.is_leader),
        // The client reads the index as a number and as a text.
        "jobs": entry.wanted_class.to_string(),
        "type": entry.purpose,
        "min_level": entry.min_level,
        "max_level": entry.max_level,
        "level": entry.level,
        "awakelevel": entry.awake_level,
        "class": entry.class,
        "nation": entry.nation,
        "zone_id": entry.zone_id,
        "zone": entry.zone,
        "current": format!("{members}/{places}"),
        "seek_open": entry.seek_open,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    fn friends(payload: Value) -> Option<FriendsAsk> {
        friends_ask(serde_json::from_value(payload).unwrap())
    }

    fn board(payload: Value) -> Option<BoardAsk> {
        board_ask(serde_json::from_value(payload).unwrap())
    }

    #[test]
    fn the_friend_requests_of_the_client_are_read() {
        for (payload, expected) in [
            (json!({"action": "list"}), Some(FriendsAsk::List)),
            (
                json!({"action": "invite", "name": "Bea"}),
                Some(FriendsAsk::Invite("Bea".to_owned())),
            ),
            (
                json!({"action": "accept", "hash": "ab12"}),
                Some(FriendsAsk::Accept("ab12".to_owned())),
            ),
            (
                json!({"action": "delete", "id": "4711"}),
                Some(FriendsAsk::Remove(4711)),
            ),
            (json!({"action": "invite"}), None),
            (json!({"action": "delete", "id": "all"}), None),
            (json!({"action": "block", "name": "Bea"}), None),
        ] {
            assert_eq!(friends(payload.clone()), expected, "{payload}");
        }
    }

    /// The payload of `SekkingPartyEmit` with every key it writes.
    #[test]
    fn a_new_entry_is_read_without_what_the_client_says_of_itself() {
        let payload = json!({
            "action": "new", "zone_id": 7000.0, "zone": "Dorion", "jobs": ["3"],
            "title": "[Leader] farm", "type": "5", "min_level": "50", "max_level": "",
            "role": 1.0, "current": "8/8",
        });
        let expected = BoardDraft {
            title: "[Leader] farm".to_owned(),
            purpose: 5,
            class: 3,
            min_level: 50,
            max_level: 0,
        };
        assert_eq!(board(payload), Some(BoardAsk::Enter(expected)));
    }

    #[test]
    fn every_filter_comes_alone() {
        let filter = |payload| match board(payload) {
            Some(BoardAsk::List(filter)) => filter,
            other => unreachable!("not a list: {other:?}"),
        };
        let none = BoardFilter::default();
        assert_eq!(filter(json!({"action": "list"})), none);
        let page = BoardFilter {
            page: 2,
            ..none.clone()
        };
        assert_eq!(filter(json!({"action": "list", "page": "2"})), page);
        let zone = BoardFilter {
            zone: "All".to_owned(),
            ..none.clone()
        };
        assert_eq!(filter(json!({"action": "list", "zone": "All"})), zone);
        let levels = BoardFilter {
            min_level: 37,
            max_level: 55,
            ..none
        };
        let payload = json!({"action": "list", "min_level": "37", "max_level": "55"});
        assert_eq!(filter(payload), levels);
        assert_eq!(board(json!({"action": "delete"})), Some(BoardAsk::Leave));
        assert_eq!(board(json!({"action": "update", "id": "33"})), None);
    }
}
