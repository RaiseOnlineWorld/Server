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
//! **Not trusted** (R-PROTO-7): a request is read into [`LuckyRequest`]; the items a `join` lists are
//! dropped here, because the price comes from the server's table only.

use serde::Serialize;
use serde_json::Value;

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
    },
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
}

/// A number above 0 as the client writes it: text of digits. The plain number is taken as well.
fn draw_number(request: &Value) -> Result<i64, LuckyRequestError> {
    let number = match request.get("id") {
        Some(Value::String(text))
            if text.len() <= MAXIMUM_DIGITS && text.bytes().all(|b| b.is_ascii_digit()) =>
        {
            text.parse().ok()
        }
        Some(Value::Number(number)) => number.as_i64(),
        _ => None,
    };
    number.filter(|n| *n > 0).ok_or(LuckyRequestError::NoDraw)
}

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
        match action {
            "list" if payload.get("status").and_then(Value::as_str) == Some("active") => {
                Ok(Self::List)
            }
            "joined" => Ok(Self::Joined),
            "detail" => draw_number(payload).map(|id| Self::Detail { id }),
            "participants" => draw_number(payload).map(|id| Self::Participants { id }),
            "winners" => draw_number(payload).map(|id| Self::Winners { id }),
            "join" => draw_number(payload).map(|id| Self::Join { id }),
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

/// What the server sends on [`REPLY_EVENT`]; `action` names the kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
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
        #[serde(rename = "winnersData")]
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

#[cfg(test)]
mod tests;
