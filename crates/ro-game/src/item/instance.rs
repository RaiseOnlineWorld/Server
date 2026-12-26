//! One existing item or stack (`game.item_instance`, `docs/data/tables/item_instance.md`).
//!
//! An [`ItemInstance`] is the canonical state of an item (R-ARCH-4): the wire record
//! (`InventorySlotInfo`) is its projection, written by the player entity
//! ([`crate::player::ItemSlot`]). The serial is always the stored one; that a plain stack is sent
//! with serial 0 is a rule of the writer, not of the item.

use jiff::Timestamp;
use ro_content::ItemDef;
use ro_db::{CharacterItem, ItemRune, NewItemRow};
use ro_protocol::enums::ItemFlag;
use ro_util::{ItemId, ItemSerial};

use super::ItemError;
use crate::player::RuneSlot;

/// An item or a stack of one item kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemInstance {
    /// Identity of the item (K58): 1 ..= 2^63 - 1, never reused.
    pub serial: ItemSerial,
    /// The item (`content.item`).
    pub item: ItemId,
    /// Pieces in the stack; 1 for a single item. Never 0: an empty stack does not exist.
    pub amount: u32,
    /// What is left of the item's duration (durability, uses or hours; the unit is unresolved,
    /// item_instance.md).
    pub duration: i32,
    /// Binding, trade, seal and rental state (`bFlag`).
    pub flag: ItemFlag,
    /// When the item disappears; `None` = never.
    pub expires_at: Option<Timestamp>,
    /// The four rune sockets.
    pub runes: [RuneSlot; 4],
    /// `RemainingRentalTime` as sent: on a bound web shop piece the end of its binding in Unix seconds
    /// ([`super::bound`]), 0 = none.
    pub remaining_rental_time: i32,
    /// The open test shop gave the item (K59): it is never sold, dropped or traded.
    pub is_test_shop_item: bool,
}

impl ItemInstance {
    /// A plain item: `amount` pieces of `item` with no flag, no expiry, closed rune sockets and no
    /// rental time.
    pub fn plain(serial: ItemSerial, item: ItemId, amount: u32, duration: i32) -> Self {
        Self {
            serial,
            item,
            amount,
            duration,
            flag: ItemFlag::ItemFlagNone,
            expires_at: None,
            runes: [RuneSlot::default(); 4],
            remaining_rental_time: 0,
            is_test_shop_item: false,
        }
    }

    /// The item of a stored row.
    ///
    /// # Errors
    /// [`ItemError::StoredValue`] when a stored value is not a value of its enum or does not fit
    /// its type; names the column.
    pub fn from_stored(item: &CharacterItem) -> Result<Self, ItemError> {
        let [r1, r2, r3, r4] = &item.runes;
        Ok(Self {
            serial: ItemSerial(item.serial),
            item: ItemId(item.item_id),
            amount: u32::try_from(item.amount).map_err(|_| ItemError::StoredValue("amount"))?,
            duration: item.duration,
            flag: u8::try_from(item.item_flag)
                .ok()
                .and_then(|flag| ItemFlag::try_from(flag).ok())
                .ok_or(ItemError::StoredValue("item_flag"))?,
            expires_at: item.expires_at,
            runes: [
                rune_slot(r1)?,
                rune_slot(r2)?,
                rune_slot(r3)?,
                rune_slot(r4)?,
            ],
            remaining_rental_time: item.remaining_rental_time,
            is_test_shop_item: item.is_test_shop_item,
        })
    }

    /// The item of a row as an item transaction inserts it, or as a kept item holds it (K319,
    /// [`crate::item_recovery`]).
    ///
    /// # Errors
    /// [`ItemError::StoredValue`] when a value is not a value of its enum or does not fit its type; names
    /// the column.
    pub fn from_row(row: &NewItemRow) -> Result<Self, ItemError> {
        let [r1, r2, r3, r4] = &row.runes;
        Ok(Self {
            serial: ItemSerial(row.serial),
            item: ItemId(row.item_id),
            amount: u32::try_from(row.amount).map_err(|_| ItemError::StoredValue("amount"))?,
            duration: row.duration,
            flag: u8::try_from(row.item_flag)
                .ok()
                .and_then(|flag| ItemFlag::try_from(flag).ok())
                .ok_or(ItemError::StoredValue("item_flag"))?,
            expires_at: row.expires_at,
            runes: [
                rune_slot(r1)?,
                rune_slot(r2)?,
                rune_slot(r3)?,
                rune_slot(r4)?,
            ],
            remaining_rental_time: row.remaining_rental_time,
            is_test_shop_item: row.is_test_shop_item,
        })
    }

    /// The row an item transaction inserts for this item.
    ///
    /// # Errors
    /// [`ItemError::StoredValue`] when a value does not fit its column.
    pub fn to_row(&self) -> Result<NewItemRow, ItemError> {
        let [r1, r2, r3, r4] = &self.runes;
        Ok(NewItemRow {
            serial: self.serial.0,
            item_id: self.item.0,
            amount: i32::try_from(self.amount).map_err(|_| ItemError::StoredValue("amount"))?,
            duration: self.duration,
            remaining_rental_time: self.remaining_rental_time,
            expires_at: self.expires_at,
            item_flag: i16::from(u8::from(self.flag)),
            is_test_shop_item: self.is_test_shop_item,
            runes: [
                stored_rune(r1)?,
                stored_rune(r2)?,
                stored_rune(r3)?,
                stored_rune(r4)?,
            ],
        })
    }

    /// How many uses the item pays: what is left of its duration for one whose kind counts uses
    /// ([`ItemDef::counts_uses`]), its pieces for every other. `def` is the item's row.
    pub fn uses(&self, def: &ItemDef) -> u32 {
        if def.counts_uses() {
            u32::try_from(self.duration).unwrap_or(0)
        } else {
            self.amount
        }
    }

    /// Whether the item's time is over at `now` (the second its end names counts, K191).
    pub fn has_ended(&self, now: Timestamp) -> bool {
        self.expires_at.is_some_and(|end| end <= now)
    }

    /// Whether `other` may share a stack with this item: the same item, flag, marker, expiry and
    /// rental time (the amounts aside). The caller checks that the item is stackable at all.
    pub fn stacks_with(&self, other: &Self) -> bool {
        self.item == other.item
            && self.flag == other.flag
            && self.is_test_shop_item == other.is_test_shop_item
            && self.expires_at == other.expires_at
            && self.remaining_rental_time == other.remaining_rental_time
            && self.duration == other.duration
            && self.runes == other.runes
    }
}

/// An item that does not exist yet, as a request names it: everything but the serial. The planner
/// gives the transaction a draft serial and the instance draws the final one when it applies the
/// transaction (K58), so a request never chooses a serial (Task 15 review M6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewItem {
    /// The item (`content.item`).
    pub item: ItemId,
    /// Pieces; 1 for a single item.
    pub amount: u32,
    /// The item's duration.
    pub duration: i32,
    /// Binding, trade, seal and rental state (`bFlag`).
    pub flag: ItemFlag,
    /// When the item disappears; `None` = never.
    pub expires_at: Option<Timestamp>,
    /// The four rune sockets.
    pub runes: [RuneSlot; 4],
    /// `RemainingRentalTime` as sent: on a bound web shop piece the end of its binding in Unix seconds
    /// ([`super::bound`]), 0 = none.
    pub remaining_rental_time: i32,
    /// The open test shop gives the item (K59).
    pub is_test_shop_item: bool,
}

impl From<ItemInstance> for NewItem {
    /// The item as a new one (a part of a stack that changes hands, Phase 4 Task 10): everything but its
    /// serial.
    fn from(item: ItemInstance) -> Self {
        Self {
            item: item.item,
            amount: item.amount,
            duration: item.duration,
            flag: item.flag,
            expires_at: item.expires_at,
            runes: item.runes,
            remaining_rental_time: item.remaining_rental_time,
            is_test_shop_item: item.is_test_shop_item,
        }
    }
}

impl NewItem {
    /// A plain item: `amount` pieces of `item` with no flag, no expiry, closed rune sockets and no
    /// rental time.
    pub fn plain(item: ItemId, amount: u32, duration: i32) -> Self {
        Self {
            item,
            amount,
            duration,
            flag: ItemFlag::ItemFlagNone,
            expires_at: None,
            runes: [RuneSlot::default(); 4],
            remaining_rental_time: 0,
            is_test_shop_item: false,
        }
    }

    /// The item with `serial`.
    pub(crate) fn with_serial(self, serial: ItemSerial) -> ItemInstance {
        ItemInstance {
            serial,
            item: self.item,
            amount: self.amount,
            duration: self.duration,
            flag: self.flag,
            expires_at: self.expires_at,
            runes: self.runes,
            remaining_rental_time: self.remaining_rental_time,
            is_test_shop_item: self.is_test_shop_item,
        }
    }
}

fn small_enum<T: TryFrom<u8>>(value: i16, column: &'static str) -> Result<T, ItemError> {
    u8::try_from(value)
        .ok()
        .and_then(|b| T::try_from(b).ok())
        .ok_or(ItemError::StoredValue(column))
}

/// A rune's expiry on the wire: Unix seconds, 0 = never (item_instance.md decision 3).
fn rune_expiry(at: Option<Timestamp>) -> Result<i32, ItemError> {
    at.map_or(Ok(0), |t| {
        i32::try_from(t.as_second()).map_err(|_| ItemError::StoredValue("rune_expires_at"))
    })
}

fn rune_slot(rune: &ItemRune) -> Result<RuneSlot, ItemError> {
    Ok(RuneSlot {
        is_empty: rune.is_empty,
        is_open: rune.is_open,
        kind: small_enum(rune.kind, "rune_type")?,
        value: rune.value,
        limited: small_enum(rune.limited_slot, "rune_limited_slot")?,
        flag: small_enum(rune.flag, "rune_flag")?,
        expiration_time: rune_expiry(rune.expires_at)?,
    })
}

fn stored_rune(rune: &RuneSlot) -> Result<ItemRune, ItemError> {
    let expires_at = if rune.expiration_time == 0 {
        None
    } else {
        Some(
            Timestamp::from_second(i64::from(rune.expiration_time))
                .map_err(|_| ItemError::StoredValue("rune_expires_at"))?,
        )
    };
    Ok(ItemRune {
        is_empty: rune.is_empty,
        is_open: rune.is_open,
        kind: i16::from(u8::from(rune.kind)),
        value: rune.value,
        limited_slot: i16::from(u8::from(rune.limited)),
        flag: i16::from(u8::from(rune.flag)),
        expires_at,
    })
}
