//! The Quiver of Eternity (391010101, sold by the web shop; K241): while it is carried with enough
//! arrows, a shot takes none of them.
//!
//! **Observed** (official recording of 2026-12-22, 20:11 to 20:57, the quiver in the bag): 1,036 accepted
//! arrow releases, nearly all `Quick Shot` 30325852 (`UseItem` 391010000, `NeedArrow` 1), and not one
//! record that takes a piece from the arrows (`UpdateInventoryNativeRobItemClinet`), while the potions and
//! scrolls of the session got theirs (`docs/phase-4/evidence-official-item-use.md` section 8).
//!
//! **From the item's text** ("You need to carry at least 5 arrow to make it work. It doesnt create
//! arrows, it makes them eternal."): the least number of arrows; and that a skill still needs the arrows it
//! shoots: the cast's item gate asks for them as without the quiver.
//!
//! **Guessed:** with fewer arrows the quiver does nothing, so a shot takes its arrows; every skill that
//! uses the arrow item is covered, also the arrow-area skills; a quiver whose time is over or that a
//! pending exchange holds does not count, nor do such arrows.

use jiff::Timestamp;
use ro_util::ItemId;

use super::Container;
use crate::player::Player;

/// "Arrow", the ammunition of every bow skill (`MAGIC.UseItem`).
pub const ARROW: ItemId = ItemId(391_010_000);
/// "Quiver of Eternity".
pub const QUIVER_OF_ETERNITY: ItemId = ItemId(391_010_101);
/// The arrows the quiver needs beside it (the item's text).
pub const LEAST_ARROWS: u64 = 5;

/// Whether `player` keeps the pieces of `item` a cast would take at `now`: they are arrows, and it carries
/// a working quiver with at least [`LEAST_ARROWS`] of them.
pub fn keeps(player: &Player, item: ItemId, now: Timestamp) -> bool {
    if item != ARROW {
        return false;
    }
    let mut quiver = false;
    let mut arrows = 0_u64;
    for entry in player.inventory.entries(Container::Inventory) {
        if player.inventory.is_locked(entry.at) || entry.item.has_ended(now) {
            continue;
        }
        if entry.item.item == QUIVER_OF_ETERNITY {
            quiver = true;
        } else if entry.item.item == ARROW {
            arrows = arrows.saturating_add(u64::from(entry.item.amount));
        }
    }
    quiver && arrows >= LEAST_ARROWS
}
