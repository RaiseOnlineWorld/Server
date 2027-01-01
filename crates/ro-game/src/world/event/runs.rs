//! The port to the records of the occurrences (Phase 7 Task 5): `game.event_run`, what a running event keeps
//! over a restart, the rate of a bonus event and who left an event early. Postgres in the server ([`PgRunLedger`]), a memory of the
//! same rules in the tests. The rooms have a port of their own ([`super::ledger`]).

use std::future::Future;
use std::pin::Pin;

use jiff::Timestamp;
use ro_db::{
    BonusPlace, BonusRateRepo, CastleState, CastleTaxEntry, DbError, EndReason, EventBanRepo,
    EventRunId, EventRunRepo, EventStateKey, EventStateRepo, LatestStart, LeaveChange, LeavesOf,
    NewEventRun, OpenEventRun, OpenRunError, OwnerChange, PgPool, RunMemory, TaxDeposit,
};
use ro_util::{CharacterId, ClanId, EventId, Gold, ZoneId};

/// The answer of a [`RunLedger`].
pub type RunFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The records of the occurrences. Every method but `open` may be called again after any failure without
/// changing anything twice.
pub trait RunLedger: Send + Sync {
    /// Opens an occurrence ([`EventRunRepo::open`]).
    fn open<'a>(&'a self, new: &'a NewEventRun) -> RunFuture<'a, Result<EventRunId, OpenRunError>>;

    /// The row an `open` with a lost answer wrote ([`EventRunRepo::written`]).
    fn written<'a>(
        &'a self,
        new: &'a NewEventRun,
    ) -> RunFuture<'a, Result<Option<EventRunId>, DbError>>;

    /// Ends an occurrence ([`EventRunRepo::close`]).
    fn close(
        &self,
        run: EventRunId,
        reason: EndReason,
        state: i16,
        at: Timestamp,
    ) -> RunFuture<'_, Result<bool, DbError>>;

    /// Moves the planned end ([`EventRunRepo::set_end`]).
    fn set_end(
        &self,
        run: EventRunId,
        ends_at: Timestamp,
        at: Timestamp,
    ) -> RunFuture<'_, Result<bool, DbError>>;

    /// The occurrences without an end ([`EventRunRepo::open_ones`]).
    fn open_ones(&self) -> RunFuture<'_, Result<Vec<OpenEventRun>, DbError>>;

    /// The latest planned start of each schedule ([`EventRunRepo::latest_planned`]).
    fn latest_planned(&self) -> RunFuture<'_, Result<Vec<LatestStart>, DbError>>;

    /// Keeps what a run must know after a restart ([`EventStateRepo::keep_run_memory`]).
    fn keep_memory<'a>(
        &'a self,
        key: EventStateKey,
        run: EventRunId,
        state: i16,
        memory: &'a RunMemory,
        at: Timestamp,
    ) -> RunFuture<'a, Result<(), DbError>>;

    /// What the run kept ([`EventStateRepo::run_memory`]).
    fn memory(
        &self,
        key: EventStateKey,
        run: EventRunId,
    ) -> RunFuture<'_, Result<RunMemory, DbError>>;

    /// Stores the rate of a bonus event ([`BonusRateRepo::store`]).
    fn store_rate(
        &self,
        place: BonusPlace,
        percent: u16,
        at: Timestamp,
    ) -> RunFuture<'_, Result<(), DbError>>;

    /// Who of `characters` left the event before ([`EventBanRepo::leaves_of`]).
    fn leaves_of<'a>(
        &'a self,
        characters: &'a [CharacterId],
        zone: ZoneId,
        event: EventId,
    ) -> RunFuture<'a, Result<Vec<LeavesOf>, DbError>>;

    /// Those of `characters` a GM's event ban counted in events still bars, with the events left
    /// ([`EventBanRepo::banned_by_count`], K413 (3)).
    fn banned_by_count<'a>(
        &'a self,
        characters: &'a [CharacterId],
    ) -> RunFuture<'a, Result<Vec<(CharacterId, u8)>, DbError>>;

    /// Counts a leave out of a running event ([`EventBanRepo::count_leave`]).
    fn count_leave<'a>(
        &'a self,
        character: CharacterId,
        zone: ZoneId,
        at: Timestamp,
        change: LeaveChange<'a>,
    ) -> RunFuture<'a, Result<(), DbError>>;

    /// The stored rate ([`BonusRateRepo::percent`]).
    fn rate(&self, place: BonusPlace) -> RunFuture<'_, Result<Option<u16>, DbError>>;

    /// The owner of a castle; `None` = no row ([`EventStateRepo::castle`]).
    fn castle(&self, key: EventStateKey) -> RunFuture<'_, Result<Option<CastleState>, DbError>>;

    /// Gives the castle another owner at the end of its war, its row made first in the state `finished`
    /// ([`EventStateRepo::create_missing`], [`EventStateRepo::change_owner`]); whether this call did it.
    fn change_owner<'a>(
        &'a self,
        key: EventStateKey,
        finished: i16,
        change: &'a OwnerChange,
        at: Timestamp,
    ) -> RunFuture<'a, Result<bool, DbError>>;

    /// Adds the owner's share of the tax to the castle's share not yet assigned, up to its cap; the new share,
    /// `None` = the castle has another owner or no row (Phase 7 Task 23b, P9-491, K409 (7);
    /// [`EventStateRepo::collect_tax`]). Never called again with the same deposit: with [`DbError::CommitUnknown`] the
    /// gold may be in the share.
    fn collect_tax<'a>(
        &'a self,
        key: EventStateKey,
        deposit: &'a TaxDeposit,
        at: Timestamp,
    ) -> RunFuture<'a, Result<Option<Gold>, DbError>>;

    /// The weekly assignment of the share to the balance for the week that starts at `week_start` (K409 (7),
    /// [`EventStateRepo::assign_tax`]); the new balance, `None` = that week is assigned already or no row.
    fn assign_tax(
        &self,
        key: EventStateKey,
        week_start: i64,
        cap: Option<Gold>,
        at: Timestamp,
    ) -> RunFuture<'_, Result<Option<Gold>, DbError>>;

    /// The castle tax window's withdrawal (P11-104): `gold` of the balance for the clan `owner` into the My Orders box of
    /// `to`, both or neither; the balance after it, `None` = the clan does not own the castle or the balance is smaller
    /// ([`EventStateRepo::withdraw_tax_to_box`]). Never called again with [`DbError::CommitUnknown`].
    fn withdraw_tax(
        &self,
        key: EventStateKey,
        owner: ClanId,
        to: CharacterId,
        gold: Gold,
        at: Timestamp,
    ) -> RunFuture<'_, Result<Option<Gold>, DbError>>;

    /// The castle's tax history, the newest first, at most `limit` entries (K418 (1), P11-116;
    /// [`EventStateRepo::tax_history`]).
    fn tax_history(
        &self,
        key: EventStateKey,
        limit: i64,
    ) -> RunFuture<'_, Result<Vec<CastleTaxEntry>, DbError>>;
}

/// The records in Postgres.
#[derive(Debug, Clone)]
pub struct PgRunLedger {
    runs: EventRunRepo,
    states: EventStateRepo,
    rates: BonusRateRepo,
    bans: EventBanRepo,
}

impl PgRunLedger {
    /// The records over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            runs: EventRunRepo::new(pool.clone()),
            states: EventStateRepo::new(pool.clone()),
            rates: BonusRateRepo::new(pool.clone()),
            bans: EventBanRepo::new(pool),
        }
    }
}

impl RunLedger for PgRunLedger {
    fn open<'a>(&'a self, new: &'a NewEventRun) -> RunFuture<'a, Result<EventRunId, OpenRunError>> {
        Box::pin(self.runs.open(new))
    }

    fn written<'a>(
        &'a self,
        new: &'a NewEventRun,
    ) -> RunFuture<'a, Result<Option<EventRunId>, DbError>> {
        Box::pin(self.runs.written(new))
    }

    fn close(
        &self,
        run: EventRunId,
        reason: EndReason,
        state: i16,
        at: Timestamp,
    ) -> RunFuture<'_, Result<bool, DbError>> {
        Box::pin(self.runs.close(run, reason, state, at))
    }

    fn set_end(
        &self,
        run: EventRunId,
        ends_at: Timestamp,
        at: Timestamp,
    ) -> RunFuture<'_, Result<bool, DbError>> {
        Box::pin(self.runs.set_end(run, ends_at, at))
    }

    fn open_ones(&self) -> RunFuture<'_, Result<Vec<OpenEventRun>, DbError>> {
        Box::pin(self.runs.open_ones())
    }

    fn latest_planned(&self) -> RunFuture<'_, Result<Vec<LatestStart>, DbError>> {
        Box::pin(self.runs.latest_planned())
    }

    fn keep_memory<'a>(
        &'a self,
        key: EventStateKey,
        run: EventRunId,
        state: i16,
        memory: &'a RunMemory,
        at: Timestamp,
    ) -> RunFuture<'a, Result<(), DbError>> {
        Box::pin(self.states.keep_run_memory(key, run, state, memory, at))
    }

    fn memory(
        &self,
        key: EventStateKey,
        run: EventRunId,
    ) -> RunFuture<'_, Result<RunMemory, DbError>> {
        Box::pin(self.states.run_memory(key, run))
    }

    fn store_rate(
        &self,
        place: BonusPlace,
        percent: u16,
        at: Timestamp,
    ) -> RunFuture<'_, Result<(), DbError>> {
        Box::pin(self.rates.store(place, percent, at))
    }

    fn leaves_of<'a>(
        &'a self,
        characters: &'a [CharacterId],
        zone: ZoneId,
        event: EventId,
    ) -> RunFuture<'a, Result<Vec<LeavesOf>, DbError>> {
        Box::pin(self.bans.leaves_of(characters, zone, event))
    }

    fn banned_by_count<'a>(
        &'a self,
        characters: &'a [CharacterId],
    ) -> RunFuture<'a, Result<Vec<(CharacterId, u8)>, DbError>> {
        Box::pin(self.bans.banned_by_count(characters))
    }

    fn count_leave<'a>(
        &'a self,
        character: CharacterId,
        zone: ZoneId,
        at: Timestamp,
        change: LeaveChange<'a>,
    ) -> RunFuture<'a, Result<(), DbError>> {
        Box::pin(self.bans.count_leave(character, zone, at, change))
    }

    fn rate(&self, place: BonusPlace) -> RunFuture<'_, Result<Option<u16>, DbError>> {
        Box::pin(self.rates.percent(place))
    }

    fn castle(&self, key: EventStateKey) -> RunFuture<'_, Result<Option<CastleState>, DbError>> {
        Box::pin(self.states.castle(key))
    }

    fn change_owner<'a>(
        &'a self,
        key: EventStateKey,
        finished: i16,
        change: &'a OwnerChange,
        at: Timestamp,
    ) -> RunFuture<'a, Result<bool, DbError>> {
        Box::pin(async move {
            self.states.create_missing(key, finished, at).await?;
            self.states.change_owner(key, change, at).await
        })
    }

    fn collect_tax<'a>(
        &'a self,
        key: EventStateKey,
        deposit: &'a TaxDeposit,
        at: Timestamp,
    ) -> RunFuture<'a, Result<Option<Gold>, DbError>> {
        Box::pin(self.states.collect_tax(key, deposit, at))
    }

    fn assign_tax(
        &self,
        key: EventStateKey,
        week_start: i64,
        cap: Option<Gold>,
        at: Timestamp,
    ) -> RunFuture<'_, Result<Option<Gold>, DbError>> {
        Box::pin(self.states.assign_tax(key, week_start, cap, at))
    }

    fn withdraw_tax(
        &self,
        key: EventStateKey,
        owner: ClanId,
        to: CharacterId,
        gold: Gold,
        at: Timestamp,
    ) -> RunFuture<'_, Result<Option<Gold>, DbError>> {
        Box::pin(self.states.withdraw_tax_to_box(key, owner, to, gold, at))
    }

    fn tax_history(
        &self,
        key: EventStateKey,
        limit: i64,
    ) -> RunFuture<'_, Result<Vec<CastleTaxEntry>, DbError>> {
        Box::pin(self.states.tax_history(key, limit))
    }
}
