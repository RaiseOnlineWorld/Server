//! The instance's constructor, accessors, zone setup and player roster (`impl Instance` outside the
//! tick phases).

use super::actor_id::ActorIdAllocator;
use super::input::{InstanceInput, LeaveReason};
use super::metrics::InstanceMetrics;
use super::session_slot::SessionSlots;
use super::{
    Closing, Departure, Instance, InstanceDef, InstanceDeps, InstanceError, InstanceId,
    InstancePlayer,
};
use crate::movement::{MovementConfig, PercentModifier, SpeedCheckConfig};
use crate::nav::NavValidator;
use crate::npc::{NpcArena, SpawnManager};
use crate::player::remote_tcp::TcpObservers;
use crate::player::{Player, PlayerActorIds};
use crate::unit::{AsUnit, PlayerId, Unit, UnitRef};
use crate::violation::{ViolationCounters, ViolationRecorder};
use crate::world::AdmissionId;
use crate::zone::level_actors::PlacedForm;
use crate::zone::remote_actors::UdpChannels;
use crate::zone::udp_join::{UdpSession, actor_guids};
use crate::zone::world_actors::{ZoneNet, ZoneSetup, ZoneSetupError};
use ro_protocol::TcpMessage;
use ro_util::CharacterId;
use slotmap::SlotMap;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self};

impl Instance {
    /// Builds an instance that reads `inbound`. Registers its metrics with the current recorder.
    pub fn new(
        id: InstanceId,
        def: InstanceDef,
        deps: InstanceDeps,
        inbound: mpsc::Receiver<InstanceInput>,
    ) -> Self {
        let metrics = InstanceMetrics::register(id);
        metrics.set_players(0);
        let started = deps.clock.now();
        let transfers = &deps.session.transfers;
        let wheel =
            super::quest_wheel::Wheel::new(&deps.session.content, |zone| transfers.serves(zone));
        Self {
            id,
            def,
            budget: deps.config.tick_budget(),
            clock: deps.clock,
            nav: deps.nav,
            rng: deps.rng,
            systems: deps.systems,
            inputs: Vec::with_capacity(inbound.max_capacity()),
            gm_forward: None,
            jail: super::jail::JailState::default(),
            gm_audit: None,
            gm_audit_waiting: std::collections::VecDeque::new(),
            gm_notices: None,
            announce_rare_drops: false,
            upgrade_captcha_every: crate::upgrade::tally::DEFAULT_EVERY,
            gathering_captcha_every: crate::captcha::GATHERED_FOR_CAPTCHA,
            random_captcha_every: None,
            macro_captchas_off: false,
            inbound,
            effects: Vec::new(),
            pending_casts: Vec::new(),
            pending_monster_casts: Vec::new(),
            pending_volleys: Vec::new(),
            pending_executions: Vec::new(),
            expiry_sweep_at: None,
            cast_timeout_log: super::cast_landing::TimeoutLog::default(),
            sat_down: Vec::new(),
            anglers: Vec::new(),
            gathering: super::gathering::GatheringState::default(),
            players: SlotMap::with_key(),
            serials: crate::item::registry::SerialRegistry::default(),
            by_character: HashMap::new(),
            stopping: false,
            metrics,
            awake_faults: std::collections::BTreeSet::new(),
            violations: ViolationRecorder::new(ViolationCounters::register()),
            policy: super::policy::Policy::default(),
            session: deps.session,
            content_source: None,
            replaced_content: None,
            actor_ids: ActorIdAllocator::new(deps.config.player_actor_ids.ids()),
            player_actor_ids: deps.config.player_actor_ids,
            session_slots: SessionSlots::default(),
            started,
            departures: Vec::new(),
            closing: Vec::new(),
            joining: Vec::new(),
            carried: None,
            tick_hz: deps.config.tick_hz.get(),
            zone: None,
            persist: deps.persist,
            save_interval: deps.save_interval,
            unsent_final_saves: VecDeque::new(),
            interest: None,
            // The UDP actor channels and the TCP side of interest management (Phase 2 Tasks 19
            // and 20).
            appear_sinks: vec![
                Box::new(UdpChannels),
                Box::new(TcpObservers),
                Box::new(super::buffs::BuffObservers),
            ],
            percent_modifiers: Vec::new(),
            ticks: 0,
            item_deps: deps.items,
            next_txn_id: 0,
            shop_purchases: Vec::new(),
            recovery_claims: Vec::new(),
            dungeons: super::dungeon::DungeonSide::default(),
            spins: super::spin::Spins::default(),
            npcs: NpcArena::default(),
            spawns: SpawnManager::empty(),
            tick_at: started,
            loot: super::loot::LootState::default(),
            pets: crate::pet::Pets::default(),
            skill_actors: crate::magic::type18::SkillActors::default(),
            trades: super::trade::Trades::default(),
            probe: None,
            parties: super::party::Parties::default(),
            quest_scripts: super::quest_scripts::ScriptHost::default(),
            quest_settings: crate::quest::rules::QuestSettings::default(),
            duels: crate::duel::DuelBook::default(),
            events: super::event::Events::default(),
            sevenfold_slots: crate::event::sevenfold::slot::SlotWatch::default(),
            bonuses: crate::event::bonus::BonusUpdate::default(),
            stalls: super::stall::Stalls::default(),
            wheel,
            killed_scripts: super::quest_kill::KilledScripts::default(),
            quest_times_at: None,
            market: super::market_desk::MarketDesks::default(),
            moderation: super::punished::Moderation::default(),
            leaves_in_tick: super::tick::LeavesInTick::default(),
            steering: crate::nav::steer::Steering::default(),
            quest_history: None,
        }
        .with_world_drop_limits()
    }

    /// The instance id.
    pub fn id(&self) -> InstanceId {
        self.id
    }

    /// What this instance is a copy of.
    pub fn def(&self) -> &InstanceDef {
        &self.def
    }

    /// The tick period and time budget.
    pub fn tick_budget(&self) -> Duration {
        self.budget
    }

    /// Position validation for systems.
    pub fn nav(&self) -> &dyn NavValidator {
        self.nav.as_ref()
    }

    /// The static content of the instance's sessions.
    pub fn content(&self) -> &ro_content::Content {
        &self.session.content
    }

    /// Where a gate into another zone asks World for the transfer (Phase 2 Task 27).
    pub(crate) fn transfers(&self) -> &dyn crate::world::TransferPort {
        self.session.transfers.as_ref()
    }

    /// The tolerance of the speed check of client moves (K91 (6)).
    pub fn speed_check(&self) -> &SpeedCheckConfig {
        &self.session.speed_check
    }

    /// The movement rules: history, policies, correction rate (Task 22).
    pub fn movement(&self) -> &MovementConfig {
        &self.session.movement
    }

    /// The inputs taken in the current tick, in arrival order (a join the apply phase took is no
    /// longer among them).
    pub fn inputs(&self) -> impl Iterator<Item = &InstanceInput> {
        self.inputs.iter().flatten()
    }

    /// Whether the instance has taken a shutdown. Its task ends once [`Instance::is_finished`]
    /// holds (no refused final save is waiting).
    pub fn is_stopped(&self) -> bool {
        self.stopping
    }

    /// Whether the instance task may end: it has taken a shutdown, every final save is in the
    /// persistence queue (a refused one keeps the instance ticking until the queue takes it or the
    /// writer stops, Task 29), and no player's leave still waits for a pending exchange (Phase 3
    /// Task 15: at most `pending_deadline`).
    pub fn is_finished(&self) -> bool {
        self.stopping
            && self.unsent_final_saves.is_empty()
            && !self.players.values().any(InstancePlayer::is_leaving)
    }

    /// Final saves the persistence queue refused and the instance still holds.
    pub fn unsent_final_saves(&self) -> usize {
        self.unsent_final_saves.len()
    }

    /// Counts a zone TCP message of a replaced connection that compute dropped (G-P2-23). A metric,
    /// not game state, so compute may record it.
    pub(crate) fn record_stale_tcp_frame(&self) {
        self.metrics.record_stale_tcp_frame();
    }

    /// Number of players in the instance.
    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// The players with their arena keys.
    pub fn players(&self) -> impl Iterator<Item = (PlayerId, &InstancePlayer)> {
        self.players.iter()
    }

    /// A player by its arena key.
    pub fn player(&self, id: PlayerId) -> Option<&InstancePlayer> {
        self.players.get(id)
    }

    /// The arena key of a character's player, if it is here.
    pub fn player_id(&self, character: CharacterId) -> Option<PlayerId> {
        self.by_character.get(&character).copied()
    }

    /// The unit behind a reference, if it still exists (spec 9.1). A placed level actor has no
    /// unit core yet.
    pub fn unit(&self, unit: UnitRef) -> Option<&Unit> {
        match unit {
            UnitRef::Player(id) => self.players.get(id).map(AsUnit::unit),
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                None
            }
            UnitRef::Npc(key) => self.npcs.get(key).map(AsUnit::unit),
        }
    }

    /// Mutable unit access; only the apply phase calls it (R-ARCH-2).
    pub(super) fn unit_mut(&mut self, unit: UnitRef) -> Option<&mut Unit> {
        match unit {
            UnitRef::Player(id) => self.players.get_mut(id).map(AsUnit::unit_mut),
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                None
            }
            UnitRef::Npc(key) => self.npcs.get_mut(key).map(AsUnit::unit_mut),
        }
    }

    /// Sets up the world's replication (NetGUID cache, game state, WorldSettings, the level's
    /// placed actors) between ticks, before the instance serves UDP clients. Without it an
    /// attached UDP connection is closed.
    ///
    /// # Errors
    /// [`ZoneSetupError`] when the setup's classes or paths are not usable, or the level's NPC
    /// actor ids do not fit their range or overlap the players' range.
    pub fn set_zone(&mut self, setup: ZoneSetup) -> Result<(), ZoneSetupError> {
        let now = self.clock.now();
        let zone = ZoneNet::new(setup, now, self.tick_hz, self.player_actor_ids)?;
        self.put_zone(zone);
        Ok(())
    }

    /// [`Instance::set_zone`] with the form of the level's NPCs given
    /// ([`ZoneNet::with_npc_form`]; test support).
    ///
    /// # Errors
    /// As [`Instance::set_zone`].
    pub fn set_zone_with_npc_form(
        &mut self,
        setup: ZoneSetup,
        npcs_spawned: bool,
    ) -> Result<(), ZoneSetupError> {
        let now = self.clock.now();
        let players = self.player_actor_ids;
        let zone = ZoneNet::with_npc_form(setup, now, self.tick_hz, players, npcs_spawned)?;
        self.put_zone(zone);
        Ok(())
    }

    /// [`Instance::set_zone`] with the form of the level's NPCs and gathering nodes given
    /// ([`ZoneNet::with_placed_form`]; test support).
    ///
    /// # Errors
    /// As [`Instance::set_zone`].
    pub fn set_zone_with_placed_form(
        &mut self,
        setup: ZoneSetup,
        form: PlacedForm,
    ) -> Result<(), ZoneSetupError> {
        let now = self.clock.now();
        let players = self.player_actor_ids;
        let zone = ZoneNet::with_placed_form(setup, now, self.tick_hz, players, form)?;
        self.put_zone(zone);
        Ok(())
    }

    fn put_zone(&mut self, zone: ZoneNet) {
        // The sublevels the client reports on (Phase 5 Task 5c).
        let mut zone = zone;
        zone.sublevels = self
            .content()
            .level_rules
            .sublevels(&zone.level_path)
            .to_vec();
        self.unfile_level_actors();
        self.zone = Some(Box::new(zone));
        self.show_gathering_nodes();
        self.file_level_actors();
    }

    /// Where each thing a GM does in this instance is noted (Phase 8 Task 21).
    pub fn set_gm_audit(&mut self, tx: mpsc::Sender<crate::gm::GmAudit>) {
        self.gm_audit = Some(tx);
    }

    /// Sets where the GM panel's calls whose target is not in this instance go (Phase 2 Task 29,
    /// [`crate::gm::execute_call`]). Before the instance runs.
    pub fn set_gm_forward(&mut self, tx: mpsc::Sender<crate::gm::GmForward>) {
        self.gm_forward = Some(tx);
    }

    /// The quest scripts of this instance, in place of [`crate::quest::script::DataOnlyScripts`] (Phase 5
    /// Task 12b). Before the instance runs, or between two ticks.
    pub fn set_quest_scripts(&mut self, scripts: Box<dyn crate::quest::script::QuestScripts>) {
        self.quest_scripts.replace(scripts);
    }

    /// The server's quest scripts (Phase 5 Task 12b): those in use now, and every newer set at the start
    /// of a later tick. Before the instance runs.
    pub fn follow_quest_scripts(&mut self, scripts: crate::quest::script::FollowedScripts) {
        self.quest_scripts.follow(scripts);
    }

    /// Where this instance hands its GM notices for the clan-socket banner (the server wiring's
    /// task to the side services).
    pub fn set_gm_notices(&mut self, tx: mpsc::Sender<crate::gm::GmNotice>) {
        self.gm_notices = Some(tx);
    }

    /// The world's replication state, if set up.
    pub fn zone(&self) -> Option<&ZoneNet> {
        self.zone.as_deref()
    }

    /// The UDP session of a player, if it has one.
    pub fn udp_session(&self, id: PlayerId) -> Option<&UdpSession> {
        self.players
            .get(id)
            .and_then(|p| p.conn.as_ref())
            .and_then(|c| c.udp.as_deref())
    }

    /// Queues a zone TCP message for a player's connection (apply phase only; it leaves in the
    /// replicate phase). Nothing for a player without a connection.
    pub(crate) fn queue_tcp(&mut self, id: PlayerId, msg: TcpMessage) {
        if let Some(conn) = self.players.get_mut(id).and_then(|p| p.conn.as_mut()) {
            conn.outbox.push(msg);
        }
    }

    /// Takes back the last record queued for `id` since the outbox was last written that `matches`; `true`
    /// if there was one. Two records of one landing become one this way (s2c 0x25/0x03).
    pub(crate) fn unqueue_tcp(
        &mut self,
        id: PlayerId,
        matches: impl Fn(&TcpMessage) -> bool,
    ) -> bool {
        let Some(conn) = self.players.get_mut(id).and_then(|p| p.conn.as_mut()) else {
            return false;
        };
        match conn.outbox.iter().rposition(matches) {
            Some(at) => {
                conn.outbox.remove(at);
                true
            }
            None => false,
        }
    }

    /// The players that see `subject` now (interest management's observer index; none while it is
    /// off).
    pub(crate) fn observers_of(&self, subject: UnitRef) -> Vec<PlayerId> {
        self.observers()
            .map(|o| o.observers_of(subject).to_vec())
            .unwrap_or_default()
    }

    /// Adds a percent speed modifier that re-applies itself after every s2c 0x24
    /// ([`crate::movement::speed_push`]). The system that owns a `SpeedPercend` effect registers it
    /// before the instance runs (MAGIC_TYPE4 in Phase 3); Phase 2 registers none.
    pub fn register_percent_modifier(&mut self, modifier: Box<dyn PercentModifier>) {
        self.percent_modifiers.push(modifier);
    }

    /// Makes a player a ready viewer between ticks, as its joined UDP session does. Test support
    /// only: the zone TCP tests have no UDP session.
    #[doc(hidden)]
    pub fn set_view_ready(&mut self, id: PlayerId) {
        if let Some(placed) = self.players.get_mut(id) {
            placed.interest.ready = true;
        }
    }

    /// The UDP session of a player, to change: for the visibility sinks at the end of apply
    /// (Phase 2 Task 19). Apply phase only.
    pub(crate) fn udp_session_mut(&mut self, id: PlayerId) -> Option<&mut UdpSession> {
        self.players
            .get_mut(id)
            .and_then(|p| p.conn.as_mut())
            .and_then(|c| c.udp.as_deref_mut())
    }

    /// Gives a player added by test support ([`Instance::add_player`]) NetGUIDs for its actors in
    /// the instance's cache (controller, PlayerState, pawn, in the order a UDP session's join
    /// assigns them), so that other connections open its pawn as they open a joined player's. Test
    /// support only: a real player's actors are its UDP session's. `None` without a zone, for a
    /// player with a connection or when the cache refuses.
    #[doc(hidden)]
    pub fn assign_actor_ids(&mut self, id: PlayerId) -> Option<PlayerActorIds> {
        let zone = self.zone.as_deref_mut()?;
        let placed = self.players.get_mut(id)?;
        if placed.conn.is_some() {
            return None;
        }
        let controller = zone.cache.assign_dynamic().ok()?;
        let state = zone.cache.assign_dynamic().ok()?;
        let pawn = zone.cache.assign_dynamic().ok()?;
        let ids = PlayerActorIds {
            controller,
            pawn,
            state,
        };
        placed.test_actor_ids = Some(ids);
        Some(ids)
    }

    /// Takes back the actor NetGUIDs [`Instance::assign_actor_ids`] gave, as a player whose UDP
    /// session ended has no actors. Test support only.
    #[doc(hidden)]
    pub fn clear_actor_ids(&mut self, id: PlayerId) {
        if let Some(placed) = self.players.get_mut(id) {
            placed.test_actor_ids = None;
        }
    }

    /// Sets the health a placed level NPC replicates, between ticks. Test support only: the NPCs'
    /// state changes with combat (Phase 3). `false` for a name that is no NPC of the level.
    #[doc(hidden)]
    pub fn set_level_npc_health(&mut self, name: &str, health: i32) -> bool {
        self.zone
            .as_deref_mut()
            .is_some_and(|zone| zone.level_actors.set_npc_health(name, health))
    }

    /// Mutable access to a player entity between ticks, outside apply. Test support only (state a
    /// golden test takes from a capture); production changes state in the apply phase only.
    /// Puts player `id` in the state of a leave that waits for its exchanges (the tests of P9-408).
    #[doc(hidden)]
    pub fn hold_leaving(&mut self, id: PlayerId) {
        let since = self.tick_at;
        if let Some(placed) = self.players.get_mut(id) {
            placed.leaving = Some(super::items::Leaving {
                reason: LeaveReason::Disconnected,
                since,
            });
        }
    }

    /// Puts player `id` in the state of a zone transfer to `zone` that World has not answered yet (the tests
    /// of P9-408).
    #[doc(hidden)]
    pub fn hold_in_transfer(&mut self, id: PlayerId, zone: ro_util::ZoneId) {
        let requested_at = self.tick_at;
        if let Some(placed) = self.players.get_mut(id) {
            placed.transfer = Some(super::player_record::PendingTransfer {
                zone,
                kind: crate::world::TransferKind::Zone,
                arrival: None,
                requested_at,
                issued: None,
                cost: ro_util::Gold(0),
                is_gm_order: false,
            });
        }
    }

    /// Puts player `id` in the state of a zone transfer to `zone` that World issued now, arriving at `arrival`: it
    /// leaves once `TeleportUserSucces` had its time (the tests of review instance-1).
    #[doc(hidden)]
    pub fn hold_issued_transfer(
        &mut self,
        id: PlayerId,
        zone: ro_util::ZoneId,
        arrival: glam::Vec3,
    ) {
        let now = self.tick_at;
        if let Some(placed) = self.players.get_mut(id) {
            placed.transfer = Some(super::player_record::PendingTransfer {
                zone,
                kind: crate::world::TransferKind::Zone,
                arrival: Some(arrival),
                requested_at: now,
                issued: Some((crate::world::ChannelNo::FIRST, now)),
                cost: ro_util::Gold(0),
                is_gm_order: false,
            });
        }
    }

    #[doc(hidden)]
    pub fn player_mut(&mut self, id: PlayerId) -> Option<&mut Player> {
        self.players.get_mut(id).map(|p| &mut p.player)
    }

    /// Queues the periodic save of player `id` now, between ticks, carrying the uses it kept in
    /// memory (K173 (1), as the periodic save does), whether or not it has a connection. Test
    /// support only: a player added with [`Self::add_player`] has no connection, so the instance
    /// queues no save for it at all (the anti-dupe simulation saves its players with this).
    /// Whether the player is here.
    #[doc(hidden)]
    pub fn queue_save(&mut self, id: PlayerId) -> bool {
        let period = self.point_period();
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        let snapshot = placed.player.snapshot_after(Duration::ZERO, None);
        super::tick::queue_snapshot(&self.persist, placed, snapshot, period);
        true
    }

    /// Adds a player without a connection between ticks, outside apply. Test support only:
    /// production code must not call it; a zone login enters through
    /// [`InstanceInput::PlayerJoin`] and the apply phase. A player added here has no connection, so
    /// nothing is sent to it and its leave is reported to nobody. Its speed anchor is seeded at its
    /// position now (injected clock), as an entry's is (K94 P7).
    #[doc(hidden)]
    pub fn add_player(
        &mut self,
        player: Player,
        admission: AdmissionId,
    ) -> Result<PlayerId, InstanceError> {
        let now = self.clock.now();
        let movement = self.session.movement;
        self.insert_player(
            InstancePlayer::placed(player, admission, None, now, &movement),
            now,
        )
    }

    /// Inserts a player that enters at `now`. Apply phase (or test support) only.
    pub(super) fn insert_player(
        &mut self,
        player: InstancePlayer,
        now: Instant,
    ) -> Result<PlayerId, InstanceError> {
        let character = player.character();
        if self.by_character.contains_key(&character) {
            return Err(InstanceError::AlreadyPresent(character));
        }
        if !self.may_hold(character, &player.player.inventory) {
            return Err(InstanceError::ItemHeldByAnother(character));
        }
        let id = self.players.insert(player);
        if let Some(placed) = self.players.get(id) {
            self.serials.enter(id, &placed.player.inventory);
        }
        // The client's two streams of the new unit (Task 24), from the injected RNG.
        self.seed_streams(UnitRef::Player(id));
        // Its regeneration clock (Task 29): the first tick one interval after the entry.
        self.start_regen_clock(UnitRef::Player(id), now);
        self.by_character.insert(character, id);
        self.parties.entered(character);
        self.events.note_entry(character);
        self.metrics.set_players(self.players.len());
        self.file_player(id);
        // A notice of an open registration that came before the player (user 2026-12-31).
        self.tell_waiting_notices(id, character, now);
        Ok(id)
    }

    /// Removes a player if it is still here, frees its session slot, closes its connection unless
    /// the connection itself ended, and queues its leave report. Apply phase only.
    pub(super) fn remove_player(&mut self, id: PlayerId, reason: LeaveReason) {
        // A trade it is part of ends first, while the partner is told (Phase 4 Task 10).
        self.trade_left(id);
        // So does a duel, while its winner can be told (Phase 7 Task 19).
        self.duel_left(id);
        // Its pet goes with it (Phase 4 Task 13).
        self.pet_back(id);
        let Some(mut removed) = self.players.remove(id) else {
            return;
        };
        // A GM order parked with the pending channel change is answered: the player left before
        // World answered (Task 28 review N-2), not "the instance has ended".
        if let Some(reply) = removed.transfer_reply.take() {
            let _ = reply.send(crate::gm::GmReply::NotHere);
        }
        removed.save_alive_after_the_room(reason);
        let mut destination = removed.transfer.and_then(|t| t.destination());
        // K411 (12) and (13) (review instance-1): a player whose nation changed leaves the old nation's map and its
        // login session ends however it leaves before `NATION_CHANGE_SESSION_END`, a logout, a lost connection or a
        // zone change too. A newer login that replaced the stay keeps its own session.
        let ends_session = reason == LeaveReason::Kicked
            || (removed.nation_left.is_some() && reason != LeaveReason::Replaced);
        if let Some(left) = removed.nation_left {
            super::character_service::leave_old_nation_map(
                &self.session.content,
                &mut removed.player,
                left.from,
                &mut destination,
            );
        }
        self.serials.leave(id, &removed.player.inventory);
        // Its pick-ups still waiting for their answers are settled when the answers arrive.
        self.keep_pending_pick_ups(&mut removed);
        let character = removed.character();
        self.drop_shop_purchases(character);
        self.party_player_left(&removed.player, reason);
        self.drop_recovery_claims(character);
        self.events
            .note_leave(character, reason, removed.player.loyalty);
        self.left_the_war(character, removed.player.clan.as_ref().map(|tag| tag.id));
        self.left_five_clan(character, removed.player.clan.as_ref().map(|tag| tag.id));
        self.left_sevenfold(character);
        self.by_character.remove(&character);
        self.metrics.set_players(self.players.len());
        // It disappears for every observer in this tick (Task 14).
        self.unfile_player(id, &removed);
        tracing::info!(
            character_id = character.0,
            admission = removed.admission.get(),
            reason = reason.as_str(),
            "player left the instance"
        );
        let Some(mut conn) = removed.conn else {
            return;
        };
        if ends_session {
            // World ends the login session, and with it the side-service sockets (Phase 8 Task 19). Told
            // now, before the leave report (it waits for the final save) and before this tick's replicate
            // phase closes the zone links (`world::session_end`).
            conn.leave.kicked();
        }
        // An open captcha goes with the player to its next entry and is not noted as failed (G-P8-60).
        let owed = self.take_open_captcha(id).or(removed.captcha_owed);
        conn.leave.captcha_owed(owed);
        // The count of the gathering captcha goes on in the next stay (F 17072, review r2-client-input-2).
        conn.leave
            .gathered_counted(removed.gathering.gathered_since_captcha);
        if let Some(mut session) = conn.udp.take() {
            // A session the server ends on purpose tells the client why before the link closes, as the
            // official server does at a zone or channel change and a logout (P9-509); not to a client already
            // gone.
            if matches!(
                reason,
                LeaveReason::Logout
                    | LeaveReason::Transfer
                    | LeaveReason::Kicked
                    | LeaveReason::InstanceShutdown
            ) {
                // A GM's or the admin API's kick says why first (K393), in the close reason's flush.
                if let (LeaveReason::Kicked, Some(notice), Some(zone)) =
                    (reason, removed.kick_notice, self.zone.as_deref())
                {
                    session.say_kicked(notice, zone);
                }
                // A shutdown sends the client back to its main menu first (K403 (1), guessed).
                if let (LeaveReason::InstanceShutdown, Some(zone)) = (reason, self.zone.as_deref())
                {
                    session.say_shutting_down(zone);
                }
                session.say_close_reason(crate::zone::udp_join::CLOSE_REASON, self.tick_at);
            }
            // Every leave ends the UDP side: the endpoint forgets the link, the cache the actors.
            self.end_session(&session, true);
        }
        self.session_slots.release(conn.session_slot);
        // What was queued for the player in this tick still leaves, in the replicate phase.
        self.closing.push(Closing {
            character,
            tcp: conn.tcp,
            outbox: conn.outbox,
            // Logout, replacement, shutdown: the server ends the connection.
            close: reason != LeaveReason::Disconnected,
        });
        self.departures.push(Departure {
            player: removed.player,
            admission: removed.admission,
            reason,
            leave: conn.leave,
            joined_at: conn.joined_at,
            destination,
        });
    }

    /// Ends a UDP session: its actors leave the NetGUID cache and, when `close_link`, the endpoint
    /// forgets the link (not when the endpoint itself reported the link closed). Apply phase only.
    pub(super) fn end_session(&mut self, session: &UdpSession, close_link: bool) {
        if close_link {
            session.close_link();
        }
        if let Some(zone) = &mut self.zone {
            for guid in actor_guids(session) {
                let _removed = zone.cache.remove_dynamic(guid);
            }
        }
    }

    /// `APlayerState::StartTime` of an entry at `now`: whole seconds since the instance started
    /// (catalog 0x03/0x01 compact `start_time`: "server uptime seconds when this character logged
    /// in"; range 0..=i32::MAX). The origin, the instance start, is `guessed`
    /// (docs/phase-1/guessed-values.md): one instance is one UE world, whose time starts with it.
    pub(super) fn start_time_s(&self, now: Instant) -> u32 {
        let seconds = now.saturating_duration_since(self.started).as_secs();
        let max = i32::MAX.unsigned_abs();
        u32::try_from(seconds).map_or(max, |s| s.min(max))
    }

    /// The wall clock in whole Unix seconds: the clock of item and rune expiries and of the low-HP
    /// stamps.
    pub(super) fn unix_s(&self) -> i64 {
        const MS_PER_S: i64 = 1000;
        self.clock.unix_millis() / MS_PER_S
    }
}
