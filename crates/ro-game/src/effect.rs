//! Effects: the state changes systems propose during compute. Only the apply phase executes them
//! (R-ARCH-2, spec 9.3), so every change goes through one place.
//!
//! Effects are applied in the order they were pushed; the instance pushes the regeneration ticks
//! first (Task 29: they meet the state they were computed from), then the effects of its inputs in
//! queue order, before any system runs. An effect that names a player by character and admission
//! ([`Effect::Leave`]) is resolved against the state at apply time, so a join and a leave of the
//! same tick are applied in queue order (Task 31 note).
//!
//! **Placement epoch (Task 22 review I-5).** A player's client-move effects ([`Effect::ClientMove`],
//! [`Effect::Turn`], [`Effect::RecordMove`], [`Effect::CorrectPosition`],
//! [`Effect::MovementBroadcast`] and a non-placement [`Effect::SpeedAnchor`]) carry the placement
//! epoch compute read. A server-side position set earlier in the same apply pass moves the epoch on
//! ([`crate::movement::AnchorKind::Placement`]), and apply drops the stale effects: a state judged
//! against the place before the set never moves the unit back or corrects it there.

use crate::ai::{AiMemory, AiState};
use crate::instance::{DisappearReason, InputIndex, LeaveReason};
use crate::item::{ItemCall, ItemTxn, ItemTxnFailure, SlotChange, TxnId, TxnNotice};
use crate::movement::{AcceptedMove, AnchorKind, SpeedMeasure};
use crate::npc::{NpcAnimationKind, NpcKey};
use crate::player::SkillShortcut;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::Violation;
use crate::world::{AdmissionId, ChannelListUpdate};
use crate::zone::UdpLinkId;
use glam::Vec3;
use ro_content::{Placement, SpawnPointId};
use ro_protocol::TcpMessage;
use ro_util::{CharacterId, Gold, NpcId, ZoneId};
use std::time::{Duration, Instant};

/// Why a move beyond the limit was applied without a verdict ([`Effect::UnjudgedMove`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unjudged {
    /// The player is a full GM (authority 0): its moves are never refused or corrected, GM mode
    /// on or off (K131, widening K121 U-7).
    FullGm,
    /// An unwired speed source is active (K96).
    Unwired(crate::movement::SpeedSource),
}

/// One proposed state change. Later tasks add variants (saves, combat).
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "a TCP reply is moved once from compute into the player's outbox; the effect buffer \
              is reused every tick, so boxing it would only add an allocation per reply"
)]
pub enum Effect {
    /// The zone's channel list World sent becomes the game state's `zoneChannelInfo`
    /// ([`crate::instance::InstanceInput::ChannelList`]).
    ChannelList(ChannelListUpdate),
    /// The titles of a character ([`crate::instance::InstanceInput::Titles`], Phase 7 Task 26).
    Titles(Box<crate::world::ranking::title::TitleUpdate>),
    /// The bonus events World sent ([`crate::instance::InstanceInput::Bonuses`], Phase 7 Task 24).
    Bonuses(crate::event::bonus::BonusUpdate),
    /// A party input of World or a client's party request (Phase 5 Task 7, [`crate::party`]).
    Party(crate::party::PartyEffect),
    /// A message of the event director or a client's request about an event (Phase 7 Task 6,
    /// [`crate::event`]).
    Event(crate::instance::EventEffect),
    /// A client's request about its clan (Phase 6 Task 10, [`crate::social::clan`]).
    Clan {
        /// The player.
        player: PlayerId,
        /// Its request.
        request: Box<crate::social::clan::wire::ClanRequest>,
    },
    /// A quest is taken or given up (Phase 5 Task 9a, [`crate::quest`]).
    Quest {
        /// Whose quest.
        player: PlayerId,
        /// What happens.
        effect: crate::quest::QuestEffect,
    },
    /// c2s 0x40 `rune_socket_request` (Phase 5 Task 3, [`crate::item::rune`]): checked, rolled and
    /// started in apply.
    RuneRequest {
        /// Who asked.
        player: PlayerId,
        /// The item, the socket and the stone.
        request: crate::item::rune::RuneRequest,
    },
    /// Place a unit at a new position, and turn it when `yaw_deg` is set. A client move reaches it
    /// only through the speed check (`zone::tcp_session`, K96); a server-side position set comes
    /// with an [`Effect::SpeedAnchor`] that restarts the speed check there (K94 P7,
    /// [`crate::movement::server_set_position`]).
    MoveTo {
        /// The unit that moves.
        unit: UnitRef,
        /// The new position.
        position: Vec3,
        /// The new facing yaw in degrees; `None` keeps the yaw.
        yaw_deg: Option<f32>,
    },
    /// A client move the speed check accepted, or a full GM's move (K131): applied as
    /// [`Effect::MoveTo`] unless a placement came in between (`epoch`).
    ClientMove {
        /// The player's unit.
        unit: UnitRef,
        /// The new position.
        position: Vec3,
        /// The new facing yaw in degrees; `None` keeps the yaw.
        yaw_deg: Option<f32>,
        /// The placement epoch compute read.
        epoch: u64,
    },
    /// Turn a unit without moving it (a SmoothSync state with a rotation and no position, or the
    /// rotation of a refused one).
    Turn {
        /// The unit that turns.
        unit: UnitRef,
        /// The new facing yaw in degrees.
        yaw_deg: f32,
        /// The placement epoch compute read.
        epoch: u64,
    },
    /// The client of a player sent a 0x02 movement state at `at` (server clock), whatever it held
    /// and whatever the speed check decided: the speed check's silence rule reads it (K108).
    MovementState {
        /// The player's unit.
        unit: UnitRef,
        /// When the state was taken (the tick's time).
        at: Instant,
    },
    /// Start a new window of the speed check at `anchor` (K94 P7, K108,
    /// [`crate::movement::speed`]). Ignored when `anchor` is older than the unit's current anchor:
    /// an anchor never moves back in time.
    SpeedAnchor {
        /// The unit whose anchor moves.
        unit: UnitRef,
        /// The new anchor.
        anchor: AcceptedMove,
        /// What else the anchor restarts ([`AnchorKind`]).
        kind: AnchorKind,
        /// The placement epoch compute read; `None` for a server-side position set.
        epoch: Option<u64>,
    },
    /// The speed check accepted a client move: it joins the unit's move history (G-P2-11 b).
    RecordMove {
        /// The unit that moved.
        unit: UnitRef,
        /// The accepted position and the tick's time.
        accepted: AcceptedMove,
        /// The effective speed the move was judged with, cm/s.
        cap_cm_per_s: f32,
        /// The placement epoch compute read.
        epoch: u64,
    },
    /// A move beyond the limit was applied without a verdict: the player is a full GM (K131)
    /// or a speed source the server does not compute is active (K96, a speed candidate). Logged in
    /// one line with the measurement, at most once per second per player.
    UnjudgedMove {
        /// The player's unit.
        unit: UnitRef,
        /// What the speed check measured.
        measure: SpeedMeasure,
        /// Why it was not judged.
        why: Unjudged,
        /// When (the tick's time): the log rate limit reads it.
        at: Instant,
    },
    /// A player's client moved it to a position beside the level's navmesh (Phase 8 Task 18): counted
    /// in `ro_moves_off_navmesh_total` and noted in a line limited per player
    /// ([`crate::violation::ViolationRecorder::observe_off_mesh`]); never refused, never a violation.
    OffNavMesh {
        /// The player's unit.
        unit: UnitRef,
        /// The position its client sent.
        position: glam::Vec3,
        /// When (the tick's time): the line's limit reads it.
        at: Instant,
    },
    /// The player's instance accepted a channel change (Phase 2 Task 28,
    /// [`crate::world::channel_change`]): World checks the seat and the cooldown and moves the
    /// player through the zone transfer.
    RequestChannelChange {
        /// The player.
        player: PlayerId,
        /// Its channel now.
        from: crate::world::ChannelKey,
        /// The channel it asked for.
        to: crate::world::ChannelKey,
        /// A GM's move ([`crate::world::TransferKind::GmChannelMove`], fix round 1): where the
        /// player arrives; `None` keeps its position.
        gm_arrival: Option<glam::Vec3>,
        /// Whether a GM ordered it, the admin route `channel` (without an arrival) included: a stun
        /// does not hold the player back then.
        is_gm_order: bool,
    },
    /// A server-side placement is about to move `unit` to `to`
    /// ([`crate::movement::server_set_position`]): apply writes its `debug` line (kind, selector,
    /// from → to) and changes nothing.
    Placing {
        /// The placed unit.
        unit: UnitRef,
        /// Why, and the selector of its message.
        kind: crate::movement::PlacementKind,
        /// The destination.
        to: glam::Vec3,
    },
    /// A unit was teleported inside its zone ([`crate::teleport::teleport_within_zone`], after its
    /// [`Effect::MoveTo`] and placement anchor): apply sends the entity's s2c 0x05 transform at the
    /// unit's new position, with the kind's selector, to the player's own client and to every player
    /// that sees it now (official session 2). The interest update then closes and opens it.
    Teleported {
        /// The teleported unit.
        unit: UnitRef,
        /// Why: it picks the selector.
        kind: crate::teleport::TeleportKind,
    },
    /// A town return passed its checks (c2s 0x05/0x01, [`crate::teleport::town`]): apply draws the
    /// landing among `points` with the instance's RNG (R-ARCH-8) and teleports the player there.
    TownReturn {
        /// The player's unit.
        unit: UnitRef,
        /// The town points of the player's nation in the level (never empty).
        points: Vec<crate::teleport::town::TownPoint>,
        /// When it asked (the tick's time).
        at: Instant,
    },
    /// Replace a unit's speed modifiers (K96: every system that changes movement speed comes here).
    /// When the change moves the unit's run cap ([`crate::movement::SpeedModifiers::max_walk_speed`]),
    /// apply goes on with [`Effect::SpeedChanged`] in the same pass (K99).
    SetSpeedModifiers {
        /// The unit.
        unit: UnitRef,
        /// Its new modifiers.
        modifiers: crate::movement::SpeedModifiers,
    },
    /// A unit's run cap moved ([`crate::movement::speed_push`]): its client gets the entity's
    /// s2c 0x24; the speed slot goes back to neutral and a cast window ends (the client's
    /// `SpeedPercend` is 1.0); then the registered percent modifiers re-apply themselves.
    SpeedChanged {
        /// The unit.
        unit: UnitRef,
    },
    /// A gate into the player's own zone passed its checks (c2s 0x05/0x03,
    /// [`crate::teleport::gate`], Phase 2 Task 27): apply charges the gate's `cost` (Phase 3 Task
    /// 23: a Consume; refused, the player stays), then draws the landing among `points` with the
    /// instance's RNG and teleports the player there ([`crate::teleport::TeleportKind::Gate`]).
    GateTeleport {
        /// The player's unit.
        unit: UnitRef,
        /// The destination's arrival points of the player's nation (never empty).
        points: Vec<crate::teleport::town::TownPoint>,
        /// When it asked (the tick's time).
        at: Instant,
        /// The destination's `TeleportCost` (K122 G5).
        cost: Gold,
    },
    /// A player's zone transfer starts (Phase 2 Task 27): a gate into another zone passed its
    /// checks, or World's GM order asked for it (Task 29's `ZoneTransfer` seam). Apply draws the
    /// arrival spot among `points` with the instance's RNG, keeps it on the player and asks World
    /// for the zone transfer ([`crate::world::TransferPort`]); a gate's `cost` is charged when World
    /// issues the transfer (Phase 3 Task 23), so a refused transfer costs nothing.
    StartTransfer {
        /// The player's unit.
        unit: UnitRef,
        /// The destination zone.
        zone: ZoneId,
        /// Where it may arrive (never empty): the town points of the player's nation in the zone's
        /// default level, or the one spot a GM named (radius 0).
        points: Vec<crate::teleport::town::TownPoint>,
        /// When it asked (the tick's time).
        at: Instant,
        /// The gate's `TeleportCost`; 0 for a GM's move.
        cost: Gold,
        /// Whether a GM moves the player: a stun or a fight does not hold it back then.
        is_gm_order: bool,
    },
    /// World's answer to a zone transfer of one of the players ([`InstanceInput::Transfer`] at
    /// this index): apply sends `TeleportUserSucces` and starts the player's departure, or ends the
    /// transfer with the refusal (Phase 2 Task 27).
    ///
    /// [`InstanceInput::Transfer`]: crate::instance::InstanceInput::Transfer
    TransferAnswered {
        /// The answer's position in this tick's inputs.
        input: InputIndex,
    },
    /// A player's zone transfer got no answer from World within
    /// [`crate::teleport::gate::TRANSFER_ANSWER_TIMEOUT`]: apply gives it up with a `warn` line,
    /// so the player can take a gate again (Task 27 review M-5).
    TransferUnanswered {
        /// The waiting player.
        player: PlayerId,
    },
    /// Correct a player whose move was refused under the `correct` policy (R-04, K113 Q8,
    /// [`crate::movement::correction`]): its connection gets the entity's correction to
    /// `to.position`, and the server places the unit there at `to.at` (a server-side position set,
    /// so the measured interval restarts then). At most one per player per
    /// `movement.correction_min_interval_ms`; nothing for a player without a connection.
    CorrectPosition {
        /// The player's unit.
        unit: UnitRef,
        /// The last accepted position and the tick's time.
        to: AcceptedMove,
        /// The placement epoch compute read.
        epoch: u64,
    },
    /// Refuse a move: the position stays, the violation is recorded (R-SEC-3) in one `warn` line
    /// with the measurement, at most once per second per player; repeats are only counted.
    RejectMove {
        /// The unit whose move was refused.
        unit: UnitRef,
        /// Why it was refused.
        violation: Violation,
        /// What the speed check measured; `None` for a move refused before it (malformed).
        measure: Option<SpeedMeasure>,
        /// When (the tick's time): the log rate limit reads it.
        at: Instant,
    },
    /// Record a violation of a client message that changes nothing else (R-SEC-3).
    Violation(Violation),
    /// Tell `player` the client's own line (`Client_UpdatePunishment`) of the punishment that forbids
    /// `action` now; nothing when none holds by apply (Phase 8 Task 19, [`crate::punished_action`]).
    PunishedNotice {
        /// The refused player.
        player: PlayerId,
        /// What it asked for.
        action: crate::punished_action::PunishedAction,
    },
    /// Take the zone TCP login of this tick's input `input` into the instance as a player
    /// (`zone::tcp_session`). Only the instance creates it.
    Admit {
        /// The [`InstanceInput::PlayerJoin`](crate::instance::InstanceInput::PlayerJoin) to take.
        input: InputIndex,
        /// `APlayerState::StartTime` of the entry: seconds since the instance started, read from
        /// the injected clock.
        start_time_s: u32,
        /// The tick's time (injected clock): the player's periodic saves count from it (K94 P13) and
        /// the speed anchor is seeded at the start point then (K94 P7).
        at: Instant,
    },
    /// The player of `admission` leaves; nothing happens when the character's player is another
    /// admission or is not here.
    Leave {
        /// The leaving character.
        character: CharacterId,
        /// The admission that leaves.
        admission: AdmissionId,
        /// Why.
        reason: LeaveReason,
    },
    /// K423 (6): the clan of the player of `admission` moved to the other nation; pushed right before the
    /// [`Effect::Leave`] World sends, so the leave saves the player in Dorion when it stands on a map of the nation
    /// left. Nothing when the character's player is another admission or is not here.
    ClanNationChanged {
        /// The member's character.
        character: CharacterId,
        /// Its admission.
        admission: AdmissionId,
    },
    /// The player of `admission` is told why it is kicked (`ClientWasKicked`, K393) when its link closes: pushed
    /// right before the [`Effect::Leave`] of a GM's or the admin API's kick. Nothing when the character's player
    /// is another admission or is not here.
    KickNotice {
        /// The kicked character.
        character: CharacterId,
        /// The admission that is kicked.
        admission: AdmissionId,
        /// Who kicks it.
        notice: crate::zone::udp_join::KickNotice,
    },
    /// Every player leaves (instance shutdown).
    LeaveAll {
        /// Why.
        reason: LeaveReason,
    },
    /// Take the UDP connection of this tick's input `input` ([`InstanceInput::UdpAttach`]) as the
    /// player's UDP session (`zone::udp_join`). Only the instance creates it.
    ///
    /// [`InstanceInput::UdpAttach`]: crate::instance::InstanceInput::UdpAttach
    AttachUdp {
        /// The input to take.
        input: InputIndex,
    },
    /// Feed the datagram of this tick's input `input` ([`InstanceInput::Udp`]) to the player's UDP
    /// session, if it is the session's link. Only the instance creates it.
    ///
    /// [`InstanceInput::Udp`]: crate::instance::InstanceInput::Udp
    UdpDatagram {
        /// The input to take.
        input: InputIndex,
        /// The tick's time (the connection's receive time).
        now: Instant,
    },
    /// The UDP link `link` of the character closed; nothing happens unless it is the player's
    /// current link. The player's UDP session ends; the player stays until its TCP leave.
    DetachUdp {
        /// The character of the link.
        character: CharacterId,
        /// The link that closed.
        link: UdpLinkId,
    },
    /// Replace a player's skill bar with a checked RPC 304 save
    /// ([`crate::player::shortcuts::decode_shortcuts`]); the next save stores it (Phase 2 Task 11,
    /// G-P1-34). Nothing happens when the player left.
    SetShortcuts {
        /// The player whose bar changes.
        player: PlayerId,
        /// The filled entries, ordered by bar and slot.
        shortcuts: Vec<SkillShortcut>,
    },
    /// Start the clock of a blinking player's spawn protection at its self spawn `at` (Task 38b,
    /// [`crate::player::Player::start_spawn_protection`]); only the first one counts.
    StartSpawnProtection {
        /// The player that spawned.
        player: PlayerId,
        /// The tick's time.
        at: Instant,
    },
    /// Broadcast an accepted SmoothSync state of a player to every player that sees it (s2c
    /// 0x02/0x02, Phase 2 Task 21, [`crate::movement::broadcast`]): its velocity, movement mode and
    /// timestamps go into the unit first, then the player writes the broadcast from its unit. The
    /// session pushes it only for a state whose owner timestamp is newer than the mover's last
    /// accepted one (it refuses the others whole); nothing happens when the player left.
    MovementBroadcast {
        /// The moving player.
        unit: UnitRef,
        /// What the accepted state carried.
        state: crate::movement::broadcast::AcceptedState,
        /// The placement epoch compute read (Task 22).
        epoch: u64,
    },
    /// End a player's spawn protection: it is normal again and its s2c 0x09 is queued on its
    /// connection and on the connection of every player that sees it
    /// ([`crate::player::Player::end_spawn_protection`]; G-P2-16, Phase 2 Task 20). Nothing happens
    /// when the player left or no longer blinks.
    EndSpawnProtection {
        /// The player whose protection ran out.
        player: PlayerId,
    },
    /// A worn item or a rune of one expired (Phase 4 Task 12, [`crate::player::Player::gear_expired`]):
    /// apply runs the player's stat recalc without it and pushes the weight and the stats when a value
    /// moved. The item itself stays.
    GearExpired {
        /// The player that wears it.
        player: PlayerId,
    },
    /// The binding of a web shop piece the player holds ended (K249, [`crate::item::bound`]): apply frees
    /// it in memory; nothing is written or sent.
    BindingEnded {
        /// The player that holds the piece.
        player: PlayerId,
    },
    /// A timed rune of an item the player holds ended (Phase 4 Task 27, [`crate::item::rune_expiry`]):
    /// apply makes it `Reforgable` in memory for the next save; nothing is sent.
    RunesEnded {
        /// The player that holds the item.
        player: PlayerId,
    },
    /// The item of one of a player's equipment slots changed: its s2c 0x29/0x02 goes to the player
    /// and every player that sees it ([`crate::player::Player::equipment_visual`], Phase 2 Task 20).
    /// The equip and unequip requests that change the slot are Phase 3 (K102, moved by K129); nothing
    /// happens when the player left.
    EquipmentChanged {
        /// The player whose equipment changed.
        player: PlayerId,
        /// The slot.
        slot: ro_protocol::enums::EquipmentType,
    },
    /// A c2s 0x03/0x05 named an actor the requester cannot see (Phase 2 Task 20): no answer, and
    /// one `UnexpectedMessage` violation (Low) for the first request of that id by that player.
    RefuseActorRequest {
        /// The requesting player.
        player: PlayerId,
        /// The actor id it named.
        actor_id: u64,
    },
    /// `subject` becomes visible to `viewer` (interest management, spec 9.5, Task 14). Ignored
    /// for the viewer itself, a subject that no longer exists or one already visible.
    Appear {
        /// The player that sees it.
        viewer: PlayerId,
        /// What it sees.
        subject: UnitRef,
    },
    /// `subject` stops being visible to `viewer`; never delayed by the open budget.
    Disappear {
        /// The player that saw it.
        viewer: PlayerId,
        /// What it saw.
        subject: UnitRef,
        /// Why.
        reason: DisappearReason,
    },
    /// `viewer`'s client is ready to see others (its UDP join is written); appears reach it from
    /// the next interest update on.
    ViewReady {
        /// The player.
        viewer: PlayerId,
    },
    /// `viewer`'s visible subjects that are beyond their exit radius, each with the time it went
    /// beyond, in [`UnitRef`] order; replaces the viewer's earlier list (the time hysteresis).
    OutsideSince {
        /// The player.
        viewer: PlayerId,
        /// The subjects and since when they are beyond their exit radius.
        subjects: Vec<(UnitRef, Instant)>,
    },
    /// The subjects waiting to appear to `viewer` beyond this tick's open budget, nearest first;
    /// they appear on the next ticks in this order. Replaces the viewer's earlier list.
    DeferAppears {
        /// The player they wait for.
        viewer: PlayerId,
        /// The waiting subjects, nearest first.
        subjects: Vec<UnitRef>,
    },
    /// Answer the development command of this tick's input `input`
    /// ([`InstanceInput::DevSendPosition`], Task 37) after its message was queued. Only the
    /// instance creates it.
    ///
    /// [`InstanceInput::DevSendPosition`]: crate::instance::InstanceInput::DevSendPosition
    DevReply {
        /// The input to answer.
        input: InputIndex,
    },
    /// Answer the GM order of this tick's input `input` with `reply` (Phase 2 Task 29,
    /// [`crate::gm`]). Only the instance creates it.
    GmReply {
        /// The input to answer.
        input: InputIndex,
        /// The answer.
        reply: crate::gm::GmReply,
    },
    /// Answer the GM order of this tick's input `input` when World has answered `player`'s channel
    /// change or move that the order started (Phase 2 Task 28 fix round 1): apply keeps the
    /// order's reply with the player's pending transfer.
    GmReplyOnTransfer {
        /// The input to answer.
        input: InputIndex,
        /// The moved player.
        player: PlayerId,
    },
    /// Answer the GM zone transfer of this tick's input `input` once its
    /// [`Effect::StartTransfer`] (pushed just before) applied: done when the player's pending
    /// transfer is this start's, refused when `player` died earlier in the pass and the start was
    /// dropped (final re-review N-1), a transfer under way when another start of the same tick
    /// stood and this one was dropped (K177).
    GmReplyOnStart {
        /// The input to answer.
        input: InputIndex,
        /// The moved player.
        player: PlayerId,
        /// The start's destination zone.
        zone: ZoneId,
        /// The start's time (its [`Effect::StartTransfer`]'s `at`).
        at: Instant,
    },
    /// A GM's placement of `player` at `position` inside its instance (apply phase; final re-review
    /// N-1 follow-up, K177): the teleport within the zone of a living player
    /// ([`crate::teleport::teleport_within_zone`], [`crate::teleport::TeleportKind::Gm`]). A player
    /// dead by now, before the pass or earlier in it, is not moved and the order is refused with
    /// "the character is dead". The GM order of this tick's input `input` is answered here; `None`
    /// for the GM panel's own call, which has no answer.
    GmPlace {
        /// The input to answer, if any.
        input: Option<InputIndex>,
        /// The placed player.
        player: PlayerId,
        /// Where it goes.
        position: Vec3,
        /// The order's time.
        at: Instant,
    },
    /// A GM notice for the clan sockets of the instance's players (apply phase): handed to the
    /// side services without waiting ([`crate::instance::Instance::set_gm_notices`]).
    GmNotice(crate::gm::GmNotice),
    /// A full GM's ban or its end, for every joined player of the instance (K377 (2), apply phase): the record
    /// goes to each player's UDP session ([`crate::gm::BanNotice::call`]).
    BanNotice(crate::gm::BanNotice),
    /// Development only (Phase 2 Task 29): the speed check judges `player`'s moves against
    /// `cm_per_s` instead of its effective speed; `None` ends the override. Nothing is sent to the
    /// client (no s2c 0x24).
    SpeedLimitOverride {
        /// The player.
        player: crate::unit::PlayerId,
        /// The judging limit in cm/s.
        cm_per_s: Option<f32>,
    },
    /// Answer the observer question of this tick's input `input`
    /// ([`InstanceInput::ObserversOf`], Phase 2 Task 18) from the observer index. Only the instance
    /// creates it.
    ///
    /// [`InstanceInput::ObserversOf`]: crate::instance::InstanceInput::ObserversOf
    ObserversReply {
        /// The input to answer.
        input: InputIndex,
    },
    /// Plan and start the web shop purchase of the input `input`
    /// ([`crate::instance::InstanceInput::ShopPurchase`], Phase 4 Task 28).
    ShopPurchase {
        /// The input that carries it.
        input: InputIndex,
    },
    /// Plan and start the claim of a kept item of the input `input`
    /// ([`crate::instance::InstanceInput::ItemRecoveryClaim`], K319).
    ItemRecoveryClaim {
        /// The input that carries it.
        input: InputIndex,
    },
    /// Carry out an item transaction that [`crate::item::plan`] checked (spec 11.4, Phase 3 Task
    /// 15). A Consume or a Rearrange changes the inventory and the gold at once and is written
    /// behind; an Exchange locks its slots and gold and is applied when its database commit is
    /// reported ([`InstanceInput::ItemTxnDone`]). Either way [`Effect::InventoryChanged`] follows
    /// the change; a transaction that no longer fits, or that persistence cannot take, changes
    /// nothing and ends as [`Effect::ItemTxnRefused`].
    ///
    /// [`InstanceInput::ItemTxnDone`]: crate::instance::InstanceInput::ItemTxnDone
    ItemTxn {
        /// The owner of the inventory.
        player: PlayerId,
        /// The planned transaction.
        txn: ItemTxn,
    },
    /// The durability wear of one damaging HP change (Task 22, `fsd` §8): its `SetDurations`
    /// Consume is applied in memory only and announced as a carried-out transaction (s2c 0x34/0x00
    /// per worn-down slot, the recalc of a broken item); the character save writes the durations
    /// (K171 (1): never a database job per hit). Refused, it changes nothing.
    WearItems {
        /// The owner of the items.
        player: PlayerId,
        /// The planned wear.
        txn: ItemTxn,
    },
    /// A repair of what `player` wears, by `percent` of each item's maximum (Phase 4 Task 37:
    /// `Repair Hammer`): planned at apply against the items as they are then, applied in memory and
    /// written by the character save, as the wear it takes back ([`Self::WearItems`]).
    RepairWorn {
        /// The owner of the items.
        player: PlayerId,
        /// The percent, more than 0.
        percent: i32,
    },
    /// The persistence writer answered the item transaction `txn` of `character`
    /// ([`InstanceInput::ItemTxnDone`]): a committed exchange is applied, a refused one releases
    /// its locks.
    ///
    /// [`InstanceInput::ItemTxnDone`]: crate::instance::InstanceInput::ItemTxnDone
    ItemTxnDone {
        /// The character of the transaction.
        character: CharacterId,
        /// The transaction.
        txn: TxnId,
        /// How its database transaction ended.
        result: Result<(), ItemTxnFailure>,
    },
    /// The items or the gold of a player changed (after the change): apply recomputes the carried
    /// weight and, when it moved, pushes the player's s2c 0x12 (K99, Task 19). The inventory
    /// records of the change are its transaction's notice ([`crate::item::notice`]); the gold
    /// record is Task 23's.
    InventoryChanged {
        /// The player.
        player: PlayerId,
        /// The slots whose content changed, with what they hold now.
        changes: Vec<SlotChange>,
        /// The new balance, when the gold changed.
        gold: Option<Gold>,
    },
    /// An item transaction of `player` was not carried out; nothing changed and its locks are
    /// released. The client reply belongs to the task that owns the request.
    ItemTxnRefused {
        /// The player.
        player: PlayerId,
        /// The transaction.
        txn: TxnId,
        /// Why.
        failure: ItemTxnFailure,
    },
    /// Queue a zone TCP message, written by its entity (R-PROTO-6), on a player's connection; the
    /// replicate phase of the same tick sends it.
    SendTcp {
        /// The player whose connection carries it.
        unit: UnitRef,
        /// The message.
        msg: TcpMessage,
    },
    /// The first spawn of one body of a spawn slot ([`crate::npc::SpawnManager::due`], Phase 3 Task
    /// 18): apply claims the slot's due wake and creates the body at `placement`. A boss that waited
    /// takes the upper-channel roll here; a failed roll waits another full delay instead.
    SpawnNpc {
        /// The spawn point.
        point: SpawnPointId,
        /// The entry of the point.
        entry: u16,
        /// What spawns.
        npc: NpcId,
        /// Where (drawn when the spawn was scheduled).
        placement: Placement,
    },
    /// A body that respawns comes back at `placement` (Task 18): the same arena entry with the reset
    /// list ([`crate::npc::Npc`]); a boss takes the upper-channel roll first. A separate effect from
    /// [`Effect::SpawnNpc`], because a respawn names the existing body.
    RespawnNpc {
        /// The body.
        npc: NpcKey,
        /// Where it comes back (drawn in the apply of its death).
        placement: Placement,
    },
    /// The corpse time of a body that respawns ended (Task 18): it waits for its respawn. On the
    /// wire (Task 20) its actor becomes hidden (`bHidden`, the official corpse end), its channels stay
    /// open.
    NpcCorpseEnd {
        /// The body.
        npc: NpcKey,
    },
    /// Remove a spawned NPC (Task 18: a body that never respawns, after its corpse time); its key is
    /// stale from now on and every wake that names it is dropped.
    DespawnNpc {
        /// The NPC.
        npc: NpcKey,
    },
    /// A unit dies (declared by Task 18 for Tasks 24 and 26, pre-flight M15): the one death funnel of
    /// every damage path ([`crate::death`]). Apply: a spawned NPC becomes a corpse, its corpse end and
    /// respawn are stamped once (Task 18), its observers get `NPC_C.DeathNotify` and the reward funnel
    /// runs; a player becomes [`crate::unit::Life::Dead`], gets the pawn's `DeathNotify`, the
    /// experience loss of K142 ([`Effect::LoseExp`]) and, killed by a player, the PvP reward (Task
    /// 26). A second kill of the same body does nothing.
    Kill {
        /// The unit that dies.
        unit: UnitRef,
        /// Who killed it, if anyone.
        killer: Option<UnitRef>,
    },
    /// The reward funnel of one NPC death, produced once per body life by its [`Effect::Kill`]
    /// (Task 26). Apply runs once per body life ([`crate::death::Credited`]): experience (Task 27),
    /// loyalty, loot (Task 30), the `on_unit_killed` hook (spec §8), each logged `unwired` until its
    /// task adds it.
    KillCredit {
        /// The dead NPC.
        npc: NpcKey,
        /// What it was.
        template: NpcId,
        /// The loot owner of D-4.
        owner: Option<PlayerId>,
    },
    /// An NPC moves toward `to` at `speed_cm_s` for this tick (Task 21, D-5): apply advances its
    /// canonical position by speed × dt toward the goal, dt being the time since its last step (at
    /// most one think interval), faces it the way it moves and hands the new motion to
    /// `Instance::move_npc`, the movement hook of Task 20 (canonical unit, interest grid, movement
    /// broadcast).
    NpcMove {
        /// The NPC.
        npc: NpcKey,
        /// The goal of the step (a chase's stand-off point, a wander point, the flee leg's end, the
        /// spawn placement).
        to: Vec3,
        /// Its speed, cm/s.
        speed_cm_s: u32,
    },
    /// The outcome of an NPC's think (Task 21): its behaviour state and its AI memory. Apply keeps a
    /// strike or an assist that arrived after the think was computed, ends a return at home with a
    /// full heal, and clears the velocity of a state that does not move.
    NpcSetState {
        /// The NPC.
        npc: NpcKey,
        /// The new state.
        state: AiState,
        /// The new memory (clocks, the consumed strike, the advanced decision stream).
        memory: AiMemory,
    },
    /// A Family hand-over (Task 21): an idle member of a struck monster's group takes `target` and
    /// thinks at once. Apply ignores a member that is no longer alive or idle.
    NpcAssist {
        /// The member.
        npc: NpcKey,
        /// The target it takes.
        target: UnitRef,
    },
    /// An NPC swings at `target` and its skill `magic` lands instead of the hit (Phase 4 Task 38c): apply
    /// shows the swing and queues the skill for the next tick's compute.
    NpcCast {
        /// The NPC.
        npc: NpcKey,
        /// The target.
        target: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
    },
    /// A scripted cast of an NPC lands (Phase 4 Task 38c, [`crate::ai::TurnMemory`]): apply queues it for
    /// the next tick's compute.
    NpcTurnCast {
        /// The NPC.
        npc: NpcKey,
        /// The cast.
        cast: crate::magic::monster::MonsterCast,
    },
    /// A scripted skill of an NPC starts (Phase 4 Task 38c): its observers see it
    /// ([`crate::npc::skill_calls`]).
    NpcSkillShown {
        /// The NPC.
        npc: NpcKey,
        /// What starts.
        shown: crate::ai::ShownSkill,
    },
    /// A scripted skill thrown at `target` hits (Phase 4 Task 38c): `NPC_C.AIFlyAtack`, before the hit.
    NpcThrow {
        /// The NPC.
        npc: NpcKey,
        /// The player.
        target: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
    },
    /// A monster's skill lands on `to` (Phase 4 Task 38c): s2c 0x14 before the effect's own records.
    SkillLanded {
        /// The monster.
        from: UnitRef,
        /// The victim.
        to: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
    },
    /// An NPC attacks `target` (declared for Task 21, resolved by Task 24): apply rolls the
    /// monster's hit on a player ([`crate::combat::monster_hit`], `guessed (HDKO)` F7) with the
    /// monster's streams and lands it through [`Effect::Damage`].
    NpcAttack {
        /// The NPC.
        npc: NpcKey,
        /// The target.
        target: UnitRef,
    },
    /// An NPC plays an animation for its observers: its s2c 0x26 `ai_play_montage` (declared for
    /// Task 20; the montage of a monster's basic swing since the final review, G-P3-70).
    NpcAnimation {
        /// The NPC.
        npc: NpcKey,
        /// What it plays.
        kind: NpcAnimationKind,
    },
    /// A unit damages another (Task 24): `amount` is the damage `GetDamage` (or a monster's hit, a
    /// skill, a tick) returned, 0 or more. Apply first runs the two guards that live in the damage
    /// path itself (study S17): a corpse takes no damage, and a unit under spawn protection takes
    /// none (K111); then the HP change ([`crate::combat::hp_change`]), the weapon and armour wear,
    /// the damage list and the struck hook of an NPC target ([`crate::ai::on_struck`], damage only),
    /// the HP records, and one [`Effect::Kill`] per death even when two lethal hits share a tick.
    Damage {
        /// The attacker.
        from: UnitRef,
        /// The target.
        to: UnitRef,
        /// The damage, 0 or more.
        amount: i32,
        /// What dealt it.
        kind: crate::combat::DamageKind,
        /// The skill, if one dealt it (Task 25).
        magic: Option<ro_content::MagicId>,
    },
    /// The result of one accepted basic-attack request (c2s 0x06, Task 24): computed in compute
    /// against the state of the tick, applied only if the swing is still due at apply (a second
    /// request of the same tick finds the first one's stamp and lands nothing). Apply stamps
    /// `CombatState::last_basic_hit_at` and `target`, then lands `hit` (the streams the roll left,
    /// the damage through [`Effect::Damage`], s2c 0x06 to the attacker). A request that passed the
    /// interval but failed the target or the reach gate carries no hit: it still uses its slot.
    BasicSwing {
        /// The attacker.
        attacker: PlayerId,
        /// The requested target, if the instance knows it.
        target: Option<UnitRef>,
        /// When the request was judged.
        at: Instant,
        /// The swing interval it was judged with.
        interval: Duration,
        /// The landed swing, if the target and the reach gate passed.
        hit: Option<crate::combat::SwingHit>,
    },
    /// The c2s 0x18 state flag of a player is echoed as s2c 0x18 with the same flag and its actor
    /// id, to the player and its observers (Task 24; study S34: stored only to be echoed, no combat
    /// logic reads it).
    EchoStateFlag {
        /// The player.
        player: PlayerId,
        /// The flag it sent.
        flag: u8,
    },
    /// The skill lock a player released (c2s 0x16) is told as s2c 0x16 with the skill it named, to
    /// the player and its observers (Phase 4 Task 23).
    EchoSkillLockRemoval {
        /// The player.
        player: PlayerId,
        /// The skill as the client named it (0: none).
        skill_id: u32,
    },
    /// A player gains experience (pre-declared by Task 24, pre-flight M15; a kill credit, later GM
    /// commands): apply runs the level-up loop and writes the records (Task 27,
    /// [`crate::progression`]).
    GainExp {
        /// The player.
        player: PlayerId,
        /// How much.
        amount: ro_util::Exp,
        /// Why.
        reason: ro_protocol::enums::EExpChangeProcessTye,
    },
    /// A player loses experience (pre-declared by Task 24; produced by Task 26 at a death, K142):
    /// apply lowers the counter, never below 0 and never a level, and writes the records (Task 27).
    LoseExp {
        /// The player.
        player: PlayerId,
        /// How much.
        amount: ro_util::Exp,
        /// Why.
        reason: ro_protocol::enums::EExpChangeProcessTye,
    },
    /// What the low-HP set-item triggers of a player's regeneration tick did (Phase 4 Task 12,
    /// [`crate::regen::low_hp_triggers`]): apply writes their stamps and heals the player; before the
    /// tick's own [`Effect::Regenerate`], as in the body.
    LowHpTriggers {
        /// The player.
        player: PlayerId,
        /// What fired and what was attempted.
        outcome: crate::regen::LowHpOutcome,
    },
    /// One regeneration tick of a unit is due (Task 29, [`crate::regen`]): apply restarts the unit's
    /// regeneration clock, then, for a unit still alive, makes the tick's two calls in their order:
    /// the HP through the HP change (the cap, the undead inversion, the clamp to the effective
    /// maximum; a player's own s2c 0x08/0x00 when it changed) and the MP clamped to `0 ..= max`
    /// (s2c 0x08/0x01 when it changed). An amount of 0 makes no call. The regeneration timers are
    /// computed first, so their effects apply against the state they were computed from.
    Regenerate {
        /// The unit.
        unit: UnitRef,
        /// The HP it gains.
        hp: i32,
        /// The MP it gains.
        mp: i32,
        /// The order of the two calls.
        order: crate::regen::RegenOrder,
    },
    /// [`Effect::ItemTxn`] whose owner's client is told with `notice` once the transaction is
    /// carried out or refused, in the same apply pass (Phase 3 Task 19, [`crate::item::notice`]);
    /// a pending exchange keeps the notice until its commit reply.
    ItemTxnNoticed {
        /// The owner of the inventory.
        player: PlayerId,
        /// The planned transaction.
        txn: ItemTxn,
        /// What the client is told.
        notice: TxnNotice,
    },
    /// Queue an inventory RPC on the player's own pawn (Phase 3 Task 19, [`ItemCall`]); the UDP
    /// session writes it in the replicate phase of the same tick. Nothing for a player without a
    /// joined UDP session.
    SendItemRpc {
        /// The player.
        player: PlayerId,
        /// The RPC.
        call: ItemCall,
    },
    /// A right-click on an item that is not worn, which the 17.0.0 client sends as an equip (c2s 0x29,
    /// K287 (1)): apply routes it by the item to its use ([`crate::instance`] `bag_use`).
    BagUse {
        /// The player.
        player: PlayerId,
        /// The inventory slot the request names.
        at: crate::item::SlotRef,
        /// The item it holds.
        item: ro_util::ItemId,
    },
    /// A used item casts its magic (Phase 3 Task 19, [`crate::item::consume::use_item`]): apply
    /// queues the cast for the next tick's compute (Task 25), whose landing judges and consumes one
    /// piece of the stack `at` with the effect (review I-5: nothing is paid before the judge).
    CastItemMagic {
        /// Who uses the item.
        caster: UnitRef,
        /// The item's magic.
        magic: ro_content::MagicId,
        /// The used stack.
        at: crate::item::SlotRef,
    },
    /// A dead player's town revive (c2s `RegeneServer`, Task 26, [`crate::death::revive`]): apply
    /// revives it at a town point of its nation (`RespawnClient`, HP full, MP kept, the zone's spawn
    /// protection, the s2c 0x05 transform). A living player's request is a Low violation.
    Revive {
        /// The player.
        player: PlayerId,
        /// When it asked (the tick's time).
        at: Instant,
    },
    /// A player opened a cast-bar skill with phase 1 (Task 25, D-11): apply stores the
    /// [`crate::magic::OpenCast`] in the unit's combat state, with the caster's place as the tick's
    /// earlier movement states left it; nothing is charged.
    OpenCast {
        /// The caster.
        unit: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// When the phase-1 request was judged.
        opened_at: Instant,
        /// When the tick closes the cast if no landing came.
        expires_at: Instant,
        /// The ground point the phase-1 request aimed at (a place-chosen area skill), which its landing
        /// falls at when the landing names none.
        aimed: Option<glam::Vec3>,
    },
    /// The open cast of a unit ends (its landing request, landed or refused; the tick's timeout).
    CloseCast {
        /// The caster.
        unit: UnitRef,
        /// The tick's timeout closes it (logged at `info`, rate-limited: a skill whose phase 3
        /// never comes is a misclassified cast bar, review m-4).
        timed_out: bool,
    },
    /// The landing of one cast (Task 25, [`crate::magic::landing`]): apply judges the cooldown, the
    /// MP and the item against the state then (a landing of the same tick, a sale or a move may have
    /// taken them); if one fails it answers s2c 0x20 and changes nothing, else it takes the item (in
    /// memory only, K173 (1)), charges the MP and applies the landing's effects in order.
    CastLanding(Box<crate::magic::Landing>),
    /// s2c 0x19 announcing a cast phase of `caster` to itself and its observers (Task 25).
    AnnounceCast {
        /// The caster.
        caster: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// The phase announced.
        phase: ro_protocol::enums::MagicOpcodeBluePrint,
        /// The single target of a targeted cast.
        target: Option<UnitRef>,
        /// The location carried (the zero point but at an area spell's landing).
        location: Vec3,
    },
    /// `Mark the Weakling` (type 18 action 255, K344, guessed): s2c 0x19 of the effecting phase with `target`, sent to
    /// the caster alone, which draws the skill's target effect on the marked player. Its party is not told: the
    /// record that shows them the mark is not known.
    MarkTarget {
        /// The caster.
        caster: PlayerId,
        /// The skill.
        magic: ro_content::MagicId,
        /// The marked player.
        target: UnitRef,
    },
    /// s2c 0x20, the result of a cast, to a player caster; the last record of the cast (Task 25).
    CastResult {
        /// The caster.
        caster: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// `None` for a success, else the refusal's `failed_type`.
        refusal: Option<ro_protocol::enums::SkillFailedType>,
    },
    /// s2c 0x08/0x01, a player's own MP as it is when apply reaches it (Task 25).
    SendOwnMana {
        /// The player.
        player: PlayerId,
    },
    /// A skill's cooldown runs until `until` (Task 25): stamped at the landing only.
    StartCooldown {
        /// The caster.
        unit: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// When it is ready again.
        until: Instant,
    },
    /// One victim of a weapon skill or an arrow (Task 25): the damage core's result, applied as a
    /// basic hit's (the side effects, the damage through the HP change). Its draws are replayed by
    /// the landing's [`Effect::ReplayStreams`], once (review I-4). An arrow's landing first consumes
    /// a paid arrow of the caster's ledger; without one it deals nothing.
    SkillHit {
        /// The caster.
        attacker: UnitRef,
        /// The victim.
        target: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// The computed hit.
        outcome: crate::combat::DamageOutcome,
        /// The landing consumes a ledger record.
        arrow: bool,
    },
    /// A skill restores HP and MP (Task 25, F10): clamped at the maxima; the HP record carries the
    /// nominal amount (observed 67 of 67).
    Heal {
        /// The caster.
        from: UnitRef,
        /// The healed unit.
        to: UnitRef,
        /// The HP restored, 0 or more.
        hp: i32,
        /// The MP restored, 0 or more.
        mp: i32,
        /// The skill.
        magic: ro_content::MagicId,
    },
    /// A unit's MP changes by `delta`, clamped to `0 ..= max` (Task 25).
    ManaChange {
        /// The unit.
        to: UnitRef,
        /// The change.
        delta: i32,
    },
    /// An over-time slot is armed on `to` (Task 25, F11); a later step still credits its owner.
    ApplyDot {
        /// The unit.
        to: UnitRef,
        /// The slot.
        slot: crate::magic::OverTimeSlot,
    },
    /// One step of the over-time slot of `magic` by `owner` on `unit` is due (Task 25).
    OverTimeTick {
        /// The unit.
        unit: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// Its owner.
        owner: UnitRef,
    },
    /// An arrow skill's release (c2s 0x21, Task 25b) pushes `count` ledger records and, with an
    /// aimed target, queues the volley: its arrows land in the next tick's compute
    /// ([`crate::magic::type2::volley`]), each consuming one record.
    ArrowsReleased {
        /// The caster.
        unit: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// The paid arrows.
        count: u32,
        /// When they expire.
        expires_at: Instant,
        /// The aimed target; `None` for a release without one (c2s 0x21/0x02): nothing lands.
        target: Option<UnitRef>,
    },
    /// s2c 0x21 `magic_attack_arrow_apply` of `caster`'s release of `magic` at `target`, to itself
    /// and its observers (Task 25b).
    AnnounceArrow {
        /// The caster.
        caster: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
        /// The aimed target, if any.
        target: Option<UnitRef>,
    },
    /// A sacrifice's HP cost on its caster (Task 25b, direct type 115, `Blood Sacrifice`): `amount`
    /// HP taken as a cost, not as damage; it never kills (registered guess).
    Sacrifice {
        /// The caster.
        caster: UnitRef,
        /// The HP given up, more than 0.
        amount: i32,
        /// The skill.
        magic: ro_content::MagicId,
    },
    /// The draws a cast's compute took from the caster's streams (Task 25), replayed in apply.
    ReplayStreams {
        /// The caster.
        unit: UnitRef,
        /// The streams the compute started from.
        before: crate::random_stream::UnitStreams,
        /// The streams after its draws.
        after: crate::random_stream::UnitStreams,
    },
    /// A progression request of a player's client (Phase 3 Task 27, [`crate::progression`]): apply
    /// checks it and changes the points, the stats or the experience option, then answers.
    Progression {
        /// The player.
        player: PlayerId,
        /// The request.
        request: crate::progression::ProgressionRpc,
    },
    /// A player's active premium has ended (Phase 4 Task 14, [`crate::premium`]): the next one of its
    /// account takes its place, or none.
    PremiumEnded {
        /// The player.
        player: PlayerId,
    },
    /// A player rides the mount of its registered item `mount`, or gets off for `None` (Phase 4 Task 13,
    /// [`crate::animal::ride`]): the mounted speed, then s2c 0x33 to the player and its observers.
    SetMount {
        /// The player.
        player: PlayerId,
        /// The mount item; `None` on foot.
        mount: Option<ro_util::ItemId>,
    },
    /// Entries of a player's list ended (K191, [`crate::animal`]): they leave it, the list is sent
    /// again, and a ridden mount or a pet out of them ends.
    AnimalsEnded {
        /// The player.
        player: PlayerId,
    },
    /// A player's pet of the registered item `pet` comes out, or goes for `None` (Phase 4 Task 13):
    /// its actor ([`crate::pet`]) and its loot reach.
    SetPet {
        /// The player.
        player: PlayerId,
        /// The pet item; `None`: no pet.
        pet: Option<ro_util::ItemId>,
    },
    /// What a pet does in this tick (Phase 4 Task 13, [`crate::pet::rules`]).
    PetStep {
        /// The pet.
        pet: crate::pet::PetId,
        /// What it is doing from now on.
        errand: crate::pet::rules::Errand,
        /// What it does now.
        act: crate::pet::rules::Act,
    },
    /// A player's client asks for another premium (Phase 4 Task 14): apply checks it and answers.
    SwitchPremium {
        /// The player.
        player: PlayerId,
        /// The position in the list the client holds.
        index: u8,
    },
    /// At least a whole second of a running player helper is not counted yet (Phase 4 Task 33).
    HelperRan {
        /// The player.
        player: PlayerId,
    },
    /// A party's `Recall` reaches this member (P11-111; mini update F 14968, 2022-09-27: "the ROW Assistant switches
    /// off ... for every party member when a Mage casts Recall"): its running helper stops, before and whatever its
    /// own town return then does.
    Recalled {
        /// The member.
        player: PlayerId,
    },
    /// A player's auto-loot filter is replaced and answered (Phase 4 Task 35, [`crate::options`]).
    SetAutoLoot {
        /// The player.
        player: PlayerId,
        /// The checked filter.
        filter: crate::options::AutoLootFilter,
    },
    /// A player asks for a walk style; the end of the apply phase sends its last one to its owner and
    /// its observers, one per second (Phase 4 Task 35, [`crate::options::WalkStyles`]).
    ChangeWalkStyle {
        /// The player.
        player: PlayerId,
        /// The style.
        style: ro_protocol::enums::LocamatifEnum,
    },
    /// A trade ends before its Exchange (Phase 4 Task 10, `instance::trade`): a question nobody answered, or
    /// a player who cannot trade any more.
    EndTrade {
        /// The trade.
        trade: u64,
    },
    /// The persistence writer answered a trade's Exchange (Phase 4 Task 10).
    TradeDone {
        /// The trade.
        trade: u64,
        /// How it ended.
        result: Result<(), crate::item::ItemTxnFailure>,
    },
    /// A loot box's life ended (Task 30, [`crate::loot`]): it closes for its observers
    /// (`Destroyed`) and goes; a pick-up still pending settles against nothing.
    LootBoxExpired {
        /// The box.
        id: crate::loot::LootBoxId,
    },
    /// World's counts of a capped item after an increment (Task 30, R-ARCH-3,
    /// [`crate::instance::InstanceInput::DropLimitCounts`]): merged into the instance's, and its
    /// pending capped item clears when they answer its own increment of this item.
    DropLimitCounts {
        /// The item.
        item: ro_util::ItemId,
        /// The server-wide counts.
        counts: crate::loot::limits::DropCounts,
        /// The answer to this instance's own increment.
        own: bool,
    },
    /// A buff or debuff lands on `to` (Task 28, [`crate::buff::plan`]): apply judges it again against
    /// the state then (a refused buff of an active kind keeps the old entry; a debuff refreshes),
    /// writes the entry, fills the freeze slot of a stun, folds the speed slot, runs the recalc with
    /// the clamp of a lowered maximum, and announces it: s2c 0x13/0x02 and 0x23 to a player, 0x23 to
    /// the observers.
    ApplyBuff {
        /// The buffed unit.
        to: UnitRef,
        /// The entry, with the exact amounts it writes.
        buff: crate::buff::Buff,
    },
    /// The buff of `kind` and skill `magic` on `unit` ends (Task 28): apply removes it and subtracts
    /// its amounts, then pushes what changed (s2c 0x13/0x02, 0x08/0x00) and the end notice (s2c
    /// 0x11, and 0x08/0x03 for a speed buff). Apply judges it against the entry then (review I-4): an
    /// entry of another skill, or an expiry of an entry refreshed in the same tick, stays.
    RemoveBuff {
        /// The unit.
        unit: UnitRef,
        /// The kind that ends.
        kind: crate::buff::BuffType,
        /// The skill of the entry that ends.
        magic: ro_content::MagicId,
        /// Why.
        reason: crate::buff::BuffEnd,
    },
    /// The freeze slot of `unit` ends (Task 28): its movement is released. Apply keeps a freeze that
    /// a stun of the same tick renewed (review I-4).
    EndFreeze {
        /// The unit.
        unit: UnitRef,
    },
    /// The saved buffs of `player` were replayed at its entry (Task 28, [`crate::buff::saved`]): its
    /// restore list empties, and the HP the entry's clamp took off comes back up to the restored
    /// maximum (review I-3).
    BuffsRestored {
        /// The player.
        player: PlayerId,
    },
    /// The replay of one saved buff of `player` (Task 28, K158): applied as [`Effect::ApplyBuff`]
    /// without the landing's heal of a maximum-HP buff (review I-3).
    RestoreBuff {
        /// The player.
        player: PlayerId,
        /// The entry, with the time it has left.
        buff: crate::buff::Buff,
    },
    /// The posture of `player` changes (Task 29, [`crate::posture`]): apply judges it again (a sit
    /// needs a living player that is not gathering and stands; a stand-up a sitting one) and writes
    /// it ([`crate::posture::write`]); a sit restarts the regeneration clock.
    SetPosture {
        /// The player.
        player: PlayerId,
        /// The posture it takes.
        posture: crate::posture::Posture,
    },
    /// A cure lands on `to` (Task 31, type-5 kind 7, [`crate::magic::type5`]): apply removes the
    /// entries the cure classes as negative (the skill's moral or a monster caster, never a buff of a
    /// friend) and the over-time damage slots, judged against the state then; a corpse is skipped.
    Cure {
        /// The caster.
        from: UnitRef,
        /// The cured unit.
        to: UnitRef,
        /// The skill.
        magic: ro_content::MagicId,
    },
    /// A skill revive of the dead player `player` in place (Task 31, [`crate::death::skill_revive`]):
    /// apply judges it again (a living player is skipped) and revives it as an accepted offer does:
    /// `RespawnClient`, HP and MP at `experience_recovery_percent`, the refund of a monster's kill,
    /// the death record and the offer cleared. The self revive of kind 4 lands it; that kind stays
    /// refused at gate 0 while its request has no carrier (G-P3-134).
    SkillRevive {
        /// The caster.
        by: UnitRef,
        /// The dead player.
        player: PlayerId,
        /// The skill.
        magic: ro_content::MagicId,
        /// `experience_recovery_percent` of the row.
        experience_recovery_percent: i32,
    },
    /// A revive offer to the dead player `player` (Task 31 fix round 2, type-5 kind 3,
    /// [`crate::death::skill_revive`]): apply keeps it on the player, replacing a pending one, and
    /// sends `ClinetRegenePlayerWait`; the player's accept revives it in place.
    OfferRevive {
        /// The caster.
        by: UnitRef,
        /// The dead player.
        player: PlayerId,
        /// The skill.
        magic: ro_content::MagicId,
        /// `experience_recovery_percent` of the row.
        experience_recovery_percent: i32,
        /// The stones the accept consumes from the dead player: the skill's `UseItem` ×
        /// `NeedStone`.
        stones: Option<(ro_util::ItemId, u32)>,
    },
    /// A taunt (Task 31, type-7 `target_change` 1): the monster `npc` takes `by` as its forced
    /// target until `until`, through the AI's target hook ([`crate::ai::AiMemory::forced`]).
    Taunt {
        /// The monster.
        npc: NpcKey,
        /// The taunter.
        by: UnitRef,
        /// When the taunt ends.
        until: Instant,
    },
    /// `unit` becomes stealthed (Task 31, [`crate::magic::type9`]); a stealth it holds is replaced.
    Stealth {
        /// The unit.
        unit: UnitRef,
        /// The stealth.
        stealth: crate::magic::type9::Stealth,
    },
    /// The stealth of `unit` ends (Task 31): its expiry (judged again at apply), or what broke it.
    EndStealth {
        /// The unit.
        unit: UnitRef,
        /// Why.
        reason: crate::magic::type9::StealthEnd,
    },
    /// `unit` detects stealthed units (Task 31, type-9 state 4).
    Detect {
        /// The unit.
        unit: UnitRef,
        /// The detection.
        detection: crate::magic::type9::Detection,
    },
    /// The detection of `unit` ended (Task 31; judged again at apply).
    EndDetection {
        /// The unit.
        unit: UnitRef,
    },
    /// The server places the spawned NPC `npc` at `feet` (Task 31: the swap of a type-8 warp),
    /// through the NPC movement hook.
    PlaceNpc {
        /// The NPC.
        npc: NpcKey,
        /// The surface point its feet stand on (not its location: the capsule's centre).
        feet: Vec3,
    },
    /// The server places player `player` at `at` (Task 31: a type-8 warp or swap) through the
    /// same-zone teleport; apply drops it for a player that died earlier in the pass (final review
    /// A M-1), as [`Effect::PlaceNpc`] does for a corpse.
    PlacePlayer {
        /// The player.
        player: PlayerId,
        /// Where.
        at: Vec3,
    },
    /// A placed actor of a type-18 skill (Task 31, [`crate::magic::type18`]): apply judges the live
    /// cap again and keeps it, under its own key (no wire id, fix round 1 I-1), until its deadline.
    PlaceSkillActor {
        /// Its caster.
        owner: UnitRef,
        /// The actor.
        actor: crate::magic::type18::PlannedActor,
    },
    /// A placed actor's pulse ([`crate::magic::skill_actor`]): a new point of its trail and the units
    /// inside it now.
    SkillActorPulse {
        /// Its key.
        id: crate::magic::type18::SkillActorKey,
        /// A new point of its trail.
        point: Option<Vec3>,
        /// The units inside it now.
        inside: Vec<UnitRef>,
    },
    /// A placed actor's deadline passed, or its owner is gone or dead (Task 31, SK-1): it goes.
    RemoveSkillActor {
        /// Its key.
        id: crate::magic::type18::SkillActorKey,
    },
    /// A Phase 3 GM order of this tick's input `input` (plan Task 32, [`crate::gm`]: a spawn, a
    /// kill, a character change, a grant, an inspection, an inventory view, an answer for a GM's
    /// client): apply carries it out and answers the order. Only the instance creates it.
    GmOrder {
        /// The input to answer.
        input: InputIndex,
        /// The order.
        action: Box<crate::gm::GmAction>,
    },
}
