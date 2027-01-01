//! Dungeons in the instance (Phase 7 Tasks 10 and 11a, [`crate::event::dungeon`]): the requests of the
//! players, the questions of the desk about them, the key that pays an entry, and the run of a room that is a
//! dungeon.
//!
//! The input phase only keeps what the desk sends; it is carried out at the end of the apply phase
//! ([`Instance::serve_dungeons`]). Requests go to the desk without waiting (R-ARCH-1).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_content::{Content, SpawnPointId};
use ro_db::{EventRoomRunId, RewardWrite};
use ro_protocol::enums::{EDungeonDifficulty, EDungeonType, EObjectErrorMessageType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{CharacterId, Gold};
use tokio::sync::oneshot;

use super::item_expiry::can_be_told;
use super::{Instance, InstancePlayer};
use crate::craft::wire::CraftCall;
use crate::event::dungeon::lair::{self, LairOutcome, LairRoom, LairUse};
use crate::event::dungeon::objects::ObjectUser;
use crate::event::dungeon::port::{
    DungeonDesk, DungeonInput, DungeonNotice, DungeonRequest, DungeonStart, KeyPayment, MemberFacts,
};
use crate::event::dungeon::run::{DungeonRun, Killed, StartedSlot};
use crate::event::dungeon::waves::Waves;
use crate::event::dungeon::wire::{DungeonCall, DungeonLine, DungeonRpc};
use crate::gm::is_full_gm;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, Give, ItemCall, ItemInstance, ItemTxn,
    SlotRef, TxnAction, TxnId, TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::moderation::punishment::Forbidden;
use crate::movement::Placement;
use crate::npc::NpcKey;
use crate::player::Player;
use crate::teleport::{TeleportKind, teleport_within_zone};
use crate::unit::{PlayerId, UnitRef};
use crate::world::RoomKey;
use ro_protocol::enums::{ItemFlag, ServerEconomyReason};
use ro_util::ItemId;

/// A player's requests are taken at most this often (`guessed`): each may cost a read of the database.
const REQUEST_INTERVAL: Duration = Duration::from_millis(500);
/// The desk's answer to a full queue is this wait, then the report is sent again.
const REPORT_RETRY: Duration = Duration::from_secs(1);

/// What the instance holds of dungeons.
#[derive(Debug, Default)]
pub(super) struct DungeonSide {
    desk: Option<DungeonDesk>,
    inbox: Vec<DungeonInput>,
    /// When a player last asked for something.
    asked: BTreeMap<CharacterId, Instant>,
    /// The keys whose transactions wait for their commit.
    paying: Vec<PayingKey>,
    /// The run, when the instance is a dungeon's room.
    run: Option<RoomOfDungeon>,
}

#[derive(Debug)]
struct PayingKey {
    character: CharacterId,
    room: EventRoomRunId,
    reply: oneshot::Sender<bool>,
}

#[derive(Debug)]
struct RoomOfDungeon {
    start: DungeonStart,
    run: DungeonRun,
    /// The waves of the level, if it has any.
    waves: Option<Waves>,
    /// The window that waits for the group; `None` = it is not shown, or not any more.
    loading: Option<Loading>,
    /// Who was told of the poison.
    told: BTreeSet<CharacterId>,
    /// The end is to be reported to the desk, not before this.
    report_at: Option<Instant>,
    /// The key gates and the elevator, when the room is Dragon's Lair ([`lair`], K416).
    lair: Option<LairRoom>,
}

/// Who was shown as there in the window that waits for the group.
#[derive(Debug, Default)]
struct Loading {
    present: BTreeSet<CharacterId>,
    /// It closes without the rest then.
    until: Option<Instant>,
}

/// How long the window waits: as long as the client counts down in it.
const LOADING_TIME: Duration = Duration::from_secs(60);

/// Whether `held` is a key as the merchant sells it. A bound, timed or rented one opens nothing: the room
/// record remembers the item and not its marks, so it could not come back as it was.
fn is_plain_key(held: &ItemInstance, key: ItemId) -> bool {
    held.item == key
        && held.flag == ItemFlag::ItemFlagNone
        && held.expires_at.is_none()
        && held.remaining_rental_time == 0
        && !held.is_test_shop_item
}

/// The slots of `player` whose stack of `key` may pay an entry now.
fn key_slots(player: &Player, key: ItemId) -> impl Iterator<Item = (SlotRef, u32)> + '_ {
    player
        .inventory
        .entries(Container::Inventory)
        .filter(move |entry| is_plain_key(entry.item, key) && !player.inventory.is_locked(entry.at))
        .map(|entry| (entry.at, entry.item.amount))
}

/// One key of `player` for one entry: an Exchange, so the key leaves the bag only after the commit that
/// also writes the room record. `None` = it has none.
fn plan_key(
    player: &Player,
    payment: &KeyPayment,
    content: &Content,
    gold_carry_cap: Gold,
) -> Option<ItemTxn> {
    let (at, _) = key_slots(player, payment.key).next()?;
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give: vec![Give { at, count: 1 }],
            gold_delta: 0,
            reason: EconomyReason::Server(ServerEconomyReason::DungeonKey),
            counterpart: Counterpart::None,
        }),
    };
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, gold_carry_cap),
        request,
    )
    .ok()?;
    Some(txn.with_reward(RewardWrite::EnterRoom(payment.entry.clone())))
}

/// Whether the transaction that pays the key for `room` still waits for its commit.
fn is_under_way(placed: &InstancePlayer, room: EventRoomRunId) -> bool {
    placed.player.pending_txns().iter().any(|pending| {
        matches!(pending.txn.reward(), Some(RewardWrite::EnterRoom(entry)) if entry.run == room)
    })
}

fn facts_of(
    placed: &InstancePlayer,
    key: Option<ItemId>,
    is_in_duel: bool,
    now: jiff::Timestamp,
) -> MemberFacts {
    let player = &placed.player;
    let is_punished = |what| player.punishments.forbids(what, now);
    MemberFacts {
        name: player.name.clone(),
        class: player.class,
        clan: placed.social.clan().map(|clan| clan.name.clone()),
        account: player.account,
        level: u32::try_from(player.level).unwrap_or(0),
        nation: player.nation,
        race: player.race,
        is_alive: !player.is_dead(),
        is_busy: player.is_busy() || placed.is_leaving() || placed.transfer.is_some(),
        is_in_duel,
        is_registered: placed.is_registered,
        is_in_room: player.room.is_some(),
        is_solo_punished: is_punished(Forbidden::SoloDungeon),
        is_group_punished: is_punished(Forbidden::GroupDungeon),
        has_premium: player.premiums.active().is_some(),
        is_game_master: is_full_gm(player.authority),
        keys: key.map_or(0, |key| {
            key_slots(player, key).fold(0_u32, |sum, (_, pieces)| sum.saturating_add(pieces))
        }),
    }
}

impl Instance {
    /// Input phase: keeps what the desk sent for the end of the apply phase.
    pub(super) fn keep_dungeon_input(&mut self, input: DungeonInput) {
        self.dungeons.inbox.push(input);
    }

    /// Apply phase: a dungeon request of the player `id` (the inbound seam).
    pub(super) fn on_dungeon_rpc(&mut self, id: PlayerId, rpc: DungeonRpc) {
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let by = placed.player.character;
        if matches!(rpc, DungeonRpc::CountedEntry) {
            // Sent by the client at every zone entry; the server counts the entry itself (RE 7-08).
            return;
        }
        let is_too_soon = self
            .dungeons
            .asked
            .get(&by)
            .is_some_and(|last| now.saturating_duration_since(*last) < REQUEST_INTERVAL);
        if is_too_soon {
            tracing::debug!(
                character_id = by.0,
                ?rpc,
                "dungeon request too soon: dropped"
            );
            return;
        }
        self.dungeons
            .asked
            .retain(|_, last| now.saturating_duration_since(*last) < REQUEST_INTERVAL);
        self.dungeons.asked.insert(by, now);
        match &rpc {
            DungeonRpc::UseObject(actor) => {
                self.use_object(id, by, actor.net_guid);
                return;
            }
            DungeonRpc::ResetByItem => {
                tracing::info!(
                    character_id = by.0,
                    "dungeon reset by item refused: which item it takes is not known (RE 7-06)"
                );
                self.dungeon_line(id, DungeonLine::NoResetItem);
                return;
            }
            DungeonRpc::CountedEntry
            | DungeonRpc::Remaining { .. }
            | DungeonRpc::Register { .. }
            | DungeonRpc::Pool { .. }
            | DungeonRpc::Reset => {}
        }
        // Of its party the desk asks the same ([`facts_of`]).
        let gate = match &rpc {
            DungeonRpc::Register {
                kind: EDungeonType::Solo,
                ..
            } => Some(Forbidden::SoloDungeon),
            DungeonRpc::Register { .. } | DungeonRpc::Pool { .. } => Some(Forbidden::GroupDungeon),
            _ => None,
        };
        if gate.is_some_and(|gate| self.is_refused(id, gate)) {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let request = match rpc {
            DungeonRpc::Remaining { zone } => DungeonRequest::Remaining {
                by,
                account: placed.player.account,
                has_premium: placed.player.premiums.active().is_some(),
                zone,
            },
            DungeonRpc::Register {
                zone,
                kind,
                difficulty,
            } => DungeonRequest::Enter {
                by,
                zone,
                kind,
                difficulty,
            },
            DungeonRpc::Pool { zone, difficulty } => DungeonRequest::Pool {
                by,
                zone,
                difficulty,
            },
            DungeonRpc::Reset => DungeonRequest::Reset { by },
            DungeonRpc::CountedEntry | DungeonRpc::UseObject(_) | DungeonRpc::ResetByItem => return,
        };
        if !self.tell_desk(request) {
            self.dungeon_line(id, DungeonLine::Failed);
        }
    }

    /// Sends `request` without waiting; `false` = there is no desk, or its queue is full.
    fn tell_desk(&self, request: DungeonRequest) -> bool {
        let Some(desk) = &self.dungeons.desk else {
            tracing::debug!(?request, "no dungeon desk: request dropped");
            return false;
        };
        match desk.try_send(request) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(%error, "dungeon desk not reached");
                false
            }
        }
    }

    /// A world object used (`ServerRecvObjeTrigger`): a device of Dragon's Lair when the room has one of that actor, the
    /// lever of a castle gate when the actor is a gate's placed door (P11-100), else refused.
    fn use_object(&mut self, id: PlayerId, character: CharacterId, net_guid: u64) {
        let is_device = self
            .dungeons
            .run
            .as_ref()
            .and_then(|room| room.lair.as_ref())
            .is_some_and(|lair| lair.device_of(net_guid).is_some());
        if is_device {
            self.use_lair_device(id, character, net_guid);
        } else if let Some(gate) = self.castle_gate_of(net_guid) {
            // The holder's lever of a castle gate (P11-100, `instance/event/castle_lever.rs`).
            self.press_castle_lever(id, character, gate);
        } else {
            self.refuse_object(id, character, net_guid);
        }
    }

    /// A gate or the elevator of Dragon's Lair (K416): checked, then one key is taken from the user's bag (a Consume,
    /// carried out here), then the gate brings its section or the elevator moves its user. A refusal takes nothing.
    fn use_lair_device(&mut self, id: PlayerId, character: CharacterId, net_guid: u64) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let Some(devices) = self
            .dungeons
            .run
            .as_ref()
            .and_then(|room| room.lair.as_ref())
        else {
            return;
        };
        let key = devices
            .device_of(net_guid)
            .map(|device| device.device.key());
        let user = ObjectUser {
            position: player.unit.position,
            level: u32::try_from(player.level).unwrap_or(0),
            gear_score: u32::try_from(player.derived.gear.gear_score).unwrap_or(0),
            holds_item: key.is_some_and(|key| {
                player
                    .inventory
                    .entries(Container::Inventory)
                    .any(|entry| entry.item.item == key && !player.inventory.is_locked(entry.at))
            }),
        };
        let checked = if player.is_dead() || placed.is_leaving() || placed.transfer.is_some() {
            Err(lair::LairRefusal::NoSuchDevice)
        } else {
            devices.check(net_guid, &user)
        };
        let lair_use = match checked {
            Ok(lair_use) => lair_use,
            Err(refusal) => {
                tracing::info!(
                    character_id = character.0,
                    net_guid,
                    %refusal,
                    "use of a Dragon's Lair device refused"
                );
                self.object_error(id, refusal.code());
                return;
            }
        };
        let LairUse { key, outcome } = lair_use;
        let planned = self.plan_for(
            id,
            TxnAction::UseOf {
                item: key,
                count: 1,
            },
        );
        let Some(Ok(txn)) = planned else {
            self.object_error(id, Some(EObjectErrorMessageType::RequiredUseItemNotFound));
            return;
        };
        if !self.start_noticed_txn(id, txn, TxnNotice::Changed) {
            return;
        }
        tracing::info!(
            character_id = character.0,
            net_guid,
            key_item_id = key.0,
            ?outcome,
            "a Dragon's Lair device was used"
        );
        match outcome {
            LairOutcome::OpenStage(stage) => self.open_lair_stage(stage),
            LairOutcome::Move(to) => {
                // The user alone (`guessed`, unwired: no elevator has a destination). RE 134783bb1: the official
                // elevator is the `Asansor` platform that carries every rider, not a teleport (P11-109).
                let placement = Placement {
                    position: to,
                    yaw_deg: None,
                };
                let now = self.tick_at;
                for effect in
                    teleport_within_zone(UnitRef::Player(id), placement, TeleportKind::Gate, now)
                {
                    self.apply_effect(effect);
                }
            }
        }
    }

    /// A gate brought the section `stage` (K416, A6): its switched-off slots come now, each once.
    fn open_lair_stage(&mut self, stage: u8) {
        let now = self.tick_at;
        let Some(room) = self.dungeons.run.as_mut() else {
            return;
        };
        if !room.lair.as_mut().is_some_and(|lair| lair.open(stage)) {
            return;
        }
        let points: Vec<SpawnPointId> = room
            .run
            .held_slots()
            .filter(|point| lair::stage_of(&point.slot_object_name) == Some(stage))
            .cloned()
            .collect();
        let forced: Vec<SpawnPointId> = points
            .into_iter()
            .filter(|point| room.run.force_held(point))
            .collect();
        let start = room.start.clone();
        for point in forced {
            let bodies = self.call_held_slot(&start, &point, now);
            if let Some(room) = self.dungeons.run.as_mut() {
                room.run.forced_came(point, bodies);
            }
        }
    }

    /// `Client_ObjectEventLogMessage` with `code`; without one nothing is shown.
    pub(in crate::instance) fn object_error(
        &mut self,
        id: PlayerId,
        code: Option<EObjectErrorMessageType>,
    ) {
        let Some(code) = code else {
            return;
        };
        let call = CraftCall::Gathering(social::ClientObjectEventLogMessageParams {
            err_type: Some(code),
        });
        self.queue_item_call(id, ItemCall::Craft(Box::new(call)));
    }

    /// No level that is open has an object of this kind ([`crate::event::dungeon::objects`]).
    fn refuse_object(&mut self, id: PlayerId, character: CharacterId, net_guid: u64) {
        tracing::info!(
            character_id = character.0,
            net_guid,
            "use of a world object refused: this level has none the server knows"
        );
        let call = CraftCall::Gathering(social::ClientObjectEventLogMessageParams {
            err_type: Some(EObjectErrorMessageType::ObjectHasBeenDestoreyed),
        });
        self.queue_item_call(id, ItemCall::Craft(Box::new(call)));
    }

    fn dungeon_line(&mut self, id: PlayerId, line: DungeonLine) {
        let Some(me) = self.players.get(id).map(|p| p.player.character) else {
            return;
        };
        let (text, is_good) = line.text(me);
        self.service_line(id, &text, is_good);
    }

    /// The end of the apply phase: what the desk sent, the keys under way, and the run.
    pub(super) fn serve_dungeons(&mut self, now: Instant) {
        for input in std::mem::take(&mut self.dungeons.inbox) {
            match input {
                DungeonInput::Connect(desk) => self.dungeons.desk = Some(desk),
                DungeonInput::Start(start) => self.start_dungeon(start, now),
                DungeonInput::Ask(question) => {
                    let id = self.player_id(question.character);
                    if let Some((id, placed)) = id.and_then(|id| Some((id, self.players.get(id)?)))
                    {
                        let facts = facts_of(
                            placed,
                            question.key,
                            self.duels.is_busy(id),
                            self.wall_time(),
                        );
                        // The desk may have given up.
                        let _ = question.reply.send(facts);
                    }
                }
                DungeonInput::PayKey(payment) => self.pay_key(payment),
                DungeonInput::Tell { character, notice } => self.tell_of_dungeon(character, notice),
            }
        }
        if !self.dungeons.paying.is_empty() {
            self.settle_keys();
        }
        if self.dungeons.run.is_some() {
            self.serve_run(now);
        }
    }

    fn tell_of_dungeon(&mut self, character: CharacterId, notice: DungeonNotice) {
        let Some(id) = self.player_id(character) else {
            return;
        };
        let is_in_pool = match notice {
            DungeonNotice::Pool { .. } | DungeonNotice::Line(DungeonLine::PoolJoined) => Some(true),
            DungeonNotice::Called | DungeonNotice::Line(DungeonLine::PoolLeft) => Some(false),
            DungeonNotice::Remaining(_) | DungeonNotice::Line(_) => None,
        };
        if let (Some(is_in_pool), Some(placed)) = (is_in_pool, self.players.get_mut(id)) {
            placed.is_in_pool = is_in_pool;
        }
        let call = match notice {
            DungeonNotice::Called => return,
            DungeonNotice::Line(line) => {
                self.dungeon_line(id, line);
                return;
            }
            DungeonNotice::Remaining(answer) => DungeonCall::remaining(answer),
            DungeonNotice::Pool {
                current,
                maximum,
                difficulty,
            } => DungeonCall::pool(current, maximum, difficulty),
        };
        self.queue_item_call(id, ItemCall::Dungeon(Box::new(call)));
    }

    // ------------------------------------------------------------------ the key

    /// Starts the transaction that takes a key and writes the room record.
    fn pay_key(&mut self, payment: KeyPayment) {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let planned = self.player_id(payment.character).and_then(|id| {
            let placed = self.players.get(id)?;
            // The checks of the desk are a moment old.
            let is_ready = !placed.player.is_dead()
                && !placed.player.is_busy()
                && !placed.is_leaving()
                && placed.transfer.is_none()
                && placed.player.room.is_none();
            let txn = is_ready
                .then(|| plan_key(&placed.player, &payment, &content, cap))
                .flatten()?;
            Some((id, txn))
        });
        let started =
            planned.is_some_and(|(id, txn)| self.start_noticed_txn(id, txn, TxnNotice::Changed));
        if !started {
            let _ = payment.reply.send(false);
            return;
        }
        self.dungeons.paying.push(PayingKey {
            character: payment.character,
            room: payment.entry.run,
            reply: payment.reply,
        });
    }

    /// What became of the keys under way. The reply of a player that is gone is dropped: the desk then
    /// releases the entry, which finds a record or none.
    fn settle_keys(&mut self) {
        for key in std::mem::take(&mut self.dungeons.paying) {
            let Some(id) = self.player_id(key.character) else {
                continue;
            };
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            if is_under_way(placed, key.room) {
                self.dungeons.paying.push(key);
                continue;
            }
            let is_paid = placed.player.rewards.take_entered(key.room);
            let _ = key.reply.send(is_paid);
        }
    }

    // ------------------------------------------------------------------ the run

    /// The room begins: the monsters of its difficulty, all at once.
    fn start_dungeon(&mut self, start: DungeonStart, now: Instant) {
        if self.dungeons.run.is_some() {
            tracing::error!(room = ?start.room, "a dungeon was started twice in one room: ignored");
            return;
        }
        let content = Arc::clone(&self.session.content);
        let mut slots = Vec::new();
        let mut held: Vec<SpawnPointId> = Vec::new();
        let mut has_final_boss = false;
        for monster in content
            .dungeons
            .monsters(&start.level_path, start.difficulty)
        {
            if !content.npc_stats.is_combat_ready(monster.npc) {
                // It could not be spawned, so it must not be waited for.
                tracing::warn!(
                    point = %monster.point,
                    npc_id = monster.npc.0,
                    is_final_boss = monster.is_final_boss,
                    "dungeon monster without combat values: left out"
                );
                continue;
            }
            if monster.is_final_boss {
                has_final_boss = true;
                continue;
            }
            if monster.is_held {
                // The room brings it later (RE P9-015).
                if !held.contains(&monster.point) {
                    held.push(monster.point.clone());
                }
                continue;
            }
            let bodies = self.spawns.bring_dungeon_slot(monster, &mut self.rng, now);
            slots.push(StartedSlot {
                id: monster.point.clone(),
                bodies,
                source: monster.source.clone(),
            });
        }
        let percents = content
            .dungeons
            .dungeon(start.room.zone)
            .and_then(|dungeon| dungeon.difficulty(start.difficulty))
            .map_or((NORMAL_PERCENT, NORMAL_PERCENT), |difficulty| {
                (difficulty.exp_percent, difficulty.gold_percent)
            });
        let run = DungeonRun::new(slots, has_final_boss, percents.0, percents.1).with_held(held);
        tracing::info!(
            zone_id = start.room.zone.0,
            room_id = start.room.room,
            difficulty = start.difficulty,
            monsters = run.points_left(),
            has_final_boss,
            exp_percent = run.exp_percent,
            gold_percent = run.gold_percent,
            "dungeon started"
        );
        if run.points_left() == 0 && !has_final_boss {
            tracing::error!(
                zone_id = start.room.zone.0,
                level_path = start.level_path,
                difficulty = start.difficulty,
                "a dungeon without a monster: it ends with its time"
            );
        }
        let waves = content
            .dungeons
            .waves(&start.level_path)
            .map(|spawner| Waves::new(spawner.times, spawner.of(start.difficulty).count()));
        // Only a level with waves, Kaleb's, has a text for the window.
        let is_group = waves.is_some() && start.roster.len() > 1;
        // Its devices' actors are not known (open, `lair`): the room has none yet.
        let devices = (start.room.zone == lair::ZONE).then(LairRoom::default);
        let mut room = RoomOfDungeon {
            start,
            run,
            waves,
            loading: is_group.then(Loading::default),
            told: BTreeSet::new(),
            report_at: None,
            lair: devices,
        };
        let opened = room.run.opens();
        let start = room.start.clone();
        self.dungeons.run = Some(room);
        self.follow_run(&start, opened, now);
    }

    /// What a step of the run calls: the next held slot (each once, RE P9-015), the final boss, the end.
    fn follow_run(&mut self, start: &DungeonStart, mut step: Killed, now: Instant) {
        loop {
            if step.is_finished
                && let Some(room) = self.dungeons.run.as_mut()
            {
                room.report_at = Some(now);
            }
            if step.calls_boss {
                self.call_final_boss(start, now);
            }
            let Some(point) = step.calls_held.take() else {
                return;
            };
            let bodies = self.call_held_slot(start, &point, now);
            let Some(room) = self.dungeons.run.as_mut() else {
                return;
            };
            step = room.run.held_came(point, bodies);
        }
    }

    /// The switched-off slot `point` that the room brings itself (`ForceSpawn`, RE P9-015).
    fn call_held_slot(&mut self, start: &DungeonStart, point: &SpawnPointId, now: Instant) -> u32 {
        let content = Arc::clone(&self.session.content);
        let mut bodies: u32 = 0;
        for monster in content
            .dungeons
            .monsters(&start.level_path, start.difficulty)
            .filter(|m| m.is_held && m.point == *point && content.npc_stats.is_combat_ready(m.npc))
        {
            bodies =
                bodies.saturating_add(self.spawns.bring_dungeon_slot(monster, &mut self.rng, now));
        }
        tracing::info!(
            room_id = start.room.room,
            slot = %point,
            bodies,
            "a held boss slot of the dungeon appears"
        );
        bodies
    }

    fn call_final_boss(&mut self, start: &DungeonStart, now: Instant) {
        let content = Arc::clone(&self.session.content);
        let mut bodies: u32 = 0;
        for monster in content
            .dungeons
            .monsters(&start.level_path, start.difficulty)
            .filter(|m| m.is_final_boss && content.npc_stats.is_combat_ready(m.npc))
        {
            bodies =
                bodies.saturating_add(self.spawns.bring_dungeon_slot(monster, &mut self.rng, now));
        }
        tracing::info!(
            room_id = start.room.room,
            bodies,
            "final boss of the dungeon appears"
        );
    }

    /// Apply phase, once per body life: a monster of the instance died ([`crate::effect::Effect::KillCredit`]).
    pub(super) fn dungeon_kill(&mut self, npc: NpcKey) {
        if self.dungeons.run.is_none() {
            return;
        }
        if let Some(point) = self.spawns.point_of_body(npc).cloned() {
            self.dungeon_body_gone(&point);
        }
    }

    /// Apply phase: a body of the slot `point` died, or could not be created at all. The run goes on without
    /// it either way: a body that never came must not keep the final boss away.
    pub(super) fn dungeon_body_gone(&mut self, point: &SpawnPointId) {
        let now = self.tick_at;
        let content = Arc::clone(&self.session.content);
        let Some(room) = self.dungeons.run.as_mut() else {
            return;
        };
        let is_final_boss = content
            .dungeons
            .monsters(&room.start.level_path, room.start.difficulty)
            .any(|monster| monster.is_final_boss && monster.point == *point);
        let killed = room.run.killed(point, is_final_boss);
        if killed == Killed::default() {
            return;
        }
        let start = room.start.clone();
        if let Some(source) = &killed.source {
            self.tell_room(&DungeonCall::source_defeated(source));
        }
        if killed.poison_ends {
            self.tell_room(&DungeonCall::poison(false));
        }
        self.follow_run(&start, killed, now);
    }

    /// Whether a dungeon's run goes on in this instance (K354 (2): a death here loses no experience).
    pub(super) fn in_dungeon_run(&self) -> bool {
        self.dungeons.run.is_some()
    }

    /// The experience and the gold of a kill here, percent of the normal amounts.
    pub(super) fn dungeon_percents(&self) -> (u32, u32) {
        self.dungeons
            .run
            .as_ref()
            .map_or((NORMAL_PERCENT, NORMAL_PERCENT), |room| {
                (room.run.exp_percent, room.run.gold_percent)
            })
    }

    fn tell_room(&mut self, call: &DungeonCall) {
        let ids: Vec<PlayerId> = self.players.keys().collect();
        for id in ids {
            self.queue_item_call(id, ItemCall::Dungeon(Box::new(call.clone())));
        }
    }

    /// The window that waits for the group: shown again whenever somebody arrives, closed when all are there or its time
    /// is over.
    fn serve_loading(&mut self, now: Instant) {
        let Some(room) = self.dungeons.run.as_mut() else {
            return;
        };
        let Some(loading) = room.loading.as_mut() else {
            return;
        };
        let present: BTreeSet<CharacterId> = self
            .players
            .values()
            .filter(|placed| placed.player.room.is_some() && can_be_told(placed))
            .map(|placed| placed.player.character)
            .collect();
        if present.is_empty() {
            return;
        }
        let until = *loading
            .until
            .get_or_insert_with(|| crate::deadline::lock_until(now, LOADING_TIME));
        let roster = &room.start.roster;
        let is_complete = roster.iter().all(|m| present.contains(&m.character));
        let call = if is_complete || until <= now {
            let was_shown = !loading.present.is_empty();
            room.loading = None;
            was_shown.then_some(DungeonCall::Loaded)
        } else if loading.present == present {
            None
        } else {
            let difficulty = EDungeonDifficulty::try_from(room.start.difficulty)
                .unwrap_or(EDungeonDifficulty::Normal);
            let level = room.start.level_path.rsplit('/').next().unwrap_or_default();
            let call = DungeonCall::loading(roster, &present, difficulty, level);
            loading.present = present;
            Some(call)
        };
        if let Some(call) = call {
            self.tell_room(&call);
        }
    }

    /// Brings the waves that are due.
    fn serve_waves(&mut self, now: Instant) {
        let content = Arc::clone(&self.session.content);
        let Some(room) = self.dungeons.run.as_mut() else {
            return;
        };
        let (Some(waves), Some(spawner)) = (
            room.waves.as_mut(),
            content.dungeons.waves(&room.start.level_path),
        ) else {
            return;
        };
        if waves.is_over() {
            return;
        }
        if waves.is_waiting() {
            let center = spawner
                .waves
                .first()
                .map(|wave| (wave.placement, wave.radius_cm));
            let is_entered = center.is_some_and(|(placement, radius)| {
                self.players.values().any(|placed| {
                    let player = &placed.player;
                    player.room.is_some()
                        && !player.is_dead()
                        && player.unit.position.distance(placement.location_cm) <= radius
                })
            });
            if !is_entered {
                return;
            }
            waves.start(now);
        }
        let step = waves.poll(now);
        for index in step.waves {
            let Some(wave) = spawner.of(room.start.difficulty).nth(index) else {
                continue;
            };
            if !content.npc_stats.is_combat_ready(wave.npc) {
                tracing::warn!(
                    npc_id = wave.npc.0,
                    index,
                    "wave without combat values: it is left out"
                );
                continue;
            }
            // A slot brings its bodies once: each wave is a slot of its own.
            let mut wave = wave.clone();
            wave.point.slot_object_name = format!("{}#{index}", wave.point.slot_object_name);
            let bodies = self.spawns.bring_dungeon_slot(&wave, &mut self.rng, now);
            tracing::info!(
                room_id = room.start.room.room,
                index,
                bodies,
                "wave of the dungeon"
            );
        }
        if step.opens_door {
            // Which actor the door is, is not known, so no client is told (`re-questions-blueprint.md`, K5).
            tracing::info!(
                room_id = room.start.room.room,
                "the time of the dungeon's door has come"
            );
        }
    }

    /// Tells who is new of the poison, and the desk of the end.
    fn serve_run(&mut self, now: Instant) {
        self.serve_loading(now);
        self.serve_waves(now);
        let Some(room) = self.dungeons.run.as_mut() else {
            return;
        };
        let mut new = Vec::new();
        if room.run.is_poisoned() {
            for (id, placed) in &self.players {
                let is_new = placed.player.room.is_some() && can_be_told(placed);
                // Who comes back after a lost connection is a new client: it left the list below.
                if is_new && room.told.insert(placed.player.character) {
                    new.push(id);
                }
            }
        }
        let players = &self.players;
        room.told.retain(|character| {
            players
                .values()
                .any(|placed| placed.player.character == *character)
        });
        let report = room
            .report_at
            .filter(|at| *at <= now)
            .map(|_| room.start.room);
        if report.is_some() {
            room.report_at = None;
        }
        for id in new {
            for call in [DungeonCall::poison(true), DungeonCall::Light] {
                self.queue_item_call(id, ItemCall::Dungeon(Box::new(call)));
            }
        }
        if let Some(room) = report {
            self.report_finished(room, now);
        }
    }

    fn report_finished(&mut self, room: RoomKey, now: Instant) {
        tracing::info!(room_id = room.room, "dungeon finished");
        if !self.tell_desk(DungeonRequest::Finished { room })
            && let Some(held) = self.dungeons.run.as_mut()
        {
            held.report_at = Some(crate::deadline::lock_until(now, REPORT_RETRY));
        }
    }
}

const NORMAL_PERCENT: u32 = 100;

/// `amount`, which is not negative, at `percent` of the normal amount, rounded down.
pub(super) fn at_percent(amount: i64, percent: u32) -> i64 {
    // Two steps without an overflow: the whole hundreds first.
    let percent = i64::from(percent);
    let hundred = i64::from(NORMAL_PERCENT);
    let whole = amount.div_euclid(hundred).saturating_mul(percent);
    let rest = amount.rem_euclid(hundred).saturating_mul(percent) / hundred;
    whole.saturating_add(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hell_gives_160_percent_exp() {
        for (amount, percent, expected) in [
            (1_000, 160, 1_600),
            (999, 160, 1_598),
            (1, 160, 1),
            (0, 160, 0),
            (12_345, 100, 12_345),
            (150, 50, 75),
            (i64::MAX, 160, i64::MAX),
        ] {
            assert_eq!(at_percent(amount, percent), expected, "{amount} {percent}");
        }
    }
}
