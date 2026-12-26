//! The port to the rounds of the lucky draw and their tickets (Phase 7 Task 30a): Postgres in the server
//! ([`LuckyDrawRepo`]), a memory of the same rules in the tests. The ticket itself is written by the item
//! transaction that pays it ([`ro_db::LuckyTicket`]), never here.

use jiff::Timestamp;
use ro_db::{DbError, EventRunId, FinishRound, LuckyDrawRepo, StoredRound, TicketRow};
use ro_util::CharacterId;

use super::runs::RunFuture;

/// The rounds. Every method may be called again after any failure without changing anything twice.
pub trait LuckyLedger: Send + Sync {
    /// Opens a round ([`LuckyDrawRepo::open_round`]).
    fn open_round(&self, run: EventRunId, draw: i32) -> RunFuture<'_, Result<(), DbError>>;

    /// The round of an occurrence ([`LuckyDrawRepo::round`]).
    fn round(&self, run: EventRunId) -> RunFuture<'_, Result<Option<StoredRound>, DbError>>;

    /// Ends the sale ([`LuckyDrawRepo::close_sales`]).
    fn close_sales(&self, run: EventRunId, at: Timestamp) -> RunFuture<'_, Result<(), DbError>>;

    /// Every ticket ([`LuckyDrawRepo::tickets`]).
    fn tickets(&self, run: EventRunId) -> RunFuture<'_, Result<Vec<TicketRow>, DbError>>;

    /// The tickets of one player ([`LuckyDrawRepo::tickets_of`]).
    fn tickets_of(
        &self,
        run: EventRunId,
        character: CharacterId,
    ) -> RunFuture<'_, Result<Option<i16>, DbError>>;

    /// Ends the round and pays ([`LuckyDrawRepo::finish`]).
    fn finish<'a>(&'a self, finish: &'a FinishRound) -> RunFuture<'a, Result<bool, DbError>>;
}

impl LuckyLedger for LuckyDrawRepo {
    fn open_round(&self, run: EventRunId, draw: i32) -> RunFuture<'_, Result<(), DbError>> {
        Box::pin(LuckyDrawRepo::open_round(self, run, draw))
    }

    fn round(&self, run: EventRunId) -> RunFuture<'_, Result<Option<StoredRound>, DbError>> {
        Box::pin(LuckyDrawRepo::round(self, run))
    }

    fn close_sales(&self, run: EventRunId, at: Timestamp) -> RunFuture<'_, Result<(), DbError>> {
        Box::pin(LuckyDrawRepo::close_sales(self, run, at))
    }

    fn tickets(&self, run: EventRunId) -> RunFuture<'_, Result<Vec<TicketRow>, DbError>> {
        Box::pin(LuckyDrawRepo::tickets(self, run))
    }

    fn tickets_of(
        &self,
        run: EventRunId,
        character: CharacterId,
    ) -> RunFuture<'_, Result<Option<i16>, DbError>> {
        Box::pin(LuckyDrawRepo::tickets_of(self, run, character))
    }

    fn finish<'a>(&'a self, finish: &'a FinishRound) -> RunFuture<'a, Result<bool, DbError>> {
        Box::pin(LuckyDrawRepo::finish(self, finish))
    }
}
