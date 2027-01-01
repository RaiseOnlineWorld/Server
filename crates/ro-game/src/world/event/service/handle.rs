//! How the operators and the game masters speak to the event service, and what it answers.

use ro_content::BonusKind;
use ro_content::event::definition::EventModuleKind;
use ro_content::event::schedule::ChannelScope;
use ro_db::EventRunId;
use ro_util::{CharacterId, EventId, ZoneId};
use tokio::sync::{mpsc, oneshot};

use super::super::bonus::event_of;
use super::super::director::{EndCause, RunOrigin, RunScope, RunTicket, StartRefusal};
use super::super::keeper::retried;
use super::super::status::wire_event_id;
use super::{EventService, answer};
use crate::event::bonus::{BonusCommand, BonusOrder};
use crate::event::castle_war::tax::{TaxWindowAnswer, TaxWindowAsk};
use crate::event::message::EventInput;
use crate::event::module::is_built;
use crate::event::registration::RegistrationRpc;
use crate::event::run::RunKey;
use crate::event::script::EventScriptSource;

/// Commands that wait for the service.
const QUEUE: usize = 64;
const SECONDS_PER_MINUTE: u32 = 60;

/// Why a command was not carried out. Nothing changed then.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EventCommandError {
    /// No event has the code or number.
    #[error("no event {0:?}")]
    UnknownEvent(String),
    /// Its module is not built, or it can open no room on this server.
    #[error("the event {0:?} cannot run on this server")]
    NotRunnable(String),
    /// The director refused the start.
    #[error(transparent)]
    Refused(#[from] StartRefusal),
    /// Nothing with this number runs.
    #[error("no run {0} is open")]
    UnknownRun(i64),
    /// No room with this number is open.
    #[error("no room run {0} of an event is open")]
    UnknownRoom(i64),
    /// The catalog has no event for this kind of bonus.
    #[error("no event is set up for this bonus")]
    NoBonusEvent,
    /// No occurrence of the event takes registrations now.
    #[error("the event {0:?} takes no registration now")]
    NotRegistering(String),
    /// The event director has ended.
    #[error("the event director has stopped")]
    Gone,
}

/// One event that is announced or runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventLine {
    /// The event.
    pub event: EventId,
    /// Its short name.
    pub code: String,
    /// Its row; `None` = it is announced only.
    pub run: Option<i64>,
    /// Its zone; `None` = the whole server.
    pub zone: Option<ZoneId>,
    /// The registered players; 0 once it runs.
    pub registered: usize,
    /// Its open rooms, by row.
    pub rooms: Vec<i64>,
    /// Seconds left; `None` = no fixed length.
    pub seconds_left: Option<u64>,
}

/// What [`EventDirectorHandle::stop`] stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// A run.
    Run,
    /// An event that was only announced.
    Announced,
}

/// A command to the service.
pub(super) enum Command {
    List {
        reply: oneshot::Sender<Vec<EventLine>>,
    },
    Start {
        event: String,
        user: String,
        reply: oneshot::Sender<Result<(), EventCommandError>>,
    },
    Stop {
        what: String,
        reply: oneshot::Sender<Result<Stopped, EventCommandError>>,
    },
    SetTime {
        run: i64,
        minutes: u32,
        reply: oneshot::Sender<Result<(), EventCommandError>>,
    },
    SetScores {
        room: i64,
        scores: [u32; 2],
        reply: oneshot::Sender<Result<(), EventCommandError>>,
    },
    Register {
        character: CharacterId,
        event: String,
        reply: oneshot::Sender<Result<(), EventCommandError>>,
    },
    Bonus {
        command: BonusCommand,
        scope: RunScope,
        user: String,
        reply: oneshot::Sender<Result<(), EventCommandError>>,
    },
    Reload {
        scripts: std::sync::Arc<dyn EventScriptSource>,
        reply: oneshot::Sender<()>,
    },
    TaxWindow {
        ask: TaxWindowAsk,
        reply: oneshot::Sender<TaxWindowAnswer>,
    },
    ShutDown {
        done: oneshot::Sender<()>,
    },
}

/// What an [`EventDirectorHandle`] sends, for [`EventService::boot`].
pub struct EventCommands(pub(super) mpsc::Receiver<Command>);

impl std::fmt::Debug for EventCommands {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventCommands")
    }
}

/// The address of the event service.
#[derive(Clone)]
pub struct EventDirectorHandle(mpsc::Sender<Command>);

impl std::fmt::Debug for EventDirectorHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventDirectorHandle")
    }
}

impl EventDirectorHandle {
    /// The address and what the service reads. Made before the service: whoever sends a command while the
    /// server boots gets its answer once the service runs.
    pub fn channel() -> (Self, EventCommands) {
        let (sender, receiver) = mpsc::channel(QUEUE);
        (Self(sender), EventCommands(receiver))
    }

    async fn ask<T>(
        &self,
        command: impl FnOnce(oneshot::Sender<T>) -> Command,
    ) -> Result<T, EventCommandError> {
        let (reply, answer) = oneshot::channel();
        self.0
            .send(command(reply))
            .await
            .map_err(|_| EventCommandError::Gone)?;
        answer.await.map_err(|_| EventCommandError::Gone)
    }

    /// A request of the castle tax window (P11-104): the castle's owner and balance, and a withdrawal of the owner
    /// clan's leader into its My Orders box.
    ///
    /// # Errors
    /// [`EventCommandError::Gone`].
    pub async fn tax_window(
        &self,
        ask: TaxWindowAsk,
    ) -> Result<TaxWindowAnswer, EventCommandError> {
        self.ask(|reply| Command::TaxWindow { ask, reply }).await
    }

    /// The events that are announced or run.
    ///
    /// # Errors
    /// [`EventCommandError::Gone`].
    pub async fn list(&self) -> Result<Vec<EventLine>, EventCommandError> {
        self.ask(|reply| Command::List { reply }).await
    }

    /// Starts the event with this code or number for `user`; one with rooms after its registration.
    ///
    /// # Errors
    /// [`EventCommandError`]: also when it is announced or runs already.
    pub async fn start(&self, event: &str, user: &str) -> Result<(), EventCommandError> {
        let (event, user) = (event.to_owned(), user.to_owned());
        self.ask(|reply| Command::Start { event, user, reply })
            .await?
    }

    /// Stops the run with this row number, or calls off the announced event with this code. Nothing is paid.
    ///
    /// # Errors
    /// [`EventCommandError`].
    pub async fn stop(&self, what: &str) -> Result<Stopped, EventCommandError> {
        let what = what.to_owned();
        self.ask(|reply| Command::Stop { what, reply }).await?
    }

    /// Gives a run or the room with this row number so many minutes from now on.
    ///
    /// # Errors
    /// [`EventCommandError`].
    pub async fn set_minutes_left(&self, run: i64, minutes: u32) -> Result<(), EventCommandError> {
        self.ask(|reply| Command::SetTime {
            run,
            minutes,
            reply,
        })
        .await?
    }

    /// Sets the scores of a room.
    ///
    /// # Errors
    /// [`EventCommandError`].
    pub async fn set_scores(&self, room: i64, scores: [u32; 2]) -> Result<(), EventCommandError> {
        self.ask(|reply| Command::SetScores {
            room,
            scores,
            reply,
        })
        .await?
    }

    /// Registers `character` for the open registration of the event with this code or number, as its client's request
    /// would (K399 (1): the operator's way into the castle war's room). The checks of a client's request apply, and the
    /// player reads the answer in its client.
    ///
    /// # Errors
    /// [`EventCommandError`]: also when no occurrence of the event takes registrations now.
    pub async fn register(
        &self,
        character: CharacterId,
        event: &str,
    ) -> Result<(), EventCommandError> {
        let event = event.to_owned();
        self.ask(|reply| Command::Register {
            character,
            event,
            reply,
        })
        .await?
    }

    /// A game master's order about the bonus events: in one channel, or on the whole server.
    ///
    /// # Errors
    /// [`EventCommandError`].
    pub async fn bonus(
        &self,
        command: BonusCommand,
        scope: RunScope,
        user: &str,
    ) -> Result<(), EventCommandError> {
        let user = user.to_owned();
        self.ask(|reply| Command::Bonus {
            command,
            scope,
            user,
            reply,
        })
        .await?
    }

    /// Every instance uses these scripts from its next tick on. The caller has compiled and checked them.
    ///
    /// # Errors
    /// [`EventCommandError::Gone`].
    pub async fn reload(
        &self,
        scripts: std::sync::Arc<dyn EventScriptSource>,
    ) -> Result<(), EventCommandError> {
        self.ask(|reply| Command::Reload { scripts, reply }).await
    }

    /// The orderly stop of the server (module documentation of the service). Returns once everything that ends
    /// with the server has ended.
    pub async fn shut_down(&self) {
        // A service that is gone has nothing to stop.
        let _ = self.ask(|done| Command::ShutDown { done }).await;
    }
}

impl EventService {
    pub(super) async fn take_command(&mut self, command: Command) {
        match command {
            Command::List { reply } => answer(reply, self.lines()),
            Command::TaxWindow { ask, reply } => {
                let shown = self.tax_window(ask).await;
                answer(reply, shown);
            }
            Command::Start { event, user, reply } => {
                let started = self.start_event(&event, user);
                answer(reply, started);
            }
            Command::Stop { what, reply } => {
                let stopped = self.stop_event(&what).await;
                answer(reply, stopped);
            }
            Command::SetTime {
                run,
                minutes,
                reply,
            } => {
                let set = self.set_time(run, minutes).await;
                answer(reply, set);
            }
            Command::SetScores {
                room,
                scores,
                reply,
            } => {
                let set = self.set_room_scores(room, scores).await;
                answer(reply, set);
            }
            Command::Register {
                character,
                event,
                reply,
            } => {
                let asked = self.register_for(character, &event).await;
                answer(reply, asked);
            }
            Command::Bonus {
                command,
                scope,
                user,
                reply,
            } => {
                let done = self.take_bonus(command, scope, user).await;
                answer(reply, done);
            }
            Command::Reload { scripts, reply } => {
                self.deps.scripts = scripts;
                self.known.forget_scripts();
                self.tell_instances().await;
                self.tell_rooms_scripts().await;
                answer(reply, ());
            }
            // The loop of the service takes it.
            Command::ShutDown { done } => answer(done, ()),
        }
    }

    fn lines(&self) -> Vec<EventLine> {
        let now = self.deps.clock.now();
        let code = |event: EventId| {
            self.deps
                .content
                .events
                .definition(event)
                .map_or_else(String::new, |definition| definition.code.clone())
        };
        let running = self.live.values().map(|live| EventLine {
            event: live.event,
            code: code(live.event),
            run: Some(live.run.0),
            zone: live.scope.zone,
            registered: 0,
            rooms: live.rooms.iter().map(|room| room.0).collect(),
            seconds_left: live
                .ends
                .map(|ends| ends.saturating_duration_since(now).as_secs()),
        });
        let announced = self
            .director
            .announced(now)
            .into_iter()
            .map(|waiting| EventLine {
                event: waiting.event,
                code: code(waiting.event),
                run: None,
                zone: waiting.scope.zone,
                registered: self.registrations.players(waiting.ticket),
                rooms: Vec::new(),
                seconds_left: Some(waiting.starts_in_seconds),
            });
        running.chain(announced).collect()
    }

    fn start_event(&mut self, event: &str, user: String) -> Result<(), EventCommandError> {
        let events = &self.deps.content.events;
        let definition = event
            .parse::<i32>()
            .ok()
            .and_then(|number| events.definition(EventId(number)))
            .or_else(|| events.by_code(event))
            .ok_or_else(|| EventCommandError::UnknownEvent(event.to_owned()))?;
        if !is_built(definition.module) || self.deps.closed.contains(&definition.id) {
            return Err(EventCommandError::NotRunnable(definition.code.clone()));
        }
        let origin = RunOrigin::Operator { user };
        let now = self.deps.clock.now();
        if definition.module == EventModuleKind::LuckyDraw {
            // Its length is the draw's.
            let seconds = self
                .draw_for(&origin)
                .map(|draw| u32::from(draw.duration_minutes).saturating_mul(SECONDS_PER_MINUTE))
                .ok_or_else(|| EventCommandError::NotRunnable(definition.code.clone()))?;
            let scope = RunScope {
                zone: definition.zone,
                channels: ChannelScope::All,
            };
            self.director
                .start_for(definition.id, origin, scope, seconds, now)?;
            return Ok(());
        }
        self.director.start_now(definition.id, origin, now)?;
        Ok(())
    }

    /// The operator's registration of `character` for `event` (a code or a number): the client's request, made for it.
    async fn register_for(
        &mut self,
        character: CharacterId,
        event: &str,
    ) -> Result<(), EventCommandError> {
        let events = &self.deps.content.events;
        let definition = event
            .parse::<i32>()
            .ok()
            .and_then(|number| events.definition(EventId(number)))
            .or_else(|| events.by_code(event))
            .ok_or_else(|| EventCommandError::UnknownEvent(event.to_owned()))?;
        let id = definition.id;
        let wire = wire_event_id(id)
            .filter(|_| self.registrations.takes(id))
            .ok_or_else(|| EventCommandError::NotRegistering(definition.code.clone()))?;
        let request = RegistrationRpc::Register {
            event: wire,
            accept_unbalanced: true,
        };
        self.registration_asked(character, request).await;
        Ok(())
    }

    async fn stop_event(&mut self, what: &str) -> Result<Stopped, EventCommandError> {
        if let Ok(run) = what.parse::<i64>() {
            let ticket = self
                .ticket_of(EventRunId(run))
                .ok_or(EventCommandError::UnknownRun(run))?;
            self.stop_ticket(ticket).await;
            return Ok(Stopped::Run);
        }
        let event = self
            .deps
            .content
            .events
            .by_code(what)
            .map(|definition| definition.id)
            .ok_or_else(|| EventCommandError::UnknownEvent(what.to_owned()))?;
        let announced: Vec<RunTicket> = self
            .director
            .announced(self.deps.clock.now())
            .into_iter()
            .filter(|waiting| waiting.event == event)
            .map(|waiting| waiting.ticket)
            .collect();
        if announced.is_empty() {
            return Err(EventCommandError::UnknownEvent(what.to_owned()));
        }
        for ticket in announced {
            self.stop_ticket(ticket).await;
        }
        Ok(Stopped::Announced)
    }

    async fn stop_ticket(&mut self, ticket: RunTicket) {
        // An occurrence that only waits for its rooms is ending for the director already.
        let waits = self
            .live
            .get(&ticket)
            .filter(|live| live.waits_for_rooms)
            .map(|live| live.event);
        if let Some(event) = waits {
            self.end_run(ticket, event, EndCause::Stopped).await;
            return;
        }
        let actions = self.director.stop(ticket, EndCause::Stopped);
        self.carry_out(actions).await;
    }

    pub(super) fn ticket_of(&self, run: EventRunId) -> Option<RunTicket> {
        self.live
            .iter()
            .find(|(_, live)| live.run == run)
            .map(|(ticket, _)| *ticket)
    }

    async fn set_time(&mut self, run: i64, minutes: u32) -> Result<(), EventCommandError> {
        let seconds = minutes.saturating_mul(SECONDS_PER_MINUTE);
        let room = ro_db::EventRoomRunId(run);
        let Some(ticket) = self.ticket_of(EventRunId(run)) else {
            // No occurrence: perhaps a room.
            let input = EventInput::SecondsLeft {
                run: RunKey::Room(room),
                seconds: u64::from(seconds),
            };
            return if self.tell_room(room, input).await {
                Ok(())
            } else {
                Err(EventCommandError::UnknownRun(run))
            };
        };
        let now = self.deps.clock.now();
        if !self.director.set_seconds_left(ticket, seconds, now) {
            return Err(EventCommandError::UnknownRun(run));
        }
        let ends = crate::deadline::lock_until(now, std::time::Duration::from_secs(seconds.into()));
        let at = self.wall();
        let Some(live) = self.live.get_mut(&ticket) else {
            return Err(EventCommandError::UnknownRun(run));
        };
        live.ends = Some(ends);
        let run = live.run;
        if let Ok(ends_at) = at.checked_add(std::time::Duration::from_secs(seconds.into())) {
            retried("new end of an event", || {
                self.deps.runs.set_end(run, ends_at, at)
            })
            .await;
            self.lucky.set_end(ticket, ends_at);
            self.set_hunt_end(ticket, ends_at);
        }
        self.bonuses.set_end(ticket, ends);
        // The bonus list and the status map name the new end.
        self.tell_instances().await;
        self.tell_attached(run, |key| EventInput::SecondsLeft {
            run: key,
            seconds: u64::from(seconds),
        })
        .await;
        Ok(())
    }

    async fn set_room_scores(
        &mut self,
        room: i64,
        scores: [u32; 2],
    ) -> Result<(), EventCommandError> {
        let run = ro_db::EventRoomRunId(room);
        let input = EventInput::Scores {
            run: RunKey::Room(run),
            scores,
        };
        if self.tell_room(run, input).await {
            Ok(())
        } else {
            Err(EventCommandError::UnknownRoom(room))
        }
    }

    async fn take_bonus(
        &mut self,
        command: BonusCommand,
        scope: RunScope,
        user: String,
    ) -> Result<(), EventCommandError> {
        match command {
            BonusCommand::CloseAll => {
                for ticket in self.bonuses.to_close(scope) {
                    self.stop_ticket(ticket).await;
                }
                Ok(())
            }
            BonusCommand::Start(order) => {
                let event = self.bonus_event(order.kind)?;
                self.start_bonus(event, order, scope, user).await
            }
        }
    }

    fn bonus_event(&self, kind: BonusKind) -> Result<EventId, EventCommandError> {
        event_of(kind, &self.deps.content.events)
            .map(|(definition, _)| definition.id)
            .ok_or(EventCommandError::NoBonusEvent)
    }

    async fn start_bonus(
        &mut self,
        event: EventId,
        order: BonusOrder,
        scope: RunScope,
        user: String,
    ) -> Result<(), EventCommandError> {
        let now = self.deps.clock.now();
        let ticket = self.director.start_for(
            event,
            RunOrigin::Operator { user },
            scope,
            order.seconds(),
            now,
        )?;
        self.rates.insert(ticket, order.percent);
        // Now, not with the next second: the game master sees at once whether it runs.
        let actions = self.director.tick(self.moment(), &mut self.deps.rng);
        self.carry_out(actions).await;
        if self.live.contains_key(&ticket) {
            Ok(())
        } else {
            Err(StartRefusal::NotRecorded.into())
        }
    }
}
