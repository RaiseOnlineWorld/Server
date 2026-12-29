//! The durable side of events (Phase 7). Task 5: the one task that runs them ([`service`]) and its port to
//! their rows ([`runs`]). Task 4a: the rooms' records ([`ledger`]) and their keeper
//! ([`keeper`]). The pure side: the calendar and the director's state machine ([`schedule`], [`restart`],
//! [`director`], [`status`], Task 5), registration and matching ([`registration`], [`matching`],
//! [`leave_ban`], Task 14), the rounds of the lucky draw ([`lucky_draw`],
//! Task 30a; [`lucky_ledger`] is their port to the database) and the running bonus events ([`bonus`], Task 24).
//!
//! **Who writes what about a room.** World keeps the members in memory and says what happened
//! ([`super::RoomNotice`]); the keeper writes it. One rule makes every order of events safe: *each record
//! is taken away by exactly one statement, and what was paid comes back in the same transaction*. Whoever
//! comes second finds no record and changes nothing.
//!
//! | What happens | Record | Charge |
//! |---|---|---|
//! | entry committed, World refuses the group | released by [`RoomKeeper::enter`] | back |
//! | the client never arrives | `EntryUnused` → released | back |
//! | arrival written | stays | spent |
//! | home again, away for too long | `Left` → deleted | spent |
//! | the room ends with a result ([`finish`]) | deleted with the end and the payments; a late member's within 60 s | back for who never arrived |
//! | the room ends, breaks down or empties | deleted with the end of the run | back for who never arrived |
//! | the instance of a paid room ends before its close | `Left` → deleted, a held reward with it | spent |
//! | the server stops at any of these points | [`release_rooms_of_last_run`] at the next boot | the same |

pub mod bonus;
pub mod director;
pub mod finish;
pub mod hunt_ledger;
pub mod keeper;
pub mod leave_ban;
pub mod ledger;
pub mod lucky_draw;
pub mod lucky_ledger;
pub mod matching;
pub mod race_ledger;
pub mod registration;
pub mod restart;
pub mod runs;
pub mod schedule;
pub mod service;
pub mod status;

pub use finish::{LATE_GRACE, RoomPayment, RoomResult};
pub use keeper::{
    EnterRoomError, OpenRoomError, OpenedRoom, ReleasedRooms, RoomKeeper, RoomMember, RoomPlan,
    RoomSpawnError, RoomSpawner, SpawnedRoom, release_rooms_of_last_run,
};
pub use ledger::{LedgerFuture, NoRooms, PgRoomLedger, RoomLedger};
