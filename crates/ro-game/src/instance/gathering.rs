//! Gathering in the instance (Phase 5 Task 15b, [`crate::gathering`]; apply phase): who works which node,
//! the clock of the turns, and what a turn gives.
//!
//! A turn is taken from the node before its item is planned, so two players that reach the last one in the
//! same tick cannot both have it. The item is an Exchange: until its answer the player's next turn waits,
//! and only a refusal gives the turn back (`Instance::turn_refused`). A player disconnected after an unknown
//! outcome gives nothing back, because the database may hold the item.

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use ro_content::Content;
use ro_content::gathering::GatheringNode;
use ro_protocol::enums::{ECaptchaType, EObjectErrorMessageType, MmoObjeStatus, PlayerResHpType};
use ro_protocol::ue::ObjectRef;
use ro_util::ItemSerial;

use super::Instance;
use super::ground::ground_near;
use crate::craft::{fishing, wire};
use crate::gathering::node::{NodeShow, Nodes};
use crate::gathering::place::Places;
use crate::gathering::rules::{self, AtNode, GatherStop, STRAY_CM, Work};
use crate::gathering::yields::{self, Yield};
use crate::gathering::{GatherNotice, Gathered};
use crate::item::request::{Exchange, Receive, TxnAction, TxnError};
use crate::item::txn::{Counterpart, EconomyReason};
use crate::item::{ItemTxn, NewItem, TxnNotice};
use crate::magic::type9::StealthEnd;
use crate::posture;
use crate::random_stream::FRandomStream;
use crate::unit::{LevelActorIndex, PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

/// One player at a node (`PossesActor`).
#[derive(Debug, Clone)]
struct Gatherer {
    player: PlayerId,
    /// The node by its actor name in the zone's level.
    node: String,
    /// Where the player stands.
    at: Vec3,
    /// `TurnTime`: when its turn began.
    since: Instant,
    /// How long the turn takes, seconds.
    turn_s: f64,
    /// The tool it began with; `None` for the bare hands.
    tool: Option<ItemSerial>,
    /// The last damage it had taken when it was last looked at.
    hit_at: Option<Instant>,
}

/// The gathering players of an instance and its nodes.
#[derive(Debug, Default)]
pub(super) struct GatheringState {
    gatherers: Vec<Gatherer>,
    nodes: Nodes,
    places: Places,
}

impl Instance {
    /// Puts every node of the zone's level at a point of its kind, full (between ticks, with a new zone).
    /// The official server does it 20 to 25 s after its start.
    pub(super) fn show_gathering_nodes(&mut self) {
        let content = Arc::clone(&self.session.content);
        self.gathering = GatheringState::default();
        let Some(level) = self
            .zone
            .as_deref()
            .map(|zone| zone.level_path().to_owned())
        else {
            return;
        };
        for node in content.gathering.nodes(&level) {
            if let Some(zone) = self.zone.as_deref_mut() {
                zone.level_actors
                    .set_node_turns(&node.actor_name, node.turns);
            }
            self.show_node(&node.actor_name, self.gathering.nodes.show(node));
            if self.gathering.nodes.is_open(node) {
                self.settle_node(node, &level, &content);
            }
        }
    }

    /// Lets the gathering nodes of `class` stand or not (Phase 7: an event with nodes of its own). Those of a
    /// [`SEASONAL`](crate::gathering::node::SEASONAL) class do not until this is called, and again after a new
    /// zone. Nodes that appear stand full at new points; whoever gathers one that goes is told that it is
    /// gone. How many nodes changed.
    pub fn set_nodes_of_class(&mut self, class: &str, stands: bool) -> usize {
        if !self.gathering.nodes.stand(class, stands) {
            return 0;
        }
        let content = Arc::clone(&self.session.content);
        let Some(level) = self
            .zone
            .as_deref()
            .map(|zone| zone.level_path().to_owned())
        else {
            return 0;
        };
        let mut changed = 0_usize;
        for node in content.gathering.nodes(&level) {
            if node.class == class {
                self.gathering.nodes.refill(node);
                if stands {
                    self.settle_node(node, &level, &content);
                } else {
                    self.gathering.places.leave(node);
                }
                self.show_node(&node.actor_name, self.gathering.nodes.show(node));
                changed = changed.saturating_add(1);
            }
        }
        changed
    }

    /// Moves `node` to a random point of its kind: on the clients, and in the interest grid.
    fn settle_node(&mut self, node: &GatheringNode, level: &str, content: &Content) {
        let grids = &content.ground;
        let ground =
            |center: Vec3, spot: Vec3| spot.with_z(ground_near(grids, level, center, spot));
        let points = content.gathering.points(level);
        let to = self
            .gathering
            .places
            .settle(node, points, &mut self.rng, ground);
        let Some(zone) = self.zone.as_deref_mut() else {
            return;
        };
        let yaw_deg = node.placement.rotation.yaw_deg;
        let moved = zone.level_actors.move_node(&node.actor_name, to, yaw_deg);
        if let Some((index, from)) = moved
            && let Some(index) = LevelActorIndex::new(index)
        {
            self.refile_level_actor(index, from, to);
        }
    }

    fn show_node(&mut self, name: &str, show: NodeShow) {
        if let Some(zone) = self.zone.as_deref_mut() {
            zone.level_actors.show_node(name, show);
        }
    }

    /// Sets when the player `id` last changed the channel, as its join does from the admission
    /// (`tick::players`). Test support only: production code must not call it. Whether the player is here.
    #[doc(hidden)]
    pub fn set_channel_change_at(&mut self, id: PlayerId, at: Option<Instant>) -> bool {
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        placed.gathering.channel_change_at = at;
        true
    }

    /// The materials the player `id` gathered since its last gathering captcha (official guide F 17072); `None` =
    /// not here. What its next stay starts from (review r2-client-input-2).
    pub fn gathered_since_captcha(&self, id: PlayerId) -> Option<u32> {
        self.players
            .get(id)
            .map(|placed| placed.gathering.gathered_since_captcha)
    }

    /// Sets [`Self::gathered_since_captcha`] of the player `id`, as gathered materials would. Test support only:
    /// production code must not call it. Whether the player is here.
    #[doc(hidden)]
    pub fn set_gathered_since_captcha(&mut self, id: PlayerId, count: u32) -> bool {
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        placed.gathering.gathered_since_captcha = count;
        true
    }

    /// The node `name` of the zone's level.
    fn gathering_node<'c>(&self, content: &'c Content, name: &str) -> Option<&'c GatheringNode> {
        let level = self.zone.as_deref()?.level_path();
        content.gathering.node(level, name)
    }

    /// `Server_PossesObject(PossesObject)`.
    pub(super) fn on_gather_object(&mut self, id: PlayerId, node: Option<&ObjectRef>) {
        match self.begin_gathering(id, node) {
            Ok(()) => {
                self.craft_call(id, wire::gathering(EObjectErrorMessageType::SuccessPosses));
            }
            Err(stop) => {
                let character_id = self.players.get(id).map(|placed| placed.player.character.0);
                tracing::debug!(?character_id, ?stop, "gathering refused");
                // A node that does not exist cannot be named by an honest client (R-SEC-3).
                let violation = (stop == GatherStop::UnknownNode)
                    .then_some((ViolationKind::MalformedPacket, Severity::Medium));
                self.record_profession_refusal(id, violation, "gathering request");
                self.tell_gather_stop(id, stop);
            }
        }
    }

    fn tell_gather_stop(&mut self, id: PlayerId, stop: GatherStop) {
        if let Some(code) = stop.code() {
            self.craft_call(id, wire::gathering(code));
        }
        if let Some(text) = stop.text() {
            self.service_line(id, &text, false);
        }
    }

    fn begin_gathering(
        &mut self,
        id: PlayerId,
        reference: Option<&ObjectRef>,
    ) -> Result<(), GatherStop> {
        let content = Arc::clone(&self.session.content);
        let now = self.tick_at;
        let node = reference
            .zip(self.zone.as_deref())
            .and_then(|(reference, zone)| zone.level_actor_of_request(reference))
            .and_then(|name| self.gathering_node(&content, &name))
            .ok_or(GatherStop::UnknownNode)?;
        let placed = self.players.get(id).ok_or(GatherStop::Busy)?;
        // While the gathering captcha waits for its answer nothing is gathered (F 17072). The client's window locks
        // the input meanwhile (RE A11, `ForceLock`), so only a changed client asks; the code is `guessed`.
        if placed.transfer_pending()
            || placed.is_leaving()
            || self.open_captcha(id) == Some(ECaptchaType::PossesNativeObjects)
        {
            return Err(GatherStop::Busy);
        }
        let player = &placed.player;
        let state = &self.gathering;
        let gatherers = state
            .gatherers
            .iter()
            .filter(|gatherer| gatherer.node == node.actor_name)
            .count();
        let at_node = AtNode {
            location: state.places.of(node),
            gatherers,
            is_open: state.nodes.is_open(node),
        };
        rules::admitted(player, node, &placed.gathering, &content, at_node, now)?;
        let work = rules::work(player, node, &content)?;
        self.room_for_any(id, &yields::possible(node, &work, &content.gathering)?)?;
        let gatherer = Gatherer {
            player: id,
            node: node.actor_name.clone(),
            at: player.unit.position,
            since: now,
            turn_s: rules::turn_s(player, node.kind, &work, &content),
            tool: work.tool.map(|(serial, _)| serial),
            hit_at: player.unit.combat.last_damage_taken_at,
        };
        self.end_stealth(UnitRef::Player(id), StealthEnd::Cast);
        if let Some(placed) = self.players.get_mut(id) {
            placed.gathering.last = Some((node.kind, now));
            posture::write(&mut placed.player, node.stance);
        }
        self.gathering.gatherers.push(gatherer);
        Ok(())
    }

    /// Refuses a player that could take none of the items `yields`, with the reason of the first.
    fn room_for_any(&self, id: PlayerId, yields: &[Yield]) -> Result<(), GatherStop> {
        let mut refused = None;
        for gives in yields {
            match self.plan_yield(id, gives, gives.count) {
                Ok(_) => return Ok(()),
                Err(stop) => {
                    refused.get_or_insert(stop);
                }
            }
        }
        refused.map_or(Ok(()), Err)
    }

    /// The Exchange of the first of `counts` (falling) pieces of `gives` that there is room for, with its pieces;
    /// the refusal of the first when none fits.
    fn plan_most(
        &self,
        id: PlayerId,
        gives: &Yield,
        counts: [u32; 3],
    ) -> Result<(ItemTxn, u32), GatherStop> {
        let mut refused = None;
        let mut tried: Option<u32> = None;
        for count in counts {
            if count == 0 || tried.is_some_and(|last| count >= last) {
                continue;
            }
            tried = Some(count);
            match self.plan_yield(id, gives, count) {
                Ok(txn) => return Ok((txn, count)),
                Err(stop) => {
                    refused.get_or_insert(stop);
                }
            }
        }
        Err(refused.unwrap_or(GatherStop::NoDropData))
    }

    fn plan_yield(&self, id: PlayerId, gives: &Yield, count: u32) -> Result<ItemTxn, GatherStop> {
        let duration = self
            .session
            .content
            .items
            .get(gives.item)
            .map_or(1, |def| def.item.duration.max(1));
        let exchange = Exchange {
            receive: vec![Receive::New(NewItem {
                flag: gives.flag,
                ..NewItem::plain(gives.item, count, duration)
            })],
            give: Vec::new(),
            gold_delta: 0,
            reason: EconomyReason::GATHERING,
            counterpart: Counterpart::None,
        };
        match self.plan_for(id, TxnAction::Exchange(exchange)) {
            Some(Ok(txn)) => Ok(txn),
            Some(Err(TxnError::NoRoom)) => Err(GatherStop::InventoryFull),
            Some(Err(TxnError::Overweight)) => Err(GatherStop::TooHeavy),
            Some(Err(error)) => {
                tracing::error!(item_id = gives.item.0, %error, "a gathered item cannot be given");
                Err(GatherStop::NoDropData)
            }
            None => Err(GatherStop::Busy),
        }
    }

    /// After the tick's effects (a leave, a commit or a move of the tick comes first, so no turn starts its
    /// transaction beside a leave): the emptied nodes come back, then every gathering player's clock.
    pub(super) fn gathering_pass(&mut self) {
        if self.gathering.nodes.all_full() && self.gathering.gatherers.is_empty() {
            return;
        }
        let content = Arc::clone(&self.session.content);
        let Some(level) = self
            .zone
            .as_deref()
            .map(|zone| zone.level_path().to_owned())
        else {
            return;
        };
        let turns = |name: &str| content.gathering.node(&level, name).map(|node| node.turns);
        for (name, show) in self.gathering.nodes.pass(self.tick_at, turns) {
            let Some(node) = content.gathering.node(&level, &name) else {
                continue;
            };
            // A node whose event ended meanwhile stays away.
            if show.status == MmoObjeStatus::WaitPosses && !self.gathering.nodes.is_open(node) {
                continue;
            }
            // A node that comes back does so at another point.
            if show.status == MmoObjeStatus::WaitPosses {
                self.settle_node(node, &level, &content);
            }
            self.show_node(&name, show);
        }
        if self.gathering.gatherers.is_empty() {
            return;
        }
        let gatherers = std::mem::take(&mut self.gathering.gatherers);
        let mut kept = Vec::with_capacity(gatherers.len());
        for mut gatherer in gatherers {
            match self.gather_on(&mut gatherer, &content) {
                Ok(true) => kept.push(gatherer),
                Ok(false) => {
                    tracing::debug!(
                        player = ?gatherer.player,
                        node = %gatherer.node,
                        "gathering ended: the player is gone or in another stance"
                    );
                }
                Err(stop) => {
                    tracing::debug!(
                        player = ?gatherer.player,
                        node = %gatherer.node,
                        ?stop,
                        "gathering ended"
                    );
                    self.stand_from_node(&gatherer, &content);
                    self.tell_gather_stop(gatherer.player, stop);
                }
            }
        }
        // A pass begins no gathering, so nothing was added meanwhile.
        self.gathering.gatherers = kept;
    }

    /// Ends the gathering of the player `id`, if it gathers, as an ordinary end (code 1): the gathering
    /// captcha was asked.
    fn stop_gathering_of(&mut self, id: PlayerId) {
        let Some(index) = self
            .gathering
            .gatherers
            .iter()
            .position(|gatherer| gatherer.player == id)
        else {
            return;
        };
        let gatherer = self.gathering.gatherers.remove(index);
        let content = Arc::clone(&self.session.content);
        self.stand_from_node(&gatherer, &content);
        self.tell_gather_stop(id, GatherStop::Ended);
    }

    /// Ends the stance of `gatherer`, if it still has it: the client offers the node again only to a
    /// standing player.
    fn stand_from_node(&mut self, gatherer: &Gatherer, content: &Content) {
        let stance = self
            .gathering_node(content, &gatherer.node)
            .map(|node| node.stance);
        if let Some(placed) = self.players.get_mut(gatherer.player)
            && Some(placed.player.activity.posture) == stance
        {
            posture::write(&mut placed.player, PlayerResHpType::PlayerUserStanding);
        }
    }

    /// One look at `gatherer`: whether it goes on. A player that is gone, dead or in another stance has
    /// ended already and is told nothing.
    fn gather_on(
        &mut self,
        gatherer: &mut Gatherer,
        content: &Content,
    ) -> Result<bool, GatherStop> {
        let Some(placed) = self.players.get(gatherer.player) else {
            return Ok(false);
        };
        let node = self
            .gathering_node(content, &gatherer.node)
            .ok_or(GatherStop::Gone)?;
        let player = &placed.player;
        if player.activity.posture != node.stance {
            return Ok(false);
        }
        let strayed = player.unit.position.distance(gatherer.at) > STRAY_CM;
        let hit_at = player.unit.combat.last_damage_taken_at;
        let is_stopped = hit_at != gatherer.hit_at && rules::is_disturbed(player);
        gatherer.hit_at = hit_at;
        if strayed || is_stopped || placed.transfer_pending() || placed.is_leaving() {
            return Err(GatherStop::Ended);
        }
        if !self.gathering.nodes.is_open(node) {
            return Err(GatherStop::Gone);
        }
        // A broken tool ends the gathering with its own code, also where the bare hands would do.
        if let Some(serial) = gatherer.tool {
            rules::started_tool(player, serial)?;
        }
        let work = rules::work(player, node, content)?;
        if work.tool.map(|(serial, _)| serial) != gatherer.tool {
            return Err(GatherStop::NoTool);
        }
        let passed = self.tick_at.saturating_duration_since(gatherer.since);
        // The Exchange of the turn before holds this one back.
        if passed.as_secs_f64() < gatherer.turn_s || player.has_pending_txn() {
            return Ok(true);
        }
        gatherer.since = self.tick_at;
        gatherer.turn_s = rules::turn_s(player, node.kind, &work, content);
        self.turn(gatherer.player, node, &work, content)?;
        if self.gathering.nodes.is_open(node) {
            Ok(true)
        } else {
            Err(GatherStop::Ended)
        }
    }

    /// One turn of the player `id` at `node`.
    fn turn(
        &mut self,
        id: PlayerId,
        node: &GatheringNode,
        work: &Work<'_>,
        content: &Content,
    ) -> Result<(), GatherStop> {
        let mut stream = FRandomStream::with_seed(self.rng.next_u32());
        let Some(placed) = self.players.get(id) else {
            return Ok(());
        };
        let player = &placed.player;
        let drawn = yields::draw(node, work, &content.gathering, &mut stream);
        let doubled = fishing::catch_count(player, content, &mut stream);
        let experience =
            rules::turn_experience(player, node.kind, work, content, &mut stream).unwrap_or(0);
        let show = self
            .gathering
            .nodes
            .take(node, self.tick_at)
            .ok_or(GatherStop::Gone)?;
        self.show_node(&node.actor_name, show);
        // The tool wears as a fishing rod does; the numbers fit every wear seen (`re-gathering.md` 1f).
        let wear = work
            .tool
            .map(|(serial, _)| (serial, fishing::rod_wear(&mut stream)));
        let Some(gives) = drawn else {
            if let Some((serial, damage)) = wear {
                self.wear_tool(id, serial, damage);
            }
            self.profession_changed(id, node.kind, experience);
            return Ok(());
        };
        let most = gives.count.saturating_mul(doubled);
        // No room for all: the pieces before the double, then one.
        let planned = self.plan_most(id, &gives, [most, gives.count, 1]);
        let (txn, count) = match planned {
            Ok(planned) => planned,
            Err(stop) => {
                self.give_turn_back(node);
                return Err(stop);
            }
        };
        let notice = GatherNotice {
            node: node.actor_name.clone(),
            object: node.object,
            kind: node.kind,
            experience,
            item: gives.item,
            count,
            wear,
        };
        // A refusal gives the turn back itself ([`Self::turn_refused`]).
        if !self.start_noticed_txn(id, txn, TxnNotice::Gathered(Box::new(notice))) {
            return Err(GatherStop::Ended);
        }
        Ok(())
    }

    fn give_turn_back(&mut self, node: &GatheringNode) {
        self.gathering.nodes.give_back(node);
        // A node whose event ended meanwhile stays away.
        let show = self.gathering.nodes.show(node);
        self.show_node(&node.actor_name, show);
    }

    /// The Exchange of a turn was committed, after its item records: the experience, the wear of the tool,
    /// then the hook.
    pub(super) fn turn_committed(&mut self, id: PlayerId, notice: &GatherNotice) {
        self.profession_changed(id, notice.kind, notice.experience);
        if let Some((serial, damage)) = notice.wear {
            self.wear_tool(id, serial, damage);
        }
        self.gathered(Gathered {
            player: id,
            object: notice.object,
            item: notice.item,
            count: notice.count,
        });
        // The gathering captcha after so many materials (F 17072): asked, it ends the gathering.
        if self.gathered_for_captcha(id) {
            self.stop_gathering_of(id);
        }
    }

    /// The Exchange of a turn was refused: nothing was given and the tool is not worn, so the node has its
    /// turn again.
    pub(super) fn turn_refused(&mut self, notice: &GatherNotice) {
        let content = Arc::clone(&self.session.content);
        if let Some(node) = self.gathering_node(&content, &notice.node) {
            self.give_turn_back(node);
        }
    }

    /// An item was gathered (once, after its commit). Quests need nothing here: they look into the bag. The
    /// gathering tasks of Phase 7 count from it.
    fn gathered(&mut self, event: Gathered) {
        tracing::debug!(
            player = ?event.player,
            object_id = event.object,
            item_id = event.item.0,
            count = event.count,
            "item gathered"
        );
        // The Collection Race Plus counts the node's object (K391 (1); that `ObjectDropID` is the scenario's
        // `gathering_object_id` is guessed).
        self.race_did(
            event.player,
            crate::event::collection_race::progress::RaceEvent::Gather(event.object),
        );
    }
}
