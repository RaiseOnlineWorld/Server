//! The in-game ticket window on the clan socket (`clan-tickets`; K301 (3), P9-224; the keys from the client's
//! Blueprints, `docs/phase-8/re-clan-tickets.md`).
//!
//! The window (`TicketSystemGame_C`) lists the account's support tickets (`action` `list`, `self` `open`), reads
//! one (`detail`) and sends another message to one (`reply` with `content`). It cannot open a ticket: tickets are
//! opened in the web window beside the shop, and the GMs read and answer them in the content editor, which checks
//! a full GM at every request (K240 (5); `docs/phase-8/support-tickets.md`). Both windows show the same tickets.
//!
//! The answer is the clan socket's `message` with `event` `clan-tickets` and the request's `self`: `open` carries
//! the list (`clan_tickets_list`), `detail` the messages (`clan_tickets_detail`), `reply` the ticket, whose
//! messages the client then asks for again (`clan_tickets_reply`). The window has no text of its own for a
//! refusal; a refused request is told with the `notice-message` banner in our own text, as the item-recovery buy
//! (K329; guessed for the tickets, [`refusal_notice`]).
//!
//! The account is always the one of the socket's verified character, never a key of the client: a socket without
//! one is a violation. The tickets come from the server through [`TicketDesk`] (ro-social owns no game state,
//! R-ARCH-5); the requests of one socket are served one after the other. The text of a ticket is personal data:
//! no log line carries it, and [`TicketNote`]'s `Debug` leaves it out.

use std::sync::{Arc, OnceLock, PoisonError};
use std::time::Instant;

use futures::future::BoxFuture;
use ro_protocol::socketio::{
    ClanTickets, ClanTicketsDetail, ClanTicketsList, ClanTicketsReply, NoticeMessage,
};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;
use tokio::sync::Mutex;

use crate::actor::ClanCharacter;
use crate::chat::limit::{ChatLimits, Limiter};
use crate::chat::notice::POSITION_TOP;
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

const SERVICE: &str = "clan";

/// The `action` of the window's list request (`FuncBalanceEmit_ClanEmit`).
pub(crate) const LIST_ACTION: &str = "list";

/// The `self` of the list request: the client's handler of the list.
pub(crate) const LIST_ROUTE: &str = "open";

/// The `action` and `self` of the request for one ticket's messages (`FuncEmit_TicketDetail_0`).
pub(crate) const DETAIL_ACTION: &str = "detail";

/// The `action` and `self` of another message to a ticket (`FuncEmit_TicketDetail`).
pub(crate) const REPLY_ACTION: &str = "reply";

/// The `type` of a GM's message: the window puts it on the GM's side (`EqualEqual_StrStr(type, "admin")`).
pub(crate) const GM_MESSAGE_TYPE: &str = "admin";

/// The `type` of the player's message. Ours (guessed): the client only tells `admin` from any other text.
pub(crate) const PLAYER_MESSAGE_TYPE: &str = "user";

/// The `sender` of a GM's message. Ours (guessed): which GM answered is not stored, and a GM's name is not shown.
pub(crate) const GM_SENDER: &str = "GM";

/// The `notice-message` placement of a refusal's notice: the top banner, as the item-recovery buy's (K329;
/// guessed for the tickets).
pub(crate) const NOTICE_POSITION: i32 = POSITION_TOP;

/// A ticket as the window's list shows it. The texts are the server's (guessed wording, the client shows them
/// as they come).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketLine {
    /// The ticket's number (`id`): what a detail or a reply names.
    pub id: i64,
    /// Its state as text (`status`).
    pub status: String,
    /// What it is about, as text (`subject`).
    pub subject: String,
    /// When it was opened, as text (`created_at`).
    pub created_at: String,
}

/// One message of a ticket. Its `Debug` leaves the text out.
#[derive(Clone, PartialEq, Eq)]
pub struct TicketNote {
    /// Written by a GM.
    pub from_gm: bool,
    /// When, as text (`created_at`).
    pub written_at: String,
    /// The text (`message`).
    pub text: String,
}

impl std::fmt::Debug for TicketNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TicketNote")
            .field("from_gm", &self.from_gm)
            .field("written_at", &self.written_at)
            .field("text_chars", &self.text.chars().count())
            .finish()
    }
}

/// One ticket with its messages, the oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketThread {
    /// The ticket's number.
    pub id: i64,
    /// The name of the character that opened it, if the server knows it: the `sender` of the player's messages
    /// (the socket's own character's name otherwise).
    pub author: Option<String>,
    /// Its messages, the oldest first.
    pub notes: Vec<TicketNote>,
}

/// Why the server's desk refused a request. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketRefusal {
    /// No such ticket of the account (another account's among them).
    NotFound,
    /// The ticket is closed: it takes no more messages.
    Closed,
    /// The account wrote as many messages as it may in an hour.
    TooManyMessages,
    /// The text is empty, too long or holds a control character.
    BadText,
    /// The tickets could not be read or written now (the server logs why).
    Unavailable,
}

impl TicketRefusal {
    /// The log label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Closed => "closed",
            Self::TooManyMessages => "too_many_messages",
            Self::BadText => "bad_text",
            Self::Unavailable => "unavailable",
        }
    }
}

/// What the ticket window asks of the server (implemented by `ro_server::ticket_desk::SupportTicketDesk`). The
/// account is the one of the socket's verified character.
pub trait TicketDesk: Send + Sync + 'static {
    /// The account's tickets, the last changed first.
    fn list(&self, account: i64) -> BoxFuture<'_, Result<Vec<TicketLine>, TicketRefusal>>;

    /// One ticket of the account with its messages; its player has looked at it now.
    fn read(&self, account: i64, ticket: i64)
    -> BoxFuture<'_, Result<TicketThread, TicketRefusal>>;

    /// The player writes `text` to its account's ticket: answered once it is stored or refused.
    fn reply(
        &self,
        account: i64,
        ticket: i64,
        text: String,
    ) -> BoxFuture<'_, Result<(), TicketRefusal>>;
}

/// Where the server puts its [`TicketDesk`] (`SocialServer::open_tickets`); empty until then.
pub(crate) type TicketSlot = Arc<OnceLock<Arc<dyn TicketDesk>>>;

/// What a request asks, once judged.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    /// The account's tickets.
    List,
    /// The messages of a ticket.
    Detail(i64),
    /// Another message to a ticket.
    Reply {
        /// The ticket.
        id: i64,
        /// The text as the client sent it.
        text: String,
    },
}

impl std::fmt::Debug for Ask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::List => f.write_str("List"),
            Self::Detail(id) => f.debug_tuple("Detail").field(id).finish(),
            Self::Reply { id, text } => f
                .debug_struct("Reply")
                .field("id", id)
                .field("text_chars", &text.chars().count())
                .finish(),
        }
    }
}

/// Why a request of the window is not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The socket has no verified character.
    Unbound,
    /// An `action` and `self` the window is not known to send together.
    ActionUnresolved,
    /// A detail or reply without a ticket number above 0, or a reply without `content`.
    Malformed,
    /// The server has not opened the desk.
    Closed,
    /// The desk refused it.
    Desk(TicketRefusal),
}

impl Refusal {
    /// The log label.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::ActionUnresolved => "action_unresolved",
            Self::Malformed => "malformed",
            Self::Closed => "desk_closed",
            Self::Desk(refusal) => refusal.as_str(),
        }
    }
}

/// Whether `event` is this module's.
pub(crate) fn takes(event: &str) -> bool {
    event == ClanTickets::EVENT
}

/// What `request` from a socket verified for `bound` asks.
pub(crate) fn judge(request: &ClanTickets, bound: Option<&ClanCharacter>) -> Result<Ask, Refusal> {
    if bound.is_none() {
        return Err(Refusal::Unbound);
    }
    let ticket = request
        .id
        .map(|id| i64::from(id.get()))
        .filter(|id| *id > 0);
    match (request.action.as_str(), request.route.as_str()) {
        (LIST_ACTION, LIST_ROUTE) => Ok(Ask::List),
        (DETAIL_ACTION, DETAIL_ACTION) => ticket.map(Ask::Detail).ok_or(Refusal::Malformed),
        (REPLY_ACTION, REPLY_ACTION) => match (ticket, &request.content) {
            (Some(id), Some(text)) => Ok(Ask::Reply {
                id,
                text: text.clone(),
            }),
            _ => Err(Refusal::Malformed),
        },
        _ => Err(Refusal::ActionUnresolved),
    }
}

/// The `results` of the list: one object per ticket, in the desk's order.
pub(crate) fn list_results(lines: &[TicketLine]) -> Vec<Value> {
    lines
        .iter()
        .map(|line| {
            json!({
                "id": line.id,
                "status": line.status,
                "subject": line.subject,
                "created_at": line.created_at,
            })
        })
        .collect()
}

/// The `results` of a ticket's messages, the oldest first. The player's messages are signed with the ticket's
/// author, or with `own_name` (the socket's character) when the server does not know it.
pub(crate) fn detail_results(thread: &TicketThread, own_name: &str) -> Vec<Value> {
    let author = thread.author.as_deref().unwrap_or(own_name);
    thread
        .notes
        .iter()
        .map(|note| {
            let (kind, sender) = if note.from_gm {
                (GM_MESSAGE_TYPE, GM_SENDER)
            } else {
                (PLAYER_MESSAGE_TYPE, author)
            };
            json!({
                "type": kind,
                "created_at": note.written_at,
                "message": note.text,
                "sender": sender,
            })
        })
        .collect()
}

/// The text of the notice of a refusal the player should see (our own text, guessed; Turkish, then English,
/// K300 (1)). `None` for a request that is not the window's.
pub(crate) fn refusal_notice(refusal: Refusal) -> Option<&'static str> {
    let text = match refusal {
        Refusal::Unbound | Refusal::ActionUnresolved | Refusal::Malformed => return None,
        Refusal::Desk(TicketRefusal::NotFound) => {
            "Böyle bir destek talebi yok. / There is no such ticket."
        }
        Refusal::Desk(TicketRefusal::Closed) => {
            "Bu talep kapandı, lütfen yeni bir talep açın. / This ticket is closed, please open a new one."
        }
        Refusal::Desk(TicketRefusal::TooManyMessages) => {
            "Çok fazla mesaj yazdınız, lütfen daha sonra tekrar deneyin. / You have written too many messages, please try again later."
        }
        Refusal::Desk(TicketRefusal::BadText) => {
            "Mesaj boş, çok uzun ya da izin verilmeyen bir karakter içeriyor. / The message is empty, too long or holds a character that is not allowed."
        }
        Refusal::Closed | Refusal::Desk(TicketRefusal::Unavailable) => {
            "Destek talepleri şu anda okunamıyor, lütfen daha sonra tekrar deneyin. / The tickets cannot be read right now, please try again later."
        }
    };
    Some(text)
}

/// The requests of a socket (ours, `guessed`, P9-595): the clan requests' rate, 2 a second on average, bursts
/// of 12. Only the rate fields are used.
const RATE: ChatLimits = ChatLimits {
    messages_per_s: 2,
    burst: 12,
    max_text_chars: 0,
};

/// A clan socket's place at the ticket desk.
pub(crate) struct TicketSeat {
    /// The server's desk, once it opened it.
    desk: TicketSlot,
    /// The socket's requests are served one after the other: one database request at a time per socket.
    turn: Mutex<()>,
    /// The pace of the socket's requests (P9-595): each one reads the database.
    pace: std::sync::Mutex<Limiter>,
}

impl TicketSeat {
    /// The seat of a new socket at `desk`.
    pub(crate) fn new(desk: TicketSlot) -> Self {
        Self {
            desk,
            turn: Mutex::new(()),
            pace: std::sync::Mutex::new(Limiter::new(&RATE, Instant::now())),
        }
    }

    /// Whether the socket's next request comes within [`RATE`]; a flood is recorded (P9-595). Asked before
    /// anything else of the request, the session check too.
    pub(crate) fn in_time(&self, socket: &SocketRef) -> bool {
        let is_in_time = self
            .pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&RATE, Instant::now());
        if !is_in_time {
            SocialViolation::Flood.record(SERVICE, &socket.id, "ticket requests");
        }
        is_in_time
    }
}

/// Handles a `clan-tickets` request of `socket`, verified for `bound`, at `seat`.
pub(crate) async fn on_event(
    tap: &SioTap,
    socket: &SocketRef,
    payload: Value,
    bound: Option<&ClanCharacter>,
    seat: &TicketSeat,
) {
    let Some(request) = sio::decode::<ClanTickets>(tap, SERVICE, ClanTickets::EVENT, payload)
    else {
        return;
    };
    let (ask, character) = match (judge(&request, bound), bound) {
        (Ok(ask), Some(character)) => (ask, character),
        (judged, _) => {
            let refusal = judged.err().unwrap_or(Refusal::Unbound);
            if refusal == Refusal::Unbound {
                SocialViolation::Unbound.record(
                    SERVICE,
                    &socket.id,
                    "clan-tickets of a socket without a verified character",
                );
            }
            refused(socket, refusal);
            return;
        }
    };
    let Some(desk) = seat.desk.get() else {
        refuse(tap, socket, Refusal::Closed);
        return;
    };
    let desk: &dyn TicketDesk = &**desk;
    let account = character.user_id;
    let _turn = seat.turn.lock().await;
    match ask {
        Ask::List => match desk.list(account).await {
            Ok(lines) => {
                let reply = ClanTicketsList::new(list_results(&lines));
                sio::emit(tap, socket, SERVICE, ClanTicketsList::EVENT, &reply);
            }
            Err(refusal) => refuse(tap, socket, Refusal::Desk(refusal)),
        },
        Ask::Detail(id) => match desk.read(account, id).await {
            Ok(thread) => {
                let results = detail_results(&thread, &character.name);
                let reply = ClanTicketsDetail::new(thread.id, results);
                sio::emit(tap, socket, SERVICE, ClanTicketsDetail::EVENT, &reply);
            }
            Err(refusal) => refuse(tap, socket, Refusal::Desk(refusal)),
        },
        Ask::Reply { id, text } => match desk.reply(account, id, text).await {
            Ok(()) => {
                let reply = ClanTicketsReply::new(id);
                sio::emit(tap, socket, SERVICE, ClanTicketsReply::EVENT, &reply);
            }
            Err(refusal) => refuse(tap, socket, Refusal::Desk(refusal)),
        },
    }
}

/// Logs `refusal` and tells it with the `notice-message` banner, if the player should see it.
fn refuse(tap: &SioTap, socket: &SocketRef, refusal: Refusal) {
    refused(socket, refusal);
    if let Some(text) = refusal_notice(refusal) {
        let notice = NoticeMessage::new(text.to_owned(), NOTICE_POSITION);
        sio::emit(tap, socket, SERVICE, NoticeMessage::EVENT, &notice);
    }
}

/// Logs that a `clan-tickets` request of `socket` was not carried out (never its text).
fn refused(socket: &SocketRef, refusal: Refusal) {
    tracing::debug!(
        service = SERVICE,
        sid = %socket.id,
        event = ClanTickets::EVENT,
        refusal = refusal.as_str(),
        "ticket request refused"
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use ro_protocol::socketio::{
        ClanTickets, ClanTicketsDetail, ClanTicketsList, ClanTicketsReply,
    };
    use serde_json::json;

    use super::{
        Ask, NOTICE_POSITION, Refusal, TicketLine, TicketNote, TicketRefusal, TicketThread,
        detail_results, judge, list_results, refusal_notice, takes,
    };
    use crate::actor::ClanCharacter;

    fn tester() -> ClanCharacter {
        ClanCharacter {
            id: 4242,
            user_id: 77,
            name: "Tester".to_owned(),
            level: 12,
            loyalty: 345,
            loyalty_monthly: 6,
            clan_id: -1,
            nation: 1,
            class: 101,
            race: 1,
            awake_level: 0,
        }
    }

    fn request(value: serde_json::Value) -> Option<ClanTickets> {
        serde_json::from_value(value).ok()
    }

    #[test]
    fn the_three_requests_of_the_window_are_read() {
        let me = tester();
        let judge = |value| judge(&request(value).unwrap(), Some(&me));
        assert_eq!(
            judge(json!({"action": "list", "self": "open"})),
            Ok(Ask::List)
        );
        // The client writes the ticket with SetNumberField: an integer or a float with an integral value.
        assert_eq!(
            judge(json!({"id": 12, "action": "detail", "self": "detail"})),
            Ok(Ask::Detail(12))
        );
        assert_eq!(
            judge(json!({"id": 12.0, "action": "detail", "self": "detail"})),
            Ok(Ask::Detail(12))
        );
        assert_eq!(
            judge(json!({"id": 12, "action": "reply", "self": "reply", "content": "hello GM"})),
            Ok(Ask::Reply {
                id: 12,
                text: "hello GM".to_owned()
            })
        );
    }

    #[test]
    fn a_request_the_window_does_not_send_is_refused() {
        let me = tester();
        let judge = |value| judge(&request(value).unwrap(), Some(&me));
        for unknown in [
            json!({"action": "open", "self": "open"}),
            json!({"action": "list", "self": "detail"}),
            json!({"action": "detail", "self": "reply", "id": 3}),
            json!({"action": "create", "self": "create", "content": "x"}),
        ] {
            assert_eq!(judge(unknown), Err(Refusal::ActionUnresolved));
        }
        for broken in [
            json!({"action": "detail", "self": "detail"}),
            json!({"action": "detail", "self": "detail", "id": 0}),
            json!({"action": "detail", "self": "detail", "id": -4}),
            json!({"action": "reply", "self": "reply", "id": 12}),
            json!({"action": "reply", "self": "reply", "content": "x"}),
        ] {
            assert_eq!(judge(broken), Err(Refusal::Malformed));
        }
        assert_eq!(
            super::judge(
                &request(json!({"action": "list", "self": "open"})).unwrap(),
                None
            ),
            Err(Refusal::Unbound)
        );
        // Not decoded at all: not an object, a fractional or textual id, a missing key.
        assert!(request(json!(["list", "open"])).is_none());
        assert!(request(json!({"action": "detail", "self": "detail", "id": 1.5})).is_none());
        assert!(request(json!({"action": "detail", "self": "detail", "id": "12"})).is_none());
        assert!(request(json!({"action": "list"})).is_none());
        assert!(request(json!({"self": "open"})).is_none());
    }

    #[test]
    fn the_list_carries_the_keys_the_window_reads() {
        let lines = [
            TicketLine {
                id: 31,
                status: "Cevaplandı / Answered".to_owned(),
                subject: "Hata / Bug".to_owned(),
                created_at: "2026-12-25 18:04 UTC".to_owned(),
            },
            TicketLine {
                id: 7,
                status: "Kapandı / Closed".to_owned(),
                subject: "Hesap / Account".to_owned(),
                created_at: "2026-11-02 09:30 UTC".to_owned(),
            },
        ];
        let reply = ClanTicketsList::new(list_results(&lines));
        assert_eq!(
            serde_json::to_value(&reply).unwrap(),
            json!({
                "event": "clan-tickets",
                "self": "open",
                "results": [
                    {"id": 31, "status": "Cevaplandı / Answered", "subject": "Hata / Bug",
                     "created_at": "2026-12-25 18:04 UTC"},
                    {"id": 7, "status": "Kapandı / Closed", "subject": "Hesap / Account",
                     "created_at": "2026-11-02 09:30 UTC"},
                ],
            })
        );
        assert_eq!(ClanTicketsList::EVENT, "message");
        assert!(list_results(&[]).is_empty(), "vacuum guard: empty");
    }

    #[test]
    fn the_messages_put_a_gms_answer_on_the_admin_side() {
        let note = |from_gm: bool, text: &str| TicketNote {
            from_gm,
            written_at: "2026-12-25 18:04 UTC".to_owned(),
            text: text.to_owned(),
        };
        let thread = TicketThread {
            id: 31,
            author: Some("Opener".to_owned()),
            notes: vec![note(false, "my item is gone"), note(true, "we look at it")],
        };
        let reply = ClanTicketsDetail::new(thread.id, detail_results(&thread, "Tester"));
        assert_eq!(
            serde_json::to_value(&reply).unwrap(),
            json!({
                "event": "clan-tickets",
                "self": "detail",
                "id": 31,
                "results": [
                    {"type": "user", "created_at": "2026-12-25 18:04 UTC",
                     "message": "my item is gone", "sender": "Opener"},
                    {"type": "admin", "created_at": "2026-12-25 18:04 UTC",
                     "message": "we look at it", "sender": "GM"},
                ],
            })
        );
        // Without a known author the player's messages carry the socket's own character's name.
        let unknown = TicketThread {
            author: None,
            ..thread
        };
        assert_eq!(
            detail_results(&unknown, "Tester")[0]["sender"],
            json!("Tester")
        );
        assert_eq!(
            serde_json::to_value(ClanTicketsReply::new(31)).unwrap(),
            json!({"event": "clan-tickets", "self": "reply", "id": 31})
        );
    }

    #[test]
    fn a_tickets_text_never_reaches_a_debug_line() {
        let note = TicketNote {
            from_gm: false,
            written_at: "x".to_owned(),
            text: "my private words here".to_owned(),
        };
        assert!(!format!("{note:?}").contains("private words"));
        assert!(format!("{note:?}").contains("text_chars: 21"));
        let ask = Ask::Reply {
            id: 4,
            text: "my private words here".to_owned(),
        };
        assert_eq!(format!("{ask:?}"), "Reply { id: 4, text_chars: 21 }");
        let decoded = request(json!({"id": 4, "action": "reply", "self": "reply",
                                     "content": "my private words here"}))
        .unwrap();
        assert!(
            !format!("{decoded:?}").contains("private words"),
            "the catalog marks content sensitive"
        );
    }

    #[test]
    fn a_refusal_of_the_window_is_told_with_our_own_text() {
        let cases = [
            (
                Refusal::Desk(TicketRefusal::NotFound),
                "Böyle bir destek talebi yok. / There is no such ticket.",
            ),
            (
                Refusal::Desk(TicketRefusal::Closed),
                "Bu talep kapandı, lütfen yeni bir talep açın. / This ticket is closed, please open a new one.",
            ),
            (
                Refusal::Desk(TicketRefusal::TooManyMessages),
                "Çok fazla mesaj yazdınız, lütfen daha sonra tekrar deneyin. / You have written too many messages, please try again later.",
            ),
            (
                Refusal::Desk(TicketRefusal::BadText),
                "Mesaj boş, çok uzun ya da izin verilmeyen bir karakter içeriyor. / The message is empty, too long or holds a character that is not allowed.",
            ),
            (
                Refusal::Desk(TicketRefusal::Unavailable),
                "Destek talepleri şu anda okunamıyor, lütfen daha sonra tekrar deneyin. / The tickets cannot be read right now, please try again later.",
            ),
            (
                Refusal::Closed,
                "Destek talepleri şu anda okunamıyor, lütfen daha sonra tekrar deneyin. / The tickets cannot be read right now, please try again later.",
            ),
        ];
        assert_eq!(cases.len(), 6, "vacuum guard");
        for (refusal, text) in cases {
            assert_eq!(refusal_notice(refusal), Some(text), "{refusal:?}");
        }
        for refusal in [
            Refusal::Unbound,
            Refusal::ActionUnresolved,
            Refusal::Malformed,
        ] {
            assert_eq!(refusal_notice(refusal), None, "{refusal:?}");
        }
        assert_eq!(NOTICE_POSITION, 1, "the top banner");
        assert_eq!(
            Refusal::Desk(TicketRefusal::TooManyMessages).as_str(),
            "too_many_messages"
        );
    }

    #[test]
    fn the_window_event_is_this_modules() {
        assert!(takes("clan-tickets"));
        assert!(!takes("item-recovery"), "vacuum guard");
    }
}
