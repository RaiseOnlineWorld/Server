//! The item changes of the in-memory character repository, one op at a time ([`step`]), and the slot
//! rule it checks once per transaction ([`slots_shared`]): moved from `items.rs` (Phase 4 Task 27
//! review M1, R-RUST-12), unchanged.

use crate::DbError;
use crate::repo::character::{BANK_CONTAINER, CHARACTER_CONTAINERS, CharacterItem};
use crate::repo::item::{
    BECOME_MISSED, DELETE_MISSED, FLAG_MISSED, ItemOpRecord, ItemRepoError, NewItemRow, Place,
    bound_form,
};

const NOT_THERE: ItemRepoError = ItemRepoError::Conflict("the item is not at the expected place");

fn is_at(item: &CharacterItem, at: Place) -> bool {
    item.container == at.container && item.slot_number == at.slot_number
}

/// The index of the item `serial` at `at`.
fn find(items: &[CharacterItem], serial: i64, at: Place) -> Result<usize, ItemRepoError> {
    items
        .iter()
        .position(|item| item.serial == serial && is_at(item, at))
        .ok_or(NOT_THERE)
}

/// The container and slot checks of `inventory_slot_slot_number_check`.
fn valid_place(at: Place) -> Result<(), ItemRepoError> {
    let fits = CHARACTER_CONTAINERS
        .iter()
        .chain([&BANK_CONTAINER])
        .any(|(container, size)| {
            *container == at.container && (0..*size).contains(&at.slot_number)
        });
    if fits {
        Ok(())
    } else {
        Err(ItemRepoError::Db(DbError::StoredValue("slot_number")))
    }
}

pub(super) fn new_item(at: Place, row: &NewItemRow) -> CharacterItem {
    CharacterItem {
        serial: row.serial,
        item_id: row.item_id,
        container: at.container,
        slot_number: at.slot_number,
        amount: row.amount,
        duration: row.duration,
        remaining_rental_time: row.remaining_rental_time,
        expires_at: row.expires_at,
        item_flag: row.item_flag,
        is_test_shop_item: row.is_test_shop_item,
        runes: row.runes,
    }
}

/// The items stored for `owner`.
pub(super) fn stored<K: PartialEq>(
    rows: &[(K, Vec<CharacterItem>)],
    owner: &K,
) -> Vec<CharacterItem> {
    rows.iter()
        .find(|(key, _)| key == owner)
        .map(|(_, items)| items.clone())
        .unwrap_or_default()
}

/// Replaces the items stored for `owner`.
pub(super) fn store<K: PartialEq>(
    rows: &mut Vec<(K, Vec<CharacterItem>)>,
    owner: K,
    items: Vec<CharacterItem>,
) {
    match rows.iter_mut().find(|(key, _)| *key == owner) {
        Some((_, held)) => *held = items,
        None => rows.push((owner, items)),
    }
}

/// Carries out one change on the items of the character and its account's bank. `taken` says whether a
/// serial exists anywhere.
pub(super) fn step(
    items: &mut Vec<CharacterItem>,
    op: &ItemOpRecord,
    taken: &dyn Fn(i64) -> bool,
) -> Result<(), ItemRepoError> {
    match op {
        ItemOpRecord::Create { at, item } => {
            if taken(item.serial) || items.iter().any(|held| held.serial == item.serial) {
                return Err(ItemRepoError::SerialTaken(item.serial));
            }
            valid_place(*at)?;
            if item.serial <= 0 {
                return Err(ItemRepoError::Db(DbError::StoredValue("item_serial")));
            }
            if item.amount <= 0 {
                return Err(ItemRepoError::Db(DbError::StoredValue("amount")));
            }
            if item.duration < 0 {
                return Err(ItemRepoError::Db(DbError::StoredValue("duration")));
            }
            items.push(new_item(*at, item));
        }
        ItemOpRecord::Delete { at, serial, amount } => {
            let index = items
                .iter()
                .position(|item| {
                    item.serial == *serial && is_at(item, *at) && item.amount == *amount
                })
                .ok_or(ItemRepoError::Conflict(DELETE_MISSED))?;
            items.remove(index);
        }
        ItemOpRecord::Move { serial, from, to } => {
            let index = find(items, *serial, *from)?;
            valid_place(*to)?;
            if let Some(item) = items.get_mut(index) {
                item.container = to.container;
                item.slot_number = to.slot_number;
            }
        }
        ItemOpRecord::Swap { a, b } => {
            let first = find(items, a.1, a.0)?;
            let second = find(items, b.1, b.0)?;
            for (index, to) in [(first, b.0), (second, a.0)] {
                if let Some(item) = items.get_mut(index) {
                    item.container = to.container;
                    item.slot_number = to.slot_number;
                }
            }
        }
        ItemOpRecord::SetAmount {
            at,
            serial,
            from,
            to,
        } => {
            let index = find(items, *serial, *at)?;
            let Some(item) = items.get_mut(index).filter(|item| item.amount == *from) else {
                return Err(ItemRepoError::Conflict(
                    "the stack does not hold the expected amount",
                ));
            };
            if *to <= 0 {
                return Err(ItemRepoError::Db(DbError::StoredValue("amount")));
            }
            item.amount = *to;
        }
        ItemOpRecord::Decrement { at, serial, by } => {
            if *by <= 0 {
                return Err(ItemRepoError::Conflict(
                    "a decrement takes at least one piece",
                ));
            }
            let index = find(items, *serial, *at)?;
            let left = items
                .get(index)
                .and_then(|item| item.amount.checked_sub(*by))
                .filter(|left| *left >= 0)
                .ok_or(ItemRepoError::Conflict(
                    "the stack holds fewer pieces than the decrement",
                ))?;
            if left == 0 {
                items.remove(index);
            } else if let Some(item) = items.get_mut(index) {
                item.amount = left;
            }
        }
        ItemOpRecord::SetDuration { at, serial, to } => {
            let index = find(items, *serial, *at)?;
            if *to < 0 {
                return Err(ItemRepoError::Db(DbError::StoredValue("duration")));
            }
            if let Some(item) = items.get_mut(index) {
                item.duration = *to;
            }
        }
        ItemOpRecord::SetExpiry { at, serial, to } => {
            let index = find(items, *serial, *at)?;
            if let Some(item) = items.get_mut(index) {
                item.expires_at = *to;
            }
        }
        ItemOpRecord::SetFlag {
            at,
            serial,
            from,
            to,
        } => {
            let item = items
                .iter_mut()
                .find(|item| {
                    item.serial == *serial
                        && is_at(item, *at)
                        && (item.item_flag == *from
                            || (Some(item.item_flag) == bound_form(*from)
                                && item.remaining_rental_time > 0))
                })
                .ok_or(ItemRepoError::Conflict(FLAG_MISSED))?;
            if item.item_flag != *from {
                item.remaining_rental_time = 0;
            }
            item.item_flag = *to;
        }
        ItemOpRecord::Become {
            at,
            serial,
            from,
            to,
            duration,
            flag,
        } => {
            let index = find(items, *serial, *at)?;
            let item = items
                .get_mut(index)
                .filter(|item| item.item_id == *from && item.amount == 1)
                .ok_or(ItemRepoError::Conflict(BECOME_MISSED))?;
            item.item_id = *to;
            item.duration = *duration;
            item.item_flag = *flag;
        }
    }
    Ok(())
}

/// Whether two items share a slot (the deferred slot key of Postgres).
pub(super) fn slots_shared(items: &[CharacterItem]) -> bool {
    items.iter().enumerate().any(|(i, a)| {
        items
            .iter()
            .skip(i.saturating_add(1))
            .any(|b| a.container == b.container && a.slot_number == b.slot_number)
    })
}
