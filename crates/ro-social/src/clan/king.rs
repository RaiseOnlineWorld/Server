//! The kingdom window on the clan socket (Phase 7 Task 36): the client's `kingdom`, answered on `king-message`.
//!
//! **The shapes** are those the client's own window reads (`docs/phase-7/re-events.md`, "The kingdom window's own
//! code"); no official socket shows them. An answer repeats `action` and `self`, which choose the page that takes it. A
//! `message` that is not empty is shown as a popup, with `type`, whatever the action is.
//!
//! **Who asks** is the character of the socket ([`super::seat`]); before anything changes its session is asked again.
//! The rights are judged behind [`KingDesk`]: what the client believes to be does not count.
//!
//! **The kingdom** (WP-2.2, K412 (5)): `options` shows the treasury, the tax range and the send-gold limit (A9),
//! `buffs` the king's events; `manage` sets the tax, sends gold and starts an event. **Not served**, because nobody
//! knows what the official server does with them: the king's notices (refused with a line) and `logs` (shown empty).
//! **The note of a candidate** is kept
//! (K258 (1)): `join` brings the leader's, `applicant_note` the candidate's own; the server judges its length. **The
//! king's own note** (K325, K331) is written with the same `applicant_note` (guessed) and shown as `lunaskar_note` /
//! `protean_note` of `current`.
//!
//! **The catalog's records** (P9-495, `catalog/socketio/events.toml`): the request is read through the generated
//! `Kingdom`, and an answer goes out as `king_current`, `king_list` or `king_line`.

use futures::future::BoxFuture;
use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{KingCurrent, KingLine, KingList, Kingdom};
use serde_json::{Map, Value, json};
use socketioxide::extract::SocketRef;

use super::seat::ClanSeat;
use super::{DIRECTORY_TIMEOUT, SERVICE};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The event the client emits.
pub const REQUEST_EVENT: &str = "kingdom";
/// The event the server emits.
pub const REPLY_EVENT: &str = "king-message";
/// The longest name a request may carry; a character's is shorter.
const LONGEST_NAME: usize = 64;
/// The most bytes a note may carry here: 255 characters of four bytes each. The server counts the characters.
const LONGEST_NOTE_BYTES: usize = 1_020;
const NOT_SERVED: &str = "This is not available yet.";

/// What the window asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KingRequest {
    /// `current`.
    Current,
    /// `next`.
    Next,
    /// `applicant`.
    Applicants,
    /// `kingdoms`.
    Past,
    /// `titles`.
    Titles,
    /// `join`: name a candidate.
    Nominate {
        /// `member_id`.
        candidate: i64,
        /// `note`; empty = none.
        note: String,
    },
    /// `applicant_note`: a candidate writes its note.
    Note {
        /// `note`; empty takes it away.
        note: String,
    },
    /// `vote`.
    Vote {
        /// `member_id`.
        candidate: i64,
    },
    /// `manage` with `add_title`.
    GiveTitle {
        /// `id`.
        title: i32,
        /// `nick`.
        name: String,
    },
    /// `manage` with `remove_title`.
    TakeTitle {
        /// `id`.
        title: i32,
    },
    /// `options`: the treasury and the tax of the own kingdom (WP-2.2).
    Treasury,
    /// `buffs`: the king's events on offer and those that run.
    KingEvents,
    /// `manage` with `tax`: the king sets the tax.
    SetTax {
        /// `value`, percent.
        percent: u8,
    },
    /// `manage` with `send_gold`: the king sends gold of the treasury.
    SendGold {
        /// `nick`.
        name: String,
        /// `value`.
        gold: i64,
    },
    /// `manage` with `buff_active`: the king starts an event.
    StartEvent {
        /// `id`: the event.
        id: i16,
        /// `value`: the rate the slider chose.
        value: i32,
    },
    /// A list this server has nothing for: `logs`.
    Nothing,
    /// Something this server does not do.
    NotServed,
}

/// The `note` of a request: missing = empty; `None` = longer than any note.
fn note(request: &Kingdom) -> Option<String> {
    match &request.note {
        None => Some(String::new()),
        Some(text) if text.len() <= LONGEST_NOTE_BYTES => Some(text.clone()),
        Some(_) => None,
    }
}

/// The numbers of the client are text (`Conv_IntToString`).
fn number<T: std::str::FromStr>(value: Option<&StringOrNumber>) -> Option<T> {
    match value? {
        StringOrNumber::String(text) if text.bytes().all(|b| b.is_ascii_digit()) => {
            text.parse().ok()
        }
        StringOrNumber::String(_) => None,
        StringOrNumber::Number(number) => number.to_string().parse().ok(),
    }
}

impl KingRequest {
    /// Reads the payload of a `kingdom` event; `None` = it is none the client sends.
    pub fn read(payload: &Value) -> Option<Self> {
        let request = serde_json::from_value::<Kingdom>(payload.clone()).ok()?;
        let member = || number(request.member_id.as_ref());
        Some(match request.action.as_str() {
            "current" => Self::Current,
            "next" => Self::Next,
            "applicant" => Self::Applicants,
            "kingdoms" => Self::Past,
            "titles" => Self::Titles,
            "logs" => Self::Nothing,
            "buffs" => Self::KingEvents,
            "options" => Self::Treasury,
            "applicant_note" => Self::Note {
                note: note(&request)?,
            },
            "join" => Self::Nominate {
                candidate: member()?,
                note: note(&request)?,
            },
            "vote" => Self::Vote {
                candidate: member()?,
            },
            "manage" => match request.operation.as_deref()? {
                "add_title" => Self::GiveTitle {
                    title: number(request.id.as_ref())?,
                    name: request
                        .nick
                        .clone()
                        .filter(|name| name.len() <= LONGEST_NAME)?,
                },
                "remove_title" => Self::TakeTitle {
                    title: number(request.id.as_ref())?,
                },
                "tax" => Self::SetTax {
                    percent: number(request.value.as_ref())?,
                },
                "send_gold" => Self::SendGold {
                    name: request
                        .nick
                        .clone()
                        .filter(|name| name.len() <= LONGEST_NAME)?,
                    gold: number(request.value.as_ref())?,
                },
                "buff_active" => Self::StartEvent {
                    id: number(request.id.as_ref())?,
                    value: number(request.value.as_ref())?,
                },
                "notice" => Self::NotServed,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// Whether it changes something.
    const fn changes(&self) -> bool {
        matches!(
            self,
            Self::Nominate { .. }
                | Self::Note { .. }
                | Self::Vote { .. }
                | Self::GiveTitle { .. }
                | Self::TakeTitle { .. }
                | Self::SetTax { .. }
                | Self::SendGold { .. }
                | Self::StartEvent { .. }
        )
    }
}

/// The open election as the window shows it. The times are shown as they are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timetable {
    /// `status`: `created`, `join`, `vote`, `selected` or `complete`.
    pub status: &'static str,
    /// `created_at`.
    pub created_at: String,
    /// `join_at`: the nominations begin.
    pub join_at: String,
    /// `vote_at`: the votes begin.
    pub vote_at: String,
    /// `end_at`: the votes end.
    pub end_at: String,
    /// `selected_at`: the new king reigns.
    pub selected_at: String,
    /// `vote.level`.
    pub minimum_level: i32,
    /// `vote.bp`.
    pub minimum_battle_points: i64,
    /// `vote.lbp`: those of the month.
    pub minimum_season_points: i64,
    /// `vote.premium`, and the line beside it.
    pub premium: Option<String>,
}

/// A character in one of the lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingPerson {
    /// The character.
    pub character: i64,
    /// Its name.
    pub name: String,
    /// Its level.
    pub level: i32,
    /// `PlayerClass`.
    pub class: i32,
    /// The name of its clan; empty without one.
    pub clan: String,
    /// Its share of the votes.
    pub vote_percent: u8,
    /// Whether it plays.
    pub is_online: bool,
    /// Its note as a candidate.
    pub note: Option<String>,
}

/// A title and who holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingTitleRow {
    /// `id`.
    pub id: u8,
    /// `title`.
    pub name: String,
    /// The holder.
    pub holder: Option<KingPerson>,
}

/// The kings of both nations by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KingNames {
    /// `lunaskar`.
    pub lunaskar: Option<String>,
    /// `protean`.
    pub protean: Option<String>,
    /// `old_lunaskar`.
    pub old_lunaskar: Option<String>,
    /// `old_protean`.
    pub old_protean: Option<String>,
    /// `lunaskar_note`: the king's own note (K325, K331); empty without one.
    pub lunaskar_note: Option<String>,
    /// `protean_note`.
    pub protean_note: Option<String>,
}

/// A king of the past.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastReign {
    /// Of Protean, else of Lunaskar.
    pub is_protean: bool,
    /// The name.
    pub name: String,
    /// The end of the reign.
    pub until: String,
}

/// The treasury of the own kingdom (`options`; RE 7-29: `gold`, `tax`, `min_tax`, `max_tax`; A9: `send_gold_limit`;
/// where the window reads them in the answer is `guessed`: in `current`, as the other pages of one object).
/// `notice_limit` (A9; the most characters of a notice's text, RE 1444b32a6) is not sent while the king's notices are
/// not served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingTreasury {
    /// `gold`.
    pub gold: i64,
    /// `tax`.
    pub tax: u8,
    /// `min_tax`.
    pub minimum_tax: u8,
    /// `max_tax`.
    pub maximum_tax: u8,
    /// `send_gold_limit`: the most gold the king sends at once; the window bounds its field by it.
    pub send_gold_limit: i64,
}

/// A king's event of the `buffs` page (RE 7-29: `id`, `title`, `cost`, `duration`, `value_type`, `min_value`,
/// `max_value`, and for a running one `active` and `end_at`; the units of `duration` are `guessed`: minutes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingEventRow {
    /// `id`.
    pub id: i16,
    /// `title`, also `value_type`.
    pub title: String,
    /// `cost`.
    pub cost: i64,
    /// `duration`, minutes.
    pub minutes: i64,
    /// `min_value`.
    pub minimum: i32,
    /// `max_value`.
    pub maximum: i32,
    /// The running event: its rate and its end as the window shows times.
    pub running: Option<(i32, String)>,
}

/// What a request comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KingReply {
    /// The treasury.
    Treasury(KingTreasury),
    /// The king's events.
    Events(Vec<KingEventRow>),
    /// Who reigns.
    Current(KingNames),
    /// The open election; `None` = there is none.
    Next(Option<Box<Timetable>>),
    /// The candidates.
    Applicants(Vec<KingPerson>),
    /// The kings of the past.
    Past(Vec<PastReign>),
    /// The titles.
    Titles(Vec<KingTitleRow>),
    /// A line for the player.
    Line {
        /// Whether something was done.
        is_success: bool,
        /// The text.
        text: String,
    },
}

fn person(who: &KingPerson) -> Value {
    json!({
        "id": who.character,
        "name": who.name,
        "level": who.level,
        "class": who.class,
        "clan_name": who.clan,
        "note": who.note.as_deref().unwrap_or_default(),
        "vote_percent": who.vote_percent,
        "is_online": u8::from(who.is_online),
    })
}

/// One answer on [`REPLY_EVENT`] as the catalog's record of its kind (P9-495).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KingPayload {
    /// `king_current`.
    Current(KingCurrent),
    /// `king_list`.
    List(KingList),
    /// `king_line`.
    Line(KingLine),
}

impl KingPayload {
    /// The empty list of a page this server has nothing for.
    fn empty(action: &str, marker: &str) -> Self {
        Self::List(KingList::new(
            action.to_owned(),
            marker.to_owned(),
            Vec::new(),
        ))
    }

    /// Emits it to `socket`; the wire log knows the record by its type.
    fn emit(&self, tap: &SioTap, socket: &SocketRef) {
        match self {
            Self::Current(p) => sio::emit(tap, socket, SERVICE, KingCurrent::EVENT, p),
            Self::List(p) => sio::emit(tap, socket, SERVICE, KingList::EVENT, p),
            Self::Line(p) => sio::emit(tap, socket, SERVICE, KingLine::EVENT, p),
        }
    }

    fn to_json(&self) -> Value {
        let json = match self {
            Self::Current(p) => serde_json::to_value(p),
            Self::List(p) => serde_json::to_value(p),
            Self::Line(p) => serde_json::to_value(p),
        };
        json.unwrap_or_else(|error| {
            tracing::error!(%error, "kingdom payload not written");
            Value::Null
        })
    }
}

/// The keys of a page beside `action` and `self`.
enum Body {
    /// `current`, or nothing.
    Current(Option<Value>),
    /// `results`.
    Results(Vec<Value>),
    /// `type` and `message`.
    Line { kind: &'static str, text: String },
}

impl KingReply {
    /// The keys beside `action` and `self`.
    fn body(&self) -> Body {
        match self {
            Self::Current(names) => {
                let mut current = Map::new();
                // The window asks whether an object is there: a nation without a king has none.
                for (key, name) in [
                    ("lunaskar", &names.lunaskar),
                    ("protean", &names.protean),
                    ("old_lunaskar", &names.old_lunaskar),
                    ("old_protean", &names.old_protean),
                ] {
                    if let Some(name) = name {
                        current.insert(key.to_owned(), json!({ "name": name }));
                    }
                }
                for (key, note) in [
                    ("lunaskar_note", &names.lunaskar_note),
                    ("protean_note", &names.protean_note),
                ] {
                    current.insert(key.to_owned(), json!(note.as_deref().unwrap_or_default()));
                }
                Body::Current(Some(Value::Object(current)))
            }
            Self::Next(None) => Body::Current(None),
            Self::Next(Some(times)) => Body::Current(Some(json!({
                "status": times.status,
                "created_at": times.created_at,
                "join_at": times.join_at,
                "vote_at": times.vote_at,
                "end_at": times.end_at,
                "selected_at": times.selected_at,
                "vote": {
                    "level": times.minimum_level,
                    "bp": times.minimum_battle_points,
                    "lbp": times.minimum_season_points,
                    "premium": u8::from(times.premium.is_some()),
                    "premium_text": times.premium.as_deref().unwrap_or_default(),
                },
            }))),
            Self::Applicants(people) => Body::Results(people.iter().map(person).collect()),
            Self::Past(kings) => {
                let rows = kings.iter().map(|king| {
                    let nation = if king.is_protean {
                        "protean"
                    } else {
                        "lunaskar"
                    };
                    json!({ "end_at": king.until, nation: { "name": king.name } })
                });
                Body::Results(rows.collect())
            }
            Self::Titles(titles) => {
                let rows = titles.iter().map(|title| {
                    let holders: Vec<Value> = title
                        .holder
                        .iter()
                        .map(|holder| {
                            let mut row = person(holder);
                            if let Some(row) = row.as_object_mut() {
                                row.insert("title_id".to_owned(), json!(title.id));
                            }
                            row
                        })
                        .collect();
                    json!({
                        "id": title.id,
                        "title": title.name,
                        // The name of the icon (`guessed`).
                        "slug": title.name.to_lowercase().replace(' ', "-"),
                        "description": "",
                        "text": "",
                        "characters": holders,
                    })
                });
                Body::Results(rows.collect())
            }
            Self::Treasury(treasury) => Body::Current(Some(json!({
                "gold": treasury.gold,
                "tax": treasury.tax,
                "min_tax": treasury.minimum_tax,
                "max_tax": treasury.maximum_tax,
                "send_gold_limit": treasury.send_gold_limit,
            }))),
            Self::Events(rows) => {
                let rows = rows.iter().map(|row| {
                    let (active, value, end_at) = match &row.running {
                        Some((value, end)) => (1, *value, end.as_str()),
                        None => (0, 0, ""),
                    };
                    json!({
                        "id": row.id,
                        "title": row.title,
                        "value_type": row.title,
                        "cost": row.cost,
                        "duration": row.minutes,
                        "min_value": row.minimum,
                        "max_value": row.maximum,
                        "active": active,
                        "value": value,
                        "end_at": end_at,
                    })
                });
                Body::Results(rows.collect())
            }
            Self::Line { is_success, text } => Body::Line {
                kind: if *is_success { "success" } else { "error" },
                text: text.clone(),
            },
        }
    }

    /// The catalog's record that answers a request with this `action` and `self`.
    pub fn to_payload(&self, action: &str, marker: &str) -> KingPayload {
        let (action, marker) = (action.to_owned(), marker.to_owned());
        match self.body() {
            Body::Current(current) => {
                KingPayload::Current(KingCurrent::new(action, marker, current))
            }
            Body::Results(results) => KingPayload::List(KingList::new(action, marker, results)),
            Body::Line { kind, text } => {
                KingPayload::Line(KingLine::new(action, marker, kind.to_owned(), text))
            }
        }
    }

    /// The payload that answers a request with this `action` and `self`, as JSON.
    pub fn to_json(&self, action: &str, marker: &str) -> Value {
        self.to_payload(action, marker).to_json()
    }
}

/// Who knows the kings: the server. Everything is asked for the character of a verified socket.
pub trait KingDesk: Send + Sync + 'static {
    /// Carries out or answers a request. `None` = nobody answers now.
    fn king(&self, by: i64, ask: KingRequest) -> BoxFuture<'static, Option<KingReply>>;

    /// Whether `character` is the king of its nation, for its own window.
    fn is_king(&self, character: i64) -> BoxFuture<'static, bool>;
}

/// The markers the client sends (`self`); another one is answered as none, so no text of a client goes back to it.
const MARKERS: [&str; 12] = [
    "activite",
    "voting",
    "allvoting",
    "notice",
    "options",
    "true",
    "reflesh",
    "init",
    "titles",
    "add_title",
    "add_remove",
    "buffactive",
];

fn known<'a>(payload: &Value, key: &str, all: &[&'a str]) -> &'a str {
    let sent = payload.get(key).and_then(Value::as_str).unwrap_or_default();
    all.iter().copied().find(|one| *one == sent).unwrap_or("")
}

/// The actions of [`KingRequest::read`].
const ACTIONS: [&str; 12] = [
    "current",
    "next",
    "applicant",
    "kingdoms",
    "titles",
    "logs",
    "buffs",
    "options",
    "applicant_note",
    "join",
    "vote",
    "manage",
];

/// Carries out and answers one `kingdom` event of `seat`.
pub(super) async fn on_event(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, payload: Value) {
    let Some(ask) = KingRequest::read(&payload) else {
        SocialViolation::Malformed.record(SERVICE, &socket.id, "kingdom request");
        return;
    };
    let action = known(&payload, "action", &ACTIONS);
    let marker = known(&payload, "self", &MARKERS);
    sio::accepted(SERVICE, REQUEST_EVENT, &json!({ "action": action }));
    let send = |reply: &KingReply, action: &str| reply.to_payload(action, marker).emit(tap, socket);
    match ask {
        KingRequest::Nothing => {
            KingPayload::empty(action, marker).emit(tap, socket);
            return;
        }
        KingRequest::NotServed => {
            // The window reads the options by itself when it opens: no popup for that.
            if action != "options" {
                let line = KingReply::Line {
                    is_success: false,
                    text: NOT_SERVED.to_owned(),
                };
                send(&line, action);
            }
            return;
        }
        _ => {}
    }
    let by = if ask.changes() {
        seat.playing(socket).await
    } else {
        seat.character()
    };
    let (Some(by), Some(desk)) = (by, seat.kings()) else {
        return;
    };
    let with_times = ask == KingRequest::Current;
    let answer = if ask.changes() {
        desk.king(by, ask).await
    } else {
        in_time(desk.king(by, ask)).await
    };
    if let Some(answer) = answer {
        send(&answer, action);
    }
    if with_times && let Some(times) = in_time(desk.king(by, KingRequest::Next)).await {
        // Nothing in the client asks for the times: the window that opens gets them (`guessed`).
        send(&times, "next");
    }
}

async fn in_time(answer: BoxFuture<'static, Option<KingReply>>) -> Option<KingReply> {
    tokio::time::timeout(DIRECTORY_TIMEOUT, answer).await.ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_read_as_the_client_sends_them() {
        let read = |payload: Value| KingRequest::read(&payload);
        for (payload, ask) in [
            (
                json!({ "action": "current", "self": "activite" }),
                KingRequest::Current,
            ),
            (
                json!({ "action": "applicant", "self": "voting" }),
                KingRequest::Applicants,
            ),
            (
                json!({ "action": "join", "member_id": "17", "note": "x" }),
                KingRequest::Nominate {
                    candidate: 17,
                    note: "x".to_owned(),
                },
            ),
            (
                json!({ "action": "join", "member_id": "17" }),
                KingRequest::Nominate {
                    candidate: 17,
                    note: String::new(),
                },
            ),
            (
                json!({ "action": "applicant_note", "note": "Vote for me" }),
                KingRequest::Note {
                    note: "Vote for me".to_owned(),
                },
            ),
            (
                json!({ "action": "vote", "member_id": "17" }),
                KingRequest::Vote { candidate: 17 },
            ),
            (
                json!({ "action": "manage", "do": "add_title", "nick": "Bea", "id": "2" }),
                KingRequest::GiveTitle {
                    title: 2,
                    name: "Bea".to_owned(),
                },
            ),
            (
                json!({ "action": "manage", "do": "remove_title", "id": "2" }),
                KingRequest::TakeTitle { title: 2 },
            ),
            // WP-2.2 (K412 (5)): the kingdom's pages and the king's deeds.
            (
                json!({ "action": "options", "self": "options" }),
                KingRequest::Treasury,
            ),
            (
                json!({ "action": "buffs", "self": "init" }),
                KingRequest::KingEvents,
            ),
            (
                json!({ "action": "manage", "do": "tax", "value": "3" }),
                KingRequest::SetTax { percent: 3 },
            ),
            (
                json!({ "action": "manage", "do": "send_gold", "value": "9", "nick": "Bea" }),
                KingRequest::SendGold {
                    name: "Bea".to_owned(),
                    gold: 9,
                },
            ),
            (
                json!({ "action": "manage", "do": "buff_active", "id": "1", "value": "10" }),
                KingRequest::StartEvent { id: 1, value: 10 },
            ),
            (
                json!({ "action": "manage", "do": "notice" }),
                KingRequest::NotServed,
            ),
            (json!({ "action": "logs" }), KingRequest::Nothing),
        ] {
            assert_eq!(read(payload.clone()), Some(ask), "{payload}");
        }
        for wrong in [
            json!(null),
            json!({}),
            json!({ "action": "crown" }),
            json!({ "action": "vote" }),
            json!({ "action": "vote", "member_id": "-1" }),
            json!({ "action": "manage" }),
            json!({ "action": "manage", "do": "add_title", "id": "2" }),
            json!({ "action": "manage", "do": "send_gold", "value": "9" }),
            json!({ "action": "manage", "do": "tax", "value": "-1" }),
            json!({ "action": "manage", "do": "buff_active", "id": "1" }),
            json!({ "action": "manage", "do": "add_title", "id": "2", "nick": "x".repeat(65) }),
            json!({ "action": "join", "member_id": "17", "note": 5 }),
            json!({ "action": "applicant_note", "note": "x".repeat(LONGEST_NOTE_BYTES + 1) }),
        ] {
            assert_eq!(read(wrong.clone()), None, "{wrong}");
        }
    }

    /// WP-2.2: the treasury answers in `current` (guessed place) with the four numbers of RE 7-29 and A9's
    /// `send_gold_limit`; an event row names its offer and, when it runs, its rate and end.
    #[test]
    fn the_treasury_and_the_events_are_written_with_the_keys_the_window_reads() {
        let treasury = KingTreasury {
            gold: 2_000_000_000,
            tax: 3,
            minimum_tax: 0,
            maximum_tax: 3,
            send_gold_limit: 2_000_000_000,
        };
        assert_eq!(
            KingReply::Treasury(treasury).to_json("options", "options"),
            json!({ "action": "options", "self": "options", "current": {
                "gold": 2_000_000_000_i64, "tax": 3, "min_tax": 0, "max_tax": 3,
                "send_gold_limit": 2_000_000_000_i64,
            } })
        );
        let row = KingEventRow {
            id: 1,
            title: "XP BONUS".to_owned(),
            cost: 100_000_000,
            minutes: 180,
            minimum: 10,
            maximum: 50,
            running: Some((20, "2026-12-30T12:00:00+03:00".to_owned())),
        };
        let json = KingReply::Events(vec![row]).to_json("buffs", "init");
        assert_eq!(json["results"][0]["value_type"], "XP BONUS");
        assert_eq!(json["results"][0]["active"], 1);
        assert_eq!(json["results"][0]["end_at"], "2026-12-30T12:00:00+03:00");
        assert_eq!(json["results"][0]["duration"], 180);
    }

    #[test]
    fn reply_repeats_action_and_self() {
        let names = KingNames {
            protean: Some("Cem".to_owned()),
            ..KingNames::default()
        };
        assert_eq!(
            KingReply::Current(names).to_json("current", "activite"),
            json!({ "action": "current", "self": "activite", "current": {
                "protean": { "name": "Cem" }, "lunaskar_note": "", "protean_note": "",
            } })
        );
        // K325, K331: the king's own note.
        let names = KingNames {
            lunaskar: Some("Bea".to_owned()),
            lunaskar_note: Some("For the realm".to_owned()),
            ..KingNames::default()
        };
        assert_eq!(
            KingReply::Current(names).to_json("current", "activite"),
            json!({ "action": "current", "self": "activite", "current": {
                "lunaskar": { "name": "Bea" }, "lunaskar_note": "For the realm", "protean_note": "",
            } })
        );
        assert_eq!(
            KingReply::Next(None).to_json("next", ""),
            json!({ "action": "next", "self": "" }),
            "without `current` the window clears the times"
        );
        let holder = KingPerson {
            character: 17,
            name: "Bea".to_owned(),
            level: 80,
            class: 101,
            clan: "Wolves".to_owned(),
            vote_percent: 0,
            is_online: true,
            note: None,
        };
        let titles = KingReply::Titles(vec![KingTitleRow {
            id: 8,
            name: "Guard Captain".to_owned(),
            holder: Some(holder),
        }]);
        let row = &titles.to_json("titles", "titles")["results"][0];
        assert_eq!(
            (&row["id"], &row["slug"]),
            (&json!(8), &json!("guard-captain"))
        );
        assert_eq!(row["characters"][0]["title_id"], json!(8));
        assert_eq!(row["characters"][0]["is_online"], json!(1));
        assert_eq!(row["characters"][0]["note"], json!(""));
    }

    #[test]
    fn a_candidate_shows_its_note() {
        let candidate = KingPerson {
            character: 17,
            name: "Bea".to_owned(),
            level: 80,
            class: 101,
            clan: "Wolves".to_owned(),
            vote_percent: 40,
            is_online: false,
            note: Some("Vote for me".to_owned()),
        };
        let reply = KingReply::Applicants(vec![candidate]).to_json("applicant", "voting");
        assert_eq!(reply["results"][0]["note"], json!("Vote for me"));
    }
}
