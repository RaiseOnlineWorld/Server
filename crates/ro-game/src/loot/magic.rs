//! The Magical Looter's rules (plan Phase 4 Task 31; `docs/phase-4/re-mount-pet.md` §17): who may
//! pick up a box by magic and from how far. The request itself is
//! [`crate::instance::Instance`]'s (`TyLooatMagic`, `instance::loot::magic`).
//!
//! - **The item** (`udp.magic_loot.item_slot_code`, guessed as the gate): a worn item whose
//!   ITEMTABLE `Slot` code is 13. Only the Magical Looter (800751000, "A magical hand helps you to
//!   loot items within 20m including pvp zones.") carries it, and it was read worn at
//!   `EquipmentArray` 5 (`Shoulder`, the slot the code gives) on 2026-12-21. The client's own gate
//!   (the pawn's native `CanCheckForLoot`) was not read.
//! - **The range** (`udp.magic_loot.range_cm`, read in the server body, `docs/phase-4/re-mount-pet.md`
//!   section 23): below 3300 cm from the player to the box or to the body of its monster. The client asks
//!   from 2000 cm on, the item text's 20 m.
//! - **Once per box** ([`crate::loot::container::LootBox::is_magic_opened`], read there too): the first
//!   accepted call uses the box up for the magic of every player; what stays in it is picked up by hand.
//!   The body tests no loot right before it marks the box; the client asks only for a box its player
//!   sees, its own or its party's (`DropBox_C.IsHidingBox`). This server tests the right first, so that
//!   a changed client cannot use up another player's box (ours, `docs/phase-3/guessed-values.md`).

use glam::Vec3;
use ro_content::ItemTable;
use ro_protocol::facts;

use crate::item::Container;
use crate::player::Player;
use crate::zone::channel_info::fact_i32;

/// The ITEMTABLE `Slot` code of an item that loots by magic (`udp.magic_loot.item_slot_code`).
pub const LOOTER_SLOT_CODE: i32 = fact_i32(facts::UDP_MAGIC_LOOT_ITEM_SLOT_CODE);

/// A magic loot reaches less than this far, in cm (`udp.magic_loot.range_cm`).
pub const MAGIC_LOOT_RANGE_CM: i32 = fact_i32(facts::UDP_MAGIC_LOOT_RANGE_CM);

/// Whether `player` wears an item that loots by magic (a worn item of [`LOOTER_SLOT_CODE`]; one
/// carried in the bag does not count).
pub fn wears_magic_looter(player: &Player, items: &ItemTable) -> bool {
    player
        .inventory
        .iter(Container::Equipment)
        .any(|(_, held)| {
            items
                .get(held.item)
                .is_some_and(|def| def.item.slot == LOOTER_SLOT_CODE)
        })
}

/// Whether `player` is nearer than [`MAGIC_LOOT_RANGE_CM`] to the box at `bx` or to the `body` of its
/// monster, while there is one. A distance that is not a number is out of reach.
pub fn within_magic_range(player: &Player, bx: Vec3, body: Option<Vec3>) -> bool {
    std::iter::once(bx)
        .chain(body)
        .any(|at| f64::from(player.unit.position.distance(at)) < f64::from(MAGIC_LOOT_RANGE_CM))
}
