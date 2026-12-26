//! The port to the rooms' tables ([`RoomLedger`]): Postgres in the server ([`PgRoomLedger`]), a memory of
//! the same rules in the tests, and none ([`NoRooms`]).

use std::future::Future;
use std::pin::Pin;

use jiff::Timestamp;
use ro_db::{
    ChargeBook, DbError, EndReason, EnterBatch, EnterError, EventRewardRepo, EventRoomRepo,
    EventRoomRunId, EventRoomRunRepo, FinishRoom, NewRoomRun, OpenRoomRun, OpenRoomRunError, Paid,
    PgPool, Release, RoomEnd, RoomFinish,
};
use ro_util::CharacterId;

/// The answer of a [`RoomLedger`].
pub type LedgerFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The records of rooms and of the characters in them. Every method but `open` and `enter` may be called
/// again after any failure, an unknown commit included, without giving anything back twice.
pub trait RoomLedger: Send + Sync {
    /// Opens a room run ([`EventRoomRunRepo::open`]).
    fn open<'a>(
        &'a self,
        new: &'a NewRoomRun,
    ) -> LedgerFuture<'a, Result<EventRoomRunId, OpenRoomRunError>>;

    /// Writes the records and takes the charges of a group, all or nothing ([`EventRoomRepo::enter`]).
    fn enter<'a>(&'a self, batch: &'a EnterBatch) -> LedgerFuture<'a, Result<(), EnterError>>;

    /// Writes the arrival, once; `false` = no record, the room is not entered
    /// ([`EventRoomRepo::arrived`]).
    fn arrived(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
        at: Timestamp,
    ) -> LedgerFuture<'_, Result<bool, DbError>>;

    /// Takes the record of a character that never arrived away and gives its charge back
    /// ([`EventRoomRepo::release`]).
    fn release(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<Release, DbError>>;

    /// Takes the record of a character that left away ([`EventRoomRepo::leave`]).
    fn leave(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<bool, DbError>>;

    /// Ends a run without paying ([`EventRoomRunRepo::end`]).
    fn end(
        &self,
        run: EventRoomRunId,
        reason: EndReason,
        at: Timestamp,
    ) -> LedgerFuture<'_, Result<RoomEnd, DbError>>;

    /// Ends a run and pays it ([`EventRewardRepo::finish_room`]).
    fn finish<'a>(
        &'a self,
        finish: &'a FinishRoom,
    ) -> LedgerFuture<'a, Result<RoomFinish, DbError>>;

    /// Frees the held reward of a member that came back after the end of `run` ([`EventRewardRepo::pay_late`]).
    fn pay_late(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<Paid, DbError>>;

    /// The runs without an end ([`EventRoomRunRepo::open_ones`]).
    fn open_ones(&self) -> LedgerFuture<'_, Result<Vec<OpenRoomRun>, DbError>>;

    /// Takes the records of ended runs away ([`EventRoomRepo::clear_ended`]).
    fn clear_ended(&self) -> LedgerFuture<'_, Result<u64, DbError>>;
}

/// The ledger in Postgres.
#[derive(Debug, Clone)]
pub struct PgRoomLedger<B> {
    runs: EventRoomRunRepo<B>,
    members: EventRoomRepo<B>,
    rewards: EventRewardRepo<B>,
}

impl<B: ChargeBook + Clone> PgRoomLedger<B> {
    /// The ledger over `pool`; `charges` takes entries and keys and gives them back.
    pub fn new(pool: PgPool, charges: B) -> Self {
        Self {
            runs: EventRoomRunRepo::new(pool.clone(), charges.clone()),
            members: EventRoomRepo::new(pool.clone(), charges.clone()),
            rewards: EventRewardRepo::new(pool, charges),
        }
    }
}

impl<B: ChargeBook> RoomLedger for PgRoomLedger<B> {
    fn open<'a>(
        &'a self,
        new: &'a NewRoomRun,
    ) -> LedgerFuture<'a, Result<EventRoomRunId, OpenRoomRunError>> {
        Box::pin(self.runs.open(new))
    }

    fn enter<'a>(&'a self, batch: &'a EnterBatch) -> LedgerFuture<'a, Result<(), EnterError>> {
        Box::pin(self.members.enter(batch))
    }

    fn arrived(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
        at: Timestamp,
    ) -> LedgerFuture<'_, Result<bool, DbError>> {
        Box::pin(self.members.arrived(run, character, at))
    }

    fn release(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<Release, DbError>> {
        Box::pin(self.members.release(run, character))
    }

    fn leave(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<bool, DbError>> {
        Box::pin(self.members.leave(run, character))
    }

    fn end(
        &self,
        run: EventRoomRunId,
        reason: EndReason,
        at: Timestamp,
    ) -> LedgerFuture<'_, Result<RoomEnd, DbError>> {
        Box::pin(self.runs.end(run, reason, at))
    }

    fn finish<'a>(
        &'a self,
        finish: &'a FinishRoom,
    ) -> LedgerFuture<'a, Result<RoomFinish, DbError>> {
        Box::pin(self.rewards.finish_room(finish))
    }

    fn pay_late(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<Paid, DbError>> {
        Box::pin(self.rewards.pay_late(run, character))
    }

    fn open_ones(&self) -> LedgerFuture<'_, Result<Vec<OpenRoomRun>, DbError>> {
        Box::pin(self.runs.open_ones())
    }

    fn clear_ended(&self) -> LedgerFuture<'_, Result<u64, DbError>> {
        Box::pin(self.members.clear_ended())
    }
}

/// The ledger of a World without rooms: no room can be opened, nobody has a record.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRooms;

/// A [`NoRooms`] ledger was asked to write.
const NO_ROOMS: DbError = DbError::NoSuchRow("room ledger");

impl RoomLedger for NoRooms {
    fn open<'a>(
        &'a self,
        _new: &'a NewRoomRun,
    ) -> LedgerFuture<'a, Result<EventRoomRunId, OpenRoomRunError>> {
        Box::pin(async { Err(OpenRoomRunError::Db(NO_ROOMS)) })
    }

    fn enter<'a>(&'a self, _batch: &'a EnterBatch) -> LedgerFuture<'a, Result<(), EnterError>> {
        Box::pin(async { Err(EnterError::RoomEnded) })
    }

    fn arrived(
        &self,
        _run: EventRoomRunId,
        _character: CharacterId,
        _at: Timestamp,
    ) -> LedgerFuture<'_, Result<bool, DbError>> {
        Box::pin(async { Ok(false) })
    }

    fn release(
        &self,
        _run: EventRoomRunId,
        _character: CharacterId,
    ) -> LedgerFuture<'_, Result<Release, DbError>> {
        Box::pin(async { Ok(Release::NoRecord) })
    }

    fn leave(
        &self,
        _run: EventRoomRunId,
        _character: CharacterId,
    ) -> LedgerFuture<'_, Result<bool, DbError>> {
        Box::pin(async { Ok(false) })
    }

    fn end(
        &self,
        _run: EventRoomRunId,
        _reason: EndReason,
        _at: Timestamp,
    ) -> LedgerFuture<'_, Result<RoomEnd, DbError>> {
        Box::pin(async { Ok(RoomEnd::AlreadyEnded) })
    }

    fn finish<'a>(
        &'a self,
        _finish: &'a FinishRoom,
    ) -> LedgerFuture<'a, Result<RoomFinish, DbError>> {
        Box::pin(async { Ok(RoomFinish::AlreadyEnded { paid: Vec::new() }) })
    }

    fn pay_late(
        &self,
        _run: EventRoomRunId,
        _character: CharacterId,
    ) -> LedgerFuture<'_, Result<Paid, DbError>> {
        Box::pin(async { Ok(Paid::NotNow) })
    }

    fn open_ones(&self) -> LedgerFuture<'_, Result<Vec<OpenRoomRun>, DbError>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn clear_ended(&self) -> LedgerFuture<'_, Result<u64, DbError>> {
        Box::pin(async { Ok(0) })
    }
}
