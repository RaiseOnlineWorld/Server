//! What the support ticket pages need of the database (K301 (3), K308 (6); `docs/phase-8/support-tickets.md`):
//! the player's window beside the web shop ([`crate::webshop`]) and the GMs' pages in the content editor
//! ([`crate::panel::editor`]) both go through [`TicketStore`]. The server gives them
//! [`ro_db::support_ticket::PgSupportTickets`]; the tests a fake. The rules (own account only, the limits, the
//! GM's history line) are the store's.

use std::future::Future;
use std::pin::Pin;

use jiff::Timestamp;
use ro_db::support_ticket::{
    PgSupportTickets, TicketBody, TicketCategory, TicketError, TicketStatus, TicketSummary,
    TicketView,
};
use ro_util::{AccountId, CharacterId};

/// A boxed future of the store.
pub type TicketFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, TicketError>> + Send + 'a>>;

/// Who writes a ticket of the player's side: the account of the live session and its character in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketWriter {
    /// The account.
    pub account: AccountId,
    /// Its character in the game.
    pub character: CharacterId,
}

/// The support tickets as the pages see them.
pub trait TicketStore: Send + Sync + 'static {
    /// Opens a ticket with its first message; returns its number.
    fn open(
        &self,
        writer: TicketWriter,
        category: TicketCategory,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, i64>;

    /// The account's newest tickets, the last changed first.
    fn own(&self, account: AccountId) -> TicketFuture<'_, Vec<TicketSummary>>;

    /// One ticket of the account with its messages; its player has looked at it now.
    fn read_own(&self, account: AccountId, ticket: i64) -> TicketFuture<'_, TicketView>;

    /// The player writes to its own ticket.
    fn reply(
        &self,
        account: AccountId,
        ticket: i64,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, ()>;

    /// The player closes its own ticket.
    fn close_own(&self, account: AccountId, ticket: i64, at: Timestamp) -> TicketFuture<'_, ()>;

    /// Page `page` (from 0) of the tickets in `status` (all with `None`), and whether another follows.
    fn gm_list(
        &self,
        status: Option<TicketStatus>,
        page: u16,
    ) -> TicketFuture<'_, (Vec<TicketSummary>, bool)>;

    /// One ticket with its messages; a GM has looked at it now.
    fn gm_read(&self, ticket: i64) -> TicketFuture<'_, TicketView>;

    /// The GM answers a ticket (with its line in the account's history).
    fn gm_answer(
        &self,
        gm: AccountId,
        ticket: i64,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, ()>;

    /// The GM closes a ticket (with its line in the account's history).
    fn gm_close(&self, gm: AccountId, ticket: i64, at: Timestamp) -> TicketFuture<'_, ()>;
}

impl TicketStore for PgSupportTickets {
    fn open(
        &self,
        writer: TicketWriter,
        category: TicketCategory,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, i64> {
        Box::pin(async move {
            PgSupportTickets::open(
                self,
                writer.account,
                Some(writer.character),
                category,
                &body,
                at,
            )
            .await
        })
    }

    fn own(&self, account: AccountId) -> TicketFuture<'_, Vec<TicketSummary>> {
        Box::pin(PgSupportTickets::own(self, account))
    }

    fn read_own(&self, account: AccountId, ticket: i64) -> TicketFuture<'_, TicketView> {
        Box::pin(PgSupportTickets::read_own(self, account, ticket))
    }

    fn reply(
        &self,
        account: AccountId,
        ticket: i64,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, ()> {
        Box::pin(async move { PgSupportTickets::reply(self, account, ticket, &body, at).await })
    }

    fn close_own(&self, account: AccountId, ticket: i64, at: Timestamp) -> TicketFuture<'_, ()> {
        Box::pin(PgSupportTickets::close_own(self, account, ticket, at))
    }

    fn gm_list(
        &self,
        status: Option<TicketStatus>,
        page: u16,
    ) -> TicketFuture<'_, (Vec<TicketSummary>, bool)> {
        Box::pin(PgSupportTickets::gm_list(self, status, page))
    }

    fn gm_read(&self, ticket: i64) -> TicketFuture<'_, TicketView> {
        Box::pin(PgSupportTickets::gm_read(self, ticket))
    }

    fn gm_answer(
        &self,
        gm: AccountId,
        ticket: i64,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, ()> {
        Box::pin(async move { PgSupportTickets::gm_answer(self, gm, ticket, &body, at).await })
    }

    fn gm_close(&self, gm: AccountId, ticket: i64, at: Timestamp) -> TicketFuture<'_, ()> {
        Box::pin(PgSupportTickets::gm_close(self, gm, ticket, at))
    }
}
