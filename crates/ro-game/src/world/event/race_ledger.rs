//! The port to the stored state of a Collection Race Plus (K391 (1)): Postgres in the server
//! ([`CollectionRaceRepo`]), a memory of the same rules in the tests.

use jiff::Timestamp;
use ro_db::{CollectionRaceRepo, CounterRow, DbError, RaceCompletion, RaceRunRow, StoredRace};
use ro_util::CharacterId;

use super::runs::RunFuture;

/// The race state. Every method may be called again after a failure without changing anything twice.
pub trait RaceLedger: Send + Sync {
    /// Opens the run row, or finds it after a restart ([`CollectionRaceRepo::open`]).
    fn open<'a>(&'a self, run: &'a RaceRunRow) -> RunFuture<'a, Result<StoredRace, DbError>>;

    /// A player accepted ([`CollectionRaceRepo::accept`]).
    fn accept(
        &self,
        serial: i32,
        character: CharacterId,
        at: i64,
    ) -> RunFuture<'_, Result<(), DbError>>;

    /// A completion; `false` = no completion is left ([`CollectionRaceRepo::complete`]).
    fn complete<'a>(
        &'a self,
        done: &'a RaceCompletion,
        at: Timestamp,
    ) -> RunFuture<'a, Result<bool, DbError>>;

    /// The counters that changed ([`CollectionRaceRepo::write_counters`]).
    fn write_counters<'a>(
        &'a self,
        serial: i32,
        rows: &'a [CounterRow],
    ) -> RunFuture<'a, Result<(), DbError>>;
}

impl RaceLedger for CollectionRaceRepo {
    fn open<'a>(&'a self, run: &'a RaceRunRow) -> RunFuture<'a, Result<StoredRace, DbError>> {
        Box::pin(CollectionRaceRepo::open(self, run))
    }

    fn accept(
        &self,
        serial: i32,
        character: CharacterId,
        at: i64,
    ) -> RunFuture<'_, Result<(), DbError>> {
        Box::pin(CollectionRaceRepo::accept(self, serial, character, at))
    }

    fn complete<'a>(
        &'a self,
        done: &'a RaceCompletion,
        at: Timestamp,
    ) -> RunFuture<'a, Result<bool, DbError>> {
        Box::pin(CollectionRaceRepo::complete(self, done, at))
    }

    fn write_counters<'a>(
        &'a self,
        serial: i32,
        rows: &'a [CounterRow],
    ) -> RunFuture<'a, Result<(), DbError>> {
        Box::pin(CollectionRaceRepo::write_counters(self, serial, rows))
    }
}
