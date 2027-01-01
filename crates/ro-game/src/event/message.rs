//! What the event director ([`crate::world::event::service`]) and the instances tell each other (R-ARCH-3).
//!
//! The director sends [`EventInput`]s into the queue of an instance; an instance answers with
//! [`EventReport`]s on a channel of the director that never waits and never drops: a lost result would be a
//! reward nobody gets.

use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;
use ro_content::event::definition::EventModuleKind;
use ro_content::lucky_draw::EntryChoice;
use ro_db::{EventRoomRunId, EventRunId, RunMemory};
use ro_protocol::enums::LuckyDrawResultType;
use ro_util::{CharacterId, EventId, ItemId, ZoneId};
use tokio::sync::{mpsc, oneshot};

use super::castle_war::owner::CastleOwner;
use super::collection_race::hunt::HuntRules;
use super::collection_race::plus::CollectionRaceRpc;
use super::collection_race::progress::RaceEvent;
use super::collection_race::race::{RaceWatch, RacerFacts};
use super::notice::EventCall;
use super::registration::{PlayerFacts, RegistrationNotice, RegistrationRpc};
use super::run::{RunKey, RunSetup};
use super::script::{EventScripts, Winner};
use crate::instance::InstanceId;
use crate::reward::choice::Participant;
use crate::world::event::lucky_draw::details::LuckyDetails;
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
    /// The item lines each member was paid with the result, for its gift window (`GiftWidget`); sent after
    /// [`Self::Paid`].
    Gifts {
        /// Which.
        run: RunKey,
        /// Per member, its item lines; a member without one is not listed.
        gifts: Vec<(CharacterId, Vec<ro_db::RewardItem>)>,
    },
    /// The winners of the room's pool, each with the line it won (P9-556), for
    /// `Client_GiveResultEventCompeteMatchReward`; sent after [`Self::Paid`], only when somebody won.
    PoolWinners {
        /// Which.
        run: RunKey,
        /// The winners in the order of the draws.
        winners: Vec<(CharacterId, ro_content::event::reward::PoolLine)>,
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
    /// The registration of an event opened (the join window, `event_notify`), or its start comes nearer (a line).
    Announce(Announcement),
    /// The registration of an event closed or the event was called off: the join windows of the players here close,
    /// except those of `spare` (registered, on their way into a room).
    CloseWindows {
        /// The event.
        event: EventId,
        /// Its name.
        name: String,
        /// The players whose window stays.
        spare: Vec<CharacterId>,
    },
    /// Count the kills for the hunting race by these rules; `None` = no race runs (Task 31).
    Hunt(Option<HuntRules>),
    /// What the running Collection Race Plus counts; `None` = no race runs (K391 (1)).
    Race(Option<Arc<RaceWatch>>),
    /// A record of the Collection Race Plus for a player of the instance; dropped when it is not here.
    RaceTell {
        /// The player.
        character: CharacterId,
        /// The record.
        call: Box<EventCall>,
    },
    /// Who holds the castle, for the game state (Task 26); an instance starts with nobody.
    Castle(CastleOwner),
    /// The status of Sevenfold, as every client is told it (K390 (3)); `None` = no occurrence ran yet.
    Sevenfold(Option<super::sevenfold::SevenfoldView>),
    /// The status of the castle war, as every client is told it, with its zone (K390 (3)); `None` = no war ran yet.
    CastleWar(Option<super::castle_war::war::CastleWarView>),
    /// What the instances need of the Five Clan crystal (K394); `None` = no fight ran yet.
    FiveClan(Option<super::five_clan::FiveClanView>),
    /// A crystal of the Five Clan fight fell: every player of its clan in the fight's zone dies (K394).
    FiveClanFall {
        /// The clan of the crystal's base.
        clan: ro_util::ClanId,
    },
    /// The war, or the Five Clan fight, refuses this player its zone: it is sent out (K390 (3), K394).
    PutOut {
        /// The player.
        character: CharacterId,
    },
    /// The castle war takes no part of these clans any more (the owner's players brought another alliance than the
    /// stored one: [`super::castle_war::war::CastleWar::take_put_out`]): their players with a seat in it are sent out
    /// of its zone.
    PutOutClans {
        /// The clans.
        clans: Vec<ro_util::ClanId>,
    },
    /// The Sevenfold gate window asks to take this player into the Sevenfold zone (`event-action` `travel_request` on the
    /// clan socket, RE 15cb255dc): the instance asks the director ([`EventReport::SevenfoldTravel`]).
    SevenfoldTravel {
        /// The player.
        character: CharacterId,
    },
    /// The director lets the player into the Sevenfold zone: it goes to its nation's arrival in `zone`, as through a
    /// gate.
    SevenfoldGo {
        /// The player.
        character: CharacterId,
        /// The Sevenfold zone.
        zone: ZoneId,
    },
    /// What the Sevenfold gate window shows (`event-action` `get_info`, RE 9ec40555f), from the status the instance
    /// was told last; the answer is dropped where no Sevenfold event is defined.
    SevenfoldInfo {
        /// Where the answer goes.
        reply: oneshot::Sender<super::sevenfold::GateInfo>,
    },
    /// The director keeps the player out of the Sevenfold zone: a line of the system channel says why.
    SevenfoldRefused {
        /// The player.
        character: CharacterId,
        /// Why.
        refusal: super::sevenfold::EntryRefusal,
    },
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
    Ask {
        /// The player.
        character: CharacterId,
        /// The entry option its join names (RE E8); `None` = the join named none.
        choice: Option<EntryChoice>,
    },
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
    /// The round the player held tickets of was drawn (K403 (1), matrix-86 #67): `Client_LuckyDrawRollingResult`.
    Rolled(CharacterId),
    /// The details of the running round for the player's window (`GetLuckyDrawDetails`).
    Details {
        /// The player.
        character: CharacterId,
        /// The round; `None` = none sells tickets.
        details: Option<Box<LuckyDetails>>,
        /// The request's `IsRefresh`, repeated.
        is_refresh: bool,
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
    /// The entry option that pays, checked against the draw (K410 (5), RE E8);
    /// [`ro_content::lucky_draw::COIN_ITEM`] = the gold.
    pub option: ItemId,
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
    /// line reaches the instances for the bingo. A lucky draw is not listed either (recording of 2026-12-25: it has
    /// its own window), but its line reaches them for the Kill Coin.
    pub is_listed: bool,
}

/// How a notice before an event reaches the player (K419, user 2026-12-31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// s2c 0x37 `event_notify`: the client opens its join window and counts the seconds down. Only at the opening of
    /// the registration, and for a player that comes, or may enter, while it is open.
    JoinWindow,
    /// A system line in the chat window: the notices before the registration opens and the later ones.
    Line,
}

/// A notice before an event. The instance tells it only to the players that may enter the event (user 2026-12-31,
/// [`crate::world::event::registration::admits`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// The event.
    pub event: EventId,
    /// Its name.
    pub name: String,
    /// Seconds until it starts. The client counts its join window down from this number as seconds
    /// (`EventJoin_C.EventRegEndSeconds`), whatever the name of its parameter (`FinisMinutes`) says: a notice of
    /// minutes closed after as many seconds (user 2026-12-31).
    pub seconds: u32,
    /// The join window or a line.
    pub kind: NoticeKind,
    /// The one player it is for, who came while the registration is open; `None` = every player of the instance.
    pub to: Option<CharacterId>,
}

/// From an instance to the director.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventReport {
    /// The Sevenfold monument fell to the last hit of a player of this clan and nation (K390 (3)); the director's
    /// machine takes the first one only.
    /// A player entered the castle war's zone and asks for its seat (K390 (3)); a refusal puts it out.
    WarEntry {
        /// The player.
        character: CharacterId,
        /// Where it is.
        instance: crate::instance::InstanceId,
        /// Its clan and the clan's name; `None` = it has none.
        clan: Option<(super::castle_war::war::WarClan, String)>,
        /// A punishment keeps it out of the war.
        is_punished: bool,
    },
    /// A player stands in the Sevenfold zone while the occurrence runs and asks for its place (P11-098); a refusal puts
    /// it out.
    SevenfoldEntry {
        /// The player.
        character: CharacterId,
        /// Where it is.
        instance: crate::instance::InstanceId,
        /// Its clan; `None` = it has none.
        clan: Option<ro_util::ClanId>,
        /// Its nation.
        nation: ro_content::Nation,
        /// A punishment keeps it out of Sevenfold (kind 29, `PunishmentSevenFold`).
        is_punished: bool,
    },
    /// A player outside the Sevenfold zone asks to be taken in by the gate window (BATCH18-G); the director answers
    /// [`EventInput::SevenfoldGo`] or [`EventInput::SevenfoldRefused`]. Its place is taken on its arrival
    /// ([`Self::SevenfoldEntry`]).
    SevenfoldTravel {
        /// The player.
        character: CharacterId,
        /// Where it is.
        instance: crate::instance::InstanceId,
        /// Its clan; `None` = it has none.
        clan: Option<ro_util::ClanId>,
        /// Its nation.
        nation: ro_content::Nation,
        /// A punishment keeps it out of Sevenfold (kind 29, `PunishmentSevenFold`).
        is_punished: bool,
    },
    /// A player with a place left the Sevenfold zone.
    SevenfoldLeft {
        /// The player.
        character: CharacterId,
    },
    /// A player of this clan left the castle war's zone.
    WarLeft {
        /// The clan.
        clan: ro_util::ClanId,
    },
    /// A player entered the Five Clan fight's zone and asks for its clan's base (K394); a refusal puts it out.
    FiveClanEntry {
        /// The player.
        character: CharacterId,
        /// Where it is.
        instance: crate::instance::InstanceId,
        /// Its clan; `None` = it has none.
        clan: Option<super::five_clan::FiveClanEntrant>,
        /// A punishment keeps it out of the fight.
        is_punished: bool,
    },
    /// A player of this clan left the Five Clan fight's zone.
    FiveClanLeft {
        /// The clan.
        clan: ro_util::ClanId,
    },
    /// The crystal of this base of the Five Clan fight was destroyed (K394).
    FiveClanCrystal {
        /// The base, 1 = the first.
        base: u8,
    },
    /// A player died on the Five Clan fight's map: it costs a death right.
    FiveClanDeath {
        /// The player.
        character: CharacterId,
        /// Where it is.
        instance: crate::instance::InstanceId,
    },
    /// The boss of the Five Clan fight has this share of its health, percent, lower than before.
    FiveClanBoss {
        /// Percent of its health.
        percent: u8,
    },
    /// The boss of the Five Clan fight died to a player of this clan; `None` = to nobody of a clan.
    FiveClanBossDied {
        /// The killer's clan.
        clan: Option<ro_util::ClanId>,
    },
    /// A player of this clan destroyed the castle's crystal (K390 (3)).
    CrystalDestroyed {
        /// The clan.
        clan: ro_util::ClanId,
    },
    MonumentFell {
        /// The clan and nation of the hitter.
        owner: super::sevenfold::Owner,
        /// The name of its clan; empty without one.
        owner_clan_name: String,
    },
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
        /// The entry option the join names (RE E8); `None` = none named (the zone's ticket request).
        choice: Option<EntryChoice>,
    },
    /// A player's window asks for the details of the running round (`GetLuckyDrawDetails`).
    LuckyDetails {
        /// The player.
        by: CharacterId,
        /// The request's `IsRefresh`, repeated in the answer.
        is_refresh: bool,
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
    /// The Collection Race Plus (K391 (1)).
    Race(RaceReport),
}

/// What an instance tells the event service of the Collection Race Plus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaceReport {
    /// A request of the race window, with what the instance knows of the player.
    Request {
        /// The player.
        character: CharacterId,
        /// What it asks.
        request: CollectionRaceRpc,
        /// Its level, gear and professions now.
        facts: RacerFacts,
    },
    /// What the players of one tick did that the race counts.
    Did(Vec<RaceDeed>),
}

/// Something a player did that the race counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceDeed {
    /// The player.
    pub character: CharacterId,
    /// What.
    pub event: RaceEvent,
    /// Its party size then, 1 = alone.
    pub party_size: usize,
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
