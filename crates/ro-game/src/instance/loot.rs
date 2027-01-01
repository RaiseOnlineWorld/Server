//! The instance side of drop and loot (plan Phase 3 Task 30, [`crate::loot`]), in the apply phase
//! only (R-ARCH-2):
//!
//! - [`Instance::drop_loot`]: the loot part of the kill credit, once per corpse (Task 26's latch):
//!   the box mode, the families without a box, the generator for the owner (or for every player
//!   around the corpse) with its party, the box at the monster moved toward the owner and open at
//!   once to the owner's party (Phase 6 Task 6), filed as a dynamic actor.
//! - [`Instance::on_loot_rpc`]: `TryToLootBox` answers `OpenLootContainer`; `LootItem(slot)` claims
//!   the entry and starts the pick-up's Exchange ([`crate::loot::pickup`]); the chest request.
//! - [`Instance::loot_settled`]: the Exchange's end takes the entry or offers it again; the
//!   pick-up of a player that left before the end is still settled by it ([`OrphanPickUp`],
//!   Task 33 ruling).
//! - [`Instance::expire_loot_box`]: a box whose life ended closes (`Destroyed`) and goes.
//! - The drop caps' round trip with World ([`DropLimitPort`], [`Instance::drop_limit_counts`]).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::{BoxMode, DropLevelLimit, MechanicKey};
use ro_net_ue::NetGuid;
use ro_protocol::ue::ObjectRef;
use ro_util::{ItemId, NpcId};

use super::Instance;
use crate::effect::Effect;
use crate::loot::box_type::{self, BoxTypeRoll};
use crate::loot::container::{BoxContents, LootEntry, deadline};
use crate::loot::group::LooterTraits;
use crate::loot::limits::DropCounts;
use crate::loot::owner::{Damager, OwnerNpc, select, select_random};
use crate::loot::roll::{
    self, ChannelDrops, DropContent, DropLooter, DropNpc, LootStreams, LooterPremium,
};
use crate::loot::{DropLimitIncrement, DropLimitView, LootBox, LootBoxId, LootSettings};
use crate::npc::NpcKey;
use crate::random_stream::FRandomStream;
use crate::unit::{PlayerId, UnitRef};
use crate::zone::dynamic_actors::DynamicKind;

mod announce;
mod magic;
mod requests;

/// The families whose monsters never leave a box (`fpl` §5.1: `+0xF14` 180, 181, 252).
const FAMILIES_WITHOUT_A_BOX: [i32; 3] = [180, 181, 252];
/// Added to the monster's bound to place the box toward the owner (`PawnBoundSize + 50.0`).
const BOX_OFFSET_CM: f32 = 50.0;
/// The radius of a per-player box's roll around the corpse (the body's argument `60000.0f` of
/// `0x14578D330`; its unit is not read: taken as cm, registered).
const PER_PLAYER_RADIUS_CM: f32 = 60_000.0;
/// `CurrentRomType` of a monster in no room (`None`, 5): a spawned field monster (gate 3).
const ROOM_TYPE_NONE: u8 = 5;
/// Milliseconds per second.
const MS_PER_S: i64 = 1000;
/// Milliseconds in a second, for the `LootBoxLifeMs` range of a template's life in seconds.
const MS_PER_SECOND: f64 = 1000.0;

/// Where an instance reports its capped drops (R-ARCH-3): World in the server
/// ([`crate::world::WorldHandle`]), which answers every instance with
/// [`super::InstanceInput::DropLimitCounts`] (`own` for the reporting one). Without a port, or
/// when a report does not reach World, the instance keeps its own counts and its pending item
/// clears at once.
pub trait DropLimitPort: Send + Sync + std::fmt::Debug {
    /// Sends `increment` of the instance `from` to World (never waits); `false` when it was not
    /// queued.
    fn report(&self, from: super::InstanceId, increment: DropLimitIncrement) -> bool;
}

/// A loot request of a player's client (decoded once in `zone::udp_join`).
#[derive(Debug, Clone, PartialEq)]
pub enum LootRpc {
    /// `TryToLootBox(TargetBox)`: open a box.
    TryToLootBox(ObjectRef),
    /// `LootItem(slot)`: take an entry of the open box.
    LootItem(i32),
    /// `Server_ExchangeItemRun(pTargetNpc, RequiredItemID, RequiredSlot)`: open a chest item.
    OpenChest {
        /// The NPC the request names (NetGUID 0: none).
        npc: ObjectRef,
        /// The chest item.
        item: i32,
        /// Its inventory slot.
        slot: u8,
    },
    /// `TyLooatMagic(TargetBox)`: the Magical Looter picks up the whole box (Phase 4 Task 31,
    /// `instance::loot::magic`).
    MagicLoot(ObjectRef),
}

/// The loot state of an instance.
#[derive(Debug, Default)]
pub struct LootState {
    pub(super) boxes: BTreeMap<LootBoxId, LootBox>,
    windows: BTreeMap<PlayerId, LootBoxId>,
    limits: DropLimitView,
    next_id: u64,
    port: Option<Arc<dyn DropLimitPort>>,
    /// The pick-ups whose player left before their Exchange's answer.
    pub(super) orphans: Vec<OrphanPickUp>,
}

/// A pick-up whose player left the instance (the leave's `pending_deadline`, a K145 disconnect for
/// another transaction) before its Exchange's answer. The instance keeps listening for the answer,
/// so the entry is still settled: a refusal offers it again, a commit or an unknown outcome takes it
/// (spec 11.4 "a refused commit releases the lock and nothing changes"; Task 33 ruling).
#[derive(Debug)]
pub(super) struct OrphanPickUp {
    /// The character of the pick-up.
    pub(super) character: ro_util::CharacterId,
    /// Its transaction.
    pub(super) txn: crate::item::TxnId,
    /// The entry it holds.
    pub(super) claim: crate::loot::container::LootClaim,
    /// The writer's answer; `None` once it was read (the input phase made it an input, which this
    /// tick or a later one applies).
    pub(super) done: Option<PickUpAnswer>,
}

/// The writer's answer to a pick-up's Exchange.
pub(super) type PickUpAnswer =
    tokio::sync::oneshot::Receiver<Result<(), crate::item::ItemTxnFailure>>;

impl Instance {
    /// The instance with World's drop-limit port, if its transfer port has one (the server).
    pub(super) fn with_world_drop_limits(mut self) -> Self {
        self.loot.port = self.session.transfers.drop_limits();
        self
    }

    /// The loot boxes of the instance.
    pub fn loot_boxes(&self) -> impl Iterator<Item = (LootBoxId, &LootBox)> {
        self.loot.boxes.iter().map(|(id, b)| (*id, b))
    }

    /// A loot box.
    pub fn loot_box(&self, id: LootBoxId) -> Option<&LootBox> {
        self.loot.boxes.get(&id)
    }

    /// The instance's view of the drop caps.
    pub fn drop_limits(&self) -> &DropLimitView {
        &self.loot.limits
    }

    /// Sends the capped drops to `port` from now on (between ticks; the server wiring: World).
    pub fn set_drop_limit_port(&mut self, port: Arc<dyn DropLimitPort>) {
        self.loot.port = Some(port);
    }

    /// The loot owner of the monster `key` dying now by `killer` (`fpl` §5.1, D-4): the port of the
    /// owner selection over its damage list ([`crate::loot::owner::select`]), drawing from the
    /// monster's stream A in the modes that draw. Players of one party count together, by the party of this
    /// moment (Phase 5 Task 10); the owner also earns the kill for its quests. A time boss draws its owner among
    /// the attackers in range ([`select_random`], K411 (22)).
    pub(super) fn loot_owner(&mut self, key: NpcKey, killer: Option<UnitRef>) -> Option<PlayerId> {
        let flag_on =
            LootSettings::from_mechanics(&self.session.content.mechanics).box_drop_type_on;
        let solo_key_base =
            LootSettings::from_mechanics(&self.session.content.mechanics).solo_group_key_base;
        let npc = self.npcs.get(key)?;
        let npc_pos = npc.unit.position;
        let list: Vec<Damager> = npc
            .ledger
            .entries()
            .filter_map(|entry| {
                let UnitRef::Player(player) = entry.by else {
                    return None;
                };
                // A player that left can neither open the box nor finish a quest (`guessed`).
                let p = &self.players.get(player)?.player;
                Some(Damager {
                    player,
                    id: p.character.0,
                    damage: entry.sum,
                    party: self.party_of(p.character).map(|party| party.id.0),
                    clan: None,
                    nation: p.nation,
                    distance_m: crate::combat::validate::distance_m(npc_pos, p.unit.position),
                    valid: !p.is_dead(),
                })
            })
            .collect();
        let owner_npc = OwnerNpc {
            box_drop_type: npc.box_drop_type,
            mode_switch: 0,
            ai_hp_turn_max: i32::try_from(ro_protocol::facts::TCP_ACTOR_MONSTER_AI_HP_TURN)
                .unwrap_or(0),
            max_health: npc.unit.max_health,
        };
        let last_attacker = match killer {
            Some(UnitRef::Player(p)) => Some(p),
            _ => None,
        };
        // K411 (22): Thunderbreath, the boss of a Thunderbreath time-boss event, unlocks its loot to a random attacker
        // or party; every other monster keeps the table (K140), also Ayaz Ata of a `boss_time` event.
        let is_thunderbreath = self.spawns.point_of(&npc.spawn.point).is_some_and(|point| {
            self.session
                .content
                .events
                .is_thunderbreath_group(&point.group.code)
        });
        let npc = self.npcs.get_mut(key)?;
        if is_thunderbreath {
            return select_random(&list, solo_key_base, &mut npc.unit.streams.a);
        }
        select(
            &list,
            &owner_npc,
            flag_on,
            solo_key_base,
            last_attacker,
            &mut npc.unit.streams.a,
        )
    }

    /// The loot part of the kill credit of the dead monster `key` (`fpl` §5.1): see the module
    /// documentation.
    pub(super) fn drop_loot(&mut self, key: NpcKey, template: NpcId, owner: Option<PlayerId>) {
        let content = Arc::clone(&self.session.content);
        let Some(stat) = content.npc_stats.get(template) else {
            return;
        };
        let Some(box_mode) = stat.box_mode.map(|m| m.value) else {
            tracing::debug!(npc_id = template.0, "no box mode: no drop");
            return;
        };
        let family = stat
            .family_type
            .map(|f| f.value)
            .or_else(|| content.npcs.template(template).map(|t| t.family_type));
        if box_mode == BoxMode::NoDrops
            || family.is_some_and(|f| FAMILIES_WITHOUT_A_BOX.contains(&f))
        {
            return;
        }
        let Some(owner) = owner else {
            return;
        };
        let now = self.tick_at;
        let now_unix_s = i32::try_from(self.clock.unix_millis() / MS_PER_S).unwrap_or(i32::MAX);
        let settings = LootSettings::from_mechanics(&content.mechanics);
        let channel = content
            .channel_rules
            .rule(self.def.zone, self.def.channel)
            .map_or_else(ChannelDrops::default, |r| ChannelDrops {
                all_disabled: r.is_all_drop_disabled,
                items_disabled: r.is_item_drop_disabled,
                gold_disabled: r.is_gold_drop_disabled,
            });
        let Some(npc_pos) = self.npcs.get(key).map(|n| n.unit.position) else {
            return;
        };
        let level = u8::try_from(stat.level.map_or(0, |l| l.value).clamp(0, 255)).unwrap_or(0);
        let drop_npc = DropNpc {
            npc: template,
            level,
            // At the percent of a dungeon's difficulty (Phase 7 Task 11a).
            money: i32::try_from(super::dungeon::at_percent(
                i64::from(stat.money_amount().unwrap_or(0)),
                self.dungeon_percents().1,
            ))
            .unwrap_or(i32::MAX),
            maximum_gold_drop_level: stat
                .maximum_gold_drop_level
                .map_or(DropLevelLimit::Unlimited, |l| l.value),
            premium_limit: &[],
            room_type: ROOM_TYPE_NONE,
        };
        let looters: Vec<PlayerId> = match box_mode {
            BoxMode::PerPlayer => self
                .players
                .iter()
                .filter(|(_, p)| p.player.unit.position.distance(npc_pos) <= PER_PLAYER_RADIUS_CM)
                .map(|(id, _)| id)
                .collect(),
            BoxMode::Shared | BoxMode::NoDrops => vec![owner],
        };
        let mut lists: BTreeMap<PlayerId, Vec<LootEntry>> = BTreeMap::new();
        for looter in looters {
            // The looter's party here, itself among it (Phase 6 Task 6): the gold's party factor and the
            // party-only lottery members read it.
            let party = self.loot_party(looter, npc_pos);
            let reseed = self.rng.next_u32();
            let drops = content_drop(&content);
            let (Some(npc), Some(placed)) = (self.npcs.get_mut(key), self.players.get_mut(looter))
            else {
                continue;
            };
            let p = &placed.player;
            let premiums = &p.premiums;
            // Gate 2 reads every entry of the list, gate 5 the active premium (`fpl` §5.3).
            let premium_kinds: Vec<u8> = premiums.entries().iter().map(|e| e.kind.0).collect();
            let premium = premiums.active().map(|_| LooterPremium {
                types: &premium_kinds,
                drop_percent: premiums.modifiers(&content.premiums).drop_percent(),
            });
            let traits = LooterTraits {
                level: u8::try_from(p.level.clamp(0, 255)).unwrap_or(0),
                zone: p.zone,
                nation: p.nation,
                gear_score: u32::try_from(p.combat.gear_score).unwrap_or(0),
                action_points: u32::try_from(p.action_points).unwrap_or(0),
                party_size: party.len(),
            };
            let looter_input = DropLooter {
                traits,
                premium,
                party: &party,
                increase_drop_rate: p.derived.gear.set.drop_rate,
                rune_drop_bonus: p.derived.gear.rune.drop_rate,
                counter_gate_flag: u8::from(placed.helper_run.is_some()),
                counter_gate_value: p.helper.used_today_wire(),
            };
            let mut streams = LootStreams {
                npc: &mut npc.unit.streams,
                looter_a: &mut placed.player.unit.streams.a,
                reseed,
            };
            match roll::generate(
                &drop_npc,
                &looter_input,
                drops,
                &mut self.loot.limits,
                &mut streams,
                &settings,
                channel,
                now_unix_s,
            ) {
                Ok(entries) => {
                    lists.insert(
                        looter,
                        entries.into_iter().map(LootEntry::available).collect(),
                    );
                }
                Err(closed) => tracing::debug!(npc_id = template.0, ?closed, "no drop"),
            }
        }
        self.report_drop_limits();
        let contents = match box_mode {
            BoxMode::PerPlayer => BoxContents::PerPlayer(lists),
            BoxMode::Shared | BoxMode::NoDrops => {
                let Some(entries) = lists.remove(&owner) else {
                    return;
                };
                BoxContents::Shared(entries)
            }
        };
        self.spawn_loot_box(key, template, owner, contents, &settings, now);
    }

    /// Creates the box of `contents` for the dead monster `key` and files it (a dynamic actor).
    fn spawn_loot_box(
        &mut self,
        key: NpcKey,
        template: NpcId,
        owner: PlayerId,
        contents: BoxContents,
        settings: &LootSettings,
        now: Instant,
    ) {
        // The owner's party at the death (`fpl` §5.5, Phase 6 Task 6).
        let (owner_party, loot_list) = self.loot_rights(owner);
        let Some(npc) = self.npcs.get(key) else {
            return;
        };
        let Some(placed) = self.players.get(owner) else {
            return;
        };
        let bound = self
            .session
            .content
            .npcs
            .template(template)
            .map_or(0.0, |t| t.pawn_capsule_radius_cm);
        let position = toward(
            npc.unit.position,
            placed.player.unit.position,
            bound + BOX_OFFSET_CM,
        );
        let life = self
            .session
            .content
            .npcs
            .template(template)
            .and_then(|t| template_life(t.box_life.0, template))
            .unwrap_or(settings.box_life);
        let instigator = npc.net.net_guid;
        let victim_at = npc.unit.position;
        let owner_name = placed.player.name.clone();
        self.loot.next_id = self.loot.next_id.saturating_add(1);
        let id = LootBoxId(self.loot.next_id);
        let net_guid = self.allocate_box_guid();
        let bx = LootBox {
            id,
            position,
            victim_at,
            monster: key,
            instigator,
            template,
            owner: Some(owner),
            owner_name,
            owner_party,
            loot_list,
            contents,
            created_at: now,
            owner_until: deadline(now, settings.ownership, now),
            expires_at: deadline(now, life, now),
            life,
            restarted: false,
            is_magic_opened: false,
            box_type: 0,
            net_guid,
        };
        tracing::debug!(box_id = id.0, npc_id = template.0, "loot box appears");
        self.loot.boxes.insert(id, bx);
        self.file_dynamic(UnitRef::LootBox(id));
    }

    /// The NetGUID of a new box from the world's cache, and the archetype of `DropBox_C` at the
    /// first box; [`NetGuid::NULL`] without a world (the box is not replicated).
    fn allocate_box_guid(&mut self) -> NetGuid {
        let Some(zone) = self.zone.as_deref_mut() else {
            return NetGuid::NULL;
        };
        let allocated = zone
            .dynamic
            .ensure_archetype(DynamicKind::LootBox, &mut zone.cache)
            .map_err(|error| error.to_string())
            .and_then(|_| zone.cache.assign_dynamic().map_err(|e| e.to_string()));
        allocated.unwrap_or_else(|error| {
            tracing::error!(%error, "loot box without a NetGUID: not replicated");
            NetGuid::NULL
        })
    }

    /// Hands the drop caps' increments to World, or, without World, takes them as answered.
    fn report_drop_limits(&mut self) {
        let increments = self.loot.limits.take_increments();
        for increment in increments {
            let queued = match &self.loot.port {
                Some(port) => {
                    let queued = port.report(self.id, increment);
                    if !queued {
                        tracing::warn!(
                            item_id = increment.item.0,
                            "drop limit report not queued: the pending item clears here"
                        );
                    }
                    queued
                }
                // Without World the view's counts (the increment included) are the server's.
                None => false,
            };
            if !queued {
                self.loot.limits.settle_locally(increment.item);
            }
        }
    }

    /// Apply of [`super::InstanceInput::DropLimitCounts`]: World's counts of `item`; `own` when they
    /// answer this instance's increment.
    pub(super) fn drop_limit_counts(&mut self, item: ItemId, counts: DropCounts, own: bool) {
        self.loot.limits.apply_world(item, counts, own);
    }

    /// Compute: the boxes whose life ended at `now`.
    pub(super) fn compute_loot(&self, now: Instant, out: &mut Vec<Effect>) {
        for (id, bx) in &self.loot.boxes {
            if bx.is_expired(now) {
                out.push(Effect::LootBoxExpired { id: *id });
            }
        }
    }

    /// Apply of [`Effect::LootBoxExpired`]: the box closes for its observers (`Destroyed`) and goes;
    /// a pick-up still pending keeps its claim and settles against nothing.
    pub(super) fn expire_loot_box(&mut self, id: LootBoxId) {
        if !self
            .loot
            .boxes
            .get(&id)
            .is_some_and(|b| b.is_expired(self.tick_at))
        {
            return;
        }
        self.unfile_dynamic(UnitRef::LootBox(id));
        self.loot.boxes.remove(&id);
        self.loot.windows.retain(|_, b| *b != id);
        tracing::debug!(box_id = id.0, "loot box disappears");
    }
}

/// The content the generator reads.
fn content_drop(content: &ro_content::Content) -> DropContent<'_> {
    DropContent {
        tables: &content.drops,
        limits: &content.drop_limits,
    }
}

/// `from` moved toward `to` by `by` cm in the horizontal plane (the box placement, `fpl` §5.1);
/// the height stays the monster's (we have no ground probe: the body's +25.0 of a failed probe is
/// not applied, registered).
fn toward(from: Vec3, to: Vec3, by: f32) -> Vec3 {
    let flat = Vec3::new(to.x - from.x, to.y - from.y, 0.0);
    let length = flat.length();
    if !length.is_finite() || length <= f32::EPSILON {
        return from;
    }
    from + flat / length * by
}

/// A template's `box_life` (seconds, registered) as a life, held to the `LootBoxLifeMs` key range
/// (logged; fix round 1 of the task review, m-6: a template value no `Instant` reaches must not end
/// the instance); `None` for 0 or a value that is no duration.
fn template_life(seconds: f32, template: NpcId) -> Option<Duration> {
    if !(seconds.is_finite() && seconds > 0.0) {
        return None;
    }
    let (minimum_ms, maximum_ms) = MechanicKey::LootBoxLifeMs.range();
    let raw_ms = f64::from(seconds) * MS_PER_SECOND;
    let held = raw_ms.clamp(minimum_ms, maximum_ms);
    if !(minimum_ms..=maximum_ms).contains(&raw_ms) {
        tracing::error!(
            npc_id = template.0,
            box_life_s = f64::from(seconds),
            held_ms = held,
            "template box_life outside the LootBoxLifeMs range: held to it"
        );
    }
    Duration::try_from_secs_f64(held / MS_PER_SECOND).ok()
}

/// The box drop type of a new body (`fpl` §5.2; Task 18's spawn path).
pub(super) fn box_drop_type_at_spawn(
    title: i32,
    settings: &LootSettings,
    stream_b: &mut FRandomStream,
) -> u8 {
    box_type::at_spawn(
        title,
        settings.box_drop_type_on,
        stream_b,
        BoxTypeRoll {
            low_max: settings.box_type_low_roll_max,
            middle_span: settings.box_type_middle_roll_span,
        },
    )
}
