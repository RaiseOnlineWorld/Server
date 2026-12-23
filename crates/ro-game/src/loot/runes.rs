//! The rune slots of a dropped item, a port of `0x14579D730` `(npc, RuinType)` (`fpl` §5.4, K141):
//! the layout code of the slot or the group member ([`RuneLayout`], Task 13b) opens slots from the
//! first one, unlocked (`SlotType` 1) or locked (0). The random layouts draw from **the monster's
//! stream A**, not stream B.

use ro_content::RuneLayout;
use ro_protocol::enums::ERuinType;

use super::DropRune;
use crate::random_stream::FRandomStream;

/// The least open slots of a random layout (`RandRange(1, maximum)`).
const FIRST_SLOT_COUNT: i32 = 1;

/// The draw of layout 41 that opens all four slots unlocked.
const MIXED_ALL_UNLOCKED: i32 = 1;

/// The draw of layout 41 that opens slot 3 unlocked.
const MIXED_THIRD_UNLOCKED: i32 = 2;

/// The four slots of layout 41's draw.
const MIXED_SLOTS: i32 = 4;

/// The rune slots `layout` gives a dropped item; `stream_a` is the monster's stream A.
pub fn rune_slots(layout: RuneLayout, stream_a: &mut FRandomStream) -> [DropRune; 4] {
    let mut slots = [DropRune::CLOSED; 4];
    match layout {
        RuneLayout::None => {}
        RuneLayout::RandomCount { maximum, state } => {
            let open = stream_a.rand_range(FIRST_SLOT_COUNT, i32::from(maximum));
            let open = usize::try_from(open).unwrap_or(0);
            for slot in slots.iter_mut().take(open) {
                *slot = DropRune::open(state);
            }
        }
        RuneLayout::Fixed(states) => {
            for (slot, state) in slots.iter_mut().zip(states) {
                if let Some(state) = state {
                    *slot = DropRune::open(state);
                }
            }
        }
        RuneLayout::Mixed => {
            let r = stream_a.rand_range(FIRST_SLOT_COUNT, MIXED_SLOTS);
            let u = DropRune::open(ERuinType::Unlock);
            let l = DropRune::open(ERuinType::Lock);
            slots = if r == MIXED_ALL_UNLOCKED {
                [u; 4]
            } else {
                [u, l, if r == MIXED_THIRD_UNLOCKED { u } else { l }, u]
            };
        }
    }
    slots
}
