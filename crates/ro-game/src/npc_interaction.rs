//! The NPC interaction gate (plan Phase 3 Task 23, study S15; `docs/phase-3/hdko-npc-ai.md` §7.3):
//! one gate for every request that names an NPC. Buy, sell and the repair of Task 22 pass it now; a
//! chest request that names an NPC (Task 30) passes it too (study S16), the bank (Phase 4 Task 8) and
//! the quest requests (Phase 5 Task 9a);
//! the other NPC functions join it in their phases.
//!
//! Rise opens an NPC's window on the client alone, from `InitNpcClinet.NpcType`; the server only
//! sees the function requests, each carrying the client's reference to the NPC. [`gate`] checks,
//! in this order:
//!
//! 1. The reference resolves to a placed `NPC_C` of this level with an init seed, as
//!    `ServerGetNpcClinet` resolves it (`zone::level_actors`): it is never trusted.
//! 2. The player is alive and not busy ([`Player::is_busy`], the one predicate every gate shares;
//!    a pending Exchange counts as busy), and its zone transfer is not under way
//!    ([`InstancePlayer::transfer_pending`]): a player that is leaving the instance is served by no
//!    NPC, so nothing an NPC does can lower its gold between a gate's cost check and the charge at
//!    World's answer (Task 23 review I-2).
//! 3. The player stands within `NpcInteractionRangeCm` of the NPC (1100 cm, `guessed (HDKO)`:
//!    `kMaxNpcRange` 11 m, `hdko/game/common/constants/Trade.h:365`; session B `#b8` tries at 15 m
//!    and bounds it only from above; the bank's own range is read, `udp.bank.range_cm`), measured in 3D from the server's position of the player to
//!    the NPC's placement.
//! 4. The NPC's type allows the function ([`NpcFunction::allows`]).
//!
//! The gate is read-only (compute or the read part of an apply handler, R-ARCH-2); each refusal is
//! a typed [`InteractionRefusal`] and the caller decides the answer.
//!
//! Inspiration (K138, structure only): HDKO `game/systems/NpcShopSystem.cpp:48-78` (the NPC gate)
//! and `docs/server/NpcEventSystem.md` "Entry gates": HDKO's "busy" predicate lives on the player
//! entity and is shared by every gate.

use glam::Vec3;
use ro_content::{CmKey, MechanicSettings, SellingGroupId};
use ro_protocol::facts;
use ro_protocol::ue::ObjectRef;
use ro_util::NpcId;

use crate::instance::{InstancePlayer, InstanceView};
use crate::player::Player;
use crate::unit::LevelActorIndex;
use crate::zone::channel_info::fact_u32;

/// `InitNpcClinet.NpcType` of a merchant (`udp.npc_type.merchant`).
const NPC_TYPE_MERCHANT: i64 = facts::UDP_NPC_TYPE_MERCHANT;
/// `InitNpcClinet.NpcType` of a potion merchant (`udp.npc_type.potion_merchant`).
const NPC_TYPE_POTION_MERCHANT: i64 = facts::UDP_NPC_TYPE_POTION_MERCHANT;
/// `InitNpcClinet.NpcType` of a banker (`udp.npc_type.banker`).
const NPC_TYPE_BANKER: i64 = facts::UDP_NPC_TYPE_BANKER;
/// How far from a banker the bank serves (`udp.bank.range_cm`, read from the official handlers).
const BANK_RANGE_CM: u32 = fact_u32(facts::UDP_BANK_RANGE_CM);

/// The client's reference to an NPC (`ShopNpc` of the shop requests): a NetGUID or a path, never
/// trusted until [`gate`] resolves it.
#[derive(Debug, Clone, PartialEq)]
pub struct NpcActorRef(pub ObjectRef);

/// What a request asks an NPC for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcFunction {
    /// Buying from or selling to its shop list (Task 23).
    Shop,
    /// Repairing an item (`EquipItemRepair`, `InventoryRepair`; Task 22).
    Repair,
    /// Opening a chest item at an NPC (`Server_ExchangeItemRun`, Task 30).
    Chest,
    /// The bank of the account (`ServerBankaIslem`, `BankaGoldIslemServer`; Phase 4 Task 8).
    Bank,
    /// Accepting or turning in a quest (`AcceptQuest`, `TurnInQuest`; Phase 5 Task 9a).
    Quest,
    /// Taking an entry out of the My Orders box (`ServerGetOfflineInventorySlotItem`, Phase 6 Task 16b).
    MyOrders,
}

impl NpcFunction {
    /// Whether an NPC of `npc_type` (`InitNpcClinet.NpcType`) serves the function: the shop is a
    /// merchant's (22) or a potion merchant's (21), the two types the client opens a shop window
    /// for (`npc_stat.md`, the facts `udp.npc_type.*`). The repair is served by the same two
    /// (`guessed (HDKO)`: `game/systems/NpcShopSystem.cpp:411` repairs at its merchant 21 and its
    /// tinker 22; which Rise NPC opens the repair window was not read, G-P3-58).
    pub fn allows(self, npc_type: u8) -> bool {
        match self {
            // Which NPC opens a chest was not read: every NPC type serves it (guessed, Task 30).
            // Neither was it read which NPC opens the box (`guessed`): the client sends its shop NPC.
            Self::Chest | Self::MyOrders => true,
            // Which NPC starts or ends which quest is in the registrations, not in its type.
            Self::Quest => true,
            Self::Bank => i64::from(npc_type) == NPC_TYPE_BANKER,
            Self::Shop | Self::Repair => {
                let npc_type = i64::from(npc_type);
                npc_type == NPC_TYPE_MERCHANT || npc_type == NPC_TYPE_POTION_MERCHANT
            }
        }
    }

    /// The range of the function in cm: the chest's is the loot range (`LootRangeCm`, K159), the
    /// bank's the official one (`udp.bank.range_cm`), the others' the NPC interaction range
    /// (`NpcInteractionRangeCm`, K146).
    pub fn range_cm(self, settings: &MechanicSettings) -> u32 {
        match self {
            Self::Chest => settings.cm(CmKey::LootRangeCm),
            Self::Bank => BANK_RANGE_CM,
            Self::Shop | Self::Repair | Self::Quest | Self::MyOrders => {
                settings.cm(CmKey::NpcInteractionRangeCm)
            }
        }
    }
}

/// A placed NPC of the level that a request names, as the gate resolved it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedNpc {
    /// Its place among the level actors.
    pub index: LevelActorIndex,
    /// Its NPC id (`npc_stat.npc_id`).
    pub npc: NpcId,
    /// Where the level places it.
    pub position: Vec3,
    /// `InitNpcClinet.NpcType`.
    pub npc_type: u8,
    /// `InitNpcClinet.SellingGrup`: the shop list it sells.
    pub selling_group: SellingGroupId,
}

/// Why the gate refused a request. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum InteractionRefusal {
    /// The reference names no seeded `NPC_C` of this level (or one without a placement).
    #[error("the reference names no NPC of the level")]
    UnknownNpc,
    /// The player is dead.
    #[error("the player is dead")]
    Dead,
    /// The player is busy ([`Player::is_busy`]) or its zone transfer is under way.
    #[error("the player is busy")]
    Busy,
    /// The player stands farther than the function's range from the NPC.
    #[error("the player is {distance_cm} cm from the NPC, beyond {range_cm} cm")]
    OutOfRange {
        /// The 3D distance in cm.
        distance_cm: f32,
        /// The function's range ([`NpcFunction::range_cm`]).
        range_cm: u32,
    },
    /// The NPC's type does not serve the function.
    #[error("an NPC of type {npc_type} does not serve the request")]
    WrongFunction {
        /// `InitNpcClinet.NpcType`.
        npc_type: u8,
    },
}

/// The placed NPC `npc` names in the instance `view`: a seeded `NPC_C` of this level with a
/// placement; `None` for anything else.
pub fn resolve(npc: &NpcActorRef, view: &InstanceView<'_>) -> Option<PlacedNpc> {
    let zone = view.zone()?;
    let index = zone.level_actors.npc_of_request(&zone.cache, &npc.0)?;
    let actor = zone.level_actors.get(index)?;
    let seed = actor.npc.as_ref()?.seed.as_ref()?;
    Some(PlacedNpc {
        index: LevelActorIndex::new(index)?,
        npc: seed.npc_id,
        position: actor.position?,
        npc_type: seed.npc_type,
        selling_group: SellingGroupId(seed.selling_group),
    })
}

/// The interaction gate (module documentation): the placed NPC `npc` names, once the instance's
/// player `who` may use its `function`.
///
/// # Errors
/// [`InteractionRefusal`], the first check that failed.
pub fn gate(
    who: &InstancePlayer,
    npc: &NpcActorRef,
    function: NpcFunction,
    view: &InstanceView<'_>,
    settings: &MechanicSettings,
) -> Result<PlacedNpc, InteractionRefusal> {
    let placed = resolve(npc, view).ok_or(InteractionRefusal::UnknownNpc)?;
    check(who, &placed, function, settings)?;
    Ok(placed)
}

/// Checks 2 to 4 of the gate for an NPC already resolved.
///
/// # Errors
/// [`InteractionRefusal`], the first check that failed.
pub fn check(
    who: &InstancePlayer,
    npc: &PlacedNpc,
    function: NpcFunction,
    settings: &MechanicSettings,
) -> Result<(), InteractionRefusal> {
    let player: &Player = &who.player;
    if player.is_dead() {
        return Err(InteractionRefusal::Dead);
    }
    if player.is_busy() || who.transfer_pending() {
        return Err(InteractionRefusal::Busy);
    }
    let range_cm = function.range_cm(settings);
    let distance_cm = player.unit.position.distance(npc.position);
    // Compared in f64, where both are exact; a distance that is not a number is not within reach.
    let within = f64::from(distance_cm) <= f64::from(range_cm);
    if !within {
        return Err(InteractionRefusal::OutOfRange {
            distance_cm,
            range_cm,
        });
    }
    if !function.allows(npc.npc_type) {
        return Err(InteractionRefusal::WrongFunction {
            npc_type: npc.npc_type,
        });
    }
    Ok(())
}
