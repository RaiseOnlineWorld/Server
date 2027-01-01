//! The payloads of the lucky draw on the clan socket (Phase 7 Task 30b): the client's `lucky` and the
//! server's `lucky-message`; [`super::games`] serves them.
//!
//! **Sources.** The shapes, value types and orders are those of the recorded clan sockets of December 2026
//! (`docs/phase-7/re-daily.md`); `join` and `winners` come from the client's window code
//! (`docs/phase-7/re-events.md`, 7-38 and 7-39). What the record shows:
//! - every request number is text (`"id": "479"`), every number of a draw is a number, and every value of a
//!   prize is text (`"COUNT": "1"`);
//! - `id` and `active_lucky_id` name the running draw, `lucky_id` the kind of draw;
//! - the list of players holds at most [`LISTED_PLAYERS`], most tickets first.
//!
//! **Not sent**, because their meaning is not known (R-PROTO-1): `hash`, `note`, `data`, `winners` and
//! `kill_coin_schedule_id` of a draw (the last four were always null) and `created_at`; the whole `status`
//! message, of which only `lucky_status` 1 was seen.
//!
//! **The answers to `join` and `winners`** are what the client's code reads (`docs/phase-7/re-events.md`, "The
//! windows' own code"); no record shows them. An answer without a known `action` is shown as a popup from `type`
//! and `message`: that is the answer to a `join`. The winners are `winnersData`.
//!
//! **Not trusted** (R-PROTO-7): a request is read into [`LuckyRequest`]. The `items` of a `join` hold the one entry
//! option the player chose (RE E8, `docs/phase-11/re-p11-e8-luckydraw-join-items-chosen-only.md`):
//! `[{type, item_id, quantity}]`, all text; it is read into a [`JoinChoice`] and only names which of the draw's own
//! options pays: the server checks it against its table, never takes its numbers as a price.
//!
//! **The catalog's records** (P9-495, `catalog/socketio/events.toml`): the request is read through the generated
//! `Lucky`, and every answer goes out as its own generated record ([`LuckyPayload`]); the shapes inside a draw, a
//! player and a winner are the catalog's `json` keys, written by the types of this module.

use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{
    Lucky, LuckyDetail, LuckyJoinedList, LuckyJoinedNews, LuckyLine, LuckyList, LuckyParticipants,
    LuckyWinners,
};
use serde::{Serialize, Serializer};
use serde_json::Value;
use socketioxide::extract::SocketRef;

use super::SERVICE;
use crate::sio::{self, SioTap};

/// The event the client emits.
pub const REQUEST_EVENT: &str = "lucky";
/// The event the server emits.
pub const REPLY_EVENT: &str = "lucky-message";
/// The most players of `participants` and `lucky_joined`, as recorded.
pub const LISTED_PLAYERS: usize = 50;
/// The most digits of a number in a request (`i64::MAX` has 19).
const MAXIMUM_DIGITS: usize = 19;

/// What the client asks. A draw is named by the `id` of its [`DrawEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LuckyRequest {
    /// `list` with `status` `active`: the running draws.
    List,
    /// `detail`.
    Detail {
        /// The draw.
        id: i64,
    },
    /// `participants`.
    Participants {
        /// The draw.
        id: i64,
    },
    /// `winners`.
    Winners {
        /// The draw.
        id: i64,
    },
    /// `joined`: the draws the player is in.
    Joined,
    /// `join`: buy a ticket.
    Join {
        /// The draw.
        id: i64,
        /// The entry option the player chose; `None` = the join named none.
        choice: Option<JoinChoice>,
    },
}

/// The one entry option of a `join` (RE E8): `type`, `item_id` and `quantity` of the requirement the player chose,
/// as the details listed it ([`Requirement`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinChoice {
    /// `type`: `GOLD` or `ITEM`.
    pub kind: RequirementKind,
    /// `item_id`: the item, the Coin 900000000 for gold.
    pub item_id: i32,
    /// `quantity`: the gold or the pieces of one ticket, above 0.
    pub quantity: i64,
}

/// A number above 0 of a choice: text of digits, or a plain number.
fn choice_number(value: Option<&Value>) -> Option<i64> {
    let number = match value? {
        Value::String(text)
            if text.len() <= MAXIMUM_DIGITS && text.bytes().all(|b| b.is_ascii_digit()) =>
        {
            text.parse().ok()
        }
        Value::Number(number) => number.as_i64(),
        _ => None,
    };
    number.filter(|n| *n > 0)
}

/// Reads the `items` of a `join`: absent = no choice; exactly one well-formed element = the choice.
fn join_choice(items: Option<&Value>) -> Result<Option<JoinChoice>, LuckyRequestError> {
    let Some(items) = items else {
        return Ok(None);
    };
    let [element] = items.as_array().map(Vec::as_slice).unwrap_or_default() else {
        return Err(LuckyRequestError::BadChoice);
    };
    let kind = match element.get("type").and_then(Value::as_str) {
        Some("GOLD") => RequirementKind::Gold,
        Some("ITEM") => RequirementKind::Item,
        _ => return Err(LuckyRequestError::BadChoice),
    };
    let item_id = choice_number(element.get("item_id"))
        .and_then(|id| i32::try_from(id).ok())
        .ok_or(LuckyRequestError::BadChoice)?;
    let quantity = choice_number(element.get("quantity")).ok_or(LuckyRequestError::BadChoice)?;
    Ok(Some(JoinChoice {
        kind,
        item_id,
        quantity,
    }))
}

/// Why a request is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LuckyRequestError {
    /// No object, or no text `action`.
    #[error("no action")]
    NoAction,
    /// An action or a list status nobody knows.
    #[error("unknown action")]
    UnknownAction,
    /// No usable `id`.
    #[error("no draw number")]
    NoDraw,
    /// The `items` of a `join` are not one entry option of the form `{type, item_id, quantity}`.
    #[error("no entry option")]
    BadChoice,
}

/// A number above 0 as the client writes it: text of digits. The plain number is taken as well.
fn draw_number(id: Option<&StringOrNumber>) -> Result<i64, LuckyRequestError> {
    let number = match id {
        Some(StringOrNumber::String(text))
            if text.len() <= MAXIMUM_DIGITS && text.bytes().all(|b| b.is_ascii_digit()) =>
        {
            text.parse().ok()
        }
        Some(StringOrNumber::Number(number)) => Some(*number),
        _ => None,
    };
    number.filter(|n| *n > 0).ok_or(LuckyRequestError::NoDraw)
}

/// The actions that name a draw.
const DRAW_ACTIONS: [&str; 4] = ["detail", "participants", "winners", "join"];

impl LuckyRequest {
    /// The `action` of the request.
    pub const fn action(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Detail { .. } => "detail",
            Self::Participants { .. } => "participants",
            Self::Winners { .. } => "winners",
            Self::Joined => "joined",
            Self::Join { .. } => "join",
        }
    }

    /// Reads the payload of a `lucky` event.
    ///
    /// # Errors
    /// What is missing or unknown; nothing of the payload is repeated in the error.
    pub fn read(payload: &Value) -> Result<Self, LuckyRequestError> {
        let action = payload
            .get("action")
            .and_then(Value::as_str)
            .ok_or(LuckyRequestError::NoAction)?;
        // A key of the wrong type: the draw number, when the action names one; else the action is not served.
        let Ok(request) = serde_json::from_value::<Lucky>(payload.clone()) else {
            return Err(if DRAW_ACTIONS.contains(&action) {
                LuckyRequestError::NoDraw
            } else {
                LuckyRequestError::UnknownAction
            });
        };
        let id = request.id.as_ref();
        match request.action.as_str() {
            "list" if request.status.as_deref() == Some("active") => Ok(Self::List),
            "joined" => Ok(Self::Joined),
            "detail" => draw_number(id).map(|id| Self::Detail { id }),
            "participants" => draw_number(id).map(|id| Self::Participants { id }),
            "winners" => draw_number(id).map(|id| Self::Winners { id }),
            "join" => {
                let id = draw_number(id)?;
                let choice = join_choice(request.items.as_ref())?;
                Ok(Self::Join { id, choice })
            }
            _ => Err(LuckyRequestError::UnknownAction),
        }
    }
}

/// The kind of a requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RequirementKind {
    /// Gold; the item is the Coin 900000000.
    Gold,
    /// An item.
    Item,
}

/// One part of the price of a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Requirement {
    /// `type`.
    #[serde(rename = "type")]
    pub kind: RequirementKind,
    /// `item_id`.
    pub item_id: i32,
    /// `quantity`: the gold or the pieces.
    pub quantity: i64,
}

/// One line of a prize. Every value goes out as text, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub struct PrizeItem {
    /// `ITEM_ID`.
    item_id: String,
    /// `COUNT`.
    count: String,
    /// `DURATION`.
    duration: String,
    /// `EXP`: the expiry of the item (guessed from its neighbours), `"0"` in every record.
    exp: String,
    /// `FLAG`: `ItemFlag`, `"0"` in every record.
    flag: String,
    /// `RENTAL`: the rental time, `"0"` in every record.
    rental: String,
}

impl PrizeItem {
    /// A line of `count` pieces without expiry, flag or rental time.
    pub fn new(item_id: i32, count: u32, duration: i32) -> Self {
        let zero = || "0".to_owned();
        Self {
            item_id: item_id.to_string(),
            count: count.to_string(),
            duration: duration.to_string(),
            exp: zero(),
            flag: zero(),
            rental: zero(),
        }
    }
}

/// One prize.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Prize {
    /// `reward`: its lines.
    pub reward: Vec<PrizeItem>,
}

/// A running draw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DrawEntry {
    /// `id`: the running draw.
    pub id: i64,
    /// `lucky_id`: the kind of draw.
    pub lucky_id: i32,
    /// `title`.
    pub title: String,
    /// `requirements`: the price of one ticket.
    pub requirements: Vec<Requirement>,
    /// `rewards`: the prizes in their order.
    pub rewards: Vec<Prize>,
    /// `current_joiner`: the players in the draw.
    pub current_joiner: u32,
    /// `min_joiner`: the fewest players.
    pub min_joiner: u32,
    /// `max_joiner`: the most players.
    pub max_joiner: u32,
    /// `max_unique_user`: the most tickets of one player (that it means this is guessed).
    pub max_unique_user: u32,
    /// `expiration`: the end of the sale, Unix seconds.
    pub expiration: i64,
    /// `remaining_time`: the seconds until then, never below 0.
    pub remaining_time: i64,
    status: &'static str,
    is_complete: u8,
}

/// What a [`DrawEntry`] is made of beside its times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawFacts {
    /// The running draw.
    pub id: i64,
    /// The kind of draw.
    pub lucky_id: i32,
    /// The name.
    pub title: String,
    /// The price of one ticket.
    pub requirements: Vec<Requirement>,
    /// The prizes in their order.
    pub rewards: Vec<Prize>,
    /// The players in the draw.
    pub players: u32,
    /// The fewest players.
    pub minimum_players: u32,
    /// The most players.
    pub maximum_players: u32,
    /// The most tickets of one player.
    pub maximum_tickets: u32,
}

impl DrawEntry {
    /// The entry of a draw that sells tickets until `ends_at`, seen at `now` (both Unix seconds). Only
    /// such draws are listed: no other `status` was recorded.
    pub fn active(facts: DrawFacts, ends_at: i64, now: i64) -> Self {
        Self {
            id: facts.id,
            lucky_id: facts.lucky_id,
            title: facts.title,
            requirements: facts.requirements,
            rewards: facts.rewards,
            current_joiner: facts.players,
            min_joiner: facts.minimum_players,
            max_joiner: facts.maximum_players,
            max_unique_user: facts.maximum_tickets,
            expiration: ends_at,
            remaining_time: ends_at.saturating_sub(now).max(0),
            status: "active",
            is_complete: 0,
        }
    }
}

/// A player of a draw. The window needs the character number; the account is never sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Participant {
    /// `name`.
    pub name: String,
    /// `character_id`.
    pub character_id: i64,
    /// `total`: the tickets.
    pub total: u32,
}

/// The players as the window shows them: most tickets first, [`LISTED_PLAYERS`] at most. Equal numbers
/// go by character number (guessed).
pub fn listed(mut players: Vec<Participant>) -> Vec<Participant> {
    players.sort_by_key(|p| (std::cmp::Reverse(p.total), p.character_id));
    players.truncate(LISTED_PLAYERS);
    players
}

/// A winner of a draw, as the result window reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WinnerEntry {
    /// `name`.
    pub name: String,
    /// `deposit`: the tickets the player had.
    pub deposit: u32,
    /// `rewards`: the lines of what it won, without the group around them that a draw has.
    pub rewards: Vec<PrizeItem>,
}

/// What the server sends on [`REPLY_EVENT`]; `action` names the kind. It is written as its catalog record
/// ([`Self::to_payload`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuckyReply {
    /// The running draws.
    List {
        /// The draws.
        results: Vec<DrawEntry>,
        /// Always [`REQUEST_EVENT`].
        event: &'static str,
    },
    /// One draw.
    Detail {
        /// The draw.
        results: Box<DrawEntry>,
        /// Every ticket of the draw.
        total_ticket: u64,
        /// Always [`REQUEST_EVENT`].
        event: &'static str,
    },
    /// The players of a draw ([`listed`]).
    Participants {
        /// The players.
        results: Vec<Participant>,
        /// Always [`REQUEST_EVENT`].
        event: &'static str,
    },
    /// The draws the player is in. Only the empty list was recorded; that a full one holds draws is
    /// guessed.
    Joined {
        /// The draws.
        results: Vec<DrawEntry>,
        /// Always [`REQUEST_EVENT`].
        event: &'static str,
    },
    /// The winners of a draw, prize 1 first.
    Winners {
        /// `winnersData`.
        winners: Vec<WinnerEntry>,
        /// Always [`REQUEST_EVENT`].
        event: &'static str,
    },
    /// Sent to everybody when a ticket was sold.
    LuckyJoined {
        /// The most players.
        max_joiner: u32,
        /// The running draw.
        active_lucky_id: i64,
        /// The players in it.
        current_joiner: u32,
        /// The players ([`listed`]).
        results: Vec<Participant>,
        /// Always [`REQUEST_EVENT`].
        event: &'static str,
    },
}

/// The JSON of a shape inside a record. The types of this module always write one; a failure is a bug, logged.
fn json_of<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or_else(|error| {
        tracing::error!(%error, "lucky draw payload not written");
        Value::Null
    })
}

fn json_list<T: Serialize>(values: &[T]) -> Vec<Value> {
    values.iter().map(json_of).collect()
}

/// A number of the window, as the catalog's record holds it.
fn wide(number: u32) -> i64 {
    i64::from(number)
}

/// One answer on [`REPLY_EVENT`] as the catalog's record of its kind (P9-495).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuckyPayload {
    /// `lucky_list`.
    List(LuckyList),
    /// `lucky_detail`.
    Detail(LuckyDetail),
    /// `lucky_participants`.
    Participants(LuckyParticipants),
    /// `lucky_joined_list`.
    Joined(LuckyJoinedList),
    /// `lucky_winners`.
    Winners(LuckyWinners),
    /// `lucky_joined_news`.
    News(LuckyJoinedNews),
    /// `lucky_line`.
    Line(LuckyLine),
}

impl LuckyPayload {
    /// A line the window shows as a popup.
    pub fn line(is_success: bool, text: &str) -> Self {
        let kind = if is_success { "success" } else { "error" };
        Self::Line(LuckyLine::new(kind.to_owned(), text.to_owned()))
    }

    /// Emits it to `socket`; the wire log knows the record by its type.
    pub(crate) fn emit(&self, tap: &SioTap, socket: &SocketRef) {
        match self {
            Self::List(p) => sio::emit(tap, socket, SERVICE, LuckyList::EVENT, p),
            Self::Detail(p) => sio::emit(tap, socket, SERVICE, LuckyDetail::EVENT, p),
            Self::Participants(p) => sio::emit(tap, socket, SERVICE, LuckyParticipants::EVENT, p),
            Self::Joined(p) => sio::emit(tap, socket, SERVICE, LuckyJoinedList::EVENT, p),
            Self::Winners(p) => sio::emit(tap, socket, SERVICE, LuckyWinners::EVENT, p),
            Self::News(p) => sio::emit(tap, socket, SERVICE, LuckyJoinedNews::EVENT, p),
            Self::Line(p) => sio::emit(tap, socket, SERVICE, LuckyLine::EVENT, p),
        }
    }
}

impl Serialize for LuckyPayload {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::List(p) => p.serialize(s),
            Self::Detail(p) => p.serialize(s),
            Self::Participants(p) => p.serialize(s),
            Self::Joined(p) => p.serialize(s),
            Self::Winners(p) => p.serialize(s),
            Self::News(p) => p.serialize(s),
            Self::Line(p) => p.serialize(s),
        }
    }
}

impl LuckyReply {
    /// The catalog's record of the answer.
    pub fn to_payload(&self) -> LuckyPayload {
        match self {
            Self::List { results, .. } => LuckyPayload::List(LuckyList::new(json_list(results))),
            Self::Detail {
                results,
                total_ticket,
                ..
            } => LuckyPayload::Detail(LuckyDetail::new(
                json_of(results.as_ref()),
                i64::try_from(*total_ticket).unwrap_or(i64::MAX),
            )),
            Self::Participants { results, .. } => {
                LuckyPayload::Participants(LuckyParticipants::new(json_list(results)))
            }
            Self::Joined { results, .. } => {
                LuckyPayload::Joined(LuckyJoinedList::new(json_list(results)))
            }
            Self::Winners { winners, .. } => {
                LuckyPayload::Winners(LuckyWinners::new(json_list(winners)))
            }
            Self::LuckyJoined {
                max_joiner,
                active_lucky_id,
                current_joiner,
                results,
                ..
            } => LuckyPayload::News(LuckyJoinedNews::new(
                wide(*max_joiner),
                *active_lucky_id,
                wide(*current_joiner),
                json_list(results),
            )),
        }
    }
}

/// Written as its catalog record, so every sender of a reply writes the catalog's keys.
impl Serialize for LuckyReply {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_payload().serialize(s)
    }
}

#[cfg(test)]
mod tests;
