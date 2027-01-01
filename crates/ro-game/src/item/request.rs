//! What a system asks the planner for, and how a request or a planned transaction can fail.

use ro_db::PasswordHash;
use ro_protocol::enums::{EGoldLossType, ItemFlag};
use ro_util::{CharacterId, Gold, ItemId, ItemSerial, NpcId};

use super::txn::{Counterpart, EconomyReason, TxnId};
use super::{ItemError, ItemInstance, NewItem, SlotRef};
use crate::player::Player;

/// The limits a transaction is planned against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TxnLimits {
    /// The most gold a character carries (`GoldCarryCap` of `content.mechanic_setting`).
    pub gold_carry_cap: Gold,
    /// The most weight the character carries (`Player.weight.maximum`, K99).
    pub max_weight: u32,
    /// When the transaction is planned: a use passes over the stacks whose time is over by then
    /// (`None`: it does not look). [`Self::at`].
    pub now: Option<jiff::Timestamp>,
}

impl TxnLimits {
    /// The limits of `player` under the carry cap `gold_carry_cap`: the limits the instance
    /// applies a transaction against, so a system plans against the same ones (Task 15 review M3;
    /// [`crate::instance::Instance::txn_limits`]).
    pub fn for_player(player: &Player, gold_carry_cap: Gold) -> Self {
        Self {
            gold_carry_cap,
            max_weight: Self::max_weight_of(player),
            now: None,
        }
    }

    /// The limits at the time `now`.
    pub fn at(self, now: jiff::Timestamp) -> Self {
        Self {
            now: Some(now),
            ..self
        }
    }

    /// The most weight `player` carries (`Player.weight.maximum`, K99); 0 for a negative value.
    pub fn max_weight_of(player: &Player) -> u32 {
        u32::try_from(player.weight.maximum).unwrap_or(0)
    }
}

/// What a system asks the planner for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxnRequest {
    /// The id the planned transaction carries; the instance stamps its own when it applies the
    /// transaction, so a system passes [`TxnId::DRAFT`].
    pub id: TxnId,
    /// The character whose inventory and gold the request is about.
    pub character: CharacterId,
    /// What to do.
    pub action: TxnAction,
}

/// The actions the planner knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TxnAction {
    /// Rearrange: move the item of `from` to `to`. Onto a filled slot it merges into a stack of
    /// the same kind with room, and otherwise the two items change places.
    Move {
        /// The slot of the item.
        from: SlotRef,
        /// The target slot.
        to: SlotRef,
    },
    /// Rearrange: the moves `(from, to)` in order, each as [`TxnAction::Move`], as one transaction
    /// (an equip that takes the other hand's item off, E2E-A fix round).
    Moves {
        /// The moves, in order.
        moves: Vec<(SlotRef, SlotRef)>,
    },
    /// Rearrange: the item of `from` to `to`, moved into an empty slot or swapped with the item
    /// there; never merged into a stack (the bag operations, Phase 4 Task 7).
    Place {
        /// The slot of the item.
        from: SlotRef,
        /// The target slot.
        to: SlotRef,
    },
    /// Rearrange: the whole stack of `from` joins the stack of `to`, a stack of the same kind with
    /// room for all of it (the bag moves, K186); refused otherwise, never in part.
    Merge {
        /// The slot of the stack that joins.
        from: SlotRef,
        /// The slot of the stack that grows.
        to: SlotRef,
    },
    /// Rearrange: the item of `from` moves into the empty slot `to` and expires at `expires_at`
    /// (a bag expansion worn by `ServerBagProcess` operation 3, Phase 4 Task 7).
    Wear {
        /// The slot of the item.
        from: SlotRef,
        /// The empty target slot.
        to: SlotRef,
        /// The expiry it gets.
        expires_at: Option<jiff::Timestamp>,
    },
    /// Rearrange: split `count` pieces off the stack at `from` into the empty slot `to`. The new
    /// stack gets a serial the instance draws when it applies the transaction.
    Split {
        /// The stack.
        from: SlotRef,
        /// The empty target slot.
        to: SlotRef,
        /// Pieces to split off; the stack keeps at least one.
        count: u32,
    },
    /// Rearrange: destroy the item at `at` (not logged, D-1).
    Destroy {
        /// The slot.
        at: SlotRef,
    },
    /// Rearrange: put the items of `container` into its first slots in the sort order of
    /// [`crate::item::layout`] (`InventorySortServer`, Task 19). Refused while a pending exchange
    /// holds a slot of the container.
    Sort {
        /// The container (the inventory).
        container: super::Container,
    },
    /// Rearrange: destroy every item of `container` but the protected ones (a full GM's `Server_ClearMyInventoryRequest`,
    /// Task 19; not logged, D-1). Refused while a pending exchange holds a slot of the container.
    Clear {
        /// The container (the inventory).
        container: super::Container,
    },
    /// Consume: `count` uses of `item` from the inventory's stacks of it, lowest slot first (ammunition,
    /// Task 19 `consume::ammo`): its pieces, or the uses its pieces hold (`ItemDef::counts_uses`). A stack
    /// a pending exchange holds is skipped, and one whose time is over at [`TxnLimits::now`].
    UseOf {
        /// The item.
        item: ItemId,
        /// Uses to take.
        count: u32,
    },
    /// Consume: use `count` pieces of the stack at `at` (potion, arrow, scroll).
    Use {
        /// The slot.
        at: SlotRef,
        /// Pieces to use.
        count: u32,
    },
    /// Consume: pay `amount` gold with no other side (a gate or repair cost).
    Pay {
        /// The amount, above 0.
        amount: Gold,
        /// Why: a gold reason that names a loss.
        reason: EGoldLossType,
    },
    /// Exchange.
    Exchange(Exchange),
    /// Exchange: one side of a trade between two players (Phase 4 Task 10, [`super::trade_side`]).
    Trade(super::trade_side::TradeSide),
    /// Exchange: an upgrade attempt, its outcome already rolled (Phase 4 Task 11b): the materials and
    /// the gold are taken and the item becomes another one or is destroyed.
    Upgrade(super::become_item::Upgrade),
    /// Exchange: `count` pieces of `from` into or out of the account's bank, the whole item into an
    /// empty slot, a part of a stack as a new stack, or onto a stack of the kind with room for them
    /// (Phase 4 Task 8, [`super::bank`]). Exactly one of the two slots lies in the bank.
    BankMove {
        /// The slot of the item.
        from: SlotRef,
        /// The target slot: empty, or a stack of the kind.
        to: SlotRef,
        /// Pieces to move, at least 1.
        count: u32,
        /// The banker.
        npc: NpcId,
    },
    /// Exchange: two bank slots change places, at least one of them filled (Phase 4 Task 8). It
    /// writes no economy row: the owner stays.
    BankSwap {
        /// One slot.
        a: SlotRef,
        /// The other slot.
        b: SlotRef,
        /// The banker.
        npc: NpcId,
    },
    /// Exchange: gold between the character and the account's bank (Phase 4 Task 8).
    BankGold {
        /// The signed change of carried gold: below 0 for a deposit.
        delta: i64,
        /// The gold in the bank now.
        bank: Gold,
        /// The banker.
        npc: NpcId,
    },
    /// Exchange: the item at `at` is locked or unlocked, its flag going from `from` to its counterpart
    /// ([`super::protection::toggled`]); `new_password` is the protection password the account gets with
    /// it (Phase 4 Task 11c). It writes no economy row: the owner stays.
    Protect {
        /// The slot.
        at: SlotRef,
        /// The flag the item carries.
        from: ItemFlag,
        /// The hash of the password to create.
        new_password: Option<PasswordHash>,
    },
    /// Exchange: the single item at `at` becomes another one in the same slot, for a fee (Phase 4
    /// Task 11c, [`super::service`]).
    Replace(super::service::Replacement),
    /// Exchange: an attempt with a rune stone, its outcome already rolled (Phase 5 Task 3,
    /// [`super::rune`]): the stone and the fee are taken and, when it worked, the item's sockets change.
    Rune(super::rune::RuneChange),
    /// Consume: set the durations of the named slots (durability wear and restore, Phase 3 Task 22,
    /// [`crate::equipment::durability`]): one `SetDuration` per slot, no gold and no economy row.
    SetDurations {
        /// The slots and their new durations, not negative.
        changes: Vec<(SlotRef, i32)>,
    },
    /// Consume: repair the item at `at` to the duration `to` for `price` gold (Phase 3 Task 22,
    /// `EquipItemRepair`, `InventoryRepair`): one `SetDuration`, and a gold row `ItemRepair` when
    /// the price is above 0.
    Repair {
        /// The slot.
        at: SlotRef,
        /// The duration after the repair (the item's maximum).
        to: i32,
        /// The price (`GetNeedRepairGold`), not negative.
        price: Gold,
    },
}

/// An exchange with another side: what the character receives, what it gives and the gold that
/// moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchange {
    /// Items the character receives. The server picks the slots: stacks fill existing stacks of
    /// the same kind first.
    pub receive: Vec<Receive>,
    /// Items the character gives away.
    pub give: Vec<Give>,
    /// The signed change of carried gold.
    pub gold_delta: i64,
    /// Why; it must fit the sign of the item and gold changes.
    pub reason: EconomyReason,
    /// The other side.
    pub counterpart: Counterpart,
}

/// One item or stack to receive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receive {
    /// A new item (a purchase, a drop, a GM or test-shop give). A stack fills the stacks of its
    /// kind first and takes a free slot for the rest; the instance draws the serial of a new
    /// stack when it applies the transaction, and draws again once if the database reports it
    /// taken (K58).
    New(NewItem),
    /// An item that exists already and keeps its serial: a ground item a player dropped, picked
    /// up again (D-2, `item_instance.md` section 4). It always takes a free slot whole, never
    /// merging into a stack, so the primary key of its serial refuses a second pick-up; a taken
    /// serial is a dupe attempt, refused and never drawn again.
    Existing(ItemInstance),
    /// [`Self::New`] aimed at the inventory slot `at` (the `TargetSlot` of a Clan Bank withdrawal): it goes
    /// there when the slot is free, or onto the stack there when that takes all of it; otherwise as
    /// [`Self::New`]. An aim that does not fit is no refusal.
    NewAt(NewItem, SlotRef),
    /// [`Self::Existing`] aimed at the inventory slot `at`: it goes there when the slot is free, otherwise as
    /// [`Self::Existing`] (whole into a free slot, never onto a stack).
    ExistingAt(ItemInstance, SlotRef),
}

/// Pieces of one slot to give away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Give {
    /// The slot.
    pub at: SlotRef,
    /// Pieces to give; the whole stack removes the item.
    pub count: u32,
}

/// Why a request was refused. Nothing changed. Each variant names the record the task that owns
/// the request answers with: an inventory move answers `MoveInventoryStackClinet` with
/// `Success = false` and a bag request echoes the unchanged slots (blockers R3-01: there is no
/// inventory failure enum); a shop request answers `BuyingError` (its code is open, R3-03); a
/// loot request answers `ELootErrorCodes` (R3-04); a gate answers `Client_GateTeleportCostError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TxnError {
    /// A count of 0. Reply: move `Success = false`; shop `BuyingError`; loot `LootError`.
    #[error("a count of zero")]
    ZeroCount,
    /// A negative count on the wire. Reply as [`Self::ZeroCount`], plus a violation (R-SEC-3).
    #[error("a negative count")]
    NegativeCount,
    /// The request names the same slot twice. Reply: move `Success = false`.
    #[error("source and target are the same slot")]
    SameSlot,
    /// The slot holds no item. Reply: move `Success = false`; shop `BuyingError`.
    #[error("slot {0:?} is empty")]
    EmptySlot(SlotRef),
    /// The target slot must be empty and is not. Reply: move `Success = false`.
    #[error("slot {0:?} is not empty")]
    SlotFilled(SlotRef),
    /// A pending exchange holds the slot. Reply: move `Success = false`; shop `BuyingError`;
    /// loot `LootError`.
    #[error("slot {0:?} is locked by a pending exchange")]
    SlotLocked(SlotRef),
    /// The item does not stack. Reply: move `Success = false`; shop `BuyingError`.
    #[error("the item does not stack")]
    NotStackable,
    /// More pieces than a stack holds (`inventory.stack_maximum`). Reply: shop `BuyingError`;
    /// loot `LootNoRoom`.
    #[error("the count passes the stack maximum")]
    StackOverflow,
    /// The item stacks, where a single item is needed (a replaced item, Phase 4 Task 11c). Reply: the
    /// service's own refusal.
    #[error("the item stacks")]
    Stackable,
    /// The stack holds fewer pieces than asked for. Reply: move `Success = false`; shop
    /// `BuyingError`.
    #[error("slot {0:?} holds fewer pieces than asked for")]
    NotEnough(SlotRef),
    /// The free stacks of the item hold fewer pieces than asked for (ammunition, Task 19). Reply:
    /// `UseItemError`.
    #[error("fewer pieces of item {} than asked for", .0.0)]
    NotEnoughOf(ItemId),
    /// No free inventory slot. Reply: shop `BuyingError`; loot `LootNoRoom`.
    #[error("no free inventory slot")]
    NoRoom,
    /// The maximum weight would be passed (K99). Reply: shop `BuyingError`; loot `LootNoRoom`.
    #[error("the maximum weight would be passed")]
    Overweight,
    /// A gold amount of 0 or below. Reply: shop `BuyingError`; gate
    /// `Client_GateTeleportCostError`.
    #[error("a gold amount of zero or below")]
    ZeroGold,
    /// The balance does not cover the cost. Reply: shop `BuyingError`; gate
    /// `Client_GateTeleportCostError`. Never a clamp.
    #[error("not enough gold")]
    NotEnoughGold,
    /// The balance would pass the carry cap. Reply: shop `BuyingError`; loot `LootError`. Never
    /// a clamp.
    #[error("the gold carry cap would be passed")]
    GoldCap,
    /// A test-shop item cannot be sold, dropped or traded (K59). Reply: shop `BuyingError`, plus
    /// a violation (R-SEC-3).
    #[error("a test-shop item cannot be sold, dropped or traded")]
    TestShopItem,
    /// The item may not change hands ([`crate::trade::may_not_be_traded`], Phase 4 Task 10). Reply: the
    /// trade ends.
    #[error("the item may not be traded")]
    Untradeable,
    /// The item is protected ([`super::protection`], K193 (1)): it does not leave its owner and is not
    /// destroyed. Normal play: the client offers these requests for a protected item too. Reply: the
    /// request's own refusal.
    #[error("the item is protected")]
    Protected,
    /// The reason does not fit the sign of the change, or the request changes nothing. A server
    /// fault: logged, the request's generic refusal is sent.
    #[error("the reason does not fit the change")]
    ReasonMismatch,
    /// The content has no such item. Reply: shop `BuyingError`; loot `LootError`.
    #[error("unknown item {}", .0.0)]
    UnknownItem(ItemId),
    /// The item is a currency or point pseudo item (`countable` = 2): it is never held in a slot.
    /// Reply: shop `BuyingError`; loot `LootError`.
    #[error("item {} is a pseudo item and is never held", .0.0)]
    PseudoItem(ItemId),
    /// The client cannot reach the item's row (`ItemTable::is_reachable`): the server never makes
    /// one. Reply: shop `BuyingError`; loot `LootError`.
    #[error("item {} is not reachable by the client", .0.0)]
    UnreachableItem(ItemId),
    /// A new item carries a flag with a persistence rule (2 duplicate, 18 waiting process, 19 no
    /// save). A server fault.
    #[error("a new item cannot carry this flag")]
    ForbiddenFlag,
    /// A serial that is not 1 ..= 2^63 - 1, or one the inventory already holds. A server fault.
    #[error("the serial is not usable")]
    InvalidSerial,
    /// The request does not fit the inventory. A server fault.
    #[error(transparent)]
    Inventory(#[from] ItemError),
    /// A repair of an item that misses no durability, or has no maximum (Phase 3 Task 22). Reply:
    /// none.
    #[error("nothing to repair")]
    NothingToRepair,
    /// No lot of the chest takes part for the opener (`exchange_reward.md` 2d step 2: none is
    /// active with a chance, of the opener's nation and level, with a member if it names a group):
    /// the opening is refused and the chest kept. Reply: none (the result code is open, Phase 4).
    #[error("no lot of chest {} takes part", .0.0)]
    NoCandidate(ItemId),
    /// The drawn lot of the chest gives no item (a group lot whose members cannot be drawn). A server
    /// fault, since the content's load refuses a member of weight 0: logged at `error`, the opening is
    /// refused and the chest kept, because every opening gives exactly one reward (K294). Reply: as
    /// [`Self::NoCandidate`].
    #[error("the drawn lot of chest {} gives no item", .0.0)]
    NoReward(ItemId),
    /// The item asked to be opened as a chest has no lot (no exchange group): it is no chest. Reply:
    /// `ResultCode` 4 (the official answer to an equipment piece, recording of 2026-12-25, P11-053).
    #[error("item {} is no chest", .0.0)]
    NotAChest(ItemId),
}

/// A count as the client sends it (`i32`) as a piece count.
///
/// # Errors
/// [`TxnError::ZeroCount`] and [`TxnError::NegativeCount`].
pub fn count_from_wire(count: i32) -> Result<u32, TxnError> {
    match u32::try_from(count) {
        Ok(0) => Err(TxnError::ZeroCount),
        Ok(count) => Ok(count),
        Err(_) => Err(TxnError::NegativeCount),
    }
}

/// Why a planned transaction was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ItemTxnFailure {
    /// The inventory or the balance changed since the transaction was planned, or one of its
    /// slots is locked.
    #[error("the transaction no longer fits the inventory")]
    Stale,
    /// The transaction could not be handed to persistence: the queue is full or stopped, the
    /// database is unreachable, the player is leaving, or the instance lacks what the
    /// transaction needs (a serial source, the gold carry cap).
    #[error("item transactions are not available")]
    Unavailable,
    /// The database did not hold what the transaction expected.
    #[error("the database refused the transaction as a conflict")]
    Conflict,
    /// The serial of an inserted item exists already: for a new item twice in a row (K58), for
    /// an item inserted again with its own serial at once (a dupe attempt, D-2).
    #[error("item serial {} is taken", .0.0)]
    SerialTaken(ItemSerial),
    /// Another character has the name a service asks for (Phase 4 Task 34).
    #[error("the character name is taken")]
    NameTaken,
    /// The database found the limited stock of a bought web shop product used up (P9-324). Nothing
    /// was written.
    #[error("the product is sold out")]
    SoldOut,
    /// Another character of the account has an unfinished quest, so the nation stays (K252 (2)).
    #[error("another character of the account has an unfinished quest")]
    AccountQuests,
    /// The database failed before the commit; nothing was written.
    #[error("the database failed")]
    Database,
    /// The database may hold the transaction or not: its commit failed, or the task that ran it
    /// failed (Task 15 review C1). Never tried again.
    #[error("the outcome of the transaction is unknown")]
    OutcomeUnknown,
    /// The persistence writer ended before it answered: the outcome is unknown as well.
    #[error("the persistence writer is gone")]
    Lost,
}

impl ItemTxnFailure {
    /// Whether the database may hold the transaction although no commit was reported
    /// ([`Self::OutcomeUnknown`], [`Self::Lost`]): memory can then follow neither way, so the
    /// instance disconnects the player and its next entry loads what the database holds.
    pub fn is_outcome_unknown(self) -> bool {
        matches!(self, Self::OutcomeUnknown | Self::Lost)
    }
}
