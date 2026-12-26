//! The paid end of a room (Phase 7 Task 10; plan rule 11, D6), for every kind of room.
//!
//! 1. [`RoomKeeper::settle`]: World says who is inside and who lost the connection less than
//!    [`LATE_GRACE`] ago, and lets nobody in any more.
//! 2. The caller chooses what each of them gets ([`crate::reward::choice::payments`]).
//! 3. [`RoomKeeper::pay`]: the end, the claims, the lines and the room records are one transaction. The
//!    players are told; what they won waits for them at home.
//! 4. The caller leaves the players a while in the room, at least [`LATE_GRACE`], and calls
//!    [`RoomKeeper::close`].
//!
//! **Who is late** logs in to its old zone. Its reward was written with the end and is held for it; it is free
//! with its return, once, while its room record stands. Its time over, or its place given up, record and
//! reward go. When the server stops meanwhile it is free too: at once at an orderly stop
//! ([`RoomKeeper::pay_the_late`]), at the next boot after a crash.
//!
//! **While the end is written** World may already report that somebody of the room left or came back. Such a
//! report waits for the end, so the order of the two never decides who is paid.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use ro_db::{EndReason, EventRoomRunId, FinishRoom, Paid, RoomFinish};
use ro_util::CharacterId;

use super::keeper::{RoomKeeper, retried};
use crate::reward::choice::Payments;
use crate::reward::tell_parked;
use crate::world::room::RoomRoll;

/// How long a player without a connection may come back and is still paid (K226 (3)).
pub const LATE_GRACE: Duration = Duration::from_secs(60);

/// The result of a room, as its record keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RoomResult {
    /// `EEventRoomWinnerType`; `None` for a room without teams.
    pub winner: Option<i16>,
    /// The scores of team A and team B.
    pub scores: Option<(i32, i32)>,
}

/// A room between its result and its close.
#[derive(Debug)]
enum Stage {
    /// Its end is being written.
    Paying {
        /// Who came back meanwhile.
        returned: Vec<CharacterId>,
        /// Whose place was given up meanwhile.
        left: Vec<CharacterId>,
    },
    /// Its end is written.
    Paid {
        /// The late ones whose reward is held for them.
        late: Vec<CharacterId>,
    },
}

/// The rooms between their result and their close. Never locked across an `await`.
#[derive(Debug, Default)]
pub(super) struct Finishing(Mutex<HashMap<EventRoomRunId, Stage>>);

impl Finishing {
    fn with<T>(&self, change: impl FnOnce(&mut HashMap<EventRoomRunId, Stage>) -> T) -> T {
        // Every change is one insert, remove or push: a poisoned map is whole.
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The place of `character` is given up. `true` = the end of the room is being written, and what is held for
    /// the character goes after it.
    pub(super) fn leaves_while_paid(&self, run: EventRoomRunId, character: CharacterId) -> bool {
        self.with(|rooms| match rooms.get_mut(&run) {
            Some(Stage::Paying { left, .. }) => {
                left.push(character);
                true
            }
            _ => false,
        })
    }

    /// The room is closed: nobody of it is paid any more.
    pub(super) fn forget(&self, run: EventRoomRunId) {
        self.with(|rooms| rooms.remove(&run));
    }

    /// `false` = somebody else ends the room.
    fn begin(&self, run: EventRoomRunId) -> bool {
        self.with(|rooms| {
            if rooms.contains_key(&run) {
                return false;
            }
            let (returned, left) = (Vec::new(), Vec::new());
            rooms.insert(run, Stage::Paying { returned, left });
            true
        })
    }

    /// The end of `run` is written and a reward is held for `late`: who of them came back meanwhile, and whose
    /// place was given up without that.
    fn paid(
        &self,
        run: EventRoomRunId,
        mut late: Vec<CharacterId>,
    ) -> (Vec<CharacterId>, Vec<CharacterId>) {
        self.with(|rooms| {
            let (returned, mut left) = match rooms.remove(&run) {
                Some(Stage::Paying { returned, left }) => (returned, left),
                _ => (Vec::new(), Vec::new()),
            };
            left.retain(|gone| late.contains(gone) && !returned.contains(gone));
            late.retain(|waiting| !left.contains(waiting));
            rooms.insert(run, Stage::Paid { late });
            (returned, left)
        })
    }

    /// Who is still to be paid, by room.
    fn waiting(&self) -> Vec<(EventRoomRunId, Vec<CharacterId>)> {
        self.with(|rooms| {
            rooms
                .iter()
                .filter_map(|(run, stage)| match stage {
                    Stage::Paid { late } => Some((*run, late.clone())),
                    Stage::Paying { .. } => None,
                })
                .collect()
        })
    }

    /// `character` came back: whether a reward is held for it, `Err` while the end is being written.
    fn take(&self, run: EventRoomRunId, character: CharacterId) -> Result<bool, StillPaying> {
        self.with(|rooms| match rooms.get_mut(&run) {
            Some(Stage::Paying { returned, .. }) => {
                returned.push(character);
                Err(StillPaying)
            }
            Some(Stage::Paid { late }) => Ok(late
                .iter()
                .position(|waiting| *waiting == character)
                .map(|index| late.swap_remove(index))
                .is_some()),
            None => Ok(false),
        })
    }
}

/// The end of the room is being written; the character is paid right after it.
struct StillPaying;

impl RoomKeeper {
    /// Step 1 (module documentation). `None` = the room is not open, was settled before or closes: whoever
    /// did that writes its end.
    pub async fn settle(&self, run: EventRoomRunId) -> Option<RoomRoll> {
        if !self.finishing().begin(run) {
            return None;
        }
        let roll = self
            .world()
            .settle_room(run, LATE_GRACE)
            .await
            .ok()
            .flatten();
        if roll.is_none() {
            self.finishing().forget(run);
        }
        roll
    }

    /// Step 3: writes the end of a settled room and pays it. Returns who has something waiting now. When the
    /// database refuses the end for good, the room ends unpaid.
    pub async fn pay(
        &self,
        run: EventRoomRunId,
        roll: &RoomRoll,
        result: RoomResult,
        payments: Payments,
    ) -> Vec<CharacterId> {
        let at = self.now();
        let finish = FinishRoom {
            run,
            winner: result.winner,
            scores: result.scores,
            payments: payments.now,
            late: roll.late.clone(),
            held: payments.late,
            hold_until: at.checked_add(LATE_GRACE).unwrap_or(Timestamp::MAX),
            at,
        };
        let held: Vec<CharacterId> = finish.held.iter().map(|p| p.character).collect();
        let written = retried("paid end of a room", || self.ledger().finish(&finish)).await;
        let (paid, late) = match written {
            Some(RoomFinish::Finished { paid, released }) => {
                self.tell_returned_keys(&released).await;
                (paid, held)
            }
            // After an unknown commit: the first try wrote it, and names whom it paid.
            Some(RoomFinish::AlreadyEnded { paid }) => (paid, held),
            None => {
                tracing::error!(room_run = run.0, "a room ends without its payments");
                self.end(run, EndReason::InstanceFailed).await;
                (Vec::new(), Vec::new())
            }
        };
        tracing::info!(
            room_run = run.0,
            paid = paid.len(),
            late = late.len(),
            "room ended and paid"
        );
        tell_parked(self.world(), &paid).await;
        let (returned, left) = self.finishing().paid(run, late);
        for character in left {
            self.leave(run, character).await;
        }
        for character in returned {
            self.pay_late(run, character).await;
        }
        paid
    }

    /// The server stops: whoever may still come back for its reward ([`LATE_GRACE`]) gets it now, because it
    /// cannot come back any more. One whose place was given up has no record and gets nothing.
    pub async fn pay_the_late(&self) {
        for (run, characters) in self.finishing().waiting() {
            for character in characters {
                self.pay_late(run, character).await;
            }
        }
    }

    /// A member of a settled room logged in again in time, in its old zone.
    pub(super) async fn pay_late(&self, run: EventRoomRunId, character: CharacterId) {
        match self.finishing().take(run, character) {
            Ok(true) => {}
            Ok(false) => {
                // The room pays it nothing: only its record goes.
                self.leave(run, character).await;
                return;
            }
            Err(StillPaying) => return,
        }
        let paid = retried("reward of a late member", || {
            self.ledger().pay_late(run, character)
        })
        .await;
        if paid == Some(Paid::Now) {
            tell_parked(self.world(), &[character]).await;
        }
    }
}
