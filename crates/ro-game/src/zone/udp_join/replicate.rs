//! The outbound replication of the UDP session: actor channel opens and closes, property updates,
//! RPC calls and the send of their bunches.

use super::{
    ActorChannel, ActorKey, MAX_SENT_RECORDS, Open, PAWN_CLASS, PS_CLASS, PlayerActors, SentRecord,
    SessionError, Stage, UdpSession, build, rpc_block,
};
use crate::death::DeathCall;
use crate::instance::DisappearReason;
use crate::player::Player;
use crate::unit::{PlayerId, UnitRef};
use crate::zone::dynamic_actors::DynamicKind;
use crate::zone::world_actors::ZoneNet;
use ro_bitstream::BitWriter;
use ro_net_ue::export::PackageMapContext;
use ro_net_ue::replication::{
    ChangeVersions, ContentObject, SpawnInfo, condition_mask, write_content_block,
    write_content_block_payload, write_new_actor,
};
use ro_net_ue::{BunchId, BunchPayload, ChannelIndex, NetGuid};
use ro_protocol::EncodeError;
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::rep::Replicated;
use ro_protocol::tables::ClassInfo;
use std::time::Instant;

impl UdpSession {
    /// Replicate phase: writes the join, the replies and the property updates, and sends what
    /// the connection packs.
    ///
    /// # Errors
    /// [`SessionError`] when a bunch cannot be written; the session must close.
    pub fn replicate(
        &mut self,
        player: &Player,
        zone: &ZoneNet,
        now: Instant,
        unix_millis: i64,
    ) -> Result<(), SessionError> {
        if let Some(actors) = &mut self.actors {
            actors.controller.fold(&mut actors.rep.controller);
            actors.pawn.fold(&mut actors.rep.pawn);
            actors.state.fold(&mut actors.rep.state);
        }
        if self.stage == Stage::Joining {
            self.write_join(player, zone)?;
            self.stage = Stage::Joined;
            // A player that joins dead (a character saved dead, or a new connection while dead)
            // gets its pawn's `DeathNotify`, so the client opens its dead dialog (Phase 3 Task 26
            // fix round 1; guessed, registered).
            if player.is_dead() {
                self.death_calls
                    .push(DeathCall::OwnDeath(player.death_notify()));
            }
        }
        let replies = std::mem::take(&mut self.replies);
        for reply in replies {
            self.write_reply(reply, player, zone, now, unix_millis)?;
        }
        if self.stage == Stage::Joined {
            let calls = std::mem::take(&mut self.item_calls);
            for call in calls {
                self.write_item_call(call, zone)?;
            }
            self.write_npc_skill_calls(zone)?;
            self.write_portal_spawn_inits(zone)?;
            let calls = std::mem::take(&mut self.death_calls);
            for call in calls {
                self.write_death_call(call, zone)?;
            }
            self.write_localized_messages(zone)?;
        }
        if self.stage == Stage::Joined
            && let Some(params) = self.teleport_success.take()
        {
            let wire = self.wire.clone();
            self.write_calls(ActorKey::State, true, zone, |ctx, w| {
                rpc_block(
                    &wire,
                    params.as_ref(),
                    &ContentObject::Actor,
                    PS_CLASS,
                    ctx,
                    w,
                )
            })?;
            self.flush(now);
        }
        if self.stage == Stage::Joined {
            self.write_progression_calls(zone)?;
            self.write_premium_calls(zone)?;
            self.write_helper_calls(zone)?;
            self.write_option_calls(zone)?;
            self.write_party_calls(zone)?;
            self.write_clan_calls(zone)?;
            self.write_companion_calls(zone)?;
            self.write_level_acks(zone)?;
            self.write_gm_calls(zone)?;
            self.write_client_row(zone)?;
        }
        if self.stage == Stage::Joined {
            self.close_and_open(zone)?;
            let fixed = [
                ActorKey::Controller,
                ActorKey::State,
                ActorKey::Pawn,
                ActorKey::GameState,
                ActorKey::WorldSettings,
            ];
            let mut keys = std::mem::take(&mut self.update_keys);
            keys.clear();
            keys.extend(fixed);
            keys.extend((0..zone.level_actors.actors().len()).map(ActorKey::Level));
            let first_remote = keys.len();
            keys.extend(self.channels.keys().filter_map(|key| match key {
                ActorKey::Remote(_) => Some(*key),
                _ => None,
            }));
            if let Some(remote) = keys.get_mut(first_remote..) {
                remote.sort_unstable_by_key(|key| match key {
                    ActorKey::Remote(id) => Some(*id),
                    _ => None,
                });
            }
            let first_dynamic = keys.len();
            keys.extend(self.channels.keys().filter_map(|key| match key {
                ActorKey::Dynamic(_) => Some(*key),
                _ => None,
            }));
            if let Some(dynamic) = keys.get_mut(first_dynamic..) {
                dynamic.sort_unstable_by_key(|key| match key {
                    ActorKey::Dynamic(unit) => Some(*unit),
                    _ => None,
                });
            }
            for key in &keys {
                let ready = self.channels.get(key).is_some_and(|c| {
                    !c.out_of_view
                        && zone.update_due(c.every, c.phase)
                        && self.conn.is_net_ready(c.channel)
                        && !self.conn.is_replication_paused(c.channel)
                });
                if ready {
                    self.write_update(*key, zone)?;
                }
            }
            self.update_keys = keys;
        }
        self.flush(now);
        Ok(())
    }

    /// The replicated state and versions of an actor.
    fn state_of<'a>(
        actors: Option<&'a PlayerActors>,
        zone: &'a ZoneNet,
        key: ActorKey,
    ) -> Option<(&'a dyn Replicated, &'a ChangeVersions)> {
        match key {
            ActorKey::Controller => {
                actors.map(|a| (&a.rep.controller as &dyn Replicated, &a.controller))
            }
            ActorKey::State => actors.map(|a| (&a.rep.state as &dyn Replicated, &a.state)),
            ActorKey::Pawn => actors.map(|a| (&a.rep.pawn as &dyn Replicated, &a.pawn)),
            ActorKey::GameState => Some((
                &zone.game_state.rep as &dyn Replicated,
                &zone.game_state.versions,
            )),
            ActorKey::WorldSettings => zone
                .world_settings
                .as_ref()
                .map(|w| (&w.rep as &dyn Replicated, &w.versions)),
            ActorKey::Level(index) => zone
                .level_actors
                .get(index)
                .map(|a| (a.rep.as_dyn(), &a.versions)),
            ActorKey::Remote(id) => zone
                .remote
                .get(id)
                .map(|p| (&p.rep as &dyn Replicated, &p.versions)),
            ActorKey::Dynamic(unit) => zone
                .dynamic
                .get(unit)
                .map(|a| (a.rep.as_dyn(), &a.versions)),
        }
    }

    /// Replicate phase (Phase 2 Task 19): closes the channels of hidden subjects and of remote pawns
    /// and dynamic actors that are gone or were replaced, then opens a channel for every shown
    /// subject without one whose actor exists, in the order they appeared.
    fn close_and_open(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for (key, reason) in std::mem::take(&mut self.to_close) {
            self.close(key, reason)?;
        }
        let mut stale = std::mem::take(&mut self.update_keys);
        stale.clear();
        stale.extend(self.channels.iter().filter_map(|(key, channel)| match key {
            ActorKey::Remote(id) => match zone.remote.get(*id) {
                Some(pawn) if pawn.guid == channel.guid => None,
                _ => Some(*key),
            },
            ActorKey::Dynamic(unit) => match zone.dynamic.get(*unit) {
                Some(actor) if actor.guid == channel.guid => None,
                _ => Some(*key),
            },
            _ => None,
        }));
        stale.sort_unstable_by_key(|key| match key {
            ActorKey::Remote(id) => (0, Some(UnitRef::Player(*id))),
            ActorKey::Dynamic(unit) => (1, Some(*unit)),
            _ => (2, None),
        });
        for key in &stale {
            // A remote pawn that is gone left the instance; a dynamic actor that is gone closes with
            // its kind's reason for a removed actor.
            let reason = match key {
                ActorKey::Dynamic(unit) => DynamicKind::of(*unit)
                    .map_or(EChannelCloseReason::Destroyed, |kind| {
                        kind.close_reason(DisappearReason::Removed)
                    }),
                _ => EChannelCloseReason::Destroyed,
            };
            self.close(*key, reason)?;
        }
        self.update_keys = stale;
        for at in 0..self.shown.len() {
            let Some(&subject) = self.shown.get(at) else {
                break;
            };
            if ActorKey::of(subject).is_none_or(|key| self.channels.contains_key(&key)) {
                continue;
            }
            match subject {
                UnitRef::Level(index) => self.write_level_open(index.get(), zone)?,
                UnitRef::Player(id) => self.write_remote_open(id, zone)?,
                dynamic if self.waits(dynamic, zone) => {}
                dynamic => self.write_dynamic_open(dynamic, zone)?,
            }
        }
        Ok(())
    }

    /// Whether the dynamic actor `unit` must wait for the channel of another one (a pet for its owner's
    /// pawn, Phase 4 Task 13); it opens in a later tick then.
    fn waits(&self, unit: UnitRef, zone: &ZoneNet) -> bool {
        zone.dynamic
            .get(unit)
            .and_then(|actor| actor.after)
            .is_some_and(|first| self.channels.values().all(|open| open.guid != first))
    }

    /// Closes the channel of `key`, if open: the close bunch is queued and the channel's state goes,
    /// so nothing more is written to it and a reopen starts from nothing.
    pub(super) fn close(
        &mut self,
        key: ActorKey,
        reason: EChannelCloseReason,
    ) -> Result<(), SessionError> {
        if let Some(channel) = self.channels.remove(&key) {
            self.conn.close_channel(channel.channel, reason)?;
            tracing::debug!(
                character_id = self.character.0,
                channel = channel.channel.get(),
                net_guid = channel.guid.0,
                actor = key.kind(),
                reason = ?reason,
                "actor channel closed"
            );
        }
        Ok(())
    }

    /// Opens the channel of another player's pawn (Phase 2 Task 19): a dynamic actor with its spawn
    /// information (the pawn archetype, the level, where it stands and its facing), then its full
    /// state for a connection that does not own it. Nothing while the pawn does not exist; never
    /// the connection's own pawn.
    fn write_remote_open(&mut self, player: PlayerId, zone: &ZoneNet) -> Result<(), SessionError> {
        let (Some(pawn), Some(actors)) = (zone.remote.get(player), &self.actors) else {
            return Ok(());
        };
        if pawn.guid == actors.ids.pawn {
            return Ok(());
        }
        let [_, _, pawn_archetype, _] = actors.archetypes;
        let location = pawn.location;
        let spawn = SpawnInfo::from_transform(
            pawn_archetype,
            zone.level,
            [
                f64::from(location.x),
                f64::from(location.y),
                f64::from(location.z),
            ],
            [0.0, f64::from(pawn.yaw_deg), 0.0],
            [1.0; 3],
            [0.0; 3],
        );
        let open = Open::actor(pawn.guid, Some(spawn));
        self.write_open(ActorKey::Remote(player), PAWN_CLASS, open, None, zone)
    }

    /// Opens the channel of the dynamic actor `unit` (Phase 3 Task 20): a dynamic actor with its spawn
    /// information (its class's archetype, the level, where it stands, its facing, and its velocity
    /// while it moves; never a scale), then its full state; a castle gate's placed door by its path. Nothing while its
    /// actor does not exist.
    fn write_dynamic_open(&mut self, unit: UnitRef, zone: &ZoneNet) -> Result<(), SessionError> {
        let Some(actor) = zone.dynamic.get(unit) else {
            return Ok(());
        };
        // A castle gate's door is placed in the level the client loaded: opened by its path (CW-DOOR).
        let spawn = if actor.is_placed {
            None
        } else {
            // The actor's own class: its kind's, or the class a spawned NPC's point names (a portal gate, BATCH21-L).
            let Some(archetype) = zone.dynamic.class_archetype(actor.class) else {
                return Ok(());
            };
            let at = |v: glam::Vec3| [f64::from(v.x), f64::from(v.y), f64::from(v.z)];
            Some(SpawnInfo::from_transform(
                archetype,
                zone.level,
                at(actor.location),
                [0.0, f64::from(actor.yaw_deg), 0.0],
                [1.0; 3],
                actor.velocity.map_or([0.0; 3], at),
            ))
        };
        let mut open = Open::actor(actor.guid, spawn);
        open.sub_objects.clone_from(&actor.sub_objects);
        self.write_open(
            ActorKey::Dynamic(unit),
            // The class whose fields the state holds: a pet's and a portal gate's is BP_NPC_Base_C's, as `Pet_C` owns
            // no net field and a gate none the server codes; its archetype above names the class itself.
            actor.rep.as_dyn().class(),
            open,
            None,
            zone,
        )?;
        // BATCH21-L: a portal gate's FX come up only through its SpawnInit, right after the open.
        self.write_portal_spawn_init(unit, zone)?;
        // BATCH21-M: a guard tower's NpcType (the client's isGuardTower) comes only through InitNpcClinet.
        self.write_npc_init(unit, zone)
    }

    /// Opens the channel of `key`, an actor of `class`, with its full state (minus `exclude`).
    pub(super) fn write_open(
        &mut self,
        key: ActorKey,
        class: &'static ClassInfo,
        open: Open,
        exclude: Option<usize>,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let channel = self.conn.open_actor_channel()?;
        tracing::debug!(
            character_id = self.character.0,
            channel = channel.get(),
            net_guid = open.actor.actor.0,
            actor = key.kind(),
            class = class.name,
            "actor channel opened"
        );
        let every = zone.update_every(class.name);
        let phase = key.update_phase(open.actor.actor);
        self.channels.insert(
            key,
            ActorChannel::new(channel, class, open.actor.actor, every, phase),
        );
        self.write_props(key, Some(open), exclude, zone)
    }

    /// A property update of `key` with its pending fields, if any.
    pub(super) fn write_update(
        &mut self,
        key: ActorKey,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        self.write_props(key, None, None, zone)
    }

    fn write_props(
        &mut self,
        key: ActorKey,
        open: Option<Open>,
        exclude: Option<usize>,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let Some(channel) = self.channels.get(&key) else {
            return Ok(());
        };
        let Some((rep, versions)) = Self::state_of(self.actors.as_ref(), zone, key) else {
            return Ok(());
        };
        let class = channel.class;
        let flags = key.flags(self.conn.is_net_initial(channel.channel));
        let allowed = condition_mask(class, flags)
            .map_err(|_| EncodeError::Inconsistent { field: class.name })?;
        let mut mask = channel.pending(versions).intersection(&allowed);
        if let Some(index) = exclude {
            mask.remove(index);
        }
        if open.is_none() && mask.is_empty() {
            return Ok(());
        }
        let snapshot = versions.clone();
        let ch = channel.channel;
        let reliable = open.is_some();
        let (payload, exports) = build(&zone.cache, &self.package_map, |ctx, w| {
            if let Some(open) = &open {
                write_new_actor(&open.actor, ctx, w)?;
                if let Some(init) = &open.init {
                    init.write(w);
                }
            }
            write_content_block(rep, &ContentObject::Actor, &mask, ctx, w)?;
            // A new default sub-object without replicated changes: its header and an empty
            // payload (capture: the NPC opens' BehaviorComponent block).
            for sub in open.iter().flat_map(|o| o.sub_objects.iter()) {
                write_content_block_payload(
                    &ContentObject::StablyNamed(*sub),
                    false,
                    &BitWriter::new(),
                    ctx,
                    w,
                )?;
            }
            Ok(())
        })?;
        let id = self.send(ch, &payload, reliable, exports, Some(key))?;
        if let Some(channel) = self.channels.get_mut(&key) {
            channel.queued.push((id, mask, snapshot));
        }
        Ok(())
    }

    /// A bunch of RPC calls on `key`'s actor; `calls` writes the content blocks.
    pub(super) fn write_calls(
        &mut self,
        key: ActorKey,
        reliable: bool,
        zone: &ZoneNet,
        calls: impl FnOnce(&mut PackageMapContext<'_>, &mut BitWriter) -> Result<(), EncodeError>,
    ) -> Result<(), SessionError> {
        self.write_calls_sent(key, reliable, zone, calls)
            .map(|_| ())
    }

    /// [`Self::write_calls`], with the channel and the bunch the calls went out in (`None`: the actor
    /// has no channel, nothing was written).
    pub(super) fn write_calls_sent(
        &mut self,
        key: ActorKey,
        reliable: bool,
        zone: &ZoneNet,
        calls: impl FnOnce(&mut PackageMapContext<'_>, &mut BitWriter) -> Result<(), EncodeError>,
    ) -> Result<Option<(ChannelIndex, ro_net_ue::BunchId)>, SessionError> {
        let Some(channel) = self.channels.get(&key).map(|c| c.channel) else {
            return Ok(None);
        };
        let (payload, exports) = build(&zone.cache, &self.package_map, calls)?;
        let bunch = self.send(channel, &payload, reliable, exports, None)?;
        Ok(Some((channel, bunch)))
    }

    pub(super) fn send(
        &mut self,
        channel: ChannelIndex,
        payload: &BunchPayload,
        reliable: bool,
        exports: Vec<Vec<NetGuid>>,
        props: Option<ActorKey>,
    ) -> Result<BunchId, SessionError> {
        let id = self.conn.send_bunch(channel, payload, reliable)?;
        if !exports.is_empty() || props.is_some() {
            self.sent.insert(id, SentRecord { exports, props });
            self.sent_order.push_back(id);
            while self.sent_order.len() > MAX_SENT_RECORDS {
                if let Some(old) = self.sent_order.pop_front() {
                    self.sent.remove(&old);
                }
            }
        }
        Ok(id)
    }
}
