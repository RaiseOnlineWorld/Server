//! Support tickets (K301 (3), K308 (6); tables `game.support_ticket` and `game.support_ticket_message`,
//! `docs/data/tables/support_ticket.md`, `docs/phase-8/support-tickets.md`).
//!
//! A player opens a ticket in the game's web window and reads the answers there; a full GM lists, reads,
//! answers and closes them in the GM area of the web panel. Both sides are web requests, never the tick, so
//! they read and write here directly (K171: a ticket is rare and must be durable).
//!
//! **Rules held here**, in one transaction each, so that two requests at once cannot both pass a limit:
//! - a player writes only to its own account's tickets, at most [`OPEN_TICKETS_PER_ACCOUNT`] not closed and
//!   [`MESSAGES_PER_HOUR`] messages an hour (both guessed); a closed ticket takes no message;
//! - every GM action writes its line in the account's history (`game.account_event`, kind `GmCommand`) in
//!   the same transaction: no answer without its audit, no audit without its answer.
//!
//! The text of a ticket is personal data: [`TicketBody`] and [`TicketMessage`] never print it in `Debug`,
//! and no error carries it.

mod pg;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};

use crate::DbError;

pub use pg::PgSupportTickets;

/// The longest message, in characters (the table's `support_ticket_message_body_check`). Guessed.
pub const BODY_MAX_CHARS: usize = 2_000;

/// Tickets of one account that may be open or answered at once; one more is refused until one is closed.
/// Guessed.
pub const OPEN_TICKETS_PER_ACCOUNT: i64 = 3;

/// Messages a player may write in one hour, the first message of a ticket included. Guessed.
pub const MESSAGES_PER_HOUR: i64 = 10;

/// The newest tickets the player's list shows.
pub const OWN_TICKETS_SHOWN: i64 = 50;

/// Tickets on one page of the GM's list.
pub const GM_PAGE_ROWS: i64 = 50;

/// `support_ticket.category`: what the ticket is about. Our own list (guessed): the client's window is a
/// web page and names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i16)]
pub enum TicketCategory {
    /// The account: login, passwords, the protection password.
    Account = 1,
    /// Items, gold, the shop.
    Items = 2,
    /// A fault of the game.
    Bug = 3,
    /// A report about another player.
    Player = 4,
    /// Anything else.
    Other = 5,
}

impl TicketCategory {
    /// Every category, in the order the form shows them.
    pub const ALL: [Self; 5] = [
        Self::Account,
        Self::Items,
        Self::Bug,
        Self::Player,
        Self::Other,
    ];

    /// The stored number.
    pub const fn code(self) -> i16 {
        self as i16
    }

    /// The category with this number.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.code() == code)
    }
}

/// `support_ticket.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i16)]
pub enum TicketStatus {
    /// Waits for a GM: new, or the player wrote again.
    Open = 1,
    /// A GM answered; waits for the player.
    Answered = 2,
    /// Closed by the player or a GM; it takes no more messages.
    Closed = 3,
}

impl TicketStatus {
    /// Every state.
    pub const ALL: [Self; 3] = [Self::Open, Self::Answered, Self::Closed];

    /// The stored number.
    pub const fn code(self) -> i16 {
        self as i16
    }

    /// The state with this number.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.code() == code)
    }
}

/// A message's text as it is stored: line ends made `\n`, blanks around it removed, 1 to [`BODY_MAX_CHARS`]
/// characters, no control character but the line end and the tab. Its `Debug` shows the length only.
#[derive(Clone, PartialEq, Eq)]
pub struct TicketBody(String);

impl std::fmt::Debug for TicketBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TicketBody({} chars)", self.0.chars().count())
    }
}

impl TicketBody {
    /// The text of `typed`; `None` when it is empty, too long or holds a control character.
    pub fn new(typed: &str) -> Option<Self> {
        let text = typed.replace("\r\n", "\n").replace('\r', "\n");
        let text = text.trim();
        let chars = text.chars().count();
        let is_clean = text
            .chars()
            .all(|c| !c.is_control() || c == '\n' || c == '\t');
        ((1..=BODY_MAX_CHARS).contains(&chars) && is_clean).then(|| Self(text.to_owned()))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A ticket as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketSummary {
    /// `support_ticket_id`.
    pub id: i64,
    /// The account that opened it.
    pub account: AccountId,
    /// Its login name (for the GM).
    pub account_name: String,
    /// The character in the game when it was opened, and its name.
    pub character: Option<(CharacterId, String)>,
    /// What it is about.
    pub category: TicketCategory,
    /// Its state.
    pub status: TicketStatus,
    /// When it was opened.
    pub created_at: Timestamp,
    /// The last message or change.
    pub updated_at: Timestamp,
    /// When it was closed.
    pub closed_at: Option<Timestamp>,
    /// A GM answered or closed it and the player has not looked since.
    pub player_unread: bool,
    /// The player wrote and no GM has looked since.
    pub gm_unread: bool,
}

/// One message. Its `Debug` leaves the text out.
#[derive(Clone, PartialEq, Eq)]
pub struct TicketMessage {
    /// When.
    pub written_at: Timestamp,
    /// Written by a GM.
    pub from_gm: bool,
    /// The text.
    pub body: String,
}

impl std::fmt::Debug for TicketMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TicketMessage")
            .field("written_at", &self.written_at)
            .field("from_gm", &self.from_gm)
            .field("body_chars", &self.body.chars().count())
            .finish()
    }
}

/// A ticket with its messages, the oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketView {
    /// The ticket.
    pub summary: TicketSummary,
    /// Its messages.
    pub messages: Vec<TicketMessage>,
}

/// Why a ticket request changed nothing.
#[derive(Debug, thiserror::Error)]
pub enum TicketError {
    /// No such ticket, or one of another account.
    #[error("no such ticket")]
    NotFound,
    /// The account has [`OPEN_TICKETS_PER_ACCOUNT`] tickets that are not closed.
    #[error("too many open tickets")]
    TooManyOpen,
    /// The account wrote [`MESSAGES_PER_HOUR`] messages in the last hour.
    #[error("too many messages in an hour")]
    TooManyMessages,
    /// The ticket is closed.
    #[error("the ticket is closed")]
    Closed,
    /// The database.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for TicketError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// The limits of a player's write: `open` tickets not closed and `last_hour` messages written in the last
/// hour, before this one; `opens` when the write opens a ticket. One rule for every store.
///
/// # Errors
/// [`TicketError::TooManyOpen`], [`TicketError::TooManyMessages`].
pub fn check_limits(open: i64, last_hour: i64, opens: bool) -> Result<(), TicketError> {
    if opens && open >= OPEN_TICKETS_PER_ACCOUNT {
        return Err(TicketError::TooManyOpen);
    }
    if last_hour >= MESSAGES_PER_HOUR {
        return Err(TicketError::TooManyMessages);
    }
    Ok(())
}

/// The `detail` of a GM's history line: `support ticket 12 answered`.
pub fn audit_detail(ticket: i64, what: &str) -> String {
    format!("support ticket {ticket} {what}")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    #[test]
    fn a_body_is_trimmed_bounded_and_without_control_characters() {
        assert_eq!(
            TicketBody::new("  line one\r\nline two\r ")
                .unwrap()
                .as_str(),
            "line one\nline two"
        );
        assert_eq!(TicketBody::new(" \n\t "), None);
        assert_eq!(TicketBody::new("a\u{0}b"), None);
        assert_eq!(TicketBody::new("a\u{1b}[31m"), None);
        let longest = "ğ".repeat(BODY_MAX_CHARS);
        assert_eq!(
            TicketBody::new(&longest).unwrap().as_str().chars().count(),
            2_000
        );
        assert_eq!(TicketBody::new(&format!("{longest}x")), None);
        assert_eq!(TicketBody::new("tab\there").unwrap().as_str(), "tab\there");
    }

    #[test]
    fn the_text_never_reaches_a_debug_line() {
        let body = TicketBody::new("my private words here").unwrap();
        assert_eq!(format!("{body:?}"), "TicketBody(21 chars)");
        let message = TicketMessage {
            written_at: Timestamp::UNIX_EPOCH,
            from_gm: false,
            body: "my private words here".to_owned(),
        };
        assert!(!format!("{message:?}").contains("private words"));
    }

    #[test]
    fn the_limits_count_open_tickets_only_when_one_is_opened() {
        assert!(check_limits(2, 9, true).is_ok());
        assert!(matches!(
            check_limits(3, 0, true),
            Err(TicketError::TooManyOpen)
        ));
        assert!(check_limits(3, 0, false).is_ok());
        assert!(matches!(
            check_limits(0, 10, false),
            Err(TicketError::TooManyMessages)
        ));
    }

    #[test]
    fn the_codes_are_the_tables() {
        assert_eq!(
            TicketCategory::ALL.map(TicketCategory::code),
            [1, 2, 3, 4, 5]
        );
        assert_eq!(TicketStatus::ALL.map(TicketStatus::code), [1, 2, 3]);
        for category in TicketCategory::ALL {
            assert_eq!(TicketCategory::from_code(category.code()), Some(category));
        }
        assert_eq!(TicketCategory::from_code(6), None);
        assert_eq!(TicketStatus::from_code(0), None);
        assert_eq!(audit_detail(12, "answered"), "support ticket 12 answered");
    }
}
