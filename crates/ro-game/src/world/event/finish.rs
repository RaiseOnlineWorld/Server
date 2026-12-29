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
//!
//! **An instance that ends before the close** (a panic, P9-483): World gives every member's place up
//! ([`RoomNotice::Left`](crate::world::RoomNotice)), so the records and held rewards of the late ones go,
//! and [`RoomKeeper::instance_ended`] forgets the room here; nobody is paid from it any more.
//!
//! **A refused end** (P9-484): when the database refuses the paid end for good, [`RoomKeeper::pay`] says so
//! ([`RoomPayment::Unpaid`]); the room's record ends as `unpaid` and the caller does not show the result.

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

/// What [`RoomKeeper::pay`] did.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomPayment {
    /// The end and the payments are committed; these characters were paid now.
    Paid(Vec<CharacterId>),
    /// The database refused the end for good: nobody was paid and the record ends as
    /// [`EndReason::Unpaid`]. The room must not show its result as paid.
    Unpaid,
}

impl RoomPayment {
    /// Who was paid now; nobody when [`Self::Unpaid`].
    pub fn paid(&self) -> &[CharacterId] {
        match self {
            Self::Paid(paid) => paid,
            Self::Unpaid => &[],
        }
    }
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
        /// Its instance ended meanwhile: nobody comes back to it any more.
        is_gone: bool,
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

    /// The instance of the room ended before its close (P9-483): a paid room is forgotten at once, one whose
    /// end is being written once that end is written ([`Self::paid`]).
    pub(super) fn instance_ended(&self, run: EventRoomRunId) {
        self.with(|rooms| match rooms.get_mut(&run) {
            Some(Stage::Paying { is_gone, .. }) => *is_gone = true,
            Some(Stage::Paid { .. }) => {
                rooms.remove(&run);
            }
            None => {}
        });
    }

    /// `false` = somebody else ends the room.
    fn begin(&self, run: EventRoomRunId) -> bool {
        self.with(|rooms| {
            if rooms.contains_key(&run) {
                return false;
            }
            let (returned, left) = (Vec::new(), Vec::new());
            let is_gone = false;
            rooms.insert(
                run,
                Stage::Paying {
                    returned,
                    left,
                    is_gone,
                },
            );
            true
        })
    }

    /// The end of `run` is written and a reward is held for `late`: who of them came back meanwhile, and whose
    /// place was given up without that. When the instance ended meanwhile, every late one that did not come
    /// back gives its place up, and the room is forgotten once the returned ones are paid
    /// ([`AfterPay::is_gone`]).
    fn paid(&self, run: EventRoomRunId, mut late: Vec<CharacterId>) -> AfterPay {
        self.with(|rooms| {
            let (returned, mut left, is_gone) = match rooms.remove(&run) {
                Some(Stage::Paying {
                    returned,
                    left,
                    is_gone,
                }) => (returned, left, is_gone),
                _ => (Vec::new(), Vec::new(), false),
            };
            if is_gone {
                left.clone_from(&late);
            }
            left.retain(|gone| late.contains(gone) && !returned.contains(gone));
            late.retain(|waiting| !left.contains(waiting));
            rooms.insert(run, Stage::Paid { late });
            AfterPay {
                returned,
                left,
                is_gone,
            }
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

/// What follows the written end of a room ([`Finishing::paid`]).
struct AfterPay {
    /// Who came back while it was written: paid now.
    returned: Vec<CharacterId>,
    /// Whose place was given up: its record and held reward go.
    left: Vec<CharacterId>,
    /// The instance ended meanwhile: the room is forgotten after the returned ones are paid.
    is_gone: bool,
}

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
    /// database refuses the end for good, the room ends [`EndReason::Unpaid`] and the answer is
    /// [`RoomPayment::Unpaid`] (P9-484): the caller does not show the result then.
    pub async fn pay(
        &self,
        run: EventRoomRunId,
        roll: &RoomRoll,
        result: RoomResult,
        payments: Payments,
    ) -> RoomPayment {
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
                // The end takes every record of the room with it: nobody of it waits for anything.
                self.end(run, EndReason::Unpaid).await;
                self.finishing().forget(run);
                return RoomPayment::Unpaid;
            }
        };
        tracing::info!(
            room_run = run.0,
            paid = paid.len(),
            late = late.len(),
            "room ended and paid"
        );
        tell_parked(self.world(), &paid).await;
        let after = self.finishing().paid(run, late);
        for character in after.left {
            self.leave(run, character).await;
        }
        for character in after.returned {
            self.pay_late(run, character).await;
        }
        if after.is_gone {
            self.finishing().forget(run);
        }
        RoomPayment::Paid(paid)
    }

    /// The instance of `run` ended before the room was closed (P9-483): nobody is paid from it any more. The
    /// records of its members go with World's `Left` notices, or with the end of the run.
    pub fn instance_ended(&self, run: EventRoomRunId) {
        self.finishing().instance_ended(run);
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
