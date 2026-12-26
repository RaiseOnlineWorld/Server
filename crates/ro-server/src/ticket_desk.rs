//! The server side of the in-game ticket window on the clan socket (`clan-tickets`; K301 (3), P9-224;
//! `docs/phase-8/re-clan-tickets.md`). It serves the same support tickets as the web window beside the shop and
//! the GMs' pages of the content editor (`docs/phase-8/support-tickets.md`), through the same store
//! ([`ro_login::support::TicketStore`] over the approved tables `game.support_ticket` and
//! `game.support_ticket_message`, K308 (6)). A request is rare and a message must be durable, so it reaches the
//! database directly when the window asks, never from the tick (K171).
//!
//! The rules are the store's: the socket's account only (another account's ticket is "no such ticket"), a closed
//! ticket takes no message, the hourly limit of messages. The window cannot open a ticket and has no GM side:
//! the GMs answer in the content editor, which checks a full GM at every request (K240 (5)).
//!
//! The texts the window shows are ours (guessed, `docs/phase-8/guessed-values.md`): a state, a subject (the
//! ticket's category) and a time, each in Turkish and English (K300 (1)), as the clan socket does not know the
//! player's language. The text of a message is never logged.

use std::sync::Arc;

use futures::future::BoxFuture;
use jiff::Timestamp;
use ro_db::support_ticket::{
    TicketBody, TicketCategory, TicketError, TicketStatus, TicketSummary, TicketView,
};
use ro_login::support::TicketStore;
use ro_social::{TicketDesk, TicketLine, TicketNote, TicketRefusal, TicketThread};
use ro_util::{AccountId, Clock};

/// The clan socket's ticket desk over the support ticket store.
pub struct SupportTicketDesk {
    store: Arc<dyn TicketStore>,
    clock: Arc<dyn Clock>,
}

impl SupportTicketDesk {
    /// The desk over `store`, stamping a message with the time of `clock`.
    pub fn new(store: Arc<dyn TicketStore>, clock: Arc<dyn Clock>) -> Self {
        Self { store, clock }
    }

    /// The time of a message written now; `None` if the clock is outside the range of a timestamp.
    fn now(&self) -> Option<Timestamp> {
        Timestamp::from_millisecond(self.clock.unix_millis()).ok()
    }
}

/// The `status` text of a ticket's state (ours, guessed; the web window's words).
pub fn status_text(status: TicketStatus) -> &'static str {
    match status {
        TicketStatus::Open => "GM bekleniyor / Waiting for a GM",
        TicketStatus::Answered => "Cevaplandı / Answered",
        TicketStatus::Closed => "Kapandı / Closed",
    }
}

/// The `subject` text of a ticket: its category (ours, guessed; the web window's words). A ticket has no subject
/// line of its own.
pub fn subject_text(category: TicketCategory) -> &'static str {
    match category {
        TicketCategory::Account => "Hesap / Account",
        TicketCategory::Items => "Eşya ve altın / Items and gold",
        TicketCategory::Bug => "Hata / Bug",
        TicketCategory::Player => "Oyuncu şikâyeti / Report a player",
        TicketCategory::Other => "Diğer / Other",
    }
}

/// The `created_at` text of a time (ours, guessed; the web window's form).
pub fn shown_time(at: Timestamp) -> String {
    format!("{} UTC", at.strftime("%Y-%m-%d %H:%M"))
}

/// A ticket as the window's list shows it.
fn line(summary: &TicketSummary) -> TicketLine {
    TicketLine {
        id: summary.id,
        status: status_text(summary.status).to_owned(),
        subject: subject_text(summary.category).to_owned(),
        created_at: shown_time(summary.created_at),
    }
}

/// A ticket with its messages as the window shows them; the player's messages are signed with the character
/// that opened the ticket.
fn thread(view: TicketView) -> TicketThread {
    TicketThread {
        id: view.summary.id,
        author: view.summary.character.map(|(_, name)| name),
        notes: view
            .messages
            .into_iter()
            .map(|message| TicketNote {
                from_gm: message.from_gm,
                written_at: shown_time(message.written_at),
                text: message.body,
            })
            .collect(),
    }
}

/// The window's refusal of a store's error; a database failure is logged (never a ticket's text: the store's
/// errors carry none).
fn refusal(error: &TicketError) -> TicketRefusal {
    match error {
        TicketError::NotFound => TicketRefusal::NotFound,
        TicketError::Closed => TicketRefusal::Closed,
        TicketError::TooManyMessages => TicketRefusal::TooManyMessages,
        // Only an open counts the open tickets; the window opens none.
        TicketError::TooManyOpen => TicketRefusal::Unavailable,
        TicketError::Db(_) => {
            tracing::warn!(error = %error, "support ticket request of the clan socket failed");
            TicketRefusal::Unavailable
        }
    }
}

impl TicketDesk for SupportTicketDesk {
    fn list(&self, account: i64) -> BoxFuture<'_, Result<Vec<TicketLine>, TicketRefusal>> {
        Box::pin(async move {
            match self.store.own(AccountId(account)).await {
                Ok(own) => Ok(own.iter().map(line).collect()),
                Err(error) => Err(refusal(&error)),
            }
        })
    }

    fn read(
        &self,
        account: i64,
        ticket: i64,
    ) -> BoxFuture<'_, Result<TicketThread, TicketRefusal>> {
        Box::pin(async move {
            match self.store.read_own(AccountId(account), ticket).await {
                Ok(view) => Ok(thread(view)),
                Err(error) => Err(refusal(&error)),
            }
        })
    }

    fn reply(
        &self,
        account: i64,
        ticket: i64,
        text: String,
    ) -> BoxFuture<'_, Result<(), TicketRefusal>> {
        Box::pin(async move {
            let Some(body) = TicketBody::new(&text) else {
                return Err(TicketRefusal::BadText);
            };
            let Some(at) = self.now() else {
                tracing::warn!("the clock is outside the timestamps, a ticket message is refused");
                return Err(TicketRefusal::Unavailable);
            };
            match self.store.reply(AccountId(account), ticket, body, at).await {
                Ok(()) => {
                    tracing::info!(
                        account_id = account,
                        ticket,
                        "support ticket answered by its player in the game's window"
                    );
                    Ok(())
                }
                Err(error) => Err(refusal(&error)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use std::sync::{Arc, Mutex};

    use jiff::Timestamp;
    use ro_db::DbError;
    use ro_db::support_ticket::{
        TicketBody, TicketCategory, TicketError, TicketMessage, TicketStatus, TicketSummary,
        TicketView,
    };
    use ro_login::support::{TicketFuture, TicketStore, TicketWriter};
    use ro_social::{TicketDesk, TicketLine, TicketNote, TicketRefusal, TicketThread};
    use ro_util::{AccountId, CharacterId, ManualClock};

    use super::{SupportTicketDesk, shown_time, status_text, subject_text};

    /// The clock: 2026-12-25 18:04:00 UTC.
    const NOW_MS: i64 = 1_798_221_840_000;
    const OWN: AccountId = AccountId(77);

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_millisecond(ms).unwrap()
    }

    fn summary(id: i64, status: TicketStatus, category: TicketCategory) -> TicketSummary {
        TicketSummary {
            id,
            account: OWN,
            account_name: "owner".to_owned(),
            character: Some((CharacterId(4242), "Opener".to_owned())),
            category,
            status,
            created_at: at(NOW_MS - 3_600_000),
            updated_at: at(NOW_MS),
            closed_at: None,
            player_unread: false,
            gm_unread: false,
        }
    }

    /// A store with fixed answers that notes every reply as (account, ticket, text, time).
    struct Store {
        own: Result<Vec<TicketSummary>, fn() -> TicketError>,
        view: Option<TicketView>,
        reply: Option<fn() -> TicketError>,
        replies: Mutex<Vec<(AccountId, i64, String, Timestamp)>>,
    }

    fn store() -> Store {
        Store {
            own: Ok(Vec::new()),
            view: None,
            reply: None,
            replies: Mutex::new(Vec::new()),
        }
    }

    fn not_here<'a, T: Send + 'a>() -> TicketFuture<'a, T> {
        Box::pin(async { Err(TicketError::NotFound) })
    }

    impl TicketStore for Store {
        fn open(
            &self,
            _: TicketWriter,
            _: TicketCategory,
            _: TicketBody,
            _: Timestamp,
        ) -> TicketFuture<'_, i64> {
            not_here()
        }

        fn own(&self, account: AccountId) -> TicketFuture<'_, Vec<TicketSummary>> {
            assert_eq!(account, OWN, "the socket's account");
            let answer = match &self.own {
                Ok(rows) => Ok(rows.clone()),
                Err(error) => Err(error()),
            };
            Box::pin(async move { answer })
        }

        fn read_own(&self, account: AccountId, ticket: i64) -> TicketFuture<'_, TicketView> {
            let answer = self
                .view
                .clone()
                .filter(|view| account == OWN && view.summary.id == ticket)
                .ok_or(TicketError::NotFound);
            Box::pin(async move { answer })
        }

        fn reply(
            &self,
            account: AccountId,
            ticket: i64,
            body: TicketBody,
            at: Timestamp,
        ) -> TicketFuture<'_, ()> {
            let answer = match self.reply {
                Some(error) => Err(error()),
                None => {
                    self.replies.lock().unwrap().push((
                        account,
                        ticket,
                        body.as_str().to_owned(),
                        at,
                    ));
                    Ok(())
                }
            };
            Box::pin(async move { answer })
        }

        fn close_own(&self, _: AccountId, _: i64, _: Timestamp) -> TicketFuture<'_, ()> {
            not_here()
        }

        fn gm_list(
            &self,
            _: Option<TicketStatus>,
            _: u16,
        ) -> TicketFuture<'_, (Vec<TicketSummary>, bool)> {
            not_here()
        }

        fn gm_read(&self, _: i64) -> TicketFuture<'_, TicketView> {
            not_here()
        }

        fn gm_answer(
            &self,
            _: AccountId,
            _: i64,
            _: TicketBody,
            _: Timestamp,
        ) -> TicketFuture<'_, ()> {
            not_here()
        }

        fn gm_close(&self, _: AccountId, _: i64, _: Timestamp) -> TicketFuture<'_, ()> {
            not_here()
        }
    }

    fn desk_over(store: Store) -> (SupportTicketDesk, Arc<Store>) {
        let store = Arc::new(store);
        let desk = SupportTicketDesk::new(store.clone(), Arc::new(ManualClock::new(NOW_MS)));
        (desk, store)
    }

    #[test]
    fn the_texts_of_the_window_are_the_web_windows_words_in_both_languages() {
        assert_eq!(
            TicketStatus::ALL.map(status_text),
            [
                "GM bekleniyor / Waiting for a GM",
                "Cevaplandı / Answered",
                "Kapandı / Closed"
            ]
        );
        assert_eq!(
            TicketCategory::ALL.map(subject_text),
            [
                "Hesap / Account",
                "Eşya ve altın / Items and gold",
                "Hata / Bug",
                "Oyuncu şikâyeti / Report a player",
                "Diğer / Other"
            ]
        );
        assert_eq!(shown_time(at(NOW_MS)), "2026-12-25 18:04 UTC");
    }

    #[tokio::test]
    async fn the_list_is_the_accounts_tickets_in_the_stores_order() {
        let (desk, _) = desk_over(Store {
            own: Ok(vec![
                summary(31, TicketStatus::Answered, TicketCategory::Bug),
                summary(7, TicketStatus::Closed, TicketCategory::Account),
            ]),
            ..store()
        });
        assert_eq!(
            desk.list(77).await,
            Ok(vec![
                TicketLine {
                    id: 31,
                    status: "Cevaplandı / Answered".to_owned(),
                    subject: "Hata / Bug".to_owned(),
                    created_at: "2026-12-25 17:04 UTC".to_owned(),
                },
                TicketLine {
                    id: 7,
                    status: "Kapandı / Closed".to_owned(),
                    subject: "Hesap / Account".to_owned(),
                    created_at: "2026-12-25 17:04 UTC".to_owned(),
                },
            ])
        );
        let (failing, _) = desk_over(Store {
            own: Err(|| TicketError::Db(DbError::StoredValue("test"))),
            ..store()
        });
        assert_eq!(failing.list(77).await, Err(TicketRefusal::Unavailable));
    }

    #[tokio::test]
    async fn a_ticket_is_read_with_its_author_and_the_gms_answers_marked() {
        let message = |from_gm: bool, body: &str| TicketMessage {
            written_at: at(NOW_MS),
            from_gm,
            body: body.to_owned(),
        };
        let (desk, _) = desk_over(Store {
            view: Some(TicketView {
                summary: summary(31, TicketStatus::Answered, TicketCategory::Bug),
                messages: vec![message(false, "my item is gone"), message(true, "we look")],
            }),
            ..store()
        });
        let note = |from_gm: bool, text: &str| TicketNote {
            from_gm,
            written_at: "2026-12-25 18:04 UTC".to_owned(),
            text: text.to_owned(),
        };
        assert_eq!(
            desk.read(77, 31).await,
            Ok(TicketThread {
                id: 31,
                author: Some("Opener".to_owned()),
                notes: vec![note(false, "my item is gone"), note(true, "we look")],
            })
        );
        // Another account's ticket, or none: no such ticket.
        assert_eq!(desk.read(88, 31).await, Err(TicketRefusal::NotFound));
        assert_eq!(desk.read(77, 32).await, Err(TicketRefusal::NotFound));
    }

    #[tokio::test]
    async fn a_reply_is_stored_for_the_account_at_the_clocks_time_with_its_text_cleaned() {
        let (desk, store) = desk_over(store());
        assert_eq!(
            desk.reply(77, 31, "  thanks\r\nagain ".to_owned()).await,
            Ok(())
        );
        assert_eq!(
            *store.replies.lock().unwrap(),
            [(OWN, 31, "thanks\nagain".to_owned(), at(NOW_MS))]
        );
        // A text the store would refuse never reaches it.
        let too_long = "x".repeat(2_001);
        for bad in ["", "   ", "a\u{0}b", too_long.as_str()] {
            assert_eq!(
                desk.reply(77, 31, bad.to_owned()).await,
                Err(TicketRefusal::BadText)
            );
        }
        assert_eq!(
            store.replies.lock().unwrap().len(),
            1,
            "vacuum guard: one stored"
        );
    }

    #[tokio::test]
    async fn the_stores_refusals_are_the_windows() {
        let cases: [(fn() -> TicketError, TicketRefusal); 5] = [
            (|| TicketError::NotFound, TicketRefusal::NotFound),
            (|| TicketError::Closed, TicketRefusal::Closed),
            (
                || TicketError::TooManyMessages,
                TicketRefusal::TooManyMessages,
            ),
            (|| TicketError::TooManyOpen, TicketRefusal::Unavailable),
            (
                || TicketError::Db(DbError::StoredValue("test")),
                TicketRefusal::Unavailable,
            ),
        ];
        for (error, expected) in cases {
            let (desk, store) = desk_over(Store {
                reply: Some(error),
                ..store()
            });
            assert_eq!(desk.reply(77, 31, "hello".to_owned()).await, Err(expected));
            assert!(store.replies.lock().unwrap().is_empty());
        }
    }
}
