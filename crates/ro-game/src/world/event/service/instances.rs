//! What each instance knows of the events, against what it should know. Compared once a second and after every
//! change: a channel that opened meanwhile gets everything, and what did not fit into the queue of a busy
//! instance is sent again with the next comparison.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use ro_content::event::config::EventConfig;
use ro_content::event::definition::RunMode;
use ro_db::EventRunId;
use ro_util::{CharacterId, EventId};

use super::super::director::{EndCause, RunTicket};
use super::{EventService, Live};
use crate::event::castle_war::owner::CastleOwner;
use crate::event::castle_war::war::CastleWarView;
use crate::event::collection_race::hunt::HuntRules;
use crate::event::collection_race::race::RaceWatch;
use crate::event::message::{Announcement, Attach, EventInput, NewScripts, NoticeKind, StatusLine};
use crate::event::run::{RunKey, RunSetup};
use crate::event::sevenfold::SevenfoldView;
use crate::instance::{InstanceHandle, InstanceId, InstanceInput};
use crate::world::InstancePlace;

/// How long the service waits for a place in the queue of an instance. One that hangs must not stop the
/// events of the others.
const SEND_WAIT: Duration = Duration::from_millis(500);

/// The seconds of a notice for a start `seconds` away.
fn notice_seconds(seconds: u64) -> u32 {
    u32::try_from(seconds).unwrap_or(u32::MAX)
}

/// What the instances were told.
#[derive(Default)]
pub(super) struct Known {
    /// Rises with every reload of the scripts.
    scripts: u64,
    status: Arc<Vec<StatusLine>>,
    told: BTreeMap<InstanceId, Told>,
}

impl Known {
    /// The scripts are new: every instance that has some gets them again.
    pub(super) fn forget_scripts(&mut self) {
        self.scripts = self.scripts.saturating_add(1);
    }
}

/// What one instance was told.
#[derive(Default)]
struct Told {
    /// It knows where the service is.
    is_connected: bool,
    /// `None` = no event ran here yet, so it has no scripts.
    scripts: Option<u64>,
    /// The generation of the bonus list; an instance starts with an empty one, generation 0.
    bonuses: u64,
    /// `None` = nothing, which is an empty list.
    status: Option<Arc<Vec<StatusLine>>>,
    attached: BTreeSet<EventRunId>,
    /// The rules of the hunting race; `None` = no race, as an instance starts.
    hunt: Option<HuntRules>,
    /// What the Collection Race Plus counts; `None` = no race, as an instance starts.
    race: Option<Arc<RaceWatch>>,
    /// The owner of the castle; nobody, as an instance starts.
    castle: CastleOwner,
    /// The status of Sevenfold; none, as an instance starts (K390 (3)).
    sevenfold: Option<SevenfoldView>,
    /// The status of the castle war; none, as an instance starts.
    castle_war: Option<CastleWarView>,
    /// The Five Clan fight; none, as an instance starts (K394).
    five_clan: Option<crate::event::five_clan::FiveClanView>,
}

/// Sends `input`; `false` = the instance took it not in time, or it is gone.
pub(super) async fn send(to: &InstanceHandle, input: InstanceInput) -> bool {
    let sent = tokio::time::timeout(SEND_WAIT, to.tx.send(input)).await;
    let is_sent = matches!(sent, Ok(Ok(())));
    if !is_sent {
        tracing::debug!(
            instance_id = to.id.0,
            "event message not taken by the instance"
        );
    }
    is_sent
}

impl EventService {
    /// Tells every instance what it does not know yet (module documentation).
    pub(super) async fn tell_instances(&mut self) {
        // World is gone: the server stops.
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        self.known
            .told
            .retain(|id, _| places.iter().any(|place| place.handle.id == *id));
        let status = self.status_lines();
        if *self.known.status != status {
            self.known.status = Arc::new(status);
        }
        for place in &places {
            self.tell_instance(place).await;
        }
    }

    async fn tell_instance(&mut self, place: &InstancePlace) {
        let to = &place.handle;
        let mut told = self.known.told.remove(&to.id).unwrap_or_default();
        if !told.is_connected {
            let connect = EventInput::Connect(self.reporter.clone());
            told.is_connected = send(to, event(connect)).await;
        }
        let bonuses = self.bonuses.update();
        if told.bonuses != bonuses.generation {
            let generation = bonuses.generation;
            if send(to, InstanceInput::Bonuses(bonuses)).await {
                told.bonuses = generation;
            }
        }
        let hunt = self.hunting.rules();
        if told.hunt != hunt && send(to, event(EventInput::Hunt(hunt))).await {
            told.hunt = hunt;
        }
        let race = self.racing.watch();
        if told.race != race && send(to, event(EventInput::Race(race.clone()))).await {
            told.race = race;
        }
        let castle = self.castle;
        if told.castle != castle && send(to, event(EventInput::Castle(castle))).await {
            told.castle = castle;
        }
        let sevenfold = self.world_events.sevenfold();
        if told.sevenfold != sevenfold
            && send(to, event(EventInput::Sevenfold(sevenfold.clone()))).await
        {
            told.sevenfold = sevenfold;
        }
        let castle_war = self.world_events.castle_war();
        if told.castle_war != castle_war
            && send(to, event(EventInput::CastleWar(castle_war.clone()))).await
        {
            told.castle_war = castle_war;
        }
        let five_clan = self.world_events.five_clan(self.wall());
        if told.five_clan != five_clan
            && send(to, event(EventInput::FiveClan(five_clan.clone()))).await
        {
            told.five_clan = five_clan;
        }
        let status = Arc::clone(&self.known.status);
        let is_told = match &told.status {
            Some(known) => Arc::ptr_eq(known, &status),
            None => status.is_empty(),
        };
        if !is_told && send(to, event(EventInput::Status(Arc::clone(&status)))).await {
            told.status = Some(status);
        }
        if told
            .scripts
            .is_some_and(|scripts| scripts != self.known.scripts)
            && self.send_scripts(to).await
        {
            told.scripts = Some(self.known.scripts);
        }
        self.tell_runs(place, &mut told).await;
        self.known.told.insert(to.id, told);
    }

    /// Brings the runs of `place` and takes the ended ones away.
    async fn tell_runs(&mut self, place: &InstancePlace, told: &mut Told) {
        let to = &place.handle;
        let wanted: BTreeSet<EventRunId> = self
            .live
            .values()
            .filter(|live| self.is_attached_at(live, place))
            .map(|live| live.run)
            .collect();
        let ended: Vec<EventRunId> = told.attached.difference(&wanted).copied().collect();
        for run in ended {
            let run_key = RunKey::Occurrence(run);
            if send(to, event(EventInput::Detach { run: run_key })).await {
                told.attached.remove(&run);
            }
        }
        let missing: Vec<EventRunId> = wanted.difference(&told.attached).copied().collect();
        for run in missing {
            let Some(attach) = self.attach_of(run) else {
                continue;
            };
            if told.scripts.is_none() {
                if !self.send_scripts(to).await {
                    return;
                }
                told.scripts = Some(self.known.scripts);
            }
            if send(to, event(EventInput::Attach(Box::new(attach)))).await {
                told.attached.insert(run);
            }
        }
    }

    pub(super) async fn send_scripts(&mut self, to: &InstanceHandle) -> bool {
        let scripts = NewScripts(self.deps.scripts.scripts());
        send(to, event(EventInput::Scripts(scripts))).await
    }

    /// The run as it stands now: with the time that is left and what it kept.
    fn attach_of(&self, run: EventRunId) -> Option<Attach> {
        let live = self.live.values().find(|live| live.run == run)?;
        let now = self.deps.clock.now();
        let seconds_left = live
            .ends
            .map(|ends| ends.saturating_duration_since(now).as_secs());
        let setup = RunSetup::attached(
            &self.deps.content,
            live.event,
            run,
            seconds_left,
            live.memory.clone(),
        )?;
        Some(Attach {
            setup: Arc::new(setup),
            reports: self.reporter.clone(),
        })
    }

    /// Whether the run belongs into the instance: rooms, bonus events, lucky draws and the hunting race
    /// have ways of their own.
    fn is_attached_at(&self, live: &Live, place: &InstancePlace) -> bool {
        place.room.is_none()
            && live.scope.holds(place.zone, place.channel)
            && self
                .deps
                .content
                .events
                .definition(live.event)
                .is_some_and(|definition| {
                    definition.run_mode != RunMode::Instance
                        && !matches!(
                            definition.config,
                            EventConfig::Bonus(_)
                                | EventConfig::LuckyDraw
                                | EventConfig::HuntingRace(_)
                                | EventConfig::CollectionRace(_)
                        )
                })
    }

    /// The running events for the status map of the client. A bonus event is not one of them: its players
    /// read a line of their own ([`crate::event::bonus`]). A season goes along unlisted: the official map was empty
    /// during New Year (recording of 2026-12-22), and the instances need it for the bingo card (Task 29). The
    /// hunting race is our own: the client has no number for it. A Collection Race Plus shows in its own window. A
    /// lucky draw goes along unlisted too: it has its own window, and the instances need it for the Kill Coin.
    fn status_lines(&self) -> Vec<StatusLine> {
        self.live
            .values()
            .filter_map(|live| {
                let definition = self.deps.content.events.definition(live.event)?;
                if matches!(
                    definition.config,
                    EventConfig::Bonus(_)
                        | EventConfig::HuntingRace(_)
                        | EventConfig::CollectionRace(_)
                ) {
                    return None;
                }
                Some(StatusLine {
                    event: live.event,
                    name: definition.name.clone(),
                    // An event with rooms concerns everybody, not only who stands in its zone.
                    zone: (definition.run_mode != RunMode::Instance)
                        .then_some(live.scope.zone)
                        .flatten(),
                    ends: live.ends,
                    module: definition.module,
                    run: live.run,
                    // The seasonal event reaches the instances for the bingo card (Task 29), unlisted. So does the
                    // lucky draw, for the Kill Coin: the client lists the map's entries as events to join, and the
                    // official map named none while a draw was open (recording of 2026-12-25, 16:02 UTC); a draw is
                    // joined in its own window (the clan socket's `lucky`, RE E8).
                    is_listed: !matches!(
                        definition.config,
                        EventConfig::Seasonal(_) | EventConfig::LuckyDraw
                    ),
                })
            })
            .collect()
    }

    /// Tells every channel that `event` starts in `seconds`, as `kind`; each instance tells the players that may
    /// enter it.
    pub(super) async fn announce(&mut self, event_id: EventId, seconds: u64, kind: NoticeKind) {
        let Some(definition) = self.deps.content.events.definition(event_id) else {
            return;
        };
        let notice = Announcement {
            event: event_id,
            name: definition.name.clone(),
            seconds: notice_seconds(seconds),
            kind,
            to: None,
        };
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        for place in places.iter().filter(|place| place.room.is_none()) {
            // A notice that finds no room in a queue is not repeated: the next one comes nearer to the start.
            send(&place.handle, event(EventInput::Announce(notice.clone()))).await;
        }
    }

    /// The registration of `event` closed, or the event was called off (K419): every channel closes the join windows
    /// of its players, except those of `spare`.
    pub(super) async fn close_windows(&mut self, event_id: EventId, spare: Vec<CharacterId>) {
        let Some(definition) = self.deps.content.events.definition(event_id) else {
            return;
        };
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        for place in places.iter().filter(|place| place.room.is_none()) {
            let close = EventInput::CloseWindows {
                event: event_id,
                name: definition.name.clone(),
                spare: spare.clone(),
            };
            send(&place.handle, event(close)).await;
        }
    }

    /// The seconds until the start the director awaits for `ticket`, when it awaits one.
    pub(super) fn seconds_until_start(&self, ticket: RunTicket) -> Option<u64> {
        let now = self.deps.clock.now();
        self.director
            .announced(now)
            .into_iter()
            .find(|waiting| waiting.ticket == ticket)
            .map(|waiting| waiting.starts_in_seconds)
    }

    /// `character` came into the game or into another zone: it hears of every event whose registration is open now,
    /// as the players that were there heard of it when it opened, if it may enter it (user 2026-12-31). Its instance
    /// keeps a notice that comes before the player for a while.
    pub(super) async fn announce_open_to(&mut self, character: CharacterId) {
        let now = self.deps.clock.now();
        let open: Vec<Announcement> = self
            .director
            .announced(now)
            .into_iter()
            .filter(|waiting| self.registrations.is_open(waiting.ticket))
            .filter_map(|waiting| {
                let definition = self.deps.content.events.definition(waiting.event)?;
                Some(Announcement {
                    event: waiting.event,
                    name: definition.name.clone(),
                    seconds: notice_seconds(waiting.starts_in_seconds),
                    kind: NoticeKind::JoinWindow,
                    to: Some(character),
                })
            })
            .collect();
        if open.is_empty() {
            return;
        }
        let Ok(Some(instance)) = self.deps.world.instance_of(character).await else {
            return;
        };
        for notice in open {
            send(&instance, event(EventInput::Announce(notice))).await;
        }
    }

    /// Tells the instances the run is attached to.
    pub(super) async fn tell_attached(
        &mut self,
        run: EventRunId,
        input: impl Fn(RunKey) -> EventInput,
    ) {
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        for place in &places {
            let is_here = self
                .known
                .told
                .get(&place.handle.id)
                .is_some_and(|told| told.attached.contains(&run));
            if is_here && !send(&place.handle, event(input(RunKey::Occurrence(run)))).await {
                tracing::warn!(
                    run_id = run.0,
                    instance_id = place.handle.id.0,
                    "change of a running event not taken by an instance"
                );
            }
        }
    }

    /// An instance has nothing left to do for the run. Once that is so in every channel it runs in, it is
    /// over.
    pub(super) async fn run_done(&mut self, run: EventRunId, instance: InstanceId) {
        let Some(ticket) = self.ticket_of(run) else {
            return;
        };
        if let Some(live) = self.live.get_mut(&ticket) {
            live.done.insert(instance);
        }
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        let is_over = self.live.get(&ticket).is_some_and(|live| {
            places
                .iter()
                .filter(|place| self.is_attached_at(live, place))
                .all(|place| live.done.contains(&place.handle.id))
        });
        if is_over {
            let actions = self.director.stop(ticket, EndCause::Completed);
            self.carry_out(actions).await;
        }
    }
}

pub(super) fn event(input: EventInput) -> InstanceInput {
    InstanceInput::Event(input)
}
