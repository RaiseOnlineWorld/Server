//! The NPC shop and the test shop (plan Phase 3 Task 23; K55, K59, K129, K141; spec 11.4).
//!
//! **Requests (R3-03, verified).** c2s `SendServerShopBuying(BuyingPacket{ItemId, Count}[],
//! ShopNpc)` and `SendServerShopSelling(SellinPacket{ItemId, slot, Count, ItemRuinSlot}[],
//! ShopNpc)` on the pawn; `Server_GetFreeShop()` and `Server_TestShopGiveRewardItem(ItemId,
//! iRewardCount)` on the controller's `SocialSystemComponent` ([`ShopRpc`]). Opening a shop needs no
//! server step: the client has `SellingGrup` from `InitNpcClinet` and the list in its own table
//! (HDKO's "shop open" reply, tariff, buy-back and loyalty shops are not taken, `npcst` §9 item 12).
//!
//! **The order of the checks** (study S15, taken from HDKO's structure; within a line the client
//! bodies' order): the request's shape (empty, slots, duplicates, the number of lines) → the
//! interaction gate ([`crate::npc_interaction`]: the NPC, the player's state, the distance, the NPC's
//! type) → the list of the NPC's `selling_group` → the ported check of every line ([`buy::check`],
//! [`sell::check`]) → one Exchange planned by the item core, which checks the weight, the gold, the
//! carry cap and the free slots once more against what pending exchanges hold back. Nothing is
//! applied before every line has passed, and the Exchange is applied only after its commit (D-1).
//!
//! **Answers.** A purchase that committed: `ChangeGoldClinetSend(Type 1, cost, balance)`, then
//! `ClientReceiveLoot(slot, false)` for each inventory slot it filled (official session 2026-12-12:
//! both purchases were delivered with `ClientReceiveLoot`, the same RPC as loot,
//! `official-session-mining.md` §11). A sale that committed: `UpdateInventoryNativeRobItemClinet`
//! for each slot, then `ChangeGoldClinetSend(Type 2, gain, balance)` (observed). A refusal:
//! `BuyingError(code)` or `SellingError(code)` with the client's own codes ([`ShopRefusal`]), or
//! `NpcMesafeError()` for a player beyond the NPC's range. Every refusal is logged at `debug` with
//! its own cause (HDKO hid four causes behind one "busy" code), and a refusal a client that follows
//! its own view never sends is recorded (R-SEC-3).

pub mod buy;
pub mod price;
mod refusal;
pub mod sell;
pub mod test_shop;
pub mod wire;

pub use refusal::{ShopRefusal, ShopSide, refused};

use glam::Vec3;
use ro_content::SellingGroupId;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{BuyingPacket, SellinPacket};
use ro_util::{ItemId, NpcId};

use crate::item::{Container, SlotRef};
use crate::npc_interaction::PlacedNpc;
use crate::player::Player;
use crate::unit::UnitRef;

/// The most pieces one line of a purchase or a sale names: the immediate `0x270E` of both client
/// checks (`Count - 1 > 0x270E` refuses, `0x145798D70`, `0x14579ADA0`), part of the verified port
/// (porting rule 6), equal to the stack maximum (`inventory.stack_maximum`).
pub const MAX_PIECES: i32 = 9999;

/// The NPC a purchase or a sale is made with, resolved from the placed merchant the request names
/// (a level actor) and its `npc_stat.selling_group` (`InitNpcClinet.SellingGrup`) by the
/// interaction gate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShopNpc {
    /// The merchant (a placed level actor).
    pub actor: UnitRef,
    /// Its NPC id: the counterpart of the economy log (K133).
    pub npc: NpcId,
    /// Where it stands.
    pub position: Vec3,
    /// The shop list it sells.
    pub selling_group: SellingGroupId,
}

impl From<&PlacedNpc> for ShopNpc {
    fn from(placed: &PlacedNpc) -> Self {
        Self {
            actor: UnitRef::Level(placed.index),
            npc: placed.npc,
            position: placed.position,
            selling_group: placed.selling_group,
        }
    }
}

/// One line of a purchase: the item and the pieces as sent; the count is checked by
/// [`buy::check`] in the body's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuyLine {
    /// The item.
    pub item: ItemId,
    /// The pieces as sent.
    pub count: i32,
}

/// A purchase whose shape is checked: not empty, no more lines than the inventory has slots. Lines
/// with `ItemId` 0 are left out, as the client's check skips them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuyRequest {
    lines: Vec<BuyLine>,
}

impl BuyRequest {
    /// The purchase of the `BuyingPacket` elements of `SendServerShopBuying`.
    ///
    /// # Errors
    /// [`ShopRefusal::EmptyRequest`], [`ShopRefusal::TooManyLines`].
    pub fn from_wire(packets: &[BuyingPacket]) -> Result<Self, ShopRefusal> {
        let lines: Vec<BuyLine> = packets
            .iter()
            .filter(|packet| packet.item_id != 0)
            .map(|packet| BuyLine {
                item: ItemId(packet.item_id),
                count: packet.count,
            })
            .collect();
        check_shape(lines.len())?;
        Ok(Self { lines })
    }

    /// The lines, in the order sent.
    pub fn lines(&self) -> &[BuyLine] {
        &self.lines
    }
}

/// One line of a sale: the item the client says is in the inventory slot, and the pieces as sent;
/// the client's rune data (`ItemRuinSlot`) is ignored in favour of the server's item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SellLine {
    /// The item the client names.
    pub item: ItemId,
    /// The inventory slot.
    pub at: SlotRef,
    /// The pieces as sent.
    pub count: i32,
}

/// A sale whose shape is checked: not empty, every slot an inventory slot and named once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SellRequest {
    lines: Vec<SellLine>,
}

impl SellRequest {
    /// The sale of the `SellinPacket` elements of `SendServerShopSelling`.
    ///
    /// # Errors
    /// [`ShopRefusal::EmptyRequest`], [`ShopRefusal::TooManyLines`], [`ShopRefusal::BadSlot`],
    /// [`ShopRefusal::DuplicateSlot`].
    pub fn from_wire(packets: &[SellinPacket]) -> Result<Self, ShopRefusal> {
        let mut lines: Vec<SellLine> = Vec::with_capacity(
            packets
                .len()
                .min(usize::from(Container::Inventory.slot_count())),
        );
        for packet in packets.iter().filter(|packet| packet.item_id != 0) {
            check_shape(lines.len().saturating_add(1))?;
            let at = u16::try_from(packet.slot)
                .ok()
                .and_then(|index| SlotRef::new(Container::Inventory, index))
                .ok_or(ShopRefusal::BadSlot(packet.slot))?;
            if lines.iter().any(|line| line.at == at) {
                return Err(ShopRefusal::DuplicateSlot(at));
            }
            lines.push(SellLine {
                item: ItemId(packet.item_id),
                at,
                count: packet.count,
            });
        }
        check_shape(lines.len())?;
        Ok(Self { lines })
    }

    /// The lines, in the order sent.
    pub fn lines(&self) -> &[SellLine] {
        &self.lines
    }
}

/// A request holds at least one line and at most as many as the inventory has slots: the client's
/// purchase check refuses more lines than free slots (`0x145798D70`, code 7), and a sale cannot name
/// more distinct slots.
fn check_shape(lines: usize) -> Result<(), ShopRefusal> {
    if lines == 0 {
        return Err(ShopRefusal::EmptyRequest);
    }
    if lines > usize::from(Container::Inventory.slot_count()) {
        return Err(ShopRefusal::TooManyLines(lines));
    }
    Ok(())
}

/// The owner controller's flag `OPEN(+0x13B2)` that both client checks test (code 111): a field
/// without a reflected name, so an input of value 0 until its writer is read (porting rule 7; no
/// behaviour hangs on it).
fn owner_controller_blocked(_player: &Player) -> bool {
    false
}

/// The player's byte `+0xF41` that both client checks test among the busy causes (code 112): a
/// field without a reflected name, so an input of value 0 until its writer is read (porting rule 7,
/// G-P3-55; no behaviour hangs on it).
fn player_busy_flag(_player: &Player) -> bool {
    false
}

/// A shop request of a client's UDP RPCs, its parameters checked for their types.
#[derive(Debug, Clone, PartialEq)]
pub enum ShopRpc {
    /// `SendServerShopBuying(BuyingPacket[], ShopNpc)`.
    Buy(Box<pawn::SendServerShopBuyingParams>),
    /// `SendServerShopSelling(SellinPacket[], ShopNpc)`.
    Sell(Box<pawn::SendServerShopSellingParams>),
    /// `Server_GetFreeShop()`.
    GetFreeShop,
    /// `Server_TestShopGiveRewardItem(ItemId, iRewardCount)` (an absent parameter is 0).
    TestShopGive {
        /// `ItemId` as sent.
        item: i32,
        /// `iRewardCount` as sent.
        count: i32,
    },
}

/// Which [`ShopRpc`] a call is, before its parameters are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShopRpcName {
    Buy,
    Sell,
    GetFreeShop,
    TestShopGive,
}

/// The shop RPCs by class and name, for the UDP session's call decoder.
pub(crate) fn rpc_name(class: &str, name: &str) -> Option<ShopRpcName> {
    Some(match (class, name) {
        (pawn::SendServerShopBuyingParams::CLASS, pawn::SendServerShopBuyingParams::NAME) => {
            ShopRpcName::Buy
        }
        (pawn::SendServerShopSellingParams::CLASS, pawn::SendServerShopSellingParams::NAME) => {
            ShopRpcName::Sell
        }
        (social::ServerGetFreeShopParams::CLASS, social::ServerGetFreeShopParams::NAME) => {
            ShopRpcName::GetFreeShop
        }
        (
            social::ServerTestShopGiveRewardItemParams::CLASS,
            social::ServerTestShopGiveRewardItemParams::NAME,
        ) => ShopRpcName::TestShopGive,
        _ => return None,
    })
}
