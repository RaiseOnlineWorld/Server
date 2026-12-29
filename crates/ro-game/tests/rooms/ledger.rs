//! A ledger in memory with the rules of the tables (`ro_db::event_room`, `ro_db::event_room_run`; the SQL
//! itself is tested in `ro-db/tests/event_rooms.rs`). A "count" costs one entry of the character's purse.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub run: EventRoomRunId,
    pub arrived: bool,
    pub charge: EntryCharge,
}

#[derive(Debug, Default)]
struct State {
    /// The end of every run ever opened, `None` while it is open.
    runs: BTreeMap<EventRoomRunId, Option<EndReason>>,
    records: BTreeMap<CharacterId, Record>,
    purses: BTreeMap<CharacterId, i64>,
    paid: Vec<(EventRoomRunId, CharacterId)>,
    /// Every paid end is refused for good, as a database that rejects a stored value would (P9-484).
    refuses_finish: bool,
}

#[derive(Debug, Default)]
pub struct MemLedger(Mutex<State>);

impl MemLedger {
    pub fn fill_purse(&self, character: CharacterId, entries: i64) {
        self.0.lock().unwrap().purses.insert(character, entries);
    }

    pub fn purse(&self, character: CharacterId) -> i64 {
        self.0.lock().unwrap().purses[&character]
    }

    pub fn record(&self, character: CharacterId) -> Option<Record> {
        self.0.lock().unwrap().records.get(&character).copied()
    }

    /// Who was paid for `run`, in order.
    pub fn paid(&self, run: EventRoomRunId) -> Vec<CharacterId> {
        let state = self.0.lock().unwrap();
        let of_run = state.paid.iter().filter(|(paid, _)| *paid == run);
        of_run.map(|(_, character)| *character).collect()
    }

    /// The end of `run`; the outer `None` = never opened.
    pub fn end_of(&self, run: EventRoomRunId) -> Option<Option<EndReason>> {
        self.0.lock().unwrap().runs.get(&run).copied()
    }

    /// From now on every paid end is refused for good.
    pub fn refuse_finish(&self) {
        self.0.lock().unwrap().refuses_finish = true;
    }

    pub fn ends(&self) -> Vec<Option<EndReason>> {
        self.0.lock().unwrap().runs.values().copied().collect()
    }
}

impl State {
    fn pay(&mut self, character: CharacterId, charge: EntryCharge, entries: i64) {
        if charge != EntryCharge::Free {
            *self.purses.entry(character).or_default() += entries;
        }
    }
}

impl RoomLedger for MemLedger {
    fn open<'a>(
        &'a self,
        _new: &'a NewRoomRun,
    ) -> LedgerFuture<'a, Result<EventRoomRunId, OpenRoomRunError>> {
        let mut state = self.0.lock().unwrap();
        let run = EventRoomRunId(i64::try_from(state.runs.len()).unwrap() + 1);
        state.runs.insert(run, None);
        Box::pin(async move { Ok(run) })
    }

    fn enter<'a>(&'a self, batch: &'a EnterBatch) -> LedgerFuture<'a, Result<(), EnterError>> {
        let mut state = self.0.lock().unwrap();
        let result = (|| {
            if state.runs.get(&batch.run) != Some(&None) {
                return Err(EnterError::RoomEnded);
            }
            for member in &batch.members {
                if state.records.contains_key(&member.character) {
                    return Err(EnterError::AlreadyInRoom(member.character));
                }
                if member.charge != EntryCharge::Free
                    && state.purses.get(&member.character).copied().unwrap_or(0) < 1
                {
                    return Err(EnterError::NotPaid(member.character));
                }
            }
            for member in &batch.members {
                state.pay(member.character, member.charge, -1);
                state.records.insert(
                    member.character,
                    Record {
                        run: batch.run,
                        arrived: false,
                        charge: member.charge,
                    },
                );
            }
            Ok(())
        })();
        Box::pin(async move { result })
    }

    fn arrived(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
        _at: Timestamp,
    ) -> LedgerFuture<'_, Result<bool, DbError>> {
        let mut state = self.0.lock().unwrap();
        let found = match state.records.get_mut(&character) {
            Some(record) if record.run == run => {
                record.arrived = true;
                true
            }
            _ => false,
        };
        Box::pin(async move { Ok(found) })
    }

    fn release(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<Release, DbError>> {
        let mut state = self.0.lock().unwrap();
        let found = match state.record_of(run, character) {
            None => Release::NoRecord,
            Some(record) if record.arrived => Release::Arrived,
            Some(record) => {
                state.records.remove(&character);
                state.pay(character, record.charge, 1);
                Release::Released(record.charge)
            }
        };
        Box::pin(async move { Ok(found) })
    }

    fn leave(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<bool, DbError>> {
        let mut state = self.0.lock().unwrap();
        let found = state.record_of(run, character).is_some();
        if found {
            state.records.remove(&character);
        }
        Box::pin(async move { Ok(found) })
    }

    fn end(
        &self,
        run: EventRoomRunId,
        reason: EndReason,
        _at: Timestamp,
    ) -> LedgerFuture<'_, Result<RoomEnd, DbError>> {
        let mut state = self.0.lock().unwrap();
        let end = if state.runs.get(&run) == Some(&None) {
            state.runs.insert(run, Some(reason));
            let gone: Vec<(CharacterId, Record)> = state
                .records
                .iter()
                .filter(|(_, record)| record.run == run)
                .map(|(character, record)| (*character, *record))
                .collect();
            let mut released = Vec::new();
            for (character, record) in gone {
                state.records.remove(&character);
                if !record.arrived {
                    state.pay(character, record.charge, 1);
                }
                released.push(ReleasedEntry {
                    character,
                    arrived: record.arrived,
                    charge: record.charge,
                });
            }
            RoomEnd::Ended(released)
        } else {
            RoomEnd::AlreadyEnded
        };
        Box::pin(async move { Ok(end) })
    }

    fn finish<'a>(
        &'a self,
        finish: &'a FinishRoom,
    ) -> LedgerFuture<'a, Result<RoomFinish, DbError>> {
        let mut state = self.0.lock().unwrap();
        if state.refuses_finish {
            return Box::pin(async { Err(DbError::StoredValue("refused by the test")) });
        }
        let run = finish.run;
        let done = if state.runs.get(&run) == Some(&None) {
            state.runs.insert(run, Some(EndReason::Completed));
            let gone: Vec<(CharacterId, Record)> = state
                .records
                .iter()
                .filter(|(character, record)| {
                    record.run == run && !(record.arrived && finish.late.contains(character))
                })
                .map(|(character, record)| (*character, *record))
                .collect();
            let mut released = Vec::new();
            let mut paid = Vec::new();
            for (character, record) in gone {
                state.records.remove(&character);
                if !record.arrived {
                    state.pay(character, record.charge, 1);
                } else if finish.payments.iter().any(|p| p.character == character) {
                    state.paid.push((run, character));
                    paid.push(character);
                }
                released.push(ReleasedEntry {
                    character,
                    arrived: record.arrived,
                    charge: record.charge,
                });
            }
            RoomFinish::Finished { paid, released }
        } else {
            RoomFinish::AlreadyEnded { paid: Vec::new() }
        };
        Box::pin(async move { Ok(done) })
    }

    fn pay_late(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> LedgerFuture<'_, Result<Paid, DbError>> {
        let mut state = self.0.lock().unwrap();
        let stands = state.record_of(run, character).is_some_and(|r| r.arrived);
        let paid = if stands && state.runs.get(&run) != Some(&None) {
            state.records.remove(&character);
            state.paid.push((run, character));
            Paid::Now
        } else {
            Paid::NotNow
        };
        Box::pin(async move { Ok(paid) })
    }

    fn open_ones(&self) -> LedgerFuture<'_, Result<Vec<OpenRoomRun>, DbError>> {
        let state = self.0.lock().unwrap();
        let open = state
            .runs
            .iter()
            .filter(|(_, end)| end.is_none())
            .map(|(run, _)| OpenRoomRun {
                run: *run,
                event: EVENT,
                zone: ROOM_ZONE,
            })
            .collect();
        Box::pin(async move { Ok(open) })
    }

    fn clear_ended(&self) -> LedgerFuture<'_, Result<u64, DbError>> {
        let mut state = self.0.lock().unwrap();
        let State { runs, records, .. } = &mut *state;
        let before = records.len();
        records.retain(|_, record| runs.get(&record.run) == Some(&None));
        let cleared = u64::try_from(before - records.len()).unwrap();
        Box::pin(async move { Ok(cleared) })
    }
}

impl State {
    fn record_of(&self, run: EventRoomRunId, character: CharacterId) -> Option<Record> {
        self.records
            .get(&character)
            .copied()
            .filter(|record| record.run == run)
    }
}
