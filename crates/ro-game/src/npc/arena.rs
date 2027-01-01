//! The NPC arena of an instance (spec 9.2): the spawned NPCs in a generational slot map, so a key of
//! a removed NPC resolves to nothing, also after its slot was reused.
//!
//! A body is created once per spawn slot ([`crate::effect::Effect::SpawnNpc`]) and revived in place
//! at every respawn ([`Npc::revive`]): the arena entry, its key and its actor id stay (the plan's
//! registered guess "the respawn reuses the actor", `docs/phase-3/hdko-npc-ai.md` §5.2). Only a body
//! that never respawns is removed ([`crate::effect::Effect::DespawnNpc`]). Every change happens in
//! the apply phase (R-ARCH-2).

use std::collections::HashMap;
use std::time::Instant;

use ro_content::{Placement, SpawnPointId};
use ro_util::NpcId;
use slotmap::SlotMap;

use crate::ai::{AiClocks, AiMemory, AiState};
use crate::buff::BuffSet;
use crate::combat::DamageLedger;
use crate::movement::SpeedModifiers;
use crate::npc::NpcNet;
use crate::posture::Posture;
use crate::unit::{ActorId, AsUnit, CombatState, Faction, Life, Motion, Unit};

slotmap::new_key_type! {
    /// Arena key of a spawned NPC inside one instance (spec 9.2). The content id of what it is stays
    /// [`NpcId`]; the key is never used on the network or in the database.
    pub struct NpcKey;
}

/// The spawn slot a body belongs to: its point and the entry of the point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnSlot {
    /// The spawn point.
    pub point: SpawnPointId,
    /// The entry's position among the point's spawnable entries (`entry_number` order).
    pub entry: u16,
}

/// Where a body is in its life cycle beyond [`Life`]: the corpse and the wait for the respawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcLife {
    /// Alive.
    Alive,
    /// Dead; the body stays until `until` (`DisappearTime`).
    Corpse {
        /// When the corpse time ends.
        until: Instant,
    },
    /// The corpse is gone; the body comes back at `at`.
    AwaitingRespawn {
        /// When the respawn is due (stamped once, in the apply of the death).
        at: Instant,
    },
}

/// The vitals a body spawns and respawns with: the stat row's maxima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vitals {
    /// Maximum HP (`npc_stat.maximum_health`).
    pub max_health: i32,
    /// Maximum MP (`npc_stat.maximum_mana`; 0 while not observed, as the TCP entry of a level NPC).
    pub max_mana: i32,
}

/// A spawned NPC (spec 9.1): the shared [`Unit`] core and what only NPCs have.
#[derive(Debug, Clone, PartialEq)]
pub struct Npc {
    /// The unit core: position, vitals, life, combat, buffs.
    pub unit: Unit,
    /// What the NPC is (`content.npc_template`, `content.npc_stat`).
    pub template: NpcId,
    /// The spawn slot it belongs to.
    pub spawn: SpawnSlot,
    /// Its runtime actor id (K94 P5), kept across respawns.
    pub actor_id: ActorId,
    /// Its life cycle: alive, corpse, awaiting the respawn.
    pub life: NpcLife,
    /// Its behaviour state (Task 21).
    pub ai: AiState,
    /// Who damaged it in this body life (Tasks 21, 24).
    pub ledger: DamageLedger,
    /// Its wire state: NetGUIDs and movement broadcast (Task 20).
    pub net: NpcNet,
    /// The phase of its think and wander clocks, drawn at every spawn and respawn.
    pub clocks: AiClocks,
    /// The bookkeeping of its AI beside the state (Task 21), reset at every spawn and respawn.
    pub memory: AiMemory,
    /// The reward funnel of this body life, once it ran (Task 26): the latch of
    /// [`crate::effect::Effect::KillCredit`], cleared at the respawn.
    pub credited: Option<crate::death::Credited>,
    /// `m_BoxDropType` (Task 30, `fpl` §5.2): rolled from the title when the body is created
    /// ([`crate::loot::box_type`]); the loot owner's mode and the value of the 0x03/0x05 entry.
    pub box_drop_type: u8,
    /// The stream that draws the montage index of each basic swing (G-P3-70,
    /// [`Npc::draw_basic_attack_variant`]): the server's own, apart from the client's two combat
    /// streams so it changes none of their draws. Seeded by the spawn's apply from the low half of
    /// the stream seed the instance's RNG drew (no extra draw); kept across respawns, as the combat
    /// streams are; advanced in apply only.
    pub montage_stream: crate::random_stream::FRandomStream,
    /// What its dungeon marked it as on the official list of action points (K324; Phase 7's dungeons set
    /// it), kept across respawns; Thalgor is known by its template
    /// ([`crate::progression::action_points::ListedBoss::of`]).
    pub listed_boss: Option<crate::progression::action_points::ListedBoss>,
    /// The values a GM set on this body (`SetTargetAttackRateDeffence`, `SetTargetResistances`; Phase 8
    /// Task 22c, [`crate::gm::target`]): they lie over the stat row until the body dies, cleared at the
    /// respawn; never saved.
    pub gm_values: crate::gm::target::GmValues,
    /// The guard tower this body is (its point's `ro_content::GuardTower`, Phase 11 BATCH21-M), set by the spawn's
    /// apply with its faction; `None` for every other body. Its AI is [`crate::ai::tower`].
    pub guard: Option<ro_content::GuardTower>,
    /// The `InitNpcClinet` this body's actor gets after its open (a guard tower: its `NpcType` is what the client's
    /// `isGuardTower()` reads, RE 924a958e6; Phase 11 BATCH21-M), set by the spawn's apply; `None` for every other body,
    /// which gets none.
    pub init: Option<NpcInit>,
}

/// The values of a spawned body's `InitNpcClinet` (`MMOPlayerController_C.InitNpcClinet(NPC, NpcName, NpcType,
/// SellingGrup, NpcLevel, NpcTitle, BoxDropType)`, the parameter order RE 924a958e6 read from the live vtable: the impl
/// writes `NpcType` to the NPC's `+0xF14`, `SellingGrup` to `+0xF18`, `BoxDropType` to `+0xF1C`, `NpcTitle` to
/// `+0xF2C` and `NpcLevel` to `+0x1061`), from its stat row at the spawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcInit {
    /// `NpcName`: the stat row's name, else the template's.
    pub name: String,
    /// `NpcType` (`npc_stat.npc_type`): 62 or 63 makes the client's `isGuardTower()` true.
    pub npc_type: u8,
    /// `SellingGrup` (`npc_stat.selling_group`; none: 0, no shop).
    pub selling_group: i32,
    /// `NpcLevel` (`npc_stat.level`).
    pub level: i32,
    /// `NpcTitle` (`npc_stat.title`, else the template's).
    pub title: i32,
    /// `BoxDropType`: the body's own, rolled at its spawn.
    pub box_drop_type: u8,
}

impl Npc {
    /// A new body of `template` at `placement`, alive with full vitals.
    pub(crate) fn spawned(
        template: NpcId,
        spawn: SpawnSlot,
        actor_id: ActorId,
        vitals: Vitals,
        placement: Placement,
        clocks: AiClocks,
        net: NpcNet,
    ) -> Self {
        Self {
            unit: Unit {
                position: placement.location_cm,
                yaw_deg: placement.rotation.yaw_deg,
                health: vitals.max_health,
                max_health: vitals.max_health,
                mana: vitals.max_mana,
                max_mana: vitals.max_mana,
                // NPC speeds come from the AI profile (Task 21); the player modifiers stay neutral.
                speed: SpeedModifiers::default(),
                motion: Motion::default(),
                faction: Faction::MONSTER,
                life: Life::Alive,
                combat: CombatState::default(),
                buffs: BuffSet::default(),
                posture: Posture::Standing,
                // Seeded by the spawn's apply from the instance's RNG (Task 24).
                streams: crate::random_stream::UnitStreams::default(),
                // Started by the spawn's apply (Task 29).
                next_regen_at: None,
            },
            template,
            spawn,
            actor_id,
            life: NpcLife::Alive,
            ai: AiState::Idle {
                since: clocks.born_at,
            },
            ledger: DamageLedger::default(),
            net,
            memory: AiMemory::born(&clocks, placement.location_cm),
            clocks,
            credited: None,
            box_drop_type: 0,
            // Seeded by the spawn's apply from the instance's RNG (G-P3-70).
            montage_stream: crate::random_stream::FRandomStream::default(),
            listed_boss: None,
            gm_values: crate::gm::target::GmValues::default(),
            // Set by the spawn's apply for a guard tower.
            guard: None,
            init: None,
        }
    }

    /// Whether the body is alive.
    pub fn is_alive(&self) -> bool {
        self.life == NpcLife::Alive
    }

    /// The death of the body at `now` (apply of the kill): a corpse until `corpse_until`, HP 0, its
    /// motion stopped (a corpse does not slide: its movement broadcast sends one settled state, Task
    /// 20). `false`, and nothing changes, when the body is not alive: a second kill of the same body
    /// does nothing (the per-death latch).
    pub(crate) fn die(&mut self, now: Instant, corpse_until: Instant) -> bool {
        if !self.is_alive() {
            return false;
        }
        self.life = NpcLife::Corpse {
            until: corpse_until,
        };
        self.unit.life = Life::Dead { since: now };
        self.unit.health = 0;
        self.unit.reset_motion();
        self.ai = AiState::Dead;
        true
    }

    /// The respawn: the same body comes back at `placement` with the reset list taken from HDKO
    /// (`hdko/game/unit/Monster.cpp:24-46`, `docs/phase-3/hdko-npc-ai.md` §5.4 item 3): HP and MP
    /// full, alive, the behaviour state at rest, target, swing times and cooldowns cleared, the
    /// damage ledger cleared (here, not at the death, so the kill credit could still read it),
    /// buffs and over-time slots removed, standing, a new placement and new clock phases. The
    /// scripted-turn counters of K140 U-1 do not exist yet (inert in Phase 3); the movement state is
    /// forgotten so the first move after the respawn starts from the new placement, and the movement
    /// broadcast announces the new placement (Task 20); the AI memory starts over (Task 21: new
    /// clocks, an empty strike, a new decision stream). The NetGUIDs stay: the actor is the same.
    pub(crate) fn revive(&mut self, placement: Placement, clocks: AiClocks) {
        let unit = &mut self.unit;
        unit.position = placement.location_cm;
        unit.yaw_deg = placement.rotation.yaw_deg;
        unit.health = unit.max_health;
        unit.mana = unit.max_mana;
        unit.reset_motion();
        unit.life = Life::Alive;
        unit.combat = CombatState::default();
        unit.buffs = BuffSet::default();
        unit.posture = Posture::Standing;
        self.life = NpcLife::Alive;
        self.ai = AiState::Idle {
            since: clocks.born_at,
        };
        self.ledger.clear();
        self.credited = None;
        // A GM's values belonged to the body that died (Phase 8 Task 22c).
        self.gm_values = crate::gm::target::GmValues::default();
        self.memory = AiMemory::born(&clocks, placement.location_cm);
        self.clocks = clocks;
        self.net.moves.placed();
    }
}

impl AsUnit for Npc {
    fn unit(&self) -> &Unit {
        &self.unit
    }

    fn unit_mut(&mut self) -> &mut Unit {
        &mut self.unit
    }
}

/// The spawned NPCs of an instance, with an index by actor id (the zone TCP requests name an NPC
/// by it, Task 20); a body's actor id never changes.
#[derive(Debug, Default)]
pub struct NpcArena {
    npcs: SlotMap<NpcKey, Npc>,
    by_actor_id: HashMap<u64, NpcKey>,
}

impl NpcArena {
    /// The NPC of `key`, if it still exists.
    pub fn get(&self, key: NpcKey) -> Option<&Npc> {
        self.npcs.get(key)
    }

    /// The NPC of `key`, to change (apply phase only).
    pub(crate) fn get_mut(&mut self, key: NpcKey) -> Option<&mut Npc> {
        self.npcs.get_mut(key)
    }

    /// Adds a body (apply phase only).
    pub(crate) fn insert(&mut self, npc: Npc) -> NpcKey {
        let actor_id = npc.actor_id.get();
        let key = self.npcs.insert(npc);
        self.by_actor_id.insert(actor_id, key);
        key
    }

    /// Removes a body (apply phase only); its key is stale from now on.
    pub(crate) fn remove(&mut self, key: NpcKey) -> Option<Npc> {
        let npc = self.npcs.remove(key)?;
        self.by_actor_id.remove(&npc.actor_id.get());
        Some(npc)
    }

    /// The NPC whose runtime actor id is `actor_id`, with its key.
    pub fn by_actor_id(&self, actor_id: u64) -> Option<(NpcKey, &Npc)> {
        let key = *self.by_actor_id.get(&actor_id)?;
        self.npcs.get(key).map(|npc| (key, npc))
    }

    /// The NPCs with their keys, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (NpcKey, &Npc)> {
        self.npcs.iter()
    }

    /// The NPCs with their keys, to change (apply phase only); a body's actor id must not change.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (NpcKey, &mut Npc)> {
        self.npcs.iter_mut()
    }

    /// Number of NPCs, alive or not.
    pub fn len(&self) -> usize {
        self.npcs.len()
    }

    /// Whether the arena holds no NPC.
    pub fn is_empty(&self) -> bool {
        self.npcs.is_empty()
    }
}
