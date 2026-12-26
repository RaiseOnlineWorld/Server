//! What the event director ([`crate::world::event::service`]) and the instances tell each other (R-ARCH-3).
//!
//! The director sends [`EventInput`]s into the queue of an instance; an instance answers with
//! [`EventReport`]s on a channel of the director that never waits and never drops: a lost result would be a
//! reward nobody gets.

use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;
use ro_content::event::definition::EventModuleKind;
use ro_db::{EventRoomRunId, EventRunId, RunMemory};
use ro_protocol::enums::LuckyDrawResultType;
use ro_util::{CharacterId, EventId, ZoneId};
use tokio::sync::{mpsc, oneshot};

use super::castle_war::owner::CastleOwner;
use super::collection_race::hunt::HuntRules;
use super::registration::{PlayerFacts, RegistrationNotice, RegistrationRpc};
use super::run::{RunKey, RunSetup};
use super::script::{EventScripts, Winner};
use crate::instance::InstanceId;
use crate::reward::choice::Participant;
use crate::world::event::lucky_draw::{HoldId, SeatHold};
use crate::world::ranking::message::RankingInput;

/// From the director to an instance.
#[derive(Debug)]
pub enum EventInput {
    /// Use these scripts from now on: before the first run, and after a reload.
    Scripts(NewScripts),
    /// Run this event here. A run that is here already stays as it is.
    Attach(Box<Attach>),
    /// The attached run is over: its groups go, its end is announced.
    Detach {
        /// Which.
        run: RunKey,
    },
    /// The result of the room is written and paid.
    Paid {
        /// Which.
        run: RunKey,
    },
    /// An operator stops the room without a result.
    Stop {
        /// Which.
        run: RunKey,
    },
    /// An operator gives the run another time.
    SecondsLeft {
        /// Which.
        run: RunKey,
        /// The new time.
        seconds: u64,
    },
    /// An operator sets the scores.
    Scores {
        /// Which.
        run: RunKey,
        /// Team 1 and 2.
        scores: [u32; 2],
    },
    /// The running events of the server, in place of the ones the instance knows.
    Status(Arc<Vec<StatusLine>>),
    /// The registration of an event opened, or its start comes nearer (`event_notify`).
    Announce(Announcement),
    /// Count the kills for the hunting race by these rules; `None` = no race runs (Task 31).
    Hunt(Option<HuntRules>),
    /// Who holds the castle, for the game state (Task 26); an instance starts with nobody.
    Castle(CastleOwner),
    /// Where the instance sends what its players ask of the events: before anything else.
    Connect(EventReporter),
    /// How is this player? The answer is dropped when it is not here.
    Ask {
        /// The player.
        character: CharacterId,
        /// Where the answer goes.
        reply: oneshot::Sender<PlayerFacts>,
    },
    /// What a player of the instance is told about its registration.
    Registration {
        /// The player.
        character: CharacterId,
        /// What.
        notice: RegistrationNotice,
    },
    /// The lucky draw (Task 30a).
    Lucky(LuckyInput),
    /// The ranking service speaks, not the director (Phase 7 Task 25).
    Ranking(RankingInput),
}

/// What the director tells an instance of the lucky draw ([`crate::world::event::lucky_draw`]).
#[derive(Debug, Clone, PartialEq)]
pub enum LuckyInput {
    /// The player asks for a ticket over the clan socket: the server's desk hands it on.
    Ask(CharacterId),
    /// The player has a seat and pays for it now.
    Pay(Box<LuckyPayment>),
    /// What became of the player's request, with the tickets it has now.
    Result {
        /// The player.
        character: CharacterId,
        /// The client's code; `None` = nothing was asked, only the tickets changed (the draw is over).
        code: Option<LuckyDrawResultType>,
        /// Its tickets; `None` = they did not change.
        tickets: Option<u32>,
    },
}

/// The payment of a held seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuckyPayment {
    /// The round.
    pub run: EventRunId,
    /// The seat.
    pub hold: SeatHold,
    /// The most tickets of one player.
    pub limit: u32,
}

/// The event scripts of one instance, on their way to it. They are made off the tick.
pub struct NewScripts(pub Box<dyn EventScripts>);

impl std::fmt::Debug for NewScripts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NewScripts")
    }
}

/// The run an instance takes over.
#[derive(Debug, Clone)]
pub struct Attach {
    /// What it is.
    pub setup: Arc<RunSetup>,
    /// Where the instance reports.
    pub reports: EventReporter,
}

/// A running event, as the status map lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    /// The event.
    pub event: EventId,
    /// Its name.
    pub name: String,
    /// The zone it runs in; `None` = everywhere, also an event in rooms of its own.
    pub zone: Option<ZoneId>,
    /// Its end; `None` = no fixed length.
    pub ends: Option<Instant>,
    /// Its module: the bingo belongs to the seasonal event ([`crate::daily::bingo`]).
    pub module: EventModuleKind,
    /// The occurrence: the season of the bingo card.
    pub run: EventRunId,
    /// Whether the client's status map lists it: the New Year is not listed (recording of 2026-12-22), but its
    /// line reaches the instances for the bingo.
    pub is_listed: bool,
}

/// A notice before an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// The event.
    pub event: EventId,
    /// Its name.
    pub name: String,
    /// Minutes until it starts.
    pub minutes: u32,
}

/// From an instance to the director.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventReport {
    /// A room has its result. Nothing is paid yet.
    Finished(Box<RoomResult>),
    /// An attached run has nothing left to do in this instance.
    Done {
        /// Which.
        run: RunKey,
        /// Where.
        instance: InstanceId,
    },
    /// What an attached run must keep over a restart changed.
    Memory {
        /// Which.
        run: RunKey,
        /// What.
        memory: RunMemory,
    },
    /// A client asks about a registration.
    Registration {
        /// The player.
        by: CharacterId,
        /// What; never [`RegistrationRpc::Escape`].
        request: RegistrationRpc,
    },
    /// A player asks for a ticket of the lucky draw.
    LuckyJoin {
        /// The player.
        by: CharacterId,
        /// Its king's title adds a ticket to the bought one.
        has_free_ticket: bool,
    },
    /// What became of the payment of a seat.
    LuckyPaid {
        /// The round.
        run: EventRunId,
        /// The seat.
        hold: HoldId,
        /// The player.
        character: CharacterId,
        /// The code of the refusal; `None` = the ticket is paid.
        refused: Option<LuckyDrawResultType>,
    },
    /// A player leaves a room for good, by itself or because it was away for too long.
    Left {
        /// The room.
        room: EventRoomRunId,
        /// The player.
        character: CharacterId,
        /// It is still inside and asks to go home.
        is_inside: bool,
        /// The fight was not over: it counts as a leave.
        counts: bool,
    },
    /// What the kills of one tick are worth in the hunting race (Task 31).
    Hunted {
        /// The players and their points.
        points: Vec<(CharacterId, u32)>,
        /// The time of the tick.
        at: Timestamp,
    },
}

/// The result of a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomResult {
    /// The room.
    pub run: RunKey,
    /// The event.
    pub event: EventId,
    /// Who won.
    pub winner: Winner,
    /// The scores; `None` for a room without teams.
    pub scores: Option<[u32; 2]>,
    /// Who took part to the end and what each one reached; whoever is not here is not paid. Who is away is
    /// World's word, not the instance's: the service asks World (P9-283), so the result carries no such list.
    pub participants: Vec<Participant>,
}

/// Where an instance reports. Sending never waits.
#[derive(Debug, Clone)]
pub struct EventReporter(mpsc::UnboundedSender<EventReport>);

impl EventReporter {
    /// The reporter and the end the director reads. It stays short: a room sends one result, an attached
    /// run a report for each change of its numbers.
    pub fn channel() -> (Self, mpsc::UnboundedReceiver<EventReport>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (Self(sender), receiver)
    }

    /// Sends `report`. A director that is gone writes nothing any more; the next boot closes what is open.
    pub fn send(&self, report: EventReport) {
        if self.0.send(report).is_err() {
            tracing::warn!("event report without a director dropped");
        }
    }
}
