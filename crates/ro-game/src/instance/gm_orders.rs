//! The Phase 3 GM orders in the instance (plan Task 32, [`crate::gm`]): a monster spawn through the
//! spawn manager, a kill through Task 26's death funnel, a change of a character's level, class,
//! nation or race, a free reset, a forced damage, an item or gold grant as an Exchange of the item
//! core, the values of a unit and the inventory view. World's orders (`InstanceInput::Gm`) reach
//! [`Instance::apply_gm_order`] through [`Effect::GmOrder`]; the GM panel's calls that name an
//! actor the GM sees or spawn around the GM are served here through the same function
//! ([`Instance::on_gm_phase3_call`]); its calls that name a character go to World and come back as
//! World's orders (one path for both carriers). The character changes are `gm_character`'s.
//! Everything runs in the apply phase (R-ARCH-2).

use std::sync::Arc;

use glam::Vec3;
use ro_content::{Placement, SpawnPointId};
use ro_protocol::FString;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::NpcId;

use super::Instance;
use super::ground::PLAYER_HALF_HEIGHT_CM;
use super::npcs::BodyRefused;
use crate::effect::Effect;
use crate::gm::items::plan_grant;
use crate::gm::server_command::{self, Typed};
use crate::gm::{
    GmAction, GmCall, GmClientCall, GmRefusal, GmReply, GmTarget, Grant, SpawnOrder, UnitReport,
    spawn,
};
use crate::item::{Container, ItemRpc, SlotRef, TxnNotice};
use crate::npc::SpawnSlot;
use crate::player::Authority;
use crate::unit::{Life, PlayerId, UnitRef};
use ro_protocol::enums::EGmModeType;

/// The slot name of a GM body's spawn slot: no spawn point of a level has it (level actors are
/// named by the editor, `BP_SpawnerSlot_C_12`), so the spawn manager never takes it for one of its
/// points.
pub const GM_SPAWN_SLOT: &str = "gm-spawn";

impl Instance {
    /// Apply phase: carries out the Phase 3 GM order `action` and returns its answer. A Phase 2
    /// order is not one ([`Instance::compute_gm`] answers those): `NotHere`.
    pub(super) fn apply_gm_order(&mut self, action: &GmAction) -> GmReply {
        match action {
            GmAction::Spawn(order) => self.gm_spawn(order),
            GmAction::Kill { target } => match self.gm_unit(*target) {
                Ok(unit) => self.gm_kill(unit),
                Err(reply) => reply,
            },
            GmAction::Change { character, change } => match self.player_id(*character) {
                Some(id) => self.gm_change(id, *change),
                None => GmReply::NotHere,
            },
            GmAction::Grant { character, grant } => match self.player_id(*character) {
                Some(id) => self.gm_grant(id, *grant),
                None => GmReply::NotHere,
            },
            GmAction::Inspect { target } => match self.gm_unit(*target) {
                Ok(unit) => self.gm_inspect(unit),
                Err(reply) => reply,
            },
            GmAction::Inventory { character } => match self.player_id(*character) {
                Some(id) => self.gm_inventory(id),
                None => GmReply::NotHere,
            },
            GmAction::ApplyIdentity {
                character,
                identity,
            } => match self.player_id(*character) {
                Some(id) => self.gm_apply_identity(id, *identity),
                None => GmReply::NotHere,
            },
            GmAction::Card { character } => match self
                .player_id(*character)
                .and_then(|id| self.players.get(id))
            {
                Some(placed) => {
                    GmReply::Card(Box::new(social::ClientOutputUserInfoDetailsParams {
                        user_name: Some(FString::new(&placed.player.name)),
                        player_class: Some(placed.player.class),
                        player_race: Some(placed.player.race),
                        player_nation: Some(placed.player.nation),
                    }))
                }
                None => GmReply::NotHere,
            },
            GmAction::Tell { character, call } => match self.player_id(*character) {
                Some(id) => {
                    if let GmClientCall::AuthorityChanged(authority) = call
                        && let Some(placed) = self.players.get_mut(id)
                    {
                        // Its rights end now, not when the client has closed itself.
                        placed.player.authority = *authority;
                    }
                    self.gm_tell(id, call.clone())
                }
                None => GmReply::NotHere,
            },
            GmAction::Line { character, text } => match self.player_id(*character) {
                Some(id) if self.udp_session_mut(id).is_some() => {
                    self.service_line(id, text, false);
                    GmReply::Done
                }
                Some(_) => GmReply::NoConnection,
                None => GmReply::NotHere,
            },
            GmAction::DestroyItem { character, slot } => match self.player_id(*character) {
                Some(id) => self.gm_destroy_item(id, *slot),
                None => GmReply::NotHere,
            },
            GmAction::KillNearest { near, npc } => match self.player_id(*near) {
                Some(id) => self.gm_kill_nearest(id, *npc),
                None => GmReply::NotHere,
            },
            GmAction::Hide { character, hide } => match self.player_id(*character) {
                Some(id) => self.gm_hide(id, *hide),
                None => GmReply::NotHere,
            },
            GmAction::Spy { character, gm } => match self.player_id(*character) {
                Some(id) => self.gm_spy(id, *gm),
                None => GmReply::NotHere,
            },
            _ => GmReply::NotHere,
        }
    }

    /// K291 `/RobItem`: the item in inventory slot `slot` of player `id` goes the client's own destroy way
    /// (`DestroyInventoryStack`): the same checks (a protected item is kept and a line says so), the same
    /// answer to its client, the same transaction. Refused here only when the slot does not exist or is empty.
    fn gm_destroy_item(&mut self, id: PlayerId, slot: i32) -> GmReply {
        let Some(at) = u16::try_from(slot)
            .ok()
            .and_then(|index| SlotRef::new(Container::Inventory, index))
        else {
            return GmReply::Refused(GmRefusal::NoSuchSlot(slot));
        };
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        if placed.player.inventory.get(at).is_none() {
            return GmReply::Refused(GmRefusal::EmptySlot(slot));
        }
        self.on_item_rpc(id, ItemRpc::Destroy { slot });
        GmReply::Done
    }

    /// K291 `/NpcKill`: the living NPC of template `npc` nearest to player `gm` dies ([`Self::gm_kill`]), and
    /// `gm`'s client hears `Client_CommandNpcKill` with its name, as after the panel's `server_CommandNpckill`.
    fn gm_kill_nearest(&mut self, gm: PlayerId, npc: NpcId) -> GmReply {
        let Some(at) = self.players.get(gm).map(|p| p.player.unit.position) else {
            return GmReply::NotHere;
        };
        let nearest = self
            .npcs
            .iter()
            .filter(|(_, body)| body.template == npc && body.is_alive())
            .filter_map(|(key, _)| {
                self.unit(UnitRef::Npc(key))
                    .map(|unit| (key, unit.position.distance_squared(at)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(key, _)| UnitRef::Npc(key));
        let Some(unit) = nearest else {
            return GmReply::Refused(GmRefusal::NoSuchMonster(npc.0));
        };
        let name = self.name_of(unit).unwrap_or_default();
        let reply = self.gm_kill(unit);
        if reply == GmReply::Done {
            let killed = social::ClientCommandNpcKillParams {
                monstername: Some(FString::new(&name)),
            };
            self.gm_tell(gm, GmClientCall::NpcKilled(killed));
        }
        reply
    }

    /// K291 `/Hide`, `/UnHide`: player `id`, a GM's character (full or limited; guessed), takes the GM mode
    /// `HideGmMode`, or leaves it for `NoGmMode`; the change goes out as the panel's ([`Self::change_gm_mode`]).
    fn gm_hide(&mut self, id: PlayerId, hide: bool) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        if !matches!(
            placed.player.authority,
            Authority::AuthorityGameMaster | Authority::AuthorityLimitedGameMaster
        ) {
            return GmReply::Refused(GmRefusal::NotAGmCharacter);
        }
        let mode = match (hide, placed.player.gm_mode) {
            (true, _) => EGmModeType::HideGmMode,
            (false, EGmModeType::HideGmMode) => EGmModeType::NoGmMode,
            (false, _) => return GmReply::Refused(GmRefusal::NotHidden),
        };
        self.change_gm_mode(id, mode);
        GmReply::Done
    }

    /// Apply phase: a Phase 3 GM panel call of the full GM `gm` (the caller checked the authority
    /// and the call's bounds). A spawn around the GM and a kill of an actor it sees are served
    /// here; a call that names a character goes to World ([`Instance::set_gm_forward`]).
    pub(super) fn on_gm_phase3_call(&mut self, gm: PlayerId, call: &GmCall) {
        let Some(placed) = self.players.get(gm) else {
            return;
        };
        let character = placed.player.character;
        match call {
            GmCall::SpawnMonster {
                npc,
                count,
                radius_cm,
                echo,
            } => {
                let (Ok(count), Ok(radius_cm)) =
                    (spawn::count(*count), spawn::radius_f64(*radius_cm))
                else {
                    return;
                };
                let order = SpawnOrder {
                    near: character,
                    npc: NpcId(*npc),
                    count,
                    at: None,
                    radius_cm,
                };
                let reply = self.gm_spawn(&order);
                log_reply(character, call.rpc(), &reply);
                self.note_gm_call(gm, call, None, result_of(&reply));
                if let (GmReply::Spawned { count }, Some(is_map_monster)) = (&reply, echo) {
                    let name = placed_name(self, gm);
                    let message =
                        spawn::spawn_message(&name, order.npc, *count, radius_cm, *is_map_monster);
                    self.gm_tell(gm, GmClientCall::SpawnMonster(message));
                }
            }
            GmCall::KillTarget { target, all } => {
                let unit = self.unit_of_object(target);
                let player = match unit {
                    Some(UnitRef::Player(id)) => Some(id),
                    _ => None,
                };
                let reply = match unit {
                    Some(UnitRef::Npc(key)) if *all => self.gm_kill_all_like(key),
                    Some(unit) => self.gm_kill(unit),
                    None => GmReply::Refused(GmRefusal::NoSuchNpc(target.net_guid)),
                };
                log_reply(character, call.rpc(), &reply);
                self.note_gm_call(gm, call, player, result_of(&reply));
            }
            GmCall::CommandNpcKill { target } => {
                let npc = self
                    .unit_of_object(target)
                    .filter(|unit| matches!(unit, UnitRef::Npc(_)));
                let reply = match npc {
                    Some(unit) => {
                        let name = self.name_of(unit).unwrap_or_default();
                        let reply = self.gm_kill(unit);
                        if reply == GmReply::Done {
                            let killed = social::ClientCommandNpcKillParams {
                                monstername: Some(FString::new(&name)),
                            };
                            self.gm_tell(gm, GmClientCall::NpcKilled(killed));
                        }
                        reply
                    }
                    None => GmReply::Refused(GmRefusal::NoSuchNpc(target.net_guid)),
                };
                log_reply(character, call.rpc(), &reply);
                self.note_gm_call(gm, call, None, result_of(&reply));
            }
            GmCall::Target(target_call) => {
                let reply = self.gm_target(gm, target_call);
                log_reply(character, call.rpc(), &reply);
                // A set the instance refused for the unit is told to the GM (its bounds were checked before).
                if let GmReply::Refused(
                    why @ (GmRefusal::NotAMonster
                    | GmRefusal::Dead
                    | GmRefusal::AboveMaximumHealth { .. }),
                ) = &reply
                {
                    self.service_line(gm, &why.to_string(), false);
                }
                self.note_gm_call(gm, call, None, result_of(&reply));
            }
            GmCall::Command { name, message } => {
                // The commands of an event room act on the run this instance holds; every other typed
                // command goes to World, which reads it again and answers a wrong argument.
                let Ok(Typed::Event(order)) = server_command::read(character, name, message) else {
                    self.forward(character, call.clone());
                    return;
                };
                let result = self.gm_event_order(gm, order);
                let (line, outcome) = match &result {
                    Ok(text) => (text.clone(), "done"),
                    Err(why) => (format!("Not done: {why}."), why.kind()),
                };
                tracing::info!(
                    character_id = character.0,
                    rpc = call.rpc(),
                    outcome,
                    "GM: event command served"
                );
                self.service_line(gm, &line, false);
                self.note_gm_call(gm, call, None, outcome);
            }
            _ => self.forward(character, call.clone()),
        }
    }

    /// The unit a GM order names here; the answer when it is not.
    fn gm_unit(&self, target: GmTarget) -> Result<UnitRef, GmReply> {
        match target {
            GmTarget::Player(character) => self
                .player_id(character)
                .map(UnitRef::Player)
                .ok_or(GmReply::NotHere),
            GmTarget::Npc { near, actor_id } => {
                if self.player_id(near).is_none() {
                    return Err(GmReply::NotHere);
                }
                self.npcs
                    .by_actor_id(actor_id)
                    .map(|(key, _)| UnitRef::Npc(key))
                    .ok_or(GmReply::Refused(GmRefusal::NoSuchNpc(actor_id)))
            }
        }
    }

    /// The spawned NPC or player whose actor the client's object reference `target` names (its
    /// dynamic NetGUID); `None` for anything else.
    pub(super) fn unit_of_object(&self, target: &ObjectRef) -> Option<UnitRef> {
        if target.net_guid == 0 {
            return None;
        }
        if let Some((key, _)) = self
            .npcs
            .iter()
            .find(|(_, npc)| npc.net.net_guid.is_dynamic() && npc.net.net_guid.0 == target.net_guid)
        {
            return Some(UnitRef::Npc(key));
        }
        let zone = self.zone()?;
        self.players
            .keys()
            .find(|id| {
                zone.remote
                    .get(*id)
                    .is_some_and(|pawn| pawn.guid.0 == target.net_guid)
            })
            .map(UnitRef::Player)
    }

    /// A GM's spawn ([`crate::gm::spawn`]): `count` bodies of the NPC within the radius of the
    /// centre, each created like a spawn slot's body (an actor id of the spawned NPCs' allocator),
    /// bookkept by the spawn manager as a GM body and filed as an interest subject.
    fn gm_spawn(&mut self, order: &SpawnOrder) -> GmReply {
        // The character that names the instance must still be here (review n-3).
        let Some(near) = self
            .player_id(order.near)
            .and_then(|id| self.players.get(id))
            .map(|p| p.player.unit.position)
        else {
            return GmReply::NotHere;
        };
        // A given centre marks the surface, as a slot does; the character's own location is its
        // capsule's centre.
        let center = order.at.unwrap_or(near - Vec3::Z * PLAYER_HALF_HEIGHT_CM);
        if self.vitals_of(order.npc).is_none() {
            return GmReply::Refused(GmRefusal::NotSpawnable(order.npc.0));
        }
        let placements = spawn::placements(center, order.radius_cm, order.count, &mut self.rng);
        let corpse_ms = self.spawns.gm_corpse_ms(order.npc);
        // The level the instance runs, an event or rotation level too (Phase 4 audit C-7).
        let level_path = self.player_level().map(str::to_owned).unwrap_or_default();
        let mut spawned: u16 = 0;
        for placement in placements {
            // The ids of the bodies that are still to come (a boss that waits, a group of an event) are not
            // the GM's to take: a body without an id would never spawn (Phase 7 Task 8).
            if self.spawns.free_actor_ids() == 0 {
                break;
            }
            let slot = SpawnSlot {
                point: SpawnPointId {
                    level_path: level_path.clone(),
                    slot_object_name: GM_SPAWN_SLOT.to_owned(),
                },
                entry: 0,
            };
            let placement = Placement {
                location_cm: self.npc_placed(order.npc, placement.location_cm),
                ..placement
            };
            match self.create_body(order.npc, slot, placement) {
                Ok(key) => {
                    self.spawns.register_gm(key, corpse_ms);
                    self.file_dynamic(UnitRef::Npc(key));
                    spawned = spawned.saturating_add(1);
                }
                Err(BodyRefused::NoActorId) => break,
                Err(BodyRefused::NoCombatValues) => {
                    return GmReply::Refused(GmRefusal::NotSpawnable(order.npc.0));
                }
            }
        }
        tracing::info!(
            npc_id = order.npc.0,
            asked = order.count,
            spawned,
            "GM: monsters spawned"
        );
        if spawned == 0 {
            return GmReply::Refused(GmRefusal::NoActorId);
        }
        GmReply::Spawned { count: spawned }
    }

    /// A GM's kill of `unit` through Task 26's death funnel ([`Effect::Kill`], no killer). A
    /// monster a GM kills pays nothing (review m-3; guessed (HDKO), registered): its reward funnel is
    /// spent before the kill ([`crate::death::Credited`] with no owner), so no damager gains
    /// experience and no loot drops.
    pub(super) fn gm_kill(&mut self, unit: UnitRef) -> GmReply {
        if !self
            .unit(unit)
            .is_some_and(|u| !matches!(u.life, Life::Dead { .. }))
        {
            return GmReply::Refused(GmRefusal::Dead);
        }
        if let UnitRef::Npc(key) = unit
            && !self.npcs.get(key).is_some_and(crate::npc::Npc::is_alive)
        {
            return GmReply::Refused(GmRefusal::Dead);
        }
        if let UnitRef::Npc(key) = unit
            && let Some(npc) = self.npcs.get_mut(key)
        {
            npc.credited = Some(crate::death::Credited {
                owner: None,
                at: self.tick_at,
            });
        }
        tracing::info!(?unit, "GM: kill");
        self.apply_effect(Effect::Kill { unit, killer: None });
        GmReply::Done
    }

    /// Kills every living NPC of this instance that is of the same kind as `key` (`AllSsid`).
    fn gm_kill_all_like(&mut self, key: crate::npc::NpcKey) -> GmReply {
        let Some(template) = self.npcs.get(key).map(|npc| npc.template) else {
            return GmReply::Refused(GmRefusal::Dead);
        };
        let all: Vec<UnitRef> = self
            .npcs
            .iter()
            .filter(|(_, npc)| npc.template == template && npc.is_alive())
            .map(|(key, _)| UnitRef::Npc(key))
            .collect();
        let mut killed = false;
        for unit in all {
            killed |= self.gm_kill(unit) == GmReply::Done;
        }
        if killed {
            GmReply::Done
        } else {
            GmReply::Refused(GmRefusal::Dead)
        }
    }

    /// A GM's grant to player `id` ([`crate::gm::items`]): one Exchange of the item core, locked
    /// now and applied when its commit arrives. Refused while the player's zone transfer is under
    /// way (its handover barrier would hold the Exchange).
    fn gm_grant(&mut self, id: PlayerId, grant: Grant) -> GmReply {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        if placed.transfer_pending() {
            return GmReply::Refused(GmRefusal::Busy);
        }
        let txn = match plan_grant(&placed.player, grant, &content, cap) {
            Ok(txn) => txn,
            Err(error) => {
                tracing::info!(
                    character_id = placed.player.character.0,
                    grant = grant.name(),
                    %error,
                    "GM: grant refused by the item core"
                );
                return GmReply::Refused(GmRefusal::Txn(error));
            }
        };
        let notice = match grant {
            Grant::Item { item, count } => TxnNotice::Give {
                item,
                amount: count,
            },
            Grant::Gold(delta) => TxnNotice::GmGold { delta, cap },
        };
        if self.start_noticed_txn(id, txn, notice) {
            GmReply::Done
        } else {
            GmReply::Refused(GmRefusal::NotStarted)
        }
    }

    /// The values of `unit` ([`UnitReport`]).
    fn gm_inspect(&self, unit: UnitRef) -> GmReply {
        let (Some(core), Some((actor_id, _))) = (self.unit(unit), self.actor_of(unit)) else {
            return GmReply::NotHere;
        };
        let (level, npc) = match unit {
            UnitRef::Player(id) => (self.players.get(id).map_or(0, |p| p.player.level), None),
            UnitRef::Npc(key) => {
                let template = self.npcs.get(key).map(|n| n.template);
                let level = template
                    .and_then(|t| self.content().npc_stats.get(t))
                    .and_then(|stat| stat.level.map(|l| l.value))
                    .map_or(0, i32::from);
                (level, template)
            }
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                (0, None)
            }
        };
        GmReply::Inspected(Box::new(UnitReport {
            name: self.name_of(unit).unwrap_or_default(),
            actor_id: actor_id.get(),
            npc,
            level,
            health: (core.health, core.max_health),
            mana: (core.mana, core.max_mana),
            alive: !matches!(core.life, Life::Dead { .. }),
            position: core.position,
        }))
    }

    /// The items and gold of player `id` ([`crate::gm::InventoryView`]).
    fn gm_inventory(&self, id: PlayerId) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        match crate::gm::items::inventory_view(&placed.player) {
            Ok(view) => GmReply::Inventory(Box::new(view)),
            Err(error) => {
                tracing::error!(
                    character_id = placed.player.character.0,
                    %error,
                    "GM: the inventory view was not written"
                );
                GmReply::Refused(GmRefusal::Records)
            }
        }
    }

    /// Queues `call` on player `id`'s UDP session (written in the next replicate phase).
    pub(super) fn gm_tell(&mut self, id: PlayerId, call: GmClientCall) -> GmReply {
        let character = self.players.get(id).map(|p| p.player.character.0);
        match self.udp_session_mut(id) {
            Some(session) => {
                session.queue_gm_call(call);
                GmReply::Done
            }
            None => {
                tracing::debug!(
                    character_id = character,
                    rpc = call.name(),
                    "GM answer of a player without a udp session dropped"
                );
                GmReply::NoConnection
            }
        }
    }
}

/// The name of player `gm`, empty when it left.
fn placed_name(instance: &Instance, gm: PlayerId) -> String {
    instance
        .players
        .get(gm)
        .map(|p| p.player.name.clone())
        .unwrap_or_default()
}

/// How an order ended, for the audit.
const fn result_of(reply: &GmReply) -> &'static str {
    match reply {
        GmReply::Done | GmReply::Spawned { .. } => "done",
        _ => "refused",
    }
}

/// The log line of a GM panel call the instance served.
fn log_reply(character: ro_util::CharacterId, rpc: &'static str, reply: &GmReply) {
    tracing::info!(
        character_id = character.0,
        rpc,
        ?reply,
        "GM: panel call served"
    );
}
