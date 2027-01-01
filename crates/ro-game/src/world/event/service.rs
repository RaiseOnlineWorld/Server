//! The event service (Phase 7 Task 5): the one task that owns the [`Director`] and carries out what it
//! decides. It writes the rows of the occurrences, opens their rooms, tells the instances which events run
//! ([`crate::event::message`]) and takes their results; the operators and the game masters speak to it
//! through [`EventDirectorHandle`].
//!
//! **One after the other.** The actions of the director are carried out in their order, each to its end. A
//! write that fails for a passing reason is tried again until the database answers; meanwhile nothing starts
//! and nothing ends, and the running events go on in their instances, which keep their own clocks.
//!
//! **What runs where is compared, not announced.** Once a second the service looks which instances exist and
//! which events each of them should run, and tells the difference (`service/instances.rs`). So a channel that opens in the middle of
//! an event gets it with the time that is left, and a message an instance could not take is sent again.
//!
//! **The boot** ([`EventService::boot`]) runs before anybody can log in, after the rooms of the last run were
//! released ([`super::release_rooms_of_last_run`]): it closes or resumes the open occurrences, then looks at
//! the starts that were missed.
//!
//! **An occurrence with rooms** is over when its last room is. Its planned time closes nobody's room: a room
//! begins later than its occurrence and may stand still in a pause.
//!
//! **Who takes part** in an occurrence with rooms registers for it (`service/registration.rs`, Task 14).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::Content;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::{EventModuleKind, RunMode};
use ro_content::event::schedule::ChannelScope;
use ro_db::{
    BonusPlace, DbError, EndReason, EventRoomRunId, EventRunId, EventStateKey, NewEventRun,
    OpenRunError, RunMemory, RunStart,
};
use ro_protocol::enums::EevtRoomStatement;
use ro_util::{ClanId, Clock, EventId, ZoneId};
use tokio::sync::{mpsc, oneshot};
use tokio::time::MissedTickBehavior;

use self::castle_tax::{CastleTax, TaxedCastle, heard_tax};
use super::bonus::BonusRuns;
use super::director::{
    Director, DirectorAction, DirectorRules, EndCause, LeftRound, Moment, OpenAnswer, RunOrigin,
    RunScope, RunTicket, StoredRun,
};
use super::hunt_ledger::HuntLedger;
use super::keeper::{RoomKeeper, retried};
use super::lucky_ledger::LuckyLedger;
use super::race_ledger::RaceLedger;
use super::runs::RunLedger;
use super::schedule::EventZone;
use crate::event::castle_war::owner::CastleOwner;
use crate::event::castle_war::tax::CollectedTax;
use crate::event::message::{EventReport, EventReporter, NoticeKind};
use crate::event::module::is_built;
use crate::event::script::EventScriptSource;
use crate::world::WorldHandle;
use crate::world::room_moves::wall_time;

mod castle_tax;
mod collection_race;
mod handle;
mod hunting;
mod instances;
mod lucky;
mod lucky_details;
mod registration;
mod rooms;
mod world_events;
mod world_five_clan;
mod world_sevenfold;
mod world_war;

pub use handle::{EventCommandError, EventCommands, EventDirectorHandle, EventLine, Stopped};

use collection_race::Racing;
use handle::Command;
use hunting::Hunting;
use instances::Known;
use lucky::Lucky;
use registration::Registrations;
use rooms::Room;
use world_events::WorldEvents;

/// How often the director looks at the clock.
const TICK: Duration = Duration::from_secs(1);
/// The wait before a start whose write was not answered is looked up and tried again.
const OPEN_RETRY: Duration = Duration::from_secs(1);
/// `channel_number` of a state that belongs to the whole zone.
const WHOLE_ZONE: i16 = 0;
/// A notice's minutes in seconds.
const SECONDS_PER_MINUTE: u64 = 60;

/// What the service needs.
pub struct EventDeps {
    /// World.
    pub world: WorldHandle,
    /// Opens, pays and closes the rooms.
    pub rooms: Arc<RoomKeeper>,
    /// The records of the occurrences.
    pub runs: Arc<dyn RunLedger>,
    /// The content.
    pub content: Arc<Content>,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// Draws the random gaps of the schedules and the pools of the rewards.
    pub rng: Box<dyn rand::Rng + Send>,
    /// The rounds of the lucky draw.
    pub lucky: Arc<dyn LuckyLedger>,
    /// The scores of the hunting race.
    pub hunts: Arc<dyn HuntLedger>,
    /// The state of the Collection Race Plus (K391 (1)).
    pub races: Arc<dyn RaceLedger>,
    /// Hears of every lucky draw whose tickets changed or that ended: the clan sockets show it. `None` = nobody.
    pub lucky_news: Option<mpsc::UnboundedSender<EventRunId>>,
    /// Hears whether a war of the castles runs, at each start and end of one: the clans refuse alliance
    /// changes meanwhile (Phase 6 Task 13, P9-415). `None` = nobody.
    pub castle_war_news: Option<mpsc::UnboundedSender<bool>>,
    /// The tax of the market's committed sales, whose share the castle's owner gets (Phase 7 Task 23b, P9-491).
    /// `None` = no market tells it.
    pub taxes: Option<mpsc::UnboundedReceiver<CollectedTax>>,
    /// The clans that were disbanded, as the clans' owner tells them (K425 (b)): a running castle war frees the castle
    /// of a disbanded owner. `None` = nobody tells.
    pub disbands: Option<mpsc::UnboundedReceiver<ClanId>>,
    /// Draws the seeds of the lucky draw and the serials of its box items: unguessable, unlike `rng`.
    pub seeds: Box<dyn rand::CryptoRng + Send>,
    /// The market's owner of the My Orders boxes, told to read a box again after a lucky draw put its prizes or
    /// refunds there (K409 (9)). `None` = no market (it reads every box at its start).
    pub boxes: Option<Arc<dyn crate::social::clan::BoxKeeper>>,
    /// The scripts of the events, for each instance its own.
    pub scripts: Arc<dyn EventScriptSource>,
    /// The zone the calendar counts in.
    pub zone: EventZone,
    /// The events that can run nowhere on this server (no room endpoint, no channel of their zone, or a zone without a
    /// wire number; K399 (1)): they are never announced, and a start is refused.
    pub closed: BTreeSet<EventId>,
}

/// An occurrence that runs.
struct Live {
    run: EventRunId,
    event: EventId,
    /// The schedule that started it; `None` = an operator or a script.
    schedule: Option<i16>,
    scope: RunScope,
    ends: Option<Instant>,
    /// What its script kept, as the instances last said.
    memory: RunMemory,
    /// The memory is not written yet.
    is_memory_dirty: bool,
    /// The instances that have nothing left to do for it.
    done: BTreeSet<crate::instance::InstanceId>,
    /// Its rooms that are not closed.
    rooms: BTreeSet<EventRoomRunId>,
    /// Its time is over and only its rooms still run.
    waits_for_rooms: bool,
}

/// The service (module documentation).
pub struct EventService {
    deps: EventDeps,
    director: Director,
    commands: mpsc::Receiver<Command>,
    reports: mpsc::UnboundedReceiver<EventReport>,
    reporter: EventReporter,
    live: BTreeMap<RunTicket, Live>,
    rooms: BTreeMap<EventRoomRunId, Room>,
    known: Known,
    bonuses: BonusRuns,
    registrations: Registrations,
    /// The rates game masters gave to bonus events that have not started yet.
    rates: BTreeMap<RunTicket, u16>,
    lucky: Lucky,
    hunting: Hunting,
    racing: Racing,
    /// Who holds the castle, for the game states (Task 26); read at the boot.
    castle: CastleOwner,
    /// The world events this service runs itself (K390 (3)).
    world_events: WorldEvents,
    /// The castle owner's share of the tax (P9-491).
    castle_tax: CastleTax,
    /// Where the market tells the tax of its sales (taken out of [`EventDeps::taxes`]).
    taxes: Option<mpsc::UnboundedReceiver<CollectedTax>>,
    /// Where the clans tell their disbands (taken out of [`EventDeps::disbands`]).
    disbands: Option<mpsc::UnboundedReceiver<ClanId>>,
    /// The castle war whose row names [`Self::castle`]'s owner: read at the boot, or the war whose winner the service
    /// wrote; `None` = no row names an owner.
    castle_row: Option<(EventId, Option<ZoneId>)>,
}

/// The reason in the row of an occurrence.
const fn reason_of(cause: EndCause) -> EndReason {
    match cause {
        EndCause::Completed => EndReason::Completed,
        EndCause::Stopped => EndReason::Stopped,
        EndCause::Cancelled => EndReason::Cancelled,
        EndCause::ServerStop => EndReason::ServerStop,
    }
}

fn state(statement: EevtRoomStatement) -> i16 {
    i16::from(u8::from(statement))
}

/// The one channel a scope names, as the row holds it.
fn channel_of(scope: RunScope) -> Option<i16> {
    match scope.channels {
        ChannelScope::All => None,
        ChannelScope::Main => Some(1),
        ChannelScope::One(channel) => Some(channel),
    }
}

impl EventService {
    /// Reads what the last run of the server left, settles it and catches up with the calendar (module
    /// documentation). The service runs only once [`Self::run`] is spawned.
    ///
    /// # Errors
    /// [`DbError`]: the server must not let players in then.
    pub async fn boot(mut deps: EventDeps, commands: EventCommands) -> Result<Self, DbError> {
        for event in deps.content.events.definitions() {
            if event.is_enabled
                && !is_built(event.module)
                && event.module != EventModuleKind::Dungeon
            {
                tracing::info!(
                    event_id = event.id.0,
                    event = %event.code,
                    module = event.module.name(),
                    "the event stays off: its module is not built"
                );
            }
        }
        let schedules = lucky::schedules(&deps.content);
        let director = Director::new(
            deps.content
                .events
                .definitions()
                .filter(|event| is_built(event.module) && !deps.closed.contains(&event.id)),
            &schedules,
            deps.zone,
            DirectorRules::of(&deps.content.event_settings),
        );
        let (reporter, reports) = EventReporter::channel();
        let registrations = Registrations::new(&deps.world);
        let taxes = deps.taxes.take();
        let disbands = deps.disbands.take();
        let now = deps.clock.now();
        let mut service = Self {
            deps,
            director,
            commands: commands.0,
            reports,
            reporter,
            live: BTreeMap::new(),
            rooms: BTreeMap::new(),
            known: Known::default(),
            bonuses: BonusRuns::default(),
            registrations,
            rates: BTreeMap::new(),
            lucky: Lucky::default(),
            hunting: Hunting::default(),
            racing: Racing::default(),
            castle: CastleOwner::default(),
            world_events: WorldEvents::default(),
            castle_tax: CastleTax::new(None, None, now),
            taxes,
            disbands,
            castle_row: None,
        };
        let (castle, row, taxed) = castle_owner(&*service.deps.runs, &service.deps.content).await?;
        service.castle = castle;
        service.castle_row = row.map(|(event, zone)| (event, Some(zone)));
        service.castle_tax = CastleTax::new(taxed, castle.clan, now);
        let open = service.deps.runs.open_ones().await?;
        let stored: Vec<StoredRun> = open
            .iter()
            .map(|run| StoredRun {
                run_id: run.run.0,
                event: run.event,
                planned: run
                    .schedule_number
                    .zip(run.planned_start_at)
                    .map(|(number, planned)| (number, planned.as_second())),
                ends_at: run.ends_at.map(Timestamp::as_second),
                scope: RunScope::stored(run.zone, run.channel),
            })
            .collect();
        let latest = service
            .deps
            .runs
            .latest_planned()
            .await?
            .into_iter()
            .map(|start| {
                (
                    (start.event, start.schedule_number),
                    start.planned_start_at.as_second(),
                )
            })
            .collect();
        let now = service.moment();
        let actions = service
            .director
            .boot(&stored, &latest, now, &mut service.deps.rng);
        service.carry_out(actions).await;
        tracing::info!(
            found = stored.len(),
            running = service.live.len(),
            "events of the last run settled"
        );
        Ok(service)
    }

    /// Runs until every handle is gone, or [`EventDirectorHandle::shut_down`] was carried out.
    pub async fn run(mut self) {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                // Results before the clock, so that a room that finished is not stopped as one that did not.
                biased;
                Some(report) = self.reports.recv() => self.take_report(report).await,
                command = self.commands.recv() => match command {
                    Some(Command::ShutDown { done }) => {
                        self.shut_down().await;
                        let _ = done.send(());
                        return;
                    }
                    Some(command) => self.take_command(command).await,
                    None => return,
                },
                heard = self.registrations.hear() => self.take_heard(heard).await,
                Some(tax) = heard_tax(&mut self.taxes) => self.take_tax(tax),
                Some(clan) = world_war::heard_disband(&mut self.disbands) => self.clan_disbanded(clan).await,
                _ = tick.tick() => self.pass().await,
            }
        }
    }

    fn moment(&self) -> Moment {
        const MS_PER_S: i64 = 1_000;
        Moment {
            wall_seconds: self.deps.clock.unix_millis().div_euclid(MS_PER_S),
            monotonic: self.deps.clock.now(),
        }
    }

    fn wall(&self) -> Timestamp {
        wall_time(&*self.deps.clock)
    }

    /// Once a second: the calendar, then the rooms, then the instances.
    pub(super) async fn pass(&mut self) {
        let now = self.moment();
        let actions = self.director.tick(now, &mut self.deps.rng);
        self.carry_out(actions).await;
        self.close_finished_rooms().await;
        self.end_without_rooms().await;
        self.look_after_overdue_seats().await;
        self.write_memories().await;
        self.write_hunt_when_due().await;
        self.write_race_when_due().await;
        self.write_tax_when_due().await;
        self.world_events.advance(self.wall());
        self.end_world_event_when_over().await;
        self.end_war_when_over().await;
        self.end_five_clan_when_over().await;
        self.tell_instances().await;
    }

    // ------------------------------------------------------------------ what the director decides

    /// Carries out `actions` in order; what an answer brings comes right after the action it answers.
    async fn carry_out(&mut self, actions: Vec<DirectorAction>) {
        let mut waiting: VecDeque<DirectorAction> = actions.into();
        while let Some(action) = waiting.pop_front() {
            if let DirectorAction::RegistrationOpened { ticket, .. } = &action {
                // The opening tells the players the time as well: a notice of the same moment says nothing new.
                let is_same = |next: &DirectorAction| matches!(next, DirectorAction::Notice { ticket: of, .. } if of == ticket);
                if waiting.front().is_some_and(is_same) {
                    waiting.pop_front();
                }
            }
            let next = self.carry_out_one(action).await;
            for action in next.into_iter().rev() {
                waiting.push_front(action);
            }
        }
    }

    async fn carry_out_one(&mut self, action: DirectorAction) -> Vec<DirectorAction> {
        match action {
            DirectorAction::RegistrationOpened {
                ticket,
                event,
                starts_in_seconds,
            } => {
                tracing::info!(event_id = event.0, starts_in_seconds, "registration opened");
                self.open_registration(ticket, event);
                // K419: the join window opens with the registration.
                self.announce(event, starts_in_seconds, NoticeKind::JoinWindow)
                    .await;
                Vec::new()
            }
            DirectorAction::Notice {
                ticket,
                event,
                minutes_left,
            } => {
                // K419: the notices before the opening, and the later ones, are a system line; the time the
                // director awaits, else the notice's minutes.
                let seconds = self
                    .seconds_until_start(ticket)
                    .unwrap_or_else(|| u64::from(minutes_left).saturating_mul(SECONDS_PER_MINUTE));
                self.announce(event, seconds, NoticeKind::Line).await;
                Vec::new()
            }
            DirectorAction::OpenRun {
                ticket,
                event,
                origin,
                scope,
                exclusive_group,
                seconds,
            } => {
                let start = Start {
                    event,
                    origin,
                    scope,
                    exclusive_group,
                    seconds,
                };
                self.open_run(ticket, start).await
            }
            DirectorAction::RunStarted { ticket, event } => self.run_started(ticket, event).await,
            DirectorAction::EndRun {
                ticket,
                event,
                cause,
            } => {
                self.end_run(ticket, event, cause).await;
                Vec::new()
            }
            DirectorAction::NotStarted { ticket, event, why } => {
                tracing::info!(
                    event_id = event.0,
                    why = why.map(|why| why.to_string()),
                    "event does not take place"
                );
                self.rates.remove(&ticket);
                self.live.remove(&ticket);
                self.call_off_registration(ticket).await;
                Vec::new()
            }
            DirectorAction::ResumeRun {
                run_id,
                ticket,
                event,
                schedule,
            } => {
                self.resume_run(EventRunId(run_id), ticket, event, schedule)
                    .await;
                if self.is_lucky(event) {
                    return self.resume_round(EventRunId(run_id), ticket).await;
                }
                if self.is_hunt(event) {
                    return self.begin_hunt(ticket, event).await;
                }
                if self.is_race(event) {
                    return self.begin_race(ticket, event).await;
                }
                Vec::new()
            }
            DirectorAction::CloseStored {
                run_id,
                event,
                round,
            } => {
                if round != LeftRound::Nothing
                    && !self
                        .settle_left_round(EventRunId(run_id), round == LeftRound::PayBack)
                        .await
                {
                    // Its row stays open: the next boot tries again.
                    return Vec::new();
                }
                if round == LeftRound::Draw
                    && self.is_hunt(event)
                    && !self.pay_hunt(EventRunId(run_id), event).await
                {
                    return Vec::new();
                }
                self.close_row(EventRunId(run_id), EndReason::ServerStop)
                    .await;
                tracing::info!(
                    event_id = event.0,
                    run_id,
                    "occurrence of the last run closed"
                );
                Vec::new()
            }
        }
    }

    /// Writes the row of an occurrence and tells the director what became of it.
    async fn open_run(&mut self, ticket: RunTicket, start: Start) -> Vec<DirectorAction> {
        let now = self.deps.clock.now();
        let at = self.wall();
        let Start {
            event,
            origin,
            scope,
            exclusive_group,
            seconds,
        } = start;
        if !self.store_rate(ticket, event, scope, at).await {
            return self.director.opened(ticket, OpenAnswer::Failed);
        }
        let draw = self.is_lucky(event).then(|| self.draw_for(&origin));
        let schedule = match origin {
            RunOrigin::Schedule { number, .. } => Some(number),
            RunOrigin::Operator { .. } | RunOrigin::Script => None,
        };
        if draw == Some(None) {
            tracing::warn!(event_id = event.0, "no lucky draw is set up for this start");
            return self.director.opened(ticket, OpenAnswer::Failed);
        }
        let length = seconds
            .and_then(|s| u64::try_from(s).ok())
            .map(Duration::from_secs);
        let new = NewEventRun {
            event,
            start: match origin {
                RunOrigin::Schedule { number, planned_at } => {
                    match Timestamp::from_second(planned_at) {
                        Ok(planned_start_at) => RunStart::Schedule {
                            number,
                            planned_start_at,
                        },
                        Err(error) => {
                            tracing::error!(event_id = event.0, %error, "planned start is no date");
                            return self.director.opened(ticket, OpenAnswer::Failed);
                        }
                    }
                }
                RunOrigin::Operator { user } => RunStart::Admin { user },
                RunOrigin::Script => RunStart::Script,
            },
            zone: scope.zone,
            channel: channel_of(scope),
            exclusive_group,
            state: state(EevtRoomStatement::Running),
            ends_at: length.and_then(|length| at.checked_add(length).ok()),
            at,
        };
        let answer = match self.write_run(&new).await {
            Ok(run) => {
                let live = Live {
                    run,
                    event,
                    schedule,
                    scope,
                    ends: length.map(|length| crate::deadline::lock_until(now, length)),
                    memory: RunMemory::default(),
                    is_memory_dirty: false,
                    done: BTreeSet::new(),
                    rooms: BTreeSet::new(),
                    waits_for_rooms: false,
                };
                self.live.insert(ticket, live);
                self.tell_castle_war(event);
                self.begin_world_event(ticket, event);
                if let Some(draw) = draw.flatten() {
                    self.open_round(run, ticket, draw, new.ends_at).await;
                }
                tracing::info!(event_id = event.0, run_id = run.0, "event started");
                OpenAnswer::Opened
            }
            Err(answer) => answer,
        };
        self.director.opened(ticket, answer)
    }

    /// Opens the row of `new`. A write whose answer was lost is looked up before it is tried again, so an
    /// occurrence never has two rows and is never given up while it has one.
    async fn write_run(&mut self, new: &NewEventRun) -> Result<EventRunId, OpenAnswer> {
        let mut was_lost = false;
        loop {
            let error = match self.deps.runs.open(new).await {
                Ok(run) => return Ok(run),
                Err(refusal @ (OpenRunError::AlreadyRan | OpenRunError::GroupBusy)) if was_lost => {
                    // Perhaps the row in the way is the one of the lost answer.
                    let own = retried("lookup of an event start", || self.deps.runs.written(new))
                        .await
                        .flatten();
                    return own.ok_or(match refusal {
                        OpenRunError::GroupBusy => OpenAnswer::GroupBusy,
                        _ => OpenAnswer::AlreadyRan,
                    });
                }
                Err(OpenRunError::AlreadyRan) => return Err(OpenAnswer::AlreadyRan),
                Err(OpenRunError::GroupBusy) => return Err(OpenAnswer::GroupBusy),
                Err(OpenRunError::Db(error)) => error,
            };
            if !error.is_transient() {
                tracing::error!(event_id = new.event.0, %error, "event start refused by the database");
                return Err(OpenAnswer::Failed);
            }
            tracing::warn!(event_id = new.event.0, %error, "event start not answered; looked up and tried again");
            was_lost = true;
            tokio::time::sleep(OPEN_RETRY).await;
            let written = retried("lookup of an event start", || self.deps.runs.written(new))
                .await
                .flatten();
            if let Some(run) = written {
                return Ok(run);
            }
        }
    }

    /// The row stands: the event begins.
    async fn run_started(&mut self, ticket: RunTicket, event: EventId) -> Vec<DirectorAction> {
        let Some(definition) = self.deps.content.events.definition(event) else {
            return self.director.stop(ticket, EndCause::Cancelled);
        };
        if let EventConfig::Bonus(config) = definition.config {
            let percent = self.rates.remove(&ticket);
            self.begin_bonus(ticket, config, percent).await;
            return Vec::new();
        }
        if definition.module == EventModuleKind::LuckyDraw && !self.lucky.has(ticket) {
            tracing::error!(
                event_id = event.0,
                "a lucky draw without its round is cancelled"
            );
            return self.director.stop(ticket, EndCause::Cancelled);
        }
        if matches!(definition.config, EventConfig::HuntingRace(_)) {
            return self.begin_hunt(ticket, event).await;
        }
        if matches!(definition.config, EventConfig::CollectionRace(_)) {
            return self.begin_race(ticket, event).await;
        }
        if definition.run_mode == RunMode::Instance {
            let (inside, registered) = self.open_rooms(ticket, event).await;
            let has_room = !inside.is_empty();
            let is_anyone_left_out = registered
                .iter()
                .any(|character| !inside.contains(character));
            // K419: the windows the registration's close spared for the registered close too, but for those on
            // the way into a room (review world-2: not ready, no place in a team, or kept outside at the start).
            // The close goes to every instance, so it is sent only when somebody was left out.
            if !has_room || is_anyone_left_out {
                self.close_windows(event, inside).await;
            }
            if has_room {
                return Vec::new();
            }
            tracing::info!(event_id = event.0, "no room opened: the event is cancelled");
            return self.director.stop(ticket, EndCause::Cancelled);
        }
        // Attached: the next comparison brings it to its instances.
        self.tell_instances().await;
        Vec::new()
    }

    /// An occurrence of the last run goes on.
    async fn resume_run(
        &mut self,
        run: EventRunId,
        ticket: RunTicket,
        event: EventId,
        schedule: Option<i16>,
    ) {
        let Some((scope, ends)) = self.director.place_of(ticket) else {
            return;
        };
        let key = memory_key(event, scope);
        let memory = retried("memory of an event", || self.deps.runs.memory(key, run))
            .await
            .unwrap_or_default();
        self.live.insert(
            ticket,
            Live {
                run,
                event,
                schedule,
                scope,
                ends,
                memory,
                is_memory_dirty: false,
                done: BTreeSet::new(),
                rooms: BTreeSet::new(),
                waits_for_rooms: false,
            },
        );
        tracing::info!(
            event_id = event.0,
            run_id = run.0,
            "event goes on after the restart"
        );
        self.tell_castle_war(event);
        self.begin_world_event(ticket, event);
        let config = self
            .deps
            .content
            .events
            .definition(event)
            .map(|definition| definition.config.clone());
        if let Some(EventConfig::Bonus(config)) = config {
            let place = bonus_place(event, scope);
            let percent = retried("rate of a bonus event", || self.deps.runs.rate(place))
                .await
                .flatten();
            self.begin_bonus(ticket, config, percent).await;
        }
    }

    /// Ends an occurrence: its instances or rooms first, then its row.
    async fn end_run(&mut self, ticket: RunTicket, event: EventId, cause: EndCause) {
        let has_rooms = self
            .live
            .get(&ticket)
            .is_some_and(|live| !live.rooms.is_empty());
        if has_rooms && cause == EndCause::Completed {
            // Its rooms end by themselves; the row waits for the last one.
            if let Some(live) = self.live.get_mut(&ticket) {
                live.waits_for_rooms = true;
            }
            return;
        }
        if has_rooms {
            self.stop_rooms_of(ticket, reason_of(cause)).await;
        }
        self.bonuses.end(ticket);
        let Some(live) = self.live.remove(&ticket) else {
            self.director.closed(ticket);
            return;
        };
        self.tell_castle_war(event);
        self.end_race(ticket).await;
        self.world_events.end(ticket);
        // The instances let go of it before its row closes.
        self.tell_instances().await;
        let is_settled = if self.is_hunt(event) {
            self.end_hunt(ticket, live.run, event, cause).await
        } else {
            !self.is_lucky(event) || self.end_round(ticket, live.run, cause).await
        };
        if is_settled {
            self.close_row(live.run, reason_of(cause)).await;
        }
        self.director.closed(ticket);
        tracing::info!(
            event_id = event.0,
            run_id = live.run.0,
            ?cause,
            "event ended"
        );
    }

    /// Closes the row of an occurrence. One the database refuses for good stays open, and the next boot closes
    /// it.
    async fn close_row(&mut self, run: EventRunId, reason: EndReason) {
        let at = self.wall();
        let completed = state(EevtRoomStatement::Completed);
        retried("end of an event", || {
            self.deps.runs.close(run, reason, completed, at)
        })
        .await;
    }

    /// The rows of the occurrences whose time was over and whose last room is closed now.
    async fn end_without_rooms(&mut self) {
        let over: Vec<(RunTicket, EventId, bool)> = self
            .live
            .iter()
            .filter(|(_, live)| live.rooms.is_empty() && self.has_rooms(live.event))
            .map(|(ticket, live)| (*ticket, live.event, live.waits_for_rooms))
            .collect();
        for (ticket, event, is_ending) in over {
            if is_ending {
                self.end_run(ticket, event, EndCause::Completed).await;
            } else {
                // Its rooms were quicker than its planned time.
                let actions = self.director.stop(ticket, EndCause::Completed);
                self.carry_out(actions).await;
            }
        }
    }

    fn has_rooms(&self, event: EventId) -> bool {
        self.deps
            .content
            .events
            .definition(event)
            .is_some_and(|definition| definition.run_mode == RunMode::Instance)
    }

    /// Writes what the scripts of the attached events asked to keep.
    async fn write_memories(&mut self) {
        let at = self.wall();
        for live in self.live.values_mut().filter(|live| live.is_memory_dirty) {
            live.is_memory_dirty = false;
            let key = memory_key(live.event, live.scope);
            let running = state(EevtRoomStatement::Running);
            let kept = self
                .deps
                .runs
                .keep_memory(key, live.run, running, &live.memory, at)
                .await;
            if let Err(error) = kept {
                // Not tried again at once: the next pass writes the newest state.
                tracing::warn!(event_id = live.event.0, %error, "memory of an event not written");
                live.is_memory_dirty = error.is_transient();
            }
        }
    }

    // ------------------------------------------------------------------ bonus events

    /// Stores the rate of a bonus event before its row: a stop in between leaves a rate nobody reads, never a
    /// run without its rate. `false` = the event is not started.
    async fn store_rate(
        &mut self,
        ticket: RunTicket,
        event: EventId,
        scope: RunScope,
        at: Timestamp,
    ) -> bool {
        let Some(definition) = self.deps.content.events.definition(event) else {
            return false;
        };
        let EventConfig::Bonus(config) = definition.config else {
            return true;
        };
        let percent = self.rates.get(&ticket).copied().unwrap_or(config.percent);
        let place = bonus_place(event, scope);
        retried("rate of a bonus event", || {
            self.deps.runs.store_rate(place, percent, at)
        })
        .await
        .is_some()
    }

    async fn begin_bonus(
        &mut self,
        ticket: RunTicket,
        config: ro_content::BonusConfig,
        percent: Option<u16>,
    ) {
        let Some(live) = self.live.get(&ticket) else {
            return;
        };
        let Some(ends) = live.ends else {
            tracing::error!(
                event_id = live.event.0,
                "a bonus event without an end is not given"
            );
            return;
        };
        self.bonuses
            .begin(ticket, config, percent, live.scope, ends);
        self.tell_instances().await;
    }

    // ------------------------------------------------------------------ the stop of the server

    /// The orderly stop: what the next boot would close is closed now and its players go home; the others keep
    /// their open row and go on after the boot.
    async fn shut_down(&mut self) {
        self.write_memories().await;
        self.write_hunt().await;
        self.write_tax_at_the_stop().await;
        self.deps.rooms.pay_the_late().await;
        let actions = self.director.shut_down();
        self.carry_out(actions).await;
        tracing::info!(kept = self.live.len(), "event director stopped");
    }
}

impl EventService {
    /// A world event whose machine is over ends its run before its time (K390 (3)): Sevenfold completed, or cancelled
    /// because its monument stood too long.
    async fn end_world_event_when_over(&mut self) {
        let Some((ticket, completed)) = self.world_events.over() else {
            return;
        };
        if !self.live.contains_key(&ticket) {
            return;
        }
        let cause = if completed {
            EndCause::Completed
        } else {
            EndCause::Cancelled
        };
        let actions = self.director.stop(ticket, cause);
        self.carry_out(actions).await;
    }

    /// The run `ticket` of `event` started or goes on: a world event begins its machine (K390 (3)).
    fn begin_world_event(&mut self, ticket: RunTicket, event: EventId) {
        let now = self.wall();
        if let Some(definition) = self.deps.content.events.definition(event) {
            self.world_events
                .begin(ticket, definition, self.castle, now);
        }
        // Titan's Arena: the moment its boss appears (F20957).
        self.world_events
            .draw_five_clan_boss(ticket, &mut self.deps.rng);
    }

    /// After a war of the castles `event` started or ended: whether one runs now (P9-415).
    fn tell_castle_war(&self, event: EventId) {
        let is_war = |event: EventId| {
            self.deps
                .content
                .events
                .definition(event)
                .is_some_and(|definition| definition.module == EventModuleKind::CastleWar)
        };
        if !is_war(event) {
            return;
        }
        let running = self.live.values().any(|live| is_war(live.event));
        if let Some(news) = &self.deps.castle_war_news {
            // A closed receiver: nobody listens any more, and nothing waits for it.
            let _ = news.send(running);
        }
    }
}

/// An occurrence that is to start.
struct Start {
    event: EventId,
    origin: RunOrigin,
    scope: RunScope,
    exclusive_group: Option<String>,
    seconds: Option<i64>,
}

/// The owner of the castle ([`CastleOwner`]): the first castle war by its number whose row names one. Its row
/// belongs to the whole zone: the castle war is one for all channels. With it the castle whose owner gets the
/// share of the tax (P9-491) and the war whose row names the owner; `None` = nobody owns a castle.
///
/// # Errors
/// [`DbError`]: the boot stops, as with every record it reads.
async fn castle_owner(
    runs: &dyn RunLedger,
    content: &Content,
) -> Result<(CastleOwner, Option<(EventId, ZoneId)>, Option<TaxedCastle>), DbError> {
    let mut wars: Vec<(EventId, ZoneId)> = content
        .events
        .definitions()
        .filter(|event| event.module == EventModuleKind::CastleWar)
        .filter_map(|event| event.zone.map(|zone| (event.id, zone)))
        .collect();
    wars.sort_unstable();
    for (event, zone) in wars {
        let key = EventStateKey {
            event,
            zone: Some(zone),
            channel_number: WHOLE_ZONE,
        };
        let owner = CastleOwner::of(runs.castle(key).await?);
        if owner.is_owned() {
            tracing::info!(
                event_id = event.0,
                clan_id = owner.wire().0,
                "the castle has an owner"
            );
            return Ok((
                owner,
                Some((event, zone)),
                TaxedCastle::of(content, event, key),
            ));
        }
    }
    Ok((CastleOwner::default(), None, None))
}

/// Where the memory of an attached event is kept: the row of its zone and channel, or for an event of the whole
/// server the row without a zone (K289, P9-281), so it too goes on after a restart.
fn memory_key(event: EventId, scope: RunScope) -> EventStateKey {
    EventStateKey {
        event,
        zone: scope.zone,
        channel_number: channel_of(scope).unwrap_or(WHOLE_ZONE),
    }
}

fn bonus_place(event: EventId, scope: RunScope) -> BonusPlace {
    BonusPlace {
        event,
        zone: scope.zone,
        channel: channel_of(scope),
    }
}

/// A reply of a command; whoever asked may be gone.
fn answer<T>(reply: oneshot::Sender<T>, value: T) {
    let _ = reply.send(value);
}
