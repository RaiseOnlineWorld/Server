//! Instances: one live copy of a zone definition, run as its own tokio task with a fixed tick
//! (spec 8, 9.3, 10; actor per instance, K13).
//!
//! The instance owns its state outright; World and the network endpoints talk to it only through
//! its bounded inbound queue (R-ARCH-3). [`spawn_instance`] starts the task and its supervisor;
//! the tick itself lives in `tick.rs` and contains no `async` code (R-ARCH-1).
//!
//! Inspiration: the HDKO reference server measures every pass of its single AI loop against the
//! pass budget (`C:/ko/hdko/Server/game/core/GameServer.cpp`, `GameServer::AiLoop`). We keep the
//! measurement (tick duration histogram and overrun counter) but tick each instance in its own
//! task with `MissedTickBehavior::Skip` (spec 6.4), so a late tick is never followed by a burst
//! of catch-up ticks.

mod action_points;
mod actor_id;
mod ai;
mod animals;
mod api;
mod appearance;
mod awake;
mod bag_use;
mod bingo_card;
mod bonus;
mod broken_pool;
mod budget;
mod buffs;
mod cast_landing;
mod channel_change;
mod character_service;
mod clan;
mod clan_bank;
mod combat;
mod companions;
mod content;
pub(crate) mod craft;
mod death;
mod detached;
mod duel;
mod dungeon;
mod dynamic;
mod equipment;
mod equipment_info;
mod event;
mod fishing;
mod gathering;
mod gm;
mod gm_character;
mod gm_orders;
mod gm_panel;
mod gm_target;
mod ground;
mod guards;
mod helper;
mod inbound;
mod input;
mod inventory;
mod item_expiry;
mod item_recovery;
mod item_service;
mod items;
mod jail;
mod kill_coin;
mod loot;
mod magic;
mod magic_types;
mod market_desk;
mod metrics;
mod monster_skills;
mod npcs;
mod observers;
mod options;
mod outbound;
mod party;
mod party_share;
mod pets;
mod player_record;
mod points;
pub(crate) mod policy;
mod premium;
mod probe;
mod progression;
mod punished;
mod quest;
mod quest_gm;
mod quest_history;
mod quest_jobs;
mod quest_kill;
mod quest_scripts;
mod quest_slot;
mod quest_time;
mod quest_turn_in;
mod quest_wheel;
mod regen;
mod rewards;
mod room;
mod serials;
mod session_slot;
mod shop;
mod sign_in;
mod skill_quest;
mod skill_revive;
mod social;
mod spawn_groups;
mod spin;
mod stall;
mod stealth;
mod stored;
mod supervisor;
mod suspect;
mod tick;
mod titles;
mod trade;
mod triggers;
mod upgrade;
mod view;
mod violations;
mod visibility;
pub(crate) mod web_shop;

pub use actor_id::{ActorIdAllocator, ActorIdRange, ActorIdsExhausted};
pub use budget::OpenBudget;
pub use equipment_info::EQUIPMENT_VIEW_COUPON;
pub use event::{EventEffect, EventRpc, VoteRpc};
pub(crate) use inbound::dispatch_tcp;
pub use inbound::{InboundRpc, InboundTcp};
pub use input::{
    DevSendOutcome, DevSendPosition, InputIndex, InstanceInput, LeaveReason, ObserversOf,
    PlayerJoin, UdpAttach,
};
pub use items::ItemDeps;
pub use loot::{DropLimitPort, LootRpc};
pub use observers::Observers;
pub use outbound::{Delivery, Outbound};
pub(crate) use policy::refused_violation;
pub use policy::{KickRecord, PolicyDeps, ReportClaim};
pub use probe::{TickPart, TickProbe};
pub use session_slot::{FIRST_SESSION_SLOT, SessionSlots, SessionSlotsExhausted};
pub use social::PlayerSocial;
pub use supervisor::{ChannelStartError, ChannelStarter, InstanceClosed, WorldNotifier, supervise};
pub use suspect::Handling;
pub use view::InstanceView;
pub use visibility::{
    AppearSink, DisappearReason, InterestRadii, InterestSetup, InterestSetupError,
};

use self::metrics::InstanceMetrics;
use self::visibility::InterestState;
use crate::effect::Effect;
use crate::movement::PercentModifier;
use crate::nav::NavValidator;
use crate::npc::{NpcArena, NpcConfig, SpawnManager};
use crate::persist::PersistHandle;
use crate::unit::PlayerId;
use crate::violation::ViolationRecorder;
use crate::zone::TcpSessionDeps;
use crate::zone::remote_actors::InterestTuning;
use crate::zone::world_actors::{ZoneNet, ZoneSetup, ZoneSetupError};
use ro_util::{CharacterId, Clock, ZoneId};
use serde::Deserialize;
use slotmap::SlotMap;
use std::collections::{HashMap, VecDeque};
use std::num::{NonZeroU32, NonZeroUsize};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::time::MissedTickBehavior;
use tracing::Instrument;

pub use player_record::InstancePlayer;
use player_record::{Closing, Departure, PendingTransfer, PlayerConn, UnsentFinalSave};
pub use quest_jobs::AbandonRefusal;

/// Identity of a running instance. Internal to the game core; the client never sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub u32);

/// Instance settings from the server configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceConfig {
    /// Ticks per second. 30 Hz per K91 (2), status `guessed`: the official server's tick is not
    /// observable (docs/phase-1/guessed-values.md).
    pub tick_hz: NonZeroU32,
    /// Capacity of the inbound queue; also the most inputs one tick takes.
    pub inbound_capacity: NonZeroUsize,
    /// The actor ids the instance gives its players, one per entry (K94 P5).
    pub player_actor_ids: ActorIdRange,
}

impl InstanceConfig {
    /// The tick period, which is also the tick's time budget.
    pub fn tick_budget(&self) -> Duration {
        // tick_hz is non-zero, so the division cannot fail; the fallback is unreachable.
        Duration::from_secs(1)
            .checked_div(self.tick_hz.get())
            .unwrap_or(Duration::from_secs(1))
    }
}

/// What an instance is a copy of. Later tasks add the map template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceDef {
    /// Human-readable name for logs and the admin API, e.g. the channel name.
    pub name: String,
    /// The zone this instance is a channel of (its definition comes from the content).
    pub zone: ZoneId,
    /// Channel number of the instance within its zone, from 1 (the zone name suffix of s2c 0x35,
    /// "Dorion 1"; `BurstContext::channel`).
    pub channel: u16,
}

/// What an instance needs from outside: configuration and injected services (R-ARCH-8).
pub struct InstanceDeps {
    /// Tick rate and queue size.
    pub config: InstanceConfig,
    /// The clock the tick measures itself with.
    pub clock: Arc<dyn Clock>,
    /// Position validation (K18).
    pub nav: Arc<dyn NavValidator>,
    /// The systems compute runs, in this order.
    pub systems: Vec<Box<dyn System>>,
    /// Where the supervisor reports the end of the instance task.
    pub world: WorldNotifier,
    /// What the zone TCP session of a player needs: content and the announced side services.
    pub session: TcpSessionDeps,
    /// The persistence queue the persist phase writes with `try_enqueue` (spec 11.4, Task 29).
    pub persist: PersistHandle,
    /// Time between two periodic saves of one player, counted from its join
    /// (`persistence.save_interval_s`, K91 (9), K94 P13).
    pub save_interval: Duration,
    /// The instance's randomness (R-ARCH-8): the landing spot of a town return (K122 G1/G2).
    pub rng: Box<dyn rand::Rng + Send>,
    /// What the item transactions need: the serial source and the gold carry cap (spec 11.4).
    pub items: ItemDeps,
}

/// A game system: reads the instance and proposes effects, never mutates (R-ARCH-2).
///
/// `run` takes `&Instance`, so the borrow checker enforces read-only access. Effects are applied
/// in the order they are pushed, after every system has run.
pub trait System: Send {
    /// The system's name for logs.
    fn name(&self) -> &'static str;
    /// Proposes this tick's effects. Must not block (R-ARCH-1).
    fn run(&self, instance: &Instance, now: Instant, out: &mut Vec<Effect>);
}

/// Errors of instance operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InstanceError {
    /// The character is already in this instance.
    #[error("character {} is already in the instance", .0.0)]
    AlreadyPresent(CharacterId),
    /// A player of this instance holds an item of the character already (Phase 4 Task 9).
    #[error("a player of the instance holds an item of character {}", .0.0)]
    ItemHeldByAnother(CharacterId),
}

/// A running instance's address: World and the endpoints send it [`InstanceInput`]s.
#[derive(Debug, Clone)]
pub struct InstanceHandle {
    /// The instance.
    pub id: InstanceId,
    /// Its bounded inbound queue.
    pub tx: mpsc::Sender<InstanceInput>,
}

impl InstanceHandle {
    /// Queues an input without waiting; a full queue drops it and counts
    /// `ro_inbound_dropped_total{instance_id}` (spec 10, backpressure). For unreliable inputs
    /// such as movement datagrams; inputs that must arrive use `tx.send(..).await` outside a tick.
    pub fn try_submit(&self, input: InstanceInput) -> Delivery {
        match self.tx.try_send(input) {
            Ok(()) => Delivery::Sent,
            Err(TrySendError::Full(_)) => {
                // Rare path outside the tick: registering the labelled counter here is fine.
                ::metrics::counter!(self::metrics::INBOUND_DROPPED, "instance_id" => self.id.0.to_string())
                    .increment(1);
                Delivery::Full
            }
            Err(TrySendError::Closed(_)) => Delivery::Closed,
        }
    }
}

/// One live instance and everything it owns (spec 9.2).
pub struct Instance {
    id: InstanceId,
    def: InstanceDef,
    budget: Duration,
    clock: Arc<dyn Clock>,
    nav: Arc<dyn NavValidator>,
    /// The instance's randomness (R-ARCH-8); drawn from in the apply phase only.
    rng: Box<dyn rand::Rng + Send>,
    systems: Vec<Box<dyn System>>,
    inbound: mpsc::Receiver<InstanceInput>,
    /// This tick's inputs, filled by the input phase and cleared at the end of the tick. The apply
    /// phase takes a join out of its slot ([`Effect::Admit`]).
    inputs: Vec<Option<InstanceInput>>,
    /// Where the GM panel's calls whose target is not in this instance go (Phase 2 Task 29): the
    /// server wiring's task that carries them out through World. `None`: they are logged and
    /// dropped.
    gm_forward: Option<mpsc::Sender<crate::gm::GmForward>>,
    /// Where each thing a GM does here is noted (Phase 8 Task 21); `None` in most tests.
    gm_audit: Option<mpsc::Sender<crate::gm::GmAudit>>,
    /// The audit rows the full queue could not take yet, in their order; sent before any newer row, at the
    /// start of each tick (P9-590: no GM action is lost, and the tick never waits).
    gm_audit_waiting: std::collections::VecDeque<crate::gm::GmAudit>,
    /// Where the GM notices for the clan sockets go (the side services); `None` in tests.
    gm_notices: Option<mpsc::Sender<crate::gm::GmNotice>>,
    /// Whether the pick-up of a unique item is announced to everybody through
    /// [`Self::gm_notices`] (K308 (5), `[items] announce_rare_drops`, [`crate::loot::announce`]);
    /// `false` in tests unless set.
    announce_rare_drops: bool,
    /// The upgrade captcha comes after this many upgrade attempts, 0: never (K324, `[items]
    /// upgrade_captcha_every`, [`crate::upgrade::tally`]); [`crate::upgrade::tally::DEFAULT_EVERY`]
    /// unless set.
    upgrade_captcha_every: u32,
    /// The gathering captcha comes after this many gathered materials, 0: never (official guide F 17072,
    /// [`crate::captcha::GATHERED_FOR_CAPTCHA`] unless set).
    gathering_captcha_every: u32,
    /// The stretch of play after which the check of the keys comes (K363, P9-450,
    /// [`crate::captcha::RANDOM_EVERY`]); `None` (tests unless set): never.
    random_captcha_every: Option<std::time::Duration>,
    /// Whether the server's own macro captchas (the check of the keys, the macro-report captcha) are off: a
    /// development server for live RE sessions (K401 (3), `[items] macro_captchas_off`; production refuses
    /// it). `false` unless set.
    macro_captchas_off: bool,
    /// Reused effect buffer (R-RUST-7).
    effects: Vec<Effect>,
    /// The casts queued for the next tick's compute (Task 25: an item's use).
    pending_casts: Vec<crate::magic::PendingCast>,
    /// The monsters' casts queued for the next tick's compute (Phase 4 Task 38c).
    pending_monster_casts: Vec<(crate::npc::NpcKey, crate::magic::monster::MonsterCast)>,
    /// The arrow volleys released in the last apply, landed by the next tick's compute (Task 25b).
    pending_volleys: Vec<crate::magic::type2::Volley>,
    /// The skills of triggers that fired in the last apply ([`crate::magic::trigger::Execution`]).
    pending_executions: Vec<crate::magic::trigger::Execution>,
    /// When the players were last searched for items whose time has passed (`item_expiry.rs`).
    expiry_sweep_at: Option<std::time::Instant>,
    /// The rate limit of the open-cast timeout's `info` line (Task 25 review m-4).
    cast_timeout_log: cast_landing::TimeoutLog,
    /// The players that sat down in this apply pass, told at its end ([`Instance::tell_sits`]).
    sat_down: Vec<PlayerId>,
    /// The players in a slot of a fishing area (Phase 4 Task 32, [`crate::craft::fishing`]).
    anglers: Vec<fishing::Angler>,
    /// The gathering players and the nodes that are not full (Phase 5 Task 15b, [`crate::gathering`]).
    gathering: gathering::GatheringState,
    players: SlotMap<PlayerId, InstancePlayer>,
    /// Who holds which item (Phase 4 Task 9, `serials.rs`).
    serials: crate::item::registry::SerialRegistry,
    by_character: HashMap<CharacterId, PlayerId>,
    /// Set when a shutdown was taken; the task ends once no refused final save is left
    /// ([`Instance::is_finished`]).
    stopping: bool,
    metrics: InstanceMetrics,
    /// The awake levels whose requirements cannot be served and that were logged.
    awake_faults: std::collections::BTreeSet<i32>,
    /// Records the violations of the players (`violations.rs`).
    violations: ViolationRecorder,
    /// What follows from a violation (`policy.rs`).
    policy: policy::Policy,
    session: TcpSessionDeps,
    /// Where a reload of the content shows (`content.rs`); `None`: the content never changes.
    content_source: Option<ro_content::ContentHandle>,
    /// The content the last [`Instance::take_content`] replaced, until the apply phase of the same tick.
    replaced_content: Option<Arc<ro_content::Content>>,
    actor_ids: ActorIdAllocator,
    /// The players' actor-id range; the level's NPC ids must stay outside it (Task 35).
    player_actor_ids: ActorIdRange,
    session_slots: SessionSlots,
    /// When the instance started (injected clock): the origin of `APlayerState::StartTime`.
    started: Instant,
    /// Players that left in this tick, reported in the persist phase.
    departures: Vec<Departure>,
    /// Connections of players that left in this tick, finished in the replicate phase.
    closing: Vec<Closing>,
    /// The characters whose join the input phase took in this tick.
    joining: Vec<CharacterId>,
    /// An input held back for the next tick because its character joins in this one.
    carried: Option<InstanceInput>,
    /// Ticks per second (the property update rate of the world is derived from it).
    tick_hz: u32,
    /// The world's replication state; `None` until [`Instance::set_zone`] (no UDP served).
    zone: Option<Box<ZoneNet>>,
    persist: PersistHandle,
    save_interval: Duration,
    /// Final saves the persistence queue refused as full, oldest first.
    unsent_final_saves: VecDeque<UnsentFinalSave>,
    /// Interest management (Task 14); `None` until [`Instance::set_interest`].
    interest: Option<Box<InterestState>>,
    /// Receivers of the visibility changes, called at the end of apply.
    appear_sinks: Vec<Box<dyn AppearSink>>,
    /// The percent speed modifiers that re-apply themselves after an s2c 0x24 (Task 23); none in
    /// Phase 2 ([`Instance::register_percent_modifier`]).
    percent_modifiers: Vec<Box<dyn PercentModifier>>,
    /// Ticks run so far: the visible sets are recomputed when it is a multiple of
    /// `update_every_ticks`. Tick bookkeeping, not game state.
    ticks: u64,
    /// What the item transactions need from outside (`items.rs`).
    item_deps: ItemDeps,
    /// The id of the last item transaction started here; ids are monotonic per instance.
    next_txn_id: u64,
    /// The web shop purchases that wait for their commit (Phase 4 Task 28, `web_shop.rs`).
    shop_purchases: Vec<web_shop::WaitingPurchase>,
    /// The claims of kept items that wait for their commit (K319, `item_recovery.rs`).
    recovery_claims: Vec<item_recovery::WaitingClaim>,
    /// The dungeon desk and the run of a dungeon's room (Phase 7 Tasks 10 and 11a, `dungeon.rs`).
    dungeons: dungeon::DungeonSide,
    /// The spins of the spin board (Phase 7 Task 28, `spin.rs`).
    spins: spin::Spins,
    /// The spawned NPCs (Phase 3 Task 18, `npcs.rs`).
    npcs: NpcArena,
    /// The spawn schedule of the instance's level; empty until [`Instance::populate_npcs`].
    spawns: SpawnManager,
    /// The time of the tick being applied (between ticks the last tick's): the apply of an effect
    /// that carries no time (an NPC's death, its respawn) reads it.
    tick_at: Instant,
    /// The loot boxes, the open loot windows and the drop caps (Phase 3 Task 30, `loot.rs`).
    loot: loot::LootState,
    /// The pets out (Phase 4 Task 13, `pets.rs`).
    pets: crate::pet::Pets,
    /// The trades (Phase 4 Task 10, `trade/`).
    trades: trade::Trades,
    /// The duels (Phase 7 Task 19, `duel.rs`).
    duels: crate::duel::DuelBook,
    /// The bonus events of the server (Phase 7 Task 24, `bonus.rs`).
    bonuses: crate::event::bonus::BonusUpdate,
    /// The stalls players stand behind (Phase 6 Task 16a, `stall.rs`).
    stalls: stall::Stalls,
    /// The merchants that stand here and what the players ask of the market (Phase 6 Task 16b,
    /// `market_desk/`).
    market: market_desk::MarketDesks,
    /// Who may not do what, and the reports about chat (Phase 6 Task 19).
    moderation: punished::Moderation,
    /// The live placed actors of type-18 skills (Phase 3 Task 31, `magic_types.rs`).
    skill_actors: crate::magic::type18::SkillActors,
    /// The desk of Exile Island (Phase 8 Task 19, `jail.rs`).
    jail: jail::JailState,
    /// Is told where each tick stands (`probe.rs`); `None` in the server.
    probe: Option<Arc<dyn TickProbe>>,
    /// The parties of the players here (Phase 5 Task 7, `party.rs`).
    parties: party::Parties,
    /// The quest scripts (Phase 5 Task 9a, `quest_scripts.rs`); the data alone until
    /// [`Instance::follow_quest_scripts`].
    quest_scripts: quest_scripts::ScriptHost,
    /// The running events (Phase 7 Task 6, `event.rs`).
    events: event::Events,
    /// The monster slots of a Sevenfold instance held by both nations (WP-5.7, RE A7; `event/sevenfold_slots.rs`);
    /// empty in every other instance.
    sevenfold_slots: crate::event::sevenfold::slot::SlotWatch,
    /// The quest rules of our own ([`crate::quest::rules`]).
    quest_settings: crate::quest::rules::QuestSettings,
    /// The quest wheel (Phase 5 Task 14, `quest_wheel.rs`).
    wheel: quest_wheel::Wheel,
    /// The kills whose quest scripts wait for script time (Phase 5 Task 10, `quest_kill.rs`).
    killed_scripts: quest_kill::KilledScripts,
    /// When the times of the quests were last looked at (Phase 5 Task 13, `quest_time.rs`).
    quest_times_at: Option<Instant>,
    /// The players whose leave is among this tick's effects, while the quest pass runs before them
    /// (`tick/apply.rs`): it starts nothing for them.
    leaves_in_tick: tick::LeavesInTick,
    /// The ways of the monsters around what blocks them and the tick's search budget (Phase 8 Task
    /// 18, [`crate::nav::steer`]); written in apply only.
    steering: crate::nav::steer::Steering<crate::npc::NpcKey>,
    /// Where the accepts and abandons of quests are written down (K388, [`Instance::set_quest_history`]).
    quest_history: Option<mpsc::Sender<crate::quest::history::QuestHistoryEntry>>,
}

/// What a running server connects an instance with (Phase 8); all of it is optional.
#[derive(Debug, Clone, Default)]
pub struct InstanceLinks {
    /// A reload of the content reaches the instance at its next tick (Task 22,
    /// [`Instance::follow_content`]).
    pub content: Option<ro_content::ContentHandle>,
    /// What follows from a violation (Task 19, [`Instance::set_policy`]).
    pub policy: Option<PolicyDeps>,
    /// Where each thing a GM does in the instance is noted (Task 21, [`Instance::set_gm_audit`]).
    pub gm_audit: Option<mpsc::Sender<crate::gm::GmAudit>>,
    /// Where the machines of the players are noted (Task 20, [`Instance::set_hardware`]).
    pub hardware: Option<crate::hardware_id::HardwareDesk>,
    /// Where reports of players and captchas are written down (Task 20, [`Instance::set_play_log`]).
    pub play_log: Option<mpsc::Sender<crate::play_event::PlayEvent>>,
    /// Where the accepts and abandons of quests are written down (K388, [`Instance::set_quest_history`]).
    pub quest_history: Option<mpsc::Sender<crate::quest::history::QuestHistoryEntry>>,
    /// Where Exile Island asks for the sentences (Task 19, [`Instance::set_jail_desk`]).
    pub jail: Option<crate::jail::JailDesk>,
    /// Whether the pick-up of a unique item is announced to everybody (K308 (5), `[items]
    /// announce_rare_drops`, [`Instance::set_rare_drop_announcements`]).
    pub announce_rare_drops: bool,
    /// After how many upgrade attempts the upgrade captcha comes (K324, `[items] upgrade_captcha_every`,
    /// [`Instance::set_upgrade_captcha_every`]); `None` keeps [`crate::upgrade::tally::DEFAULT_EVERY`].
    pub upgrade_captcha_every: Option<u32>,
    /// The stretch of play after which the check of the keys comes (K363, P9-450,
    /// [`Instance::set_random_captcha_every`]); `None`: never.
    pub random_captcha_every: Option<std::time::Duration>,
    /// Whether the server's own macro captchas are off (K401 (3), `[items] macro_captchas_off`, development
    /// only, [`Instance::set_macro_captchas_off`]).
    pub macro_captchas_off: bool,
}

/// Starts an instance task ticking at `deps.config.tick_hz` and its supervisor (R-ARCH-10).
///
/// The task waits only between ticks, on a `tokio::time::interval` with
/// `MissedTickBehavior::Skip` (spec 6.4); a tick that runs late skips the missed slots instead of
/// bursting. The task ends after the tick that took [`InstanceInput::Shutdown`], or later while a
/// final save the persistence queue refused waits to be offered again ([`Instance::is_finished`]).
pub fn spawn_instance(id: InstanceId, def: InstanceDef, deps: InstanceDeps) -> InstanceHandle {
    let (tx, rx) = mpsc::channel(deps.config.inbound_capacity.get());
    let world = deps.world.clone();
    let span = tracing::info_span!("instance", instance_id = id.0, name = %def.name);
    let instance = Instance::new(id, def, deps, rx);
    run(instance, span, world);
    InstanceHandle { id, tx }
}

/// [`spawn_instance`] for an instance that serves UDP clients: its world replication is set up
/// from `zone` before the first tick ([`Instance::set_zone`]), and, with `interest`, its interest
/// management from the tunables and the relevancy facts of the level's classes
/// ([`InterestTuning::setup`], [`Instance::set_interest`]; Phase 2 Task 19).
///
/// # Errors
/// [`ZoneSetupError`] when the setup is not usable; nothing is spawned then.
///
/// `gm_forward` is where the GM panel's calls whose target is not in this instance go (Phase 2
/// Task 29, [`Instance::set_gm_forward`]).
///
/// `links` connects the instance with what changes or judges while it runs ([`InstanceLinks`]).
///
/// With `npcs`, the level's NPCs are populated before the first tick (Phase 3 Task 18,
/// [`Instance::populate_zone_npcs`]); they take the actor ids of the spawned NPCs' range (K148,
/// [`ZoneNet::spawned_npc_actor_ids`]).
///
/// `quest_scripts` are the server's quest scripts ([`Instance::follow_quest_scripts`]); without them every
/// quest runs from its data. `quest_settings` are the quest rules of the settings (`[quest]`, P9-294); without
/// them the instance keeps [`crate::quest::rules::QuestSettings::default`].
#[allow(
    clippy::too_many_arguments,
    reason = "the setup steps of one zone instance, each optional for the tests"
)]
pub fn spawn_zone_instance(
    id: InstanceId,
    def: InstanceDef,
    deps: InstanceDeps,
    zone: ZoneSetup,
    interest: Option<&InterestTuning>,
    gm_forward: Option<mpsc::Sender<crate::gm::GmForward>>,
    gm_notices: Option<mpsc::Sender<crate::gm::GmNotice>>,
    npcs: Option<NpcConfig>,
    links: InstanceLinks,
    quest_scripts: Option<crate::quest::script::FollowedScripts>,
    quest_settings: Option<crate::quest::rules::QuestSettings>,
) -> Result<InstanceHandle, ZoneSetupError> {
    let interest = interest
        .map(|tuning| tuning.setup(zone.level_classes()))
        .transpose()?;
    let (tx, rx) = mpsc::channel(deps.config.inbound_capacity.get());
    let world = deps.world.clone();
    let span = tracing::info_span!("instance", instance_id = id.0, name = %def.name);
    let mut instance = Instance::new(id, def, deps, rx);
    instance.set_zone(zone)?;
    if let Some(setup) = interest {
        instance.set_interest(setup)?;
    }
    if let Some(tx) = gm_forward {
        instance.set_gm_forward(tx);
    }
    if let Some(tx) = gm_notices {
        instance.set_gm_notices(tx);
    }
    if let Some(config) = npcs {
        instance.populate_zone_npcs(config);
    }
    if let Some(source) = links.content {
        instance.follow_content(source);
    }
    if let Some(audit) = links.gm_audit {
        instance.set_gm_audit(audit);
    }
    if let Some(desk) = links.hardware {
        instance.set_hardware(desk);
    }
    if let Some(desk) = links.jail {
        instance.set_jail_desk(desk);
    }
    if let Some(log) = links.play_log {
        instance.set_play_log(log);
    }
    if let Some(log) = links.quest_history {
        instance.set_quest_history(log);
    }
    if let Some(policy) = links.policy {
        instance.set_policy(policy);
    }
    instance.set_rare_drop_announcements(links.announce_rare_drops);
    if let Some(every) = links.upgrade_captcha_every {
        instance.set_upgrade_captcha_every(every);
    }
    instance.set_random_captcha_every(links.random_captcha_every);
    instance.set_macro_captchas_off(links.macro_captchas_off);
    if let Some(scripts) = quest_scripts {
        instance.follow_quest_scripts(scripts);
    }
    if let Some(settings) = quest_settings {
        instance.set_quest_settings(settings);
    }
    run(instance, span, world);
    Ok(InstanceHandle { id, tx })
}

fn run(mut instance: Instance, span: tracing::Span, world: WorldNotifier) {
    let id = instance.id;
    let (culprit, suspect) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(
        async move {
            tracing::info!(tick_period = ?instance.budget, "instance started");
            let mut interval = tokio::time::interval(instance.budget);
            interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let now = instance.clock.now();
                // Caught only to learn whose input it was (`suspect.rs`): the state may be
                // half-applied, so the panic goes on and ends the task.
                if let Err(panic) = catch_unwind(AssertUnwindSafe(|| instance.tick(now))) {
                    if let Some(character) = suspect::take() {
                        // The supervisor waits for the task's end, then reads it.
                        let _ = culprit.send(character);
                    }
                    resume_unwind(panic);
                }
                if instance.is_finished() {
                    break;
                }
            }
        }
        .instrument(span),
    );
    supervisor::supervise_with(task, id, world, suspect);
}
