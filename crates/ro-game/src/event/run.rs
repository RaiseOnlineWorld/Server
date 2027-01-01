//! One run of an event in an instance (Phase 7 Task 6): its clock, scores, stages, timers, players and
//! result, without the instance around it. A room is one run ([`RunKey::Room`]); an event without rooms has
//! one in every instance it is attached to ([`RunKey::Occurrence`]).
//!
//! **Clock.** All times are monotonic. A room waits until everybody it expects is there or
//! `EventRoomStartWaitMs` is over, then prepares, then runs. An attached event runs at once. A pause stops the
//! clock: the end, the stage's end and the script's timers move on by its length.
//!
//! **The first result counts.** [`EventRun::finish`] sets it once; scores, stages, timers and later results
//! change nothing after it.
//!
//! **Who lost the connection** keeps its place in the run for `EventAwayMs` (K226 (3)); who left on purpose is
//! gone at once.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_content::event::config::EventConfig;
use ro_content::event::definition::{EventModuleKind, PlainSetting, RunMode};
use ro_content::event::schedule::ScheduleKind;
use ro_content::event::{EventSpawn, EventStage, SpawnAction, StageAdvance};
use ro_content::{Content, EventSettingKey as Key, EventSettings, Nation, PlayerClass};
use ro_db::{EventRoomRunId, EventRunId, RunMemory};
use ro_protocol::enums::{
    EDungeonDifficulty, EevtRoomStatement as Statement, EevtRoomType, RoomType,
};
use ro_util::{CharacterId, EventId};

use super::rules::{DeathCost, Overrides};
use super::script::{MOST_TIMERS, MOST_VALUES, ScriptPlayer, Winner};
use super::state::RoomState;
use crate::deadline::lock_until;

const SECONDS_PER_MINUTE: u64 = 60;
const MS_PER_S: u64 = 1_000;
/// The longest a GM's pause (`/PauseEvent`) holds the fight before its countdown begins by itself (guessed: the
/// official command has no limit that is known; ours, so that a forgotten pause does not keep a room open).
pub const GM_PAUSE_LONGEST: Duration = Duration::from_secs(30 * 60);

/// Which run it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RunKey {
    /// An event attached to the instances of its zone (`game.event_run`).
    Occurrence(EventRunId),
    /// A room (`game.event_room_run`).
    Room(EventRoomRunId),
}

/// The server's own numbers of a run (`content.mechanic_setting`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunRules {
    /// How long a room waits for its last player.
    pub start_wait: Duration,
    /// How long a lost connection keeps the place.
    pub away: Duration,
    /// The countdown at the end of a pause.
    pub resume_countdown: Duration,
    /// The points of a killed player in a team war.
    pub player_kill_points: i32,
    /// The corpse time of a boss without one.
    pub boss_corpse_ms: u32,
}

impl RunRules {
    /// The numbers of the settings.
    pub fn of(settings: &EventSettings) -> Self {
        let number = |key| settings.count(key);
        Self {
            start_wait: settings.duration(Key::EventRoomStartWaitMs),
            away: settings.duration(Key::EventAwayMs),
            resume_countdown: settings.duration(Key::EventResumeCountdownMs),
            player_kill_points: i32::try_from(number(Key::EventPlayerKillPoints)).unwrap_or(0),
            boss_corpse_ms: u32::try_from(number(Key::EventBossCorpseMs)).unwrap_or(0),
        }
    }
}

/// What a run is made of. The director builds it from the content and sends it to the instances.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSetup {
    /// Which run.
    pub key: RunKey,
    /// The occurrence a room belongs to; the run itself for an attached event.
    pub occurrence: Option<EventRunId>,
    /// The schedule (`event_schedule.schedule_number`) that started the occurrence of a room; `None` = an operator,
    /// a script, or no room. The round of a schedule may have other room characters (`schedule_levels`).
    pub schedule: Option<i16>,
    /// The event.
    pub event: EventId,
    /// Its short name: what the logs and the scripts use.
    pub code: String,
    /// The name the client shows.
    pub name: String,
    /// The module that runs it.
    pub module: EventModuleKind,
    /// `EEVTRoomType`; `None` = none the client knows.
    pub room_type: Option<EevtRoomType>,
    /// The `RoomType` of its zone (`zone_definition.room_type`); `None` without a zone. What
    /// `ClientEventStartNotify.RoomType` carries, which the client stores into `EventProgress_C.EventType` (RE peer,
    /// P7-R1); `guessed`: which value the official server sends needs a recording.
    pub zone_room_type: RoomType,
    /// The difficulty of a dungeon.
    pub difficulty: Option<EDungeonDifficulty>,
    /// The players a room waits for.
    pub expected: u32,
    /// The time before the fight.
    pub preparation: Duration,
    /// The time of the fight; `None` = no fixed length.
    pub duration: Option<Duration>,
    /// How long the pauses of a run may last together (`guessed`: the setting names one pause, and without a sum a
    /// losing side could keep a room open for ever); `None` = pausing is refused.
    pub pause_limit: Option<Duration>,
    /// The score that ends the run.
    pub winning_score: Option<u32>,
    /// The rules it changes.
    pub overrides: Overrides,
    /// The names of team A and B.
    pub team_names: [String; 2],
    /// Its stages, in order.
    pub stages: Vec<EventStage>,
    /// Its spawn groups.
    pub spawns: Vec<EventSpawn>,
    /// The shortest and longest wait between two spawns of a boss, ms, of an event with an hour window.
    pub window_wait_ms: Option<(u32, u32)>,
    /// The settings of the module.
    pub config: EventConfig,
    /// The settings a script reads by name.
    pub settings: Arc<BTreeMap<String, PlainSetting>>,
    /// The server's own numbers.
    pub rules: RunRules,
    /// What an attached run kept over a restart.
    pub memory: RunMemory,
}

/// What a room is opened with, beside its event.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomFacts {
    /// The occurrence it belongs to; `None` for a dungeon a party opened.
    pub occurrence: Option<EventRunId>,
    /// The schedule that started the occurrence; `None` = an operator, a script, or no occurrence.
    pub schedule: Option<i16>,
    /// The players that will come.
    pub expected: u32,
    /// The difficulty.
    pub difficulty: Option<EDungeonDifficulty>,
    /// The names of team A and B, empty without teams.
    pub team_names: [String; 2],
}

/// The wait inside the hour window of `event`; one event has one window.
fn window_wait_ms(content: &Content, event: EventId) -> Option<(u32, u32)> {
    const MS_PER_MINUTE: u32 = 60_000;
    let schedules = content.events.schedules().iter();
    schedules
        .filter(|schedule| schedule.event == event)
        .find_map(|schedule| match schedule.kind {
            ScheduleKind::Window(Some(window)) => Some((
                window.interval_minutes.saturating_mul(MS_PER_MINUTE),
                window
                    .interval_maximum_minutes
                    .saturating_mul(MS_PER_MINUTE),
            )),
            _ => None,
        })
}

impl RunSetup {
    /// The run of the attached event `event`; `seconds_left` replaces its length, `None` = it has none.
    /// `None` when the content has no such event.
    pub fn attached(
        content: &Content,
        event: EventId,
        run: EventRunId,
        seconds_left: Option<u64>,
        memory: RunMemory,
    ) -> Option<Self> {
        let mut setup = Self::base(content, event, RunKey::Occurrence(run))?;
        setup.occurrence = Some(run);
        setup.duration = seconds_left.map(Duration::from_secs);
        setup.memory = memory;
        Some(setup)
    }

    /// The run of a room of `event`. `None` when the content has no such event.
    pub fn room(
        content: &Content,
        event: EventId,
        run: EventRoomRunId,
        facts: RoomFacts,
    ) -> Option<Self> {
        let mut setup = Self::base(content, event, RunKey::Room(run))?;
        setup.occurrence = facts.occurrence;
        setup.schedule = facts.schedule;
        setup.expected = facts.expected;
        setup.difficulty = facts.difficulty;
        setup.team_names = facts.team_names;
        Some(setup)
    }

    fn base(content: &Content, event: EventId, key: RunKey) -> Option<Self> {
        let definition = content.events.definition(event)?;
        let minutes = |n: u32| Duration::from_secs(u64::from(n).saturating_mul(SECONDS_PER_MINUTE));
        let has_rooms = definition.run_mode == RunMode::Instance;
        Some(Self {
            key,
            occurrence: None,
            schedule: None,
            event,
            code: definition.code.clone(),
            name: definition.name.clone(),
            module: definition.module,
            room_type: definition.room_type,
            zone_room_type: definition
                .zone
                .and_then(|zone| content.zones.definition(zone))
                .map_or(RoomType::None, |zone| zone.room_type),
            difficulty: None,
            expected: 0,
            preparation: gate_wait(&definition.config).unwrap_or_else(|| {
                definition
                    .preparation_minutes
                    .map_or(Duration::ZERO, minutes)
            }),
            duration: definition.duration_minutes.map(minutes),
            pause_limit: definition.pause_minutes.filter(|m| *m > 0).map(minutes),
            winning_score: definition.winning_score,
            overrides: Overrides {
                priority: definition.priority,
                zone_rules: definition.rule_override.clone(),
                // Death Valley's Deathmatch mode (F 20151) costs what a death match room costs, though it has none.
                death: (has_rooms || is_open_zone(&definition.config))
                    .then(|| DeathCost::in_room_of(definition.module)),
            },
            team_names: Default::default(),
            stages: content.events.stages(event).to_vec(),
            spawns: content.events.spawns(event).to_vec(),
            window_wait_ms: window_wait_ms(content, event),
            config: definition.config.clone(),
            settings: Arc::new(definition.plain_settings.clone()),
            rules: RunRules::of(&content.event_settings),
            memory: RunMemory::default(),
        })
    }
}

/// A player of a run, as it was when the instance last looked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunPlayer {
    /// The character.
    pub character: CharacterId,
    /// Its team.
    pub team: Option<u8>,
    /// Its class.
    pub class: PlayerClass,
    /// Its level.
    pub level: i32,
    /// Its nation.
    pub nation: Nation,
    /// Its gear score.
    pub gear_score: u32,
}

impl From<RunPlayer> for ScriptPlayer {
    fn from(player: RunPlayer) -> Self {
        Self {
            character: player.character,
            team: player.team,
            class: player.class,
            level: player.level,
            nation: player.nation,
        }
    }
}

/// A place in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// Who.
    pub player: RunPlayer,
    /// The points it made for its team.
    pub points: u32,
    /// Since when it has no connection; `None` = it is inside.
    pub away_since: Option<Instant>,
    /// Its battle points at its first arrival and when the instance last looked; `None` = not looked at yet.
    pub battle_points: Option<BattlePoints>,
}

/// The battle points of a member during a run (`loyalty`): Blood Valley pays a share of the best gain (F 13020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattlePoints {
    /// At its first arrival.
    pub at_entry: i64,
    /// When the instance last looked.
    pub now: i64,
}

impl BattlePoints {
    /// What it gained in the run; a loss is no gain.
    pub fn gained(self) -> u64 {
        u64::try_from(self.now.saturating_sub(self.at_entry)).unwrap_or(0)
    }
}

/// What the clock of a run brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStep {
    /// Everybody is there: the preparation begins.
    Preparing,
    /// The fight begins, or goes on after a restart.
    Started,
    /// A stage began.
    StageBegan(i16),
    /// A timer of the script is up.
    TimerUp(String),
    /// The pause is nearly over: so many seconds.
    ResumesIn(u32),
    /// The pause is over.
    Resumed,
    /// Somebody was away for too long: its place is given up.
    Gone(RunPlayer),
    /// The time is up: a result is needed.
    TimeUp,
}

/// Why nobody may pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PauseRefusal {
    /// `event_definition.pause_minutes` is empty.
    #[error("this event cannot be paused")]
    NoLimit,
    /// The fight does not run.
    #[error("nothing runs that could be paused")]
    NotRunning,
    /// The player is not one of the run.
    #[error("the player takes no part")]
    NoMember,
    /// The pauses of this run have used the time there is for them.
    #[error("the time for pauses is used up")]
    UsedUp,
    /// A GM paused the fight: only a GM ends that pause (Phase 8 Task 21, guessed).
    #[error("a GM paused the fight")]
    HeldByGm,
}

#[derive(Debug, Clone, Copy)]
struct Pause {
    since: Instant,
    /// The countdown begins at this moment at the latest.
    resume_at: Instant,
    /// The last second that was told.
    told: Option<u32>,
    /// A GM's pause: it uses none of the time of the players' pauses.
    by_gm: bool,
}

/// The change of a score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreChange {
    /// Whether the score is another one now.
    pub changed: bool,
    /// Whether a team has the winning score.
    pub reached: bool,
}

/// A run (module documentation).
#[derive(Debug)]
pub struct EventRun {
    setup: Arc<RunSetup>,
    state: RoomState,
    /// A room waits for its players until then.
    waits_until: Instant,
    fight_at: Instant,
    ends: Option<Instant>,
    scores: [u32; 2],
    stage: Option<i16>,
    stage_ends: Option<Instant>,
    timers: BTreeMap<String, Instant>,
    values: BTreeMap<String, i64>,
    /// The stage or a number changed since [`Self::take_memory`].
    memory_changed: bool,
    pause: Option<Pause>,
    /// How long the pauses that are over lasted.
    paused_for: Duration,
    members: BTreeMap<CharacterId, Member>,
    winner: Option<Winner>,
    time_up_told: bool,
}

/// Seconds from `now` to `end`, a part of a second counted as one.
fn seconds_between(now: Instant, end: Instant) -> u64 {
    let left = end.saturating_duration_since(now);
    u64::try_from(left.as_millis())
        .unwrap_or(u64::MAX)
        .div_ceil(MS_PER_S)
}

impl EventRun {
    /// The run `setup`, taken in hand at `now`.
    pub fn new(setup: Arc<RunSetup>, now: Instant) -> Self {
        let mut state = RoomState::default();
        // A run exists only once its instance does; the two steps before that were the director's.
        for step in [Statement::WaitingTeleport, Statement::WaitingStart] {
            // The way of the table: it cannot be refused.
            let _ = state.advance(step);
        }
        Self {
            state,
            waits_until: lock_until(now, setup.rules.start_wait),
            fight_at: now,
            ends: None,
            scores: [0; 2],
            stage: None,
            stage_ends: None,
            timers: BTreeMap::new(),
            values: setup.memory.values.clone(),
            memory_changed: false,
            pause: None,
            paused_for: Duration::ZERO,
            members: BTreeMap::new(),
            winner: None,
            time_up_told: false,
            setup,
        }
    }

    /// What it is made of.
    pub fn setup(&self) -> &Arc<RunSetup> {
        &self.setup
    }

    /// Where it stands.
    pub fn state(&self) -> RoomState {
        self.state
    }

    /// The scores of team 1 and 2.
    pub fn scores(&self) -> [u32; 2] {
        self.scores
    }

    /// The stage it is in.
    pub fn stage(&self) -> Option<i16> {
        self.stage
    }

    /// The numbers its script kept.
    pub fn values(&self) -> &BTreeMap<String, i64> {
        &self.values
    }

    /// The result, once it is over.
    pub fn winner(&self) -> Option<Winner> {
        self.winner
    }

    /// Its members, wherever they are, in character order.
    pub fn members(&self) -> impl Iterator<Item = &Member> {
        self.members.values()
    }

    /// One member.
    pub fn member(&self, character: CharacterId) -> Option<&Member> {
        self.members.get(&character)
    }

    /// The seconds left: of the preparation while it lasts, else of the fight. `None` = no fixed length.
    pub fn seconds_left(&self, now: Instant) -> Option<u64> {
        match self.state.statement() {
            Statement::WaitingPrepare => Some(seconds_between(now, self.fight_at)),
            // While it is paused the clock stands where the pause began.
            _ => {
                let at = self.pause.map_or(now, |pause| pause.since);
                self.ends.map(|ends| seconds_between(at, ends))
            }
        }
    }

    // ------------------------------------------------------------------ players

    /// A player comes in, for the first time or again. `true` = it was away and has its old place.
    ///
    /// **The level and the gear score of its first arrival stay** until the reward is paid (K253 (2)): the official
    /// server takes the gear score at the entry (PN 11.0.4 (7)), so neither a change of gear inside nor a new
    /// connection chooses another reward. That the arrival is the entry, and that the level follows the same rule, is
    /// `guessed`.
    pub fn entered(&mut self, player: RunPlayer) -> bool {
        match self.members.get_mut(&player.character) {
            Some(member) => {
                member.player = RunPlayer {
                    level: member.player.level,
                    gear_score: member.player.gear_score,
                    ..player
                };
                member.away_since.take().is_some()
            }
            None => {
                self.members.insert(
                    player.character,
                    Member {
                        player,
                        points: 0,
                        away_since: None,
                        battle_points: None,
                    },
                );
                false
            }
        }
    }

    /// A player is not in the instance any more. `keeps_place` = its connection broke; else it is gone, and
    /// the answer is what it was.
    pub fn left(
        &mut self,
        character: CharacterId,
        keeps_place: bool,
        now: Instant,
    ) -> Option<RunPlayer> {
        if self.state.is_over() {
            // The result stands, and with it who was there.
            return None;
        }
        if keeps_place {
            if let Some(member) = self.members.get_mut(&character) {
                member.away_since = Some(now);
            }
            return None;
        }
        self.members.remove(&character).map(|member| member.player)
    }

    /// The battle points of a member are `points` now; the first look is its entry. A character that is no member
    /// changes nothing.
    pub fn note_battle_points(&mut self, character: CharacterId, points: i64) {
        if let Some(member) = self.members.get_mut(&character) {
            member.battle_points = Some(match member.battle_points {
                Some(known) => BattlePoints {
                    now: points,
                    ..known
                },
                None => BattlePoints {
                    at_entry: points,
                    now: points,
                },
            });
        }
    }

    // ------------------------------------------------------------------ the clock

    /// What is due at `now`, in order.
    pub fn tick(&mut self, now: Instant) -> Vec<RunStep> {
        let mut steps = Vec::new();
        self.give_up_places(now, &mut steps);
        match self.state.statement() {
            Statement::WaitingStart => self.start_if_ready(now, &mut steps),
            Statement::WaitingPrepare if now >= self.fight_at => self.begin(now, &mut steps),
            Statement::Running => self.run_clock(now, &mut steps),
            Statement::Paused => {
                if self.pause.is_none_or(|pause| now >= pause.resume_at) {
                    self.count_down(now);
                }
            }
            Statement::WaitingUnpause => self.resume_when_due(now, &mut steps),
            _ => {}
        }
        steps
    }

    fn give_up_places(&mut self, now: Instant, steps: &mut Vec<RunStep>) {
        if self.state.is_over() {
            return;
        }
        let away = self.setup.rules.away;
        let gone: Vec<CharacterId> = self
            .members
            .iter()
            .filter(|(_, member)| {
                member
                    .away_since
                    .is_some_and(|since| now.saturating_duration_since(since) >= away)
            })
            .map(|(character, _)| *character)
            .collect();
        for character in gone {
            if let Some(member) = self.members.remove(&character) {
                steps.push(RunStep::Gone(member.player));
            }
        }
    }

    fn step_to(&mut self, to: Statement) -> bool {
        match self.state.advance(to) {
            Ok(()) => true,
            Err(error) => {
                tracing::error!(event = %self.setup.code, %error, "wrong step of an event refused");
                false
            }
        }
    }

    fn start_if_ready(&mut self, now: Instant, steps: &mut Vec<RunStep>) {
        let is_ready = match self.setup.key {
            RunKey::Occurrence(_) => true,
            RunKey::Room(_) => {
                let inside = self
                    .members
                    .values()
                    .filter(|member| member.away_since.is_none())
                    .count();
                let expected = usize::try_from(self.setup.expected).unwrap_or(usize::MAX);
                inside > 0 && (inside >= expected || now >= self.waits_until)
            }
        };
        if !is_ready {
            return;
        }
        self.step_to(Statement::Started);
        self.step_to(Statement::WaitingPrepare);
        self.fight_at = lock_until(now, self.setup.preparation);
        if now < self.fight_at {
            steps.push(RunStep::Preparing);
        } else {
            self.begin(now, steps);
        }
    }

    fn begin(&mut self, now: Instant, steps: &mut Vec<RunStep>) {
        if !self.step_to(Statement::Running) {
            return;
        }
        self.ends = self.setup.duration.map(|length| lock_until(now, length));
        steps.push(RunStep::Started);
        let first = self
            .setup
            .memory
            .stage
            .or_else(|| self.setup.stages.first().map(|stage| stage.number));
        if let Some(number) = first
            && self.set_stage(number, now)
        {
            steps.push(RunStep::StageBegan(number));
        }
    }

    fn run_clock(&mut self, now: Instant, steps: &mut Vec<RunStep>) {
        if self.stage_ends.is_some_and(|end| now >= end)
            && let Some(next) = self.next_stage()
            && self.set_stage(next, now)
        {
            steps.push(RunStep::StageBegan(next));
        }
        let due: Vec<String> = self
            .timers
            .iter()
            .filter(|(_, at)| now >= **at)
            .map(|(name, _)| name.clone())
            .collect();
        for name in due {
            self.timers.remove(&name);
            steps.push(RunStep::TimerUp(name));
        }
        if !self.time_up_told && self.ends.is_some_and(|ends| now >= ends) {
            self.time_up_told = true;
            steps.push(RunStep::TimeUp);
        }
    }

    // ------------------------------------------------------------------ stages, scores, timers

    /// The stage after the present one.
    pub fn next_stage(&self) -> Option<i16> {
        let now = self.stage?;
        self.setup
            .stages
            .iter()
            .map(|stage| stage.number)
            .find(|number| *number > now)
    }

    /// The rule that ends the present stage.
    pub fn stage_rule(&self) -> Option<StageAdvance> {
        let now = self.stage?;
        self.setup
            .stages
            .iter()
            .find(|stage| stage.number == now)
            .map(|stage| stage.advance)
    }

    /// Goes to stage `number`; `false` = the event has no such stage, it is there already, or nothing runs.
    pub fn set_stage(&mut self, number: i16, now: Instant) -> bool {
        if !self.state.is_running() || self.stage == Some(number) {
            return false;
        }
        let Some(stage) = self.setup.stages.iter().find(|s| s.number == number) else {
            return false;
        };
        let limit = match stage.advance {
            StageAdvance::Time(seconds) => Some(seconds),
            _ => stage.maximum_seconds,
        };
        self.stage_ends =
            limit.map(|seconds| lock_until(now, Duration::from_secs(u64::from(seconds))));
        self.stage = Some(number);
        self.memory_changed = true;
        true
    }

    /// Changes the score of `team` (1 or 2), never below 0. Nothing counts but in the fight.
    pub fn add_score(&mut self, team: u8, points: i32) -> ScoreChange {
        let nothing = ScoreChange {
            changed: false,
            reached: false,
        };
        if !self.state.is_running() {
            return nothing;
        }
        let Some(score) = usize::from(team)
            .checked_sub(1)
            .and_then(|place| self.scores.get_mut(place))
        else {
            return nothing;
        };
        let before = *score;
        *score = score.saturating_add_signed(points);
        ScoreChange {
            changed: *score != before,
            reached: self
                .setup
                .winning_score
                .is_some_and(|winning| *score >= winning),
        }
    }

    /// Sets both scores (an operator); it counts like every other change.
    pub fn set_scores(&mut self, scores: [u32; 2]) -> ScoreChange {
        if !self.state.is_running() {
            return ScoreChange {
                changed: false,
                reached: false,
            };
        }
        let changed = self.scores != scores;
        self.scores = scores;
        ScoreChange {
            changed,
            reached: self
                .setup
                .winning_score
                .is_some_and(|winning| scores.iter().any(|score| *score >= winning)),
        }
    }

    /// Credits points to a member: what its share of the reward is measured by.
    pub fn credit(&mut self, character: CharacterId, points: u32) {
        if self.state.is_running()
            && let Some(member) = self.members.get_mut(&character)
        {
            member.points = member.points.saturating_add(points);
        }
    }

    /// Keeps a number of the script; `false` = the run keeps [`MOST_VALUES`] already.
    pub fn set_value(&mut self, name: String, value: i64) -> bool {
        if !self.values.contains_key(&name) && self.values.len() >= MOST_VALUES {
            return false;
        }
        if self.values.insert(name, value) != Some(value) {
            self.memory_changed = true;
        }
        true
    }

    /// Starts a timer of the script; `false` = [`MOST_TIMERS`] run already, or nothing runs.
    pub fn set_timer(&mut self, name: String, seconds: u32, now: Instant) -> bool {
        let is_new = !self.timers.contains_key(&name);
        if !self.state.is_running() || (is_new && self.timers.len() >= MOST_TIMERS) {
            return false;
        }
        let at = lock_until(now, Duration::from_secs(u64::from(seconds)));
        self.timers.insert(name, at);
        true
    }

    /// An operator gives the run another time.
    pub fn set_seconds_left(&mut self, seconds: u64, now: Instant) -> bool {
        if !self.state.is_running() {
            return false;
        }
        self.ends = Some(lock_until(now, Duration::from_secs(seconds)));
        self.time_up_told = false;
        true
    }

    /// What an attached run has to keep over a restart, once after each change.
    pub fn take_memory(&mut self) -> Option<RunMemory> {
        std::mem::take(&mut self.memory_changed).then(|| RunMemory {
            stage: self.stage,
            values: self.values.clone(),
        })
    }

    /// Whether spawn group `code` belongs to the run in its present stage.
    pub fn wants_group(&self, code: &str) -> bool {
        self.setup
            .spawns
            .iter()
            .any(|spawn| spawn.spawn_group == code && self.is_in_stage(spawn))
    }

    /// The spawn groups that stand in the present stage because the tables say so.
    pub fn groups_now(&self) -> impl Iterator<Item = &EventSpawn> {
        self.setup
            .spawns
            .iter()
            .filter(|spawn| spawn.action == SpawnAction::Add && self.is_in_stage(spawn))
    }

    fn is_in_stage(&self, spawn: &EventSpawn) -> bool {
        match (spawn.stage_from, spawn.stage_to, self.stage) {
            (None, None, _) => true,
            (_, _, None) => false,
            (from, to, Some(stage)) => {
                from.is_none_or(|from| stage >= from) && to.is_none_or(|to| stage <= to)
            }
        }
    }

    // ------------------------------------------------------------------ pause

    /// A player pauses the fight, or ends the pause it is in (both come from one button).
    ///
    /// # Errors
    /// [`PauseRefusal`].
    pub fn pause_pressed(
        &mut self,
        character: CharacterId,
        now: Instant,
    ) -> Result<PausePress, PauseRefusal> {
        if !self.members.contains_key(&character) {
            return Err(PauseRefusal::NoMember);
        }
        let limit = self.setup.pause_limit.ok_or(PauseRefusal::NoLimit)?;
        match self.state.statement() {
            Statement::Running => {
                let left = limit.saturating_sub(self.paused_for);
                if left.is_zero() {
                    return Err(PauseRefusal::UsedUp);
                }
                self.step_to(Statement::Paused);
                self.pause = Some(Pause {
                    since: now,
                    resume_at: lock_until(now, left),
                    told: None,
                    by_gm: false,
                });
                Ok(PausePress::Paused)
            }
            Statement::Paused if self.pause.is_some_and(|pause| pause.by_gm) => {
                Err(PauseRefusal::HeldByGm)
            }
            Statement::Paused => {
                self.count_down(now);
                Ok(PausePress::Resuming)
            }
            _ => Err(PauseRefusal::NotRunning),
        }
    }

    /// A GM pauses the fight, or ends the pause (`/PauseEvent`, Phase 8 Task 21; guessed from the row's
    /// description "pause an pvp, partyVs, clanVs or dungeon events"). The GM need not take part, the event
    /// need not allow pauses, and the pause uses none of the players' time; it ends by the GM's next command, or
    /// by itself after [`GM_PAUSE_LONGEST`]. A player's pause is ended the same way.
    ///
    /// # Errors
    /// [`PauseRefusal::NotRunning`] before the fight and after it.
    pub fn gm_pause(&mut self, now: Instant) -> Result<PausePress, PauseRefusal> {
        match self.state.statement() {
            Statement::Running => {
                self.step_to(Statement::Paused);
                self.pause = Some(Pause {
                    since: now,
                    resume_at: lock_until(now, GM_PAUSE_LONGEST),
                    told: None,
                    by_gm: true,
                });
                Ok(PausePress::Paused)
            }
            Statement::Paused => {
                self.count_down(now);
                Ok(PausePress::Resuming)
            }
            _ => Err(PauseRefusal::NotRunning),
        }
    }

    fn count_down(&mut self, now: Instant) {
        if self.step_to(Statement::WaitingUnpause)
            && let Some(pause) = &mut self.pause
        {
            pause.resume_at = lock_until(now, self.setup.rules.resume_countdown);
            pause.told = None;
        }
    }

    fn resume_when_due(&mut self, now: Instant, steps: &mut Vec<RunStep>) {
        let Some(pause) = &mut self.pause else {
            self.step_to(Statement::Running);
            return;
        };
        if now < pause.resume_at {
            let left = u32::try_from(seconds_between(now, pause.resume_at)).unwrap_or(u32::MAX);
            if pause.told != Some(left) {
                pause.told = Some(left);
                steps.push(RunStep::ResumesIn(left));
            }
            return;
        }
        let stood = now.saturating_duration_since(pause.since);
        let by_gm = pause.by_gm;
        self.pause = None;
        if !by_gm {
            self.paused_for = self.paused_for.saturating_add(stood);
        }
        for at in self
            .ends
            .iter_mut()
            .chain(self.stage_ends.iter_mut())
            .chain(self.timers.values_mut())
        {
            *at = lock_until(*at, stood);
        }
        self.step_to(Statement::Running);
        steps.push(RunStep::Resumed);
    }

    // ------------------------------------------------------------------ the end

    /// Ends the run with `winner`; `true` = this call did it. The first result stands.
    pub fn finish(&mut self, winner: Winner) -> bool {
        if self.state.is_over() || !self.step_to(Statement::Finished) {
            return false;
        }
        self.winner = Some(winner);
        self.timers.clear();
        self.pause = None;
        true
    }

    /// The result is written and shown: the players go home.
    pub fn kick_out(&mut self) {
        if self.state.statement() == Statement::Finished {
            self.step_to(Statement::WatitingKickOut);
        }
    }
}

/// What the pause button did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PausePress {
    /// The fight stands.
    Paused,
    /// The countdown to go on runs.
    Resuming,
}

/// The wait at the gate of a mount race (K390 (3), official guide F 16917: 30 s), which replaces the event's
/// preparation minutes; `None` for every other event.
fn gate_wait(config: &EventConfig) -> Option<Duration> {
    match config {
        EventConfig::MountRace(race) => race
            .gate_wait_s
            .map(|seconds| Duration::from_secs(u64::from(seconds.get()))),
        _ => None,
    }
}

/// Whether `config` is the death match as the mode of an open zone (Death Valley, official guide F 20151).
pub fn is_open_zone(config: &EventConfig) -> bool {
    matches!(config, EventConfig::Deathmatch(death_match) if death_match.open_zone)
}

#[cfg(test)]
mod tests;
