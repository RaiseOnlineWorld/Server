//! The events that run in an instance (Phase 7 Task 6, [`crate::event`]): the director's messages, the pass
//! that moves every run on once a tick, and what the players here are told.
//!
//! Everything happens in the apply phase. A death, an entry and a leave are only noted where they happen
//! (`death.rs`, `api.rs`); the event pass at the end of the same apply hands each of them to every run once,
//! so two hits that land in one tick are one death and one point.
//!
//! **The end of a room.** The first result stands ([`EventRun::finish`]). The instance reports it with
//! everybody who took part and shows nothing: only when the director answers that it is written and paid do
//! the players see the end, and only then does World send them home.
//!
//! **Several runs** live side by side (K15): each has its own clock, scores, module and spawn groups; what
//! they change of the rules is put together by priority ([`crate::event::rules::resolve`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_content::SpawnerClass;
use ro_content::event::StageAdvance;
use ro_content::event::config::{EventConfig, SeasonalConfig};
use ro_content::event::definition::EventModuleKind;
use ro_util::CharacterId;

use super::input::InputIndex;
use super::item_expiry::can_be_told;
use super::{Instance, InstanceInput, InstancePlayer, LeaveReason};
use crate::event::collection_race::plus::CollectionRaceRpc;
use crate::event::collection_race::race::RaceWatch;
use crate::event::free_for_all::character_swap::CharacterChoice;
use crate::event::message::{Attach, EventInput, EventReport, EventReporter, RaceDeed, RoomResult};
use crate::event::module::{EventAction, EventModule, Fallen, module_of};
use crate::event::notice::EventCall;
use crate::event::registration::RegistrationRpc;
use crate::event::rules::{Resolved, resolve};
use crate::event::run::{EventRun, PausePress, PauseRefusal, RunKey, RunPlayer, RunStep};
use crate::event::script::{
    EventHook, EventRequest, EventScriptError, EventScripts, EventView, ScriptUnit, Subject, Winner,
};
use crate::event::side::EventSide;
use crate::item::ItemCall;
use crate::moderation::punishment::Forbidden;
use crate::npc::{AttachMode, Leave, NpcKey, SpawnOwner};
use crate::unit::PlayerId;
use crate::zone_ranking::RankingRpc;

mod castle_lever;
mod collection_race;
mod death_valley;
mod deathmatch;
mod five_clan;
mod gifts;
mod gm;
mod host;
mod hunting;
mod lucky;
mod race;
mod ranking;
mod registration;
mod sevenfold_entry;
mod sevenfold_slots;
mod sevenfold_travel;
mod spin_groups;
mod temple;
mod votes;
mod world;

use host::{EventHost, HookCall};
use ranking::Rankings;
pub use votes::VoteRpc;
use votes::Votes;

/// How long a result waits for a script that found no time (`guessed`); then the data decides.
const DECIDE_WAIT: Duration = Duration::from_secs(1);
/// What a player reads that wants to pause an event without pauses (our own text, `guessed`).
const NO_PAUSE_TEXT: &str = "This event cannot be paused.";
/// What a player reads when the pauses of the run have used their time (our own text, `guessed`).
const PAUSE_USED_TEXT: &str = "The time for pauses is used up.";
/// What the players of a room read that an operator stops (our own text, `guessed`).
const STOPPED_TEXT: &str = "The event was stopped.";

/// What an effect asks of the events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventEffect {
    /// A message of the director.
    Input(InputIndex),
    /// A request of a client.
    Request {
        /// Who.
        player: PlayerId,
        /// What.
        request: EventRpc,
    },
}

/// What a client asks of an event (RE 7-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventRpc {
    /// `ClinetGameEventEnter`: the client entered the zone and asks for the event it stands in.
    State,
    /// `Player_PauseScore`: the pause button.
    Pause,
    /// A registration, or the way out of a room (Phase 7 Task 14).
    Registration(RegistrationRpc),
    /// A ranking (Phase 7 Task 25).
    Ranking(RankingRpc),
    /// `Server_RegisterLuckyDrawEvent`: a ticket of the lucky draw (Task 30a).
    LuckyTicket,
    /// `GetLuckyDrawDetails`: the details of the running round (K363).
    LuckyDetails {
        /// The request's `IsRefresh`, repeated in the answer.
        is_refresh: bool,
    },
    /// `Server_GetSpinboardGroups`: the wheels of the spin board.
    SpinGroups,
    /// A vote of the own team (Task 16).
    Vote(VoteRpc),
    /// A request of the Collection Race Plus window (Task 31).
    CollectionRace(CollectionRaceRpc),
    /// `sendDeathMatchReset(JobID, gender)`: the prepared character a player of a death match picks (Task 17).
    Character(CharacterChoice),
}

/// A run and what the instance keeps beside it.
struct Running {
    run: EventRun,
    /// Made when the preparation or the fight begins.
    module: Option<Box<dyn EventModule>>,
    /// The votes of the teams, from the start of the fight on.
    votes: Option<Votes>,
    reports: EventReporter,
    /// The members that have not seen the present state yet: told once their UDP join is written.
    unshown: BTreeSet<CharacterId>,
    /// The spawn groups brought for it; `false` = refused, and not asked for again.
    groups: BTreeMap<String, bool>,
    /// Monsters of the present stage have stood: only then can "all dead" end it.
    stage_stood: bool,
    /// A result is needed since then.
    decide_since: Option<Instant>,
    /// The members a punishment keeps from gifts, as each was when it was last here.
    without_gifts: BTreeSet<CharacterId>,
    /// `Done` was reported.
    is_done: bool,
}

/// The events of an instance.
#[derive(Default)]
pub(super) struct Events {
    runs: Vec<Running>,
    host: EventHost,
    entered: Vec<CharacterId>,
    /// Who left, why, and its battle points (loyalty) as it left.
    left: Vec<(CharacterId, LeaveReason, i64)>,
    deaths: Vec<(Fallen, Option<CharacterId>)>,
    /// Members of rooms have sides on their units.
    has_sides: bool,
    /// The event service, for what the players ask of it; `None` until it said where it is.
    service: Option<EventReporter>,
    /// When each player last asked about a registration.
    asked: BTreeMap<CharacterId, Instant>,
    /// The refused registrations that are not looked at again for a while.
    refusals: registration::RefusalHold,
    /// Notices of events for players that had not arrived when they came.
    waiting_notices: registration::WaitingNotices,
    /// The notices of events that came here, and whom they were told, for a player that may enter later.
    heard_notices: registration::HeardNotices,
    /// When each player last asked for a ticket of the lucky draw.
    lucky_asked: BTreeMap<CharacterId, Instant>,
    /// When each player last asked for the details of the lucky draw.
    lucky_details_asked: BTreeMap<CharacterId, Instant>,
    /// When each player last asked for the wheels of the spin board.
    spin_groups_asked: BTreeMap<CharacterId, Instant>,
    /// The rankings, which go on without any event.
    rankings: Rankings,
    /// The payments for the lucky draw that wait for their commit.
    lucky: Vec<lucky::Paying>,
    /// The hunting race (Task 31).
    hunt: hunting::Hunt,
    /// The accepted moves of members of rooms since the last pass (the mount race, K390 (3)).
    steps: Vec<(CharacterId, crate::event::mount_race::RaceStep)>,
    /// When each player's last noted move ended.
    last_step: BTreeMap<CharacterId, Instant>,
    /// What the running Collection Race Plus counts; `None` = no race runs (K391 (1)).
    race: Option<Arc<RaceWatch>>,
    /// What the players did this tick that the race counts.
    race_deeds: Vec<RaceDeed>,
    /// The players of this instance that have their seat in the castle war (K390 (3)).
    war_seats: BTreeSet<CharacterId>,
    /// The Five Clan fight as the director last told it; `None` = none ran yet (K394).
    five_clan: Option<crate::event::five_clan::FiveClanView>,
    /// The players of this instance that have their seat in the Five Clan fight.
    five_clan_seats: BTreeSet<CharacterId>,
    /// The players of this instance that asked for their place in the Sevenfold zone (P11-098).
    sevenfold_seats: BTreeSet<CharacterId>,
    /// When each player last asked the Sevenfold gate window's travel (BATCH18-G).
    travel_asked: BTreeMap<CharacterId, Instant>,
    /// The players of this instance that were told their crystal's class in this fight (RE FC-CLASS).
    five_clan_told: BTreeSet<CharacterId>,
    /// The lowest share of the Five Clan boss's health reported in this fight, percent; `None` = none yet.
    five_clan_boss_percent: Option<u8>,
    /// The bases of the Titan's Arena fight running here: their gates and timers; `None` = no fight here.
    five_clan_bases: Option<crate::event::titan_base::Bases>,
    /// The boss of the Titan's Arena fight running here was asked for (brought or refused), once per fight.
    five_clan_boss_brought: bool,
}

impl Events {
    /// `character` entered the instance.
    pub(super) fn note_entry(&mut self, character: CharacterId) {
        self.entered.push(character);
    }

    /// `character` left the instance for `reason` with `battle_points` (its loyalty then).
    pub(super) fn note_leave(
        &mut self,
        character: CharacterId,
        reason: LeaveReason,
        battle_points: i64,
    ) {
        self.left.push((character, reason, battle_points));
        self.rankings.note_leave(character);
        self.refusals.forget(character);
        self.heard_notices.forget(character);
    }

    /// Somebody died by `killer`.
    pub(super) fn note_death(&mut self, fallen: Fallen, killer: Option<CharacterId>) {
        // Without a run nobody would ever take it out again.
        if !self.runs.is_empty() {
            self.deaths.push((fallen, killer));
        }
    }

    fn place_of(&self, key: RunKey) -> Option<usize> {
        self.runs
            .iter()
            .position(|running| running.run.setup().key == key)
    }
}

/// The spawn owner of a run.
fn owner_of(key: RunKey) -> SpawnOwner {
    match key {
        RunKey::Occurrence(run) => SpawnOwner::EventRun(run.0),
        RunKey::Room(run) => SpawnOwner::RoomRun(run.0),
    }
}

/// The player as a run sees it.
fn run_player(placed: &InstancePlayer) -> RunPlayer {
    let player = &placed.player;
    RunPlayer {
        character: player.character,
        team: player
            .room
            .and_then(|seat| seat.team)
            .map(std::num::NonZeroU8::get),
        class: player.class,
        level: player.level,
        nation: player.nation,
        gear_score: u32::try_from(player.derived.gear.gear_score).unwrap_or(0),
    }
}

/// Whether the player takes part in the run: a room has its members, an attached event everybody here.
fn belongs(placed: &InstancePlayer, key: RunKey) -> bool {
    match key {
        RunKey::Room(run) => placed.player.room.is_some_and(|seat| seat.run == run),
        RunKey::Occurrence(_) => true,
    }
}

impl Instance {
    /// Uses `scripts` for the events from the next pass on: at the start of the instance and after a reload.
    pub fn set_event_scripts(&mut self, scripts: Box<dyn EventScripts>) {
        self.events.host.replace(scripts);
    }

    /// The rules that hold here now: the zone's, with the running events on top.
    pub fn event_rules(&self) -> Resolved {
        let zone = self.session.content.zones.definition(self.def.zone);
        resolve(
            zone,
            self.events
                .runs
                .iter()
                .map(|running| &running.run.setup().overrides),
        )
    }

    /// A run in this instance, for the tests and the admin view.
    pub fn event_run(&self, key: RunKey) -> Option<&EventRun> {
        self.events
            .place_of(key)
            .and_then(|place| self.events.runs.get(place))
            .map(|running| &running.run)
    }

    /// The rule of an event that runs here and lets only basic attacks hurt this monster.
    pub(super) fn basic_attack_rule(&self, npc: NpcKey) -> Option<&SeasonalConfig> {
        let template = self.npcs.get(npc)?.template;
        self.events
            .runs
            .iter()
            .find_map(|running| match &running.run.setup().config {
                EventConfig::Seasonal(config) if config.basic_attack_only.contains(&template.0) => {
                    Some(config)
                }
                _ => None,
            })
    }

    /// Notes the death of a monster for the runs (apply phase).
    pub(super) fn event_unit_died(&mut self, npc: NpcKey, killer: Option<PlayerId>) {
        self.monument_died(npc, killer);
        self.crystal_died(npc, killer);
        self.five_clan_crystal_died(npc);
        self.five_clan_boss_died(npc, killer);
        let Some(unit) = self.script_unit(npc) else {
            return;
        };
        let killer = killer
            .and_then(|id| self.players.get(id))
            .map(|p| p.character());
        self.events.note_death(Fallen::Unit(unit), killer);
    }

    fn script_unit(&self, npc: NpcKey) -> Option<ScriptUnit> {
        let body = self.npcs.get(npc)?;
        let point = self.spawns.point_of(&body.spawn.point);
        let objective = point.and_then(|point| self.session.content.spawns.objective_of(&point.id));
        Some(ScriptUnit {
            npc: body.template,
            is_boss: point.is_some_and(|point| point.class == SpawnerClass::Boss),
            group: point.map_or_else(String::new, |point| point.group.code.clone()),
            kill_point: objective.map_or(0, |objective| objective.kill_point),
            // Team A stands for Karus and team B for El Morad, as the levels place them (`side_of_team`).
            owner_team: objective.and_then(|objective| match objective.owner {
                Some(ro_content::Nation::Karus) => Some(crate::world::TEAM_A),
                Some(ro_content::Nation::Elmorad) => Some(crate::world::TEAM_B),
                _ => None,
            }),
            point: point.map_or_else(String::new, |point| point.id.slot_object_name.clone()),
        })
    }

    /// Apply of [`crate::effect::Effect::Event`].
    pub(super) fn apply_event(&mut self, effect: EventEffect) {
        match effect {
            EventEffect::Input(index) => {
                let Some(slot) = self.inputs.get_mut(index.get()) else {
                    return;
                };
                if !matches!(slot, Some(InstanceInput::Event(_))) {
                    return;
                }
                if let Some(InstanceInput::Event(input)) = slot.take() {
                    self.event_input(input);
                }
            }
            EventEffect::Request {
                player,
                request: EventRpc::State,
            } => {
                let Some(character) = self.players.get(player).map(|p| p.character()) else {
                    return;
                };
                // Outside of a room nothing is sent (`guessed`).
                for running in &mut self.events.runs {
                    if matches!(running.run.setup().key, RunKey::Room(_))
                        && running.run.member(character).is_some()
                    {
                        running.unshown.insert(character);
                    }
                }
            }
            EventEffect::Request {
                player,
                request: EventRpc::Pause,
            } => self.pause_pressed(player),
            EventEffect::Request {
                player,
                request: EventRpc::Registration(request),
            } => self.registration_request(player, request),
            EventEffect::Request {
                player,
                request: EventRpc::Ranking(request),
            } => self.ranking_request(player, request),
            EventEffect::Request {
                player,
                request: EventRpc::LuckyTicket,
            } => self.lucky_request(player, None),
            EventEffect::Request {
                player,
                request: EventRpc::LuckyDetails { is_refresh },
            } => self.lucky_details_request(player, is_refresh),
            EventEffect::Request {
                player,
                request: EventRpc::SpinGroups,
            } => self.spin_groups_request(player),
            EventEffect::Request {
                player,
                request: EventRpc::Vote(request),
            } => self.vote_request(player, request),
            EventEffect::Request {
                player,
                request: EventRpc::CollectionRace(request),
            } => self.collection_race_request(player, request),
            EventEffect::Request {
                player,
                request: EventRpc::Character(choice),
            } => self.character_choice(player, choice),
        }
    }

    fn event_input(&mut self, input: EventInput) {
        let now = self.tick_at;
        match input {
            EventInput::Scripts(scripts) => self.set_event_scripts(scripts.0),
            EventInput::Attach(attach) => self.attach_event(*attach, now),
            EventInput::Detach { run } => self.detach_event(run),
            EventInput::Paid { run } => self.show_result(run),
            EventInput::Gifts { run, gifts } => self.show_gifts(run, &gifts),
            EventInput::PoolWinners { run, winners } => self.show_pool_winners(run, &winners),
            EventInput::Stop { run } => {
                if let Some(running) = self.running(run) {
                    // No report: the director has written the end already.
                    running.run.finish(Winner::Nobody);
                    self.events.host.forget(run);
                    self.tell_members(run, &EventCall::text(None, STOPPED_TEXT));
                }
            }
            EventInput::SecondsLeft { run, seconds } => {
                if let Some(running) = self.running(run)
                    && running.run.set_seconds_left(seconds, now)
                {
                    running.show_to_all();
                }
            }
            EventInput::Scores { run, scores } => {
                if let Some(running) = self.running(run) {
                    let change = running.run.set_scores(scores);
                    if change.reached {
                        running.decide_since.get_or_insert(now);
                    }
                    if change.changed {
                        self.tell_scores(run);
                    }
                }
            }
            EventInput::Status(lines) => {
                if let Some(zone) = &mut self.zone {
                    zone.event_status = lines;
                }
            }
            EventInput::Connect(service) => self.events.service = Some(service),
            EventInput::Hunt(rules) => self.events.hunt.rules = rules,
            EventInput::Race(watch) => self.events.race = watch,
            EventInput::RaceTell { character, call } => self.tell(character, *call),
            EventInput::Castle(owner) => {
                if let Some(zone) = &mut self.zone {
                    zone.set_castle(owner);
                }
            }
            EventInput::Sevenfold(view) => self.tell_sevenfold(view),
            EventInput::CastleWar(view) => self.tell_castle_war(view),
            EventInput::FiveClan(view) => self.tell_five_clan(view),
            EventInput::FiveClanFall { clan } => self.five_clan_fall(clan),
            EventInput::PutOut { character } => self.put_out_of_the_war(character),
            EventInput::PutOutClans { clans } => self.put_out_clans_of_the_war(&clans),
            EventInput::SevenfoldTravel { character } => self.sevenfold_travel_asked(character),
            EventInput::SevenfoldInfo { reply } => self.sevenfold_info(reply),
            EventInput::SevenfoldGo { character, zone } => self.sevenfold_go(character, zone, now),
            EventInput::SevenfoldRefused { character, refusal } => {
                self.sevenfold_refused(character, refusal);
            }
            EventInput::Ask { character, reply } => self.answer_for(character, reply),
            EventInput::Registration { character, notice } => {
                self.tell_registration(character, &notice);
            }
            EventInput::Ranking(input) => self.ranking_input(input),
            EventInput::Lucky(input) => self.lucky_input(input),
            EventInput::Announce(notice) => self.announce(notice),
            EventInput::CloseWindows { event, name, spare } => {
                self.close_windows(event, &name, &spare);
            }
        }
    }

    fn running(&mut self, run: RunKey) -> Option<&mut Running> {
        let place = self.events.place_of(run)?;
        self.events.runs.get_mut(place)
    }

    fn attach_event(&mut self, attach: Attach, now: Instant) {
        let key = attach.setup.key;
        if self.events.place_of(key).is_some() {
            tracing::debug!(?key, "the run is here already");
            return;
        }
        tracing::info!(event = %attach.setup.code, ?key, "event runs in this instance");
        let open_zone = crate::event::run::is_open_zone(&attach.setup.config);
        self.let_nodes_stand(&attach.setup.config, true);
        self.events.runs.push(Running {
            run: EventRun::new(attach.setup, now),
            module: None,
            votes: None,
            reports: attach.reports,
            unshown: BTreeSet::new(),
            without_gifts: BTreeSet::new(),
            groups: BTreeMap::new(),
            stage_stood: false,
            decide_since: None,
            is_done: false,
        });
        // Death Valley's Deathmatch mode (F 20151): whoever is here already is sent out instead.
        if open_zone {
            self.open_zone_begins(key);
            return;
        }
        // Whoever is here already takes part from the start.
        let here: Vec<CharacterId> = self
            .players
            .values()
            .filter(|placed| belongs(placed, key))
            .map(|placed| placed.character())
            .collect();
        for character in here {
            if !self.events.entered.contains(&character) {
                self.events.entered.push(character);
            }
        }
    }

    /// The attached run is over: its script says goodbye, its groups go.
    fn detach_event(&mut self, key: RunKey) {
        let Some(place) = self.events.place_of(key) else {
            return;
        };
        let mut events = std::mem::take(&mut self.events);
        let now = self.tick_at;
        if let Some(running) = events.runs.get_mut(place) {
            running.run.finish(Winner::Nobody);
            let winner = running.run.winner().unwrap_or(Winner::Nobody);
            let code = running.run.setup().code.clone();
            if events.host.handles(&code, EventHook::Ended) {
                let view = self.view_of(running, Subject::Result(winner), now);
                // One try: an event that is gone has nobody to wait for.
                if let Ok(requests) = events.host.ask(&code, EventHook::Ended, &view) {
                    self.carry_out_requests(running, requests, EventHook::Ended, now);
                }
            }
            self.take_groups_away(running);
            self.let_nodes_stand(&running.run.setup().config, false);
            if crate::event::run::is_open_zone(&running.run.setup().config) {
                self.open_zone_ends(running);
            }
        }
        events.host.forget(key);
        events.runs.remove(place);
        self.put_events_back(events);
        tracing::info!(?key, "event left this instance");
    }

    /// The gathering nodes of a season come and go with its event. Two events with the same class are not counted:
    /// the first that ends takes them away.
    fn let_nodes_stand(&mut self, config: &EventConfig, stand: bool) {
        let EventConfig::Seasonal(season) = config else {
            return;
        };
        for class in &season.gathering_nodes {
            let nodes = self.set_nodes_of_class(class, stand);
            tracing::info!(%class, stand, nodes, "gathering nodes of a season");
        }
    }

    fn take_groups_away(&mut self, running: &Running) {
        let owner = owner_of(running.run.setup().key);
        // The bosses of a window live only while it is open (`guessed`).
        let is_window = running.run.setup().module == EventModuleKind::BossHourWindow;
        for (code, brought) in &running.groups {
            if !brought {
                continue;
            }
            let goes = running
                .run
                .setup()
                .spawns
                .iter()
                .find(|spawn| spawn.spawn_group == *code)
                .is_none_or(|spawn| spawn.despawn_on_end);
            let leave = if goes || is_window {
                Leave::Now
            } else {
                Leave::Killed
            };
            self.detach_spawn_group(code, owner, leave);
        }
    }

    /// Gives the events back after a pass that worked on them; what was noted meanwhile is kept.
    fn put_events_back(&mut self, mut events: Events) {
        let noted = std::mem::take(&mut self.events);
        events.entered.extend(noted.entered);
        events.left.extend(noted.left);
        events.deaths.extend(noted.deaths);
        events.steps.extend(noted.steps);
        events.runs.extend(noted.runs);
        self.events = events;
    }

    // ------------------------------------------------------------------ the pass

    /// Apply phase, once a tick, at its end: every run goes on.
    pub(super) fn event_pass(&mut self) {
        self.ranking_pass();
        self.settle_lucky_payments();
        self.report_hunt();
        self.report_race();
        self.five_clan_pass();
        if self.events.runs.is_empty() {
            self.events.entered.clear();
            self.events.left.clear();
            self.events.steps.clear();
            self.clear_sides();
            self.write_war_sides();
            return;
        }
        let now = self.tick_at;
        let mut events = std::mem::take(&mut self.events);
        events.host.begin_tick();
        self.take_moves(&mut events, now);
        let lying_down = self.open_zone_entries(&mut events);
        for running in &mut events.runs {
            for step in running.run.tick(now) {
                self.take_step(running, &mut events.host, step, now);
            }
            if let Some(module) = &mut running.module
                && !running.run.state().is_over()
            {
                let actions = module.on_tick(&running.run, now);
                self.take_actions(running, actions, now);
            }
            self.send_board(running, now);
            self.send_race_rank(running, now);
        }
        for running in &mut events.runs {
            self.vote_pass(running, now);
        }
        for (fallen, killer) in std::mem::take(&mut events.deaths) {
            for running in &mut events.runs {
                self.take_death(running, &mut events.host, &fallen, killer, now);
            }
        }
        self.take_race_steps(&mut events, now);
        self.run_hooks(&mut events, now);
        for running in &mut events.runs {
            self.end_stage_when_cleared(running, &mut events.host, now);
            self.decide(running, &mut events.host, now);
            self.show_state(running, now);
            if let Some(memory) = running.run.take_memory()
                && matches!(running.run.setup().key, RunKey::Occurrence(_))
            {
                running.reports.send(EventReport::Memory {
                    run: running.run.setup().key,
                    memory,
                });
            }
        }
        for running in &mut events.runs {
            self.note_gift_bans(running);
        }
        self.write_sides(&mut events, now);
        self.put_events_back(events);
        self.lie_down(lying_down);
        // The castle war's sides over the room's (PN 12.0.0): its module has none of its own.
        self.write_war_sides();
    }

    /// The entries and leaves of this tick, in the order leave, then entry: who comes back in the tick its old
    /// connection ended is inside.
    fn take_moves(&mut self, events: &mut Events, now: Instant) {
        for (character, reason, battle_points) in std::mem::take(&mut events.left) {
            // An older admission's leave after the newer entry.
            if self.by_character.contains_key(&character) {
                continue;
            }
            let broke = matches!(reason, LeaveReason::Disconnected | LeaveReason::Replaced);
            // It left the game: a logout, or a connection that ended (PN 5.0.0 counts them in the team wars).
            let left_the_game = broke || reason == LeaveReason::Logout;
            for running in &mut events.runs {
                let keeps_place = broke && matches!(running.run.setup().key, RunKey::Room(_));
                running.unshown.remove(&character);
                if let Some(votes) = &mut running.votes {
                    votes.leave(character, keeps_place);
                }
                let who = running.run.member(character).map(|member| member.player);
                // What it gained up to its departure: a member away at the end keeps it (Blood Valley, F 13020;
                // the end looks only at who is inside; `guessed`, `docs/phase-11/guessed-values-b26.md`).
                if !running.run.state().is_over() {
                    running.run.note_battle_points(character, battle_points);
                }
                if left_the_game
                    && !running.run.state().is_over()
                    && let (Some(player), Some(module)) = (who, &mut running.module)
                {
                    module.on_player_exit(&running.run, &player, now);
                }
                if let Some(player) = running.run.left(character, keeps_place, now)
                    && let Some(module) = &mut running.module
                {
                    module.on_player_leave(&running.run, &player, now);
                }
                if let Some(player) = who
                    && !running.run.state().is_over()
                {
                    let key = running.run.setup().key;
                    let code = running.run.setup().code.clone();
                    events.host.queue(
                        &code,
                        HookCall {
                            run: key,
                            hook: EventHook::PlayerLeft,
                            subject: Subject::Player(player.into()),
                        },
                    );
                }
            }
        }
        for character in std::mem::take(&mut events.entered) {
            let Some(placed) = self
                .by_character
                .get(&character)
                .and_then(|id| self.players.get(*id))
            else {
                continue;
            };
            let player = run_player(placed);
            let battle_points = placed.player.loyalty;
            for running in &mut events.runs {
                let key = running.run.setup().key;
                if !belongs(placed, key) {
                    continue;
                }
                running.run.entered(player);
                running.run.note_battle_points(character, battle_points);
                if let Some(votes) = &mut running.votes {
                    votes.enter(character, player.team, now);
                }
                running.unshown.insert(character);
                if let Some(module) = &mut running.module {
                    module.on_player_enter(&running.run, &player, now);
                }
                let code = running.run.setup().code.clone();
                events.host.queue(
                    &code,
                    HookCall {
                        run: key,
                        hook: EventHook::PlayerEntered,
                        subject: Subject::Player(player.into()),
                    },
                );
            }
        }
    }

    fn take_step(
        &mut self,
        running: &mut Running,
        host: &mut EventHost,
        step: RunStep,
        now: Instant,
    ) {
        let key = running.run.setup().key;
        let code = running.run.setup().code.clone();
        let mut hook = |hook, subject| {
            host.queue(
                &code,
                HookCall {
                    run: key,
                    hook,
                    subject,
                },
            );
        };
        match step {
            RunStep::Preparing => {
                running.make_module(now, &mut self.rng);
                running.show_to_all();
            }
            RunStep::Started => {
                running.make_module(now, &mut self.rng);
                running.votes = Votes::of(&running.run, &self.session.content.event_settings, now);
                running.show_to_all();
                if let Some(module) = &mut running.module {
                    let actions = module.on_start(&running.run, now);
                    self.take_actions(running, actions, now);
                }
                // Inferno Temple: its rooms' monsters and its boss stand only from the fight on (WP-B).
                let setup = Arc::clone(running.run.setup());
                if let EventConfig::TeamWar(config) = &setup.config
                    && let Some(rooms) = &config.temple
                    && !running.run.state().is_over()
                {
                    self.bring_temple(rooms, now);
                }
                hook(EventHook::Started, Subject::Run);
                self.fit_groups(running);
            }
            RunStep::StageBegan(number) => {
                running.stage_stood = false;
                hook(EventHook::Stage, Subject::Stage(number));
                self.fit_groups(running);
            }
            RunStep::TimerUp(name) => hook(EventHook::Timer, Subject::Timer(name)),
            RunStep::ResumesIn(seconds) => {
                self.tell_run(&running.run, &EventCall::resumes_in(seconds));
            }
            RunStep::Resumed => {
                if let Some(votes) = &mut running.votes {
                    votes.resumed(now);
                }
                self.tell_run(&running.run, &EventCall::pause(false, ""));
                // The clock of the clients stood as well: they get the time that is left.
                running.show_to_all();
            }
            RunStep::Gone(player) => {
                if let RunKey::Room(room) = key {
                    running.reports.send(EventReport::Left {
                        room,
                        character: player.character,
                        is_inside: false,
                        counts: !running.run.state().is_over(),
                    });
                }
                if let Some(votes) = &mut running.votes {
                    votes.leave(player.character, false);
                }
                if let Some(module) = &mut running.module {
                    module.on_player_leave(&running.run, &player, now);
                }
            }
            RunStep::TimeUp => {
                running.decide_since.get_or_insert(now);
            }
        }
    }

    fn take_death(
        &mut self,
        running: &mut Running,
        host: &mut EventHost,
        fallen: &Fallen,
        killer: Option<CharacterId>,
        now: Instant,
    ) {
        if !running.run.state().is_running() {
            return;
        }
        if let Some(module) = &mut running.module {
            let actions = module.on_unit_killed(&running.run, fallen, killer, now);
            self.take_actions(running, actions, now);
        }
        if let Fallen::Unit(unit) = fallen {
            let killer = killer
                .and_then(|character| running.run.member(character))
                .map(|member| member.player.into());
            host.queue(
                &running.run.setup().code.clone(),
                HookCall {
                    run: running.run.setup().key,
                    hook: EventHook::UnitKilled,
                    subject: Subject::Unit {
                        unit: unit.clone(),
                        killer,
                    },
                },
            );
        }
    }

    fn take_actions(&mut self, running: &mut Running, actions: Vec<EventAction>, now: Instant) {
        for action in actions {
            match action {
                EventAction::Score { team, by, points } => {
                    let change = running.run.add_score(team, points);
                    if let (true, Some(by), Ok(points)) =
                        (change.changed, by, u32::try_from(points))
                    {
                        running.run.credit(by, points);
                    }
                    self.after_score(running, change, now);
                }
                EventAction::Finish(winner) => self.finish(running, winner),
                EventAction::Done => self.report_done(running),
                EventAction::TooFast(character) => self.race_too_fast(character),
                EventAction::Gift {
                    character,
                    gift_box,
                } => self.race_gift(running, character, gift_box),
                EventAction::PutOut(character) => {
                    // World sends it home as after the escape button; it is no leave that bars it later.
                    if let RunKey::Room(room) = running.run.setup().key
                        && self.player_id(character).is_some()
                    {
                        running.reports.send(EventReport::Left {
                            room,
                            character,
                            is_inside: true,
                            counts: false,
                        });
                    }
                }
                // The door is the level's `BP_Door_C` of the team's nation and room, opened by its parameterless
                // multicast `OpenDoorMultiCast` (RE E1, RE B17 Q4); the door actors stand in a sublevel the level
                // export did not capture, so their paths are not known and no client is told yet (R-PROTO-1). The
                // door is open on the server's side: the respawn point and the scores do not wait for it.
                EventAction::DoorOpened { team, door } => tracing::info!(
                    event = %running.run.setup().code,
                    team,
                    door,
                    "a door of the temple opened"
                ),
            }
        }
    }

    fn after_score(
        &mut self,
        running: &mut Running,
        change: crate::event::run::ScoreChange,
        now: Instant,
    ) {
        if change.reached {
            running.decide_since.get_or_insert(now);
        }
        if change.changed {
            self.tell_scores_of(&running.run);
        }
    }

    // ------------------------------------------------------------------ scripts

    /// Calls the hooks that wait, the oldest first, until the script time of the tick is used up.
    fn run_hooks(&mut self, events: &mut Events, now: Instant) {
        while let Some(call) = events.host.next() {
            let Some(place) = events
                .runs
                .iter()
                .position(|running| running.run.setup().key == call.run)
            else {
                continue;
            };
            let Some(running) = events.runs.get_mut(place) else {
                continue;
            };
            // After the end only the last word is spoken.
            if running.run.state().is_over() && call.hook != EventHook::Ended {
                continue;
            }
            let code = running.run.setup().code.clone();
            let view = self.view_of(running, call.subject.clone(), now);
            match events.host.ask(&code, call.hook, &view) {
                Ok(requests) => self.carry_out_requests(running, requests, call.hook, now),
                Err(EventScriptError::OverBudget) => {
                    events.host.put_back(call);
                    return;
                }
                // Logged where it failed; what it asked for before is dropped and the run goes on.
                Err(EventScriptError::Failed) => {}
            }
        }
    }

    /// The copies a script reads.
    fn view_of(&self, running: &Running, subject: Subject, now: Instant) -> EventView {
        let run = &running.run;
        let inside = |team: Option<u8>| {
            let count = run
                .members()
                .filter(|member| member.away_since.is_none())
                .filter(|member| team.is_none() || member.player.team == team)
                .count();
            u32::try_from(count).unwrap_or(u32::MAX)
        };
        EventView {
            stage: run.stage(),
            seconds_left: run.seconds_left(now),
            scores: run.scores(),
            players: [inside(None), inside(Some(1)), inside(Some(2))],
            alive: self.alive_in(running),
            settings: Arc::clone(&run.setup().settings),
            values: run.values().clone(),
            subject,
        }
    }

    /// The living monsters of each spawn group of the run.
    fn alive_in(&self, running: &Running) -> BTreeMap<String, u32> {
        let mut alive: BTreeMap<String, u32> = running
            .run
            .setup()
            .spawns
            .iter()
            .map(|spawn| (spawn.spawn_group.clone(), 0))
            .collect();
        if alive.is_empty() {
            return alive;
        }
        for (_, npc) in self.npcs.iter().filter(|(_, npc)| npc.is_alive()) {
            if let Some(count) = self
                .spawns
                .point_of(&npc.spawn.point)
                .and_then(|point| alive.get_mut(&point.group.code))
            {
                *count = count.saturating_add(1);
            }
        }
        alive
    }

    /// Carries out what a script asked for. Every request is checked again; a wrong one is logged and the
    /// others count all the same.
    fn carry_out_requests(
        &mut self,
        running: &mut Running,
        requests: Vec<EventRequest>,
        hook: EventHook,
        now: Instant,
    ) {
        for request in requests {
            let notices_only = hook == EventHook::Ended;
            if notices_only && !matches!(request, EventRequest::Notice { .. }) {
                tracing::warn!(event = %running.run.setup().code, ?request, "request after the end dropped");
                continue;
            }
            let done = match request {
                EventRequest::SetValue { name, value } => running.run.set_value(name, value),
                EventRequest::AddScore { team, points } => {
                    let change = running.run.add_score(team, points);
                    self.after_score(running, change, now);
                    true
                }
                EventRequest::SetStage(number) => {
                    let went = running.run.set_stage(number, now);
                    if went {
                        running.stage_stood = false;
                        self.fit_groups(running);
                    }
                    went
                }
                EventRequest::Timer { name, seconds } => running.run.set_timer(name, seconds, now),
                EventRequest::Spawn(group) => self.bring_for_script(running, &group),
                EventRequest::Despawn(group) => {
                    let had = running.groups.remove(&group) == Some(true);
                    if had {
                        let owner = owner_of(running.run.setup().key);
                        self.detach_spawn_group(&group, owner, Leave::Now);
                    }
                    had
                }
                EventRequest::Notice { team, text } => {
                    let members: Vec<CharacterId> = running
                        .run
                        .members()
                        .filter(|member| team.is_none() || member.player.team == team)
                        .map(|member| member.player.character)
                        .collect();
                    for character in members {
                        // The language of the player, once something tells it to the server.
                        let line = EventCall::text(team, &text.in_language(None));
                        self.tell(character, line);
                    }
                    true
                }
                EventRequest::Finish(winner) => {
                    let is_there = match winner {
                        Winner::Player(who) => running.run.member(who).is_some(),
                        Winner::Team(team) => matches!(team, 1 | 2),
                        Winner::Draw | Winner::Nobody => true,
                    };
                    if is_there && running.run.state().is_running() {
                        self.finish(running, winner);
                    }
                    is_there
                }
            };
            if !done {
                tracing::warn!(
                    event = %running.run.setup().code,
                    ?hook,
                    "request of an event script not carried out"
                );
            }
        }
    }

    // ------------------------------------------------------------------ spawn groups

    /// Brings the groups of the present stage and takes those away whose stage is over.
    fn fit_groups(&mut self, running: &mut Running) {
        let owner = owner_of(running.run.setup().key);
        let over: Vec<String> = running
            .groups
            .keys()
            .filter(|code| !running.run.wants_group(code))
            .cloned()
            .collect();
        for code in over {
            if running.groups.remove(&code) == Some(true) {
                self.detach_spawn_group(&code, owner, Leave::Now);
            }
        }
        let wanted: Vec<String> = running
            .run
            .groups_now()
            .map(|spawn| spawn.spawn_group.clone())
            .filter(|code| !running.groups.contains_key(code))
            .collect();
        let setup = running.run.setup();
        let corpse_ms = setup.rules.boss_corpse_ms;
        let mode = match setup.module {
            EventModuleKind::BossHourWindow => {
                // Started by hand while its hours are not known: every boss comes once.
                let (minimum_ms, maximum_ms) = setup.window_wait_ms.unwrap_or((u32::MAX, u32::MAX));
                AttachMode::Window {
                    corpse_ms,
                    minimum_ms,
                    maximum_ms,
                }
            }
            EventModuleKind::BossTime => AttachMode::Once { corpse_ms },
            _ => AttachMode::AsPlaced,
        };
        // The window is one event for the whole server: most levels have none of its bosses.
        let is_everywhere = setup.module == EventModuleKind::BossHourWindow;
        for code in wanted {
            if is_everywhere && !self.level_has_group(&code) {
                running.groups.insert(code, false);
                continue;
            }
            let brought = self.bring_group(running, &code, owner, mode);
            running.groups.insert(code, brought);
        }
        if running.run.setup().module == EventModuleKind::BossTime
            && !running.groups.values().any(|brought| *brought)
        {
            // Nothing stands here for it: another channel's boss, or yesterday's still lives.
            self.report_done(running);
        }
    }

    fn bring_group(
        &mut self,
        running: &Running,
        code: &str,
        owner: SpawnOwner,
        mode: AttachMode,
    ) -> bool {
        if matches!(mode, AttachMode::Once { .. })
            && running.run.setup().module == EventModuleKind::BossTime
            && self.stands_already(code)
        {
            tracing::info!(
                group = code,
                "the boss of an earlier hour still lives: no second one"
            );
            return false;
        }
        // Refused and logged there: another channel's group, or one that a room's level has brought itself.
        self.attach_spawn_group(code, owner, mode).is_ok()
    }

    /// Whether the instance's level has a point of the group.
    fn level_has_group(&self, code: &str) -> bool {
        self.zone.as_ref().is_some_and(|zone| {
            self.session
                .content
                .spawns
                .group_points(&zone.level_path, code)
                .next()
                .is_some()
        })
    }

    /// Whether a living monster of a kind that group `code` would bring stands here already.
    fn stands_already(&self, code: &str) -> bool {
        let Some(level) = self.zone.as_ref().map(|zone| zone.level_path.clone()) else {
            return false;
        };
        let kinds: BTreeSet<_> = self
            .session
            .content
            .spawns
            .group_points(&level, code)
            .flat_map(|point| {
                point
                    .entries
                    .iter()
                    .map(|entry| entry.npc)
                    .chain(point.untimed_entries.iter().copied())
            })
            .collect();
        self.npcs
            .iter()
            .any(|(_, npc)| npc.is_alive() && kinds.contains(&npc.template))
    }

    /// A script brings a group: one of the event's own, in its stage, all bodies at once.
    fn bring_for_script(&mut self, running: &mut Running, code: &str) -> bool {
        if !running.run.wants_group(code) {
            tracing::warn!(
                event = %running.run.setup().code,
                group = code,
                "the group is none of the event's in this stage"
            );
            return false;
        }
        let owner = owner_of(running.run.setup().key);
        let mode = AttachMode::Once {
            corpse_ms: running.run.setup().rules.boss_corpse_ms,
        };
        let brought = self.bring_group(running, code, owner, mode);
        running.groups.insert(code.to_owned(), brought);
        brought
    }

    /// Ends a stage whose monsters are all dead.
    fn end_stage_when_cleared(
        &mut self,
        running: &mut Running,
        host: &mut EventHost,
        now: Instant,
    ) {
        if !running.run.state().is_running() {
            return;
        }
        let is_over = match running.run.stage_rule() {
            Some(StageAdvance::KillAll) => {
                let alive = self.alive_in(running);
                let left: u32 = running
                    .run
                    .groups_now()
                    .filter_map(|spawn| alive.get(&spawn.spawn_group))
                    .fold(0, |sum, count| sum.saturating_add(*count));
                running.stage_stood |= left > 0;
                running.stage_stood && left == 0
            }
            Some(StageAdvance::Score(needed)) => {
                running.run.scores().iter().any(|score| *score >= needed)
            }
            _ => false,
        };
        if is_over
            && let Some(next) = running.run.next_stage()
            && running.run.set_stage(next, now)
        {
            self.take_step(running, host, RunStep::StageBegan(next), now);
        }
    }

    // ------------------------------------------------------------------ the end

    /// Settles a run whose time is up or whose score is reached: the script's word, else the data's.
    fn decide(&mut self, running: &mut Running, host: &mut EventHost, now: Instant) {
        let Some(since) = running.decide_since else {
            return;
        };
        if !running.run.state().is_running() {
            return;
        }
        let code = running.run.setup().code.clone();
        if host.handles(&code, EventHook::Decide) {
            let view = self.view_of(running, Subject::Run, now);
            match host.ask(&code, EventHook::Decide, &view) {
                Ok(requests) => self.carry_out_requests(running, requests, EventHook::Decide, now),
                Err(EventScriptError::OverBudget)
                    if now.saturating_duration_since(since) < DECIDE_WAIT =>
                {
                    return;
                }
                Err(error) => {
                    tracing::warn!(event = %code, %error, "the data decides who won");
                }
            }
        }
        if running.run.state().is_running() {
            let winner = running
                .module
                .as_ref()
                .map_or(Winner::Nobody, |module| module.decide(&running.run));
            self.finish(running, winner);
        }
    }

    /// Keeps who may get no gift. Whoever lost the connection stays as it was, so nobody escapes a punishment by it.
    fn note_gift_bans(&self, running: &mut Running) {
        if !matches!(running.run.setup().key, RunKey::Room(_)) {
            return;
        }
        for member in running.run.members() {
            let character = member.player.character;
            let Some(id) = self.player_id(character) else {
                continue;
            };
            if self.forbids(id, Forbidden::EventGift) {
                running.without_gifts.insert(character);
            } else {
                running.without_gifts.remove(&character);
            }
        }
    }

    /// The run has its result. A room reports it and waits for the director; an attached event is done here.
    fn finish(&mut self, running: &mut Running, winner: Winner) {
        let key = running.run.setup().key;
        if matches!(key, RunKey::Occurrence(_)) {
            self.report_done(running);
            return;
        }
        if !running.run.finish(winner) {
            return;
        }
        // The battle points of the end, for a share measured by them (Blood Valley, F 13020).
        let members: Vec<CharacterId> = running
            .run
            .members()
            .map(|member| member.player.character)
            .collect();
        for character in members {
            if let Some(placed) = self
                .player_id(character)
                .and_then(|id| self.players.get(id))
            {
                running
                    .run
                    .note_battle_points(character, placed.player.loyalty);
            }
        }
        self.note_gift_bans(running);
        let mut participants = running
            .module
            .as_ref()
            .map_or_else(Vec::new, |module| module.participants(&running.run, winner));
        participants.retain(|who| !running.without_gifts.contains(&who.character));
        for character in &running.without_gifts {
            if let Some(id) = self.player_id(*character) {
                // It reads why it gets nothing.
                self.is_refused(id, Forbidden::EventGift);
            }
        }
        let has_teams = matches!(running.run.setup().module, EventModuleKind::TeamWar);
        tracing::info!(
            event = %running.run.setup().code,
            ?key,
            ?winner,
            paid = participants.len(),
            "event finished; its result goes to the director"
        );
        running
            .reports
            .send(EventReport::Finished(Box::new(RoomResult {
                run: key,
                event: running.run.setup().event,
                winner,
                scores: has_teams.then(|| running.run.scores()),
                participants,
            })));
    }

    fn report_done(&mut self, running: &mut Running) {
        let run = running.run.setup().key;
        if !std::mem::replace(&mut running.is_done, true) {
            running.reports.send(EventReport::Done {
                run,
                instance: self.id,
            });
        }
    }

    /// The result is written and paid: everybody sees who won.
    fn show_result(&mut self, key: RunKey) {
        let Some(running) = self.running(key) else {
            return;
        };
        running.run.kick_out();
        let winner = running.run.winner().unwrap_or(Winner::Nobody);
        let code = running.run.setup().code.clone();
        let calls: Vec<(CharacterId, EventCall)> = running
            .run
            .members()
            .map(|member| {
                let (character, team) = (member.player.character, member.player.team);
                (character, running.run.ended_call(character, team))
            })
            .collect();
        for (character, call) in calls {
            self.tell(character, call);
            self.tell(character, EventCall::registrations_cleared());
        }
        self.events.host.queue(
            &code,
            HookCall {
                run: key,
                hook: EventHook::Ended,
                subject: Subject::Result(winner),
            },
        );
    }

    // ------------------------------------------------------------------ pause

    fn pause_pressed(&mut self, id: PlayerId) {
        let now = self.tick_at;
        let Some((character, name)) = self
            .players
            .get(id)
            .map(|placed| (placed.character(), placed.player.name.clone()))
        else {
            return;
        };
        let mut answer = Err(PauseRefusal::NoMember);
        let mut key = None;
        for running in &mut self.events.runs {
            let of = running.run.setup().key;
            if matches!(of, RunKey::Room(_)) && running.run.member(character).is_some() {
                answer = running.run.pause_pressed(character, now);
                key = Some(of);
                break;
            }
        }
        match (answer, key) {
            (Ok(PausePress::Paused), Some(key)) => {
                tracing::info!(character_id = character.0, ?key, "event paused");
                self.tell_members(key, &EventCall::pause(true, &name));
            }
            // The countdown tells the rest.
            (Ok(_), _) => {}
            (Err(refusal), _) => {
                tracing::debug!(character_id = character.0, %refusal, "pause refused");
                let text = match refusal {
                    PauseRefusal::NoLimit => Some(NO_PAUSE_TEXT),
                    PauseRefusal::UsedUp => Some(PAUSE_USED_TEXT),
                    PauseRefusal::NotRunning | PauseRefusal::NoMember | PauseRefusal::HeldByGm => {
                        None
                    }
                };
                if let Some(text) = text {
                    self.tell(character, EventCall::text(None, text));
                }
            }
        }
    }

    // ------------------------------------------------------------------ telling the clients

    fn tell(&mut self, character: CharacterId, call: EventCall) {
        if let Some(id) = self.by_character.get(&character).copied() {
            self.queue_item_call(id, ItemCall::Event(Box::new(call)));
        }
    }

    fn tell_members(&mut self, key: RunKey, call: &EventCall) {
        let members: Vec<CharacterId> = self
            .event_run(key)
            .into_iter()
            .flat_map(EventRun::members)
            .map(|member| member.player.character)
            .collect();
        for character in members {
            self.tell(character, call.clone());
        }
    }

    /// [`Self::tell_members`] while the pass holds the run.
    fn tell_run(&mut self, run: &EventRun, call: &EventCall) {
        for member in run.members() {
            self.tell(member.player.character, call.clone());
        }
    }

    fn tell_scores(&mut self, key: RunKey) {
        let Some(place) = self.events.place_of(key) else {
            return;
        };
        let events = std::mem::take(&mut self.events);
        if let Some(running) = events.runs.get(place) {
            self.tell_scores_of(&running.run);
        }
        self.put_events_back(events);
    }

    /// The scores, on both transports.
    fn tell_scores_of(&mut self, run: &EventRun) {
        let record = run.score_record();
        for member in run.members() {
            let character = member.player.character;
            self.tell(character, run.score_call());
            if let (Some(id), Some(record)) = (self.by_character.get(&character).copied(), &record)
            {
                self.queue_tcp(id, record.clone());
            }
        }
    }

    /// Shows the present state of a room to the members that have not seen it, once their join is written.
    fn show_state(&mut self, running: &mut Running, now: Instant) {
        if matches!(running.run.setup().key, RunKey::Occurrence(_)) || running.module.is_none() {
            return;
        }
        let ready: Vec<(CharacterId, Option<u8>)> = running
            .unshown
            .iter()
            .filter_map(|character| {
                let id = self.by_character.get(character)?;
                let placed = self.players.get(*id).filter(|placed| can_be_told(placed))?;
                Some((*character, run_player(placed).team))
            })
            .collect();
        if ready.is_empty() {
            return;
        }
        let monsters = self
            .alive_in(running)
            .values()
            .fold(0_u32, |sum, count| sum.saturating_add(*count));
        for (character, team) in ready {
            running.unshown.remove(&character);
            let call = running.run.start_notify(team, monsters, now);
            self.tell(character, call);
            if let Some(mount) = running.run.mount_start_notify(now) {
                self.tell(character, mount);
            }
            self.tell(character, EventCall::registrations_cleared());
        }
    }

    // ------------------------------------------------------------------ sides

    /// Writes the side of every player to its unit: what the target rule reads.
    fn write_sides(&mut self, events: &mut Events, now: Instant) {
        let mut has_sides = false;
        for placed in self.players.values_mut() {
            let mut side: Option<EventSide> = None;
            for running in &events.runs {
                // An attached event leaves the sides to the zone, but for Death Valley's Deathmatch mode.
                if matches!(running.run.setup().key, RunKey::Occurrence(_))
                    && !crate::event::run::is_open_zone(&running.run.setup().config)
                {
                    continue;
                }
                side = Some(
                    match (&running.module, running.run.member(placed.player.character)) {
                        (Some(module), Some(member)) => {
                            match module.side_of(&running.run, &member.player, now) {
                                Some(side) => side,
                                None => continue,
                            }
                        }
                        // Before the start, and for whoever looks on.
                        _ => EventSide::Peace,
                    },
                );
            }
            has_sides |= side.is_some();
            placed.player.unit.combat.event_side = side;
        }
        events.has_sides = has_sides;
    }

    fn clear_sides(&mut self) {
        if std::mem::take(&mut self.events.has_sides) {
            for placed in self.players.values_mut() {
                placed.player.unit.combat.event_side = None;
            }
        }
    }
}

impl Running {
    /// Makes the module once the room is complete, and tells it who is there.
    fn make_module(&mut self, now: Instant, rng: &mut impl rand::Rng) {
        if self.module.is_some() {
            return;
        }
        let mut module = module_of(&self.run, now, rng);
        for member in self.run.members() {
            module.on_player_enter(&self.run, &member.player, now);
        }
        self.module = Some(module);
    }

    /// Everybody is told the present state again.
    fn show_to_all(&mut self) {
        self.unshown = self
            .run
            .members()
            .map(|member| member.player.character)
            .collect();
    }
}
