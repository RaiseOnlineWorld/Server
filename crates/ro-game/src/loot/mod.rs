//! Drop and loot (plan Phase 3 Task 30; K51, K141, D-1, D-2, D-4): the client's drop generator, the
//! loot owner, the box drop type, the loot boxes and their pick-up.
//!
//! **The ported bodies (K141, `docs/phase-3/formulas-progression-loot.md` `fpl` §5, §7).** Each
//! module ports one function of the shipping client by address, under the porting rules of the
//! global constraints (the same operand types, order of operations, truncations, caps and random
//! draws; constants of a body are named constants beside it, compiled tunables are
//! [`ro_content::MechanicKey`]s):
//!
//! | Module | Body | `fpl` |
//! |---|---|---|
//! | [`owner`] | the loot owner selection `0x145787800` | §5.1 |
//! | [`box_type`] | the box drop type `0x145798030` | §5.2 |
//! | [`roll`] | the drop generator `GiveNpcHaveItem` `0x14553E2C0` → `0x1457921B0` | §5.3 |
//! | [`gold`] | its gold part and `GetPartyCoinDrop` `0x14578C2E0` | §5.3 |
//! | [`group`] | its weighted group lottery `group_pick` | §5.3 |
//! | [`limits`] | its drop caps and the pending capped item `g_pending_limit_item` | §5.3 |
//! | [`runes`] | the rune slots of a dropped item `0x14579D730` | §5.4 |
//!
//! The streams (`fpl` §7): the monster's stream B draws the box type, the gold, one step per live
//! slot, the group lottery and the special duration; its stream A the rune slots and the owner
//! modes 1, 2 and 8; the looter's stream A is reseeded at every call of the generator from the
//! instance's injected RNG (R-ARCH-8).
//!
//! **What has no body** (the `DropBox_C` Blueprint, `fpl` §5.5, O6): the owner's right and the box
//! life are [`container`]'s, from `LootOwnershipMs` and `LootBoxLifeMs` (K146) and the template's
//! `box_life`; the pick-up is [`pickup`]'s (an Exchange, D-1); a chest's lots are [`chest`]'s; the
//! Magical Looter's gate and range are [`magic`]'s (Phase 4 Task 31).

pub mod announce;
pub mod box_type;
pub mod chest;
pub mod container;
pub mod filter;
pub mod gold;
pub mod group;
pub mod limits;
pub mod magic;
pub mod owner;
pub mod pickup;
pub mod roll;
pub mod runes;
pub mod settings;
pub mod wire;

use ro_protocol::enums::{ERuinType, ItemFlag};
use ro_util::ItemId;

pub use container::{LootBox, LootBoxId, LootClaim, LootEntry, eligible};
pub use limits::{DropLimitIncrement, DropLimitView};
pub use settings::LootSettings;

/// The item number of the gold entry of a drop list (`cur.ItemId = 900000000`, an immediate of the
/// generator `0x1457921B0`, `fpl` §5.3).
pub const GOLD_ITEM: ItemId = ItemId(900_000_000);

/// The most entries of one drop list, gold included (`if out.len < 12: push`, `fpl` §5.3).
pub const MAX_DROP_ENTRIES: usize = 12;

/// One rune slot of a dropped item (`RuinSlotDetails`: `isSlotEmpty`, `isSlotOpen`, `SlotType`;
/// `fpl` §5.4). A slot the layout does not open stays as the body starts it: all zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropRune {
    /// `isSlotEmpty`: 0 in every slot the layout writes.
    pub is_empty: bool,
    /// `isSlotOpen`.
    pub is_open: bool,
    /// `SlotType`: `UNLOCK` (1) or `LOCK` (0) for an open slot.
    pub kind: ERuinType,
}

impl DropRune {
    /// A slot the layout does not open.
    pub const CLOSED: Self = Self {
        is_empty: false,
        is_open: false,
        kind: ERuinType::Lock,
    };

    /// An open slot of `kind`.
    pub const fn open(kind: ERuinType) -> Self {
        Self {
            is_empty: false,
            is_open: true,
            kind,
        }
    }
}

/// One entry of a drop list, the client's `NpcItemDropList` (84 bytes; `fpl` §5.3): what a box
/// holds until it is picked up (lean contents: the item and its serial are created at the pick-up's
/// commit, D-1, D-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropEntry {
    /// `ItemId`: an item, or [`GOLD_ITEM`] for the gold.
    pub item: ItemId,
    /// `Count`: pieces, or the gold amount.
    pub count: i32,
    /// `Drutaion`: the created item's duration.
    pub duration: i32,
    /// `ItemExpiration`: the stored expiry (0 never, below 10,000,000 minutes after the pick-up, else
    /// a Unix time in seconds; `economy-client-evidence.md` E-8).
    pub expiration: i32,
    /// `ItemFlage`.
    pub flag: ItemFlag,
    /// `DropRuins`: the four rune slots.
    pub runes: [DropRune; 4],
}

impl DropEntry {
    /// The generator's record at its start: all zero.
    pub const EMPTY: Self = Self {
        item: ItemId(0),
        count: 0,
        duration: 0,
        expiration: 0,
        flag: ItemFlag::ItemFlagNone,
        runes: [DropRune::CLOSED; 4],
    };

    /// Whether the entry is the gold.
    pub fn is_gold(&self) -> bool {
        self.item == GOLD_ITEM
    }
}
