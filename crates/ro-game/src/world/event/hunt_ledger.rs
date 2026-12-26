//! The port to the stored scores of the hunting race (Phase 7 Task 31): Postgres in the server
//! ([`HuntingRaceRepo`]), a memory of the same rules in the tests.

use jiff::Timestamp;
use ro_db::{DbError, EventPayment, EventRunId, HuntScoreRow, HuntingRaceRepo};
use ro_util::CharacterId;

use super::runs::RunFuture;

/// The scores. Every method may be called again after any failure without changing anything twice.
pub trait HuntLedger: Send + Sync {
    /// Every score of a race ([`HuntingRaceRepo::scores`]).
    fn scores(&self, run: EventRunId) -> RunFuture<'_, Result<Vec<HuntScoreRow>, DbError>>;

    /// Writes scores ([`HuntingRaceRepo::write`]).
    fn write<'a>(
        &'a self,
        run: EventRunId,
        scores: &'a [HuntScoreRow],
    ) -> RunFuture<'a, Result<(), DbError>>;

    /// Pays the prizes ([`HuntingRaceRepo::pay`]).
    fn pay<'a>(
        &'a self,
        run: EventRunId,
        payments: &'a [EventPayment],
        at: Timestamp,
    ) -> RunFuture<'a, Result<Vec<CharacterId>, DbError>>;
}

impl HuntLedger for HuntingRaceRepo {
    fn scores(&self, run: EventRunId) -> RunFuture<'_, Result<Vec<HuntScoreRow>, DbError>> {
        Box::pin(HuntingRaceRepo::scores(self, run))
    }

    fn write<'a>(
        &'a self,
        run: EventRunId,
        scores: &'a [HuntScoreRow],
    ) -> RunFuture<'a, Result<(), DbError>> {
        Box::pin(HuntingRaceRepo::write(self, run, scores))
    }

    fn pay<'a>(
        &'a self,
        run: EventRunId,
        payments: &'a [EventPayment],
        at: Timestamp,
    ) -> RunFuture<'a, Result<Vec<CharacterId>, DbError>> {
        Box::pin(HuntingRaceRepo::pay(self, run, payments, at))
    }
}
