//! Pieces that change hands in the in-memory state: [`crate::repo::pieces`] with the same checks. The
//! goods on sale and in the My Orders boxes are the characters' `escrowed` items.

use ro_util::CharacterId;

use super::Characters;
use crate::repo::character::{CharacterItem, SERVER_CONTAINERS_FROM};
use crate::repo::item::{ItemOpRecord, NO_CHARACTER, Place};
use crate::repo::market::MarketError;
use crate::repo::pieces::{
    OTHER_ITEM, STACK_MISSED, Stack, WRONG_PIECES, pieces_received, received,
};

fn conflict<T>(what: &'static str) -> Result<T, MarketError> {
    Err(MarketError::Conflict(what))
}

/// The items of `character` in the kind of container `at` is.
pub(super) fn shelf(
    state: &mut Characters,
    character: CharacterId,
    at: Place,
) -> Result<&mut Vec<CharacterItem>, MarketError> {
    let shelves = if at.container >= SERVER_CONTAINERS_FROM {
        &mut state.escrowed
    } else {
        &mut state.held
    };
    if !shelves.iter().any(|(owner, _)| *owner == character) {
        shelves.push((character, Vec::new()));
    }
    shelves
        .iter_mut()
        .find(|(owner, _)| *owner == character)
        .map(|(_, items)| items)
        .ok_or(MarketError::Conflict(NO_CHARACTER))
}

pub(super) fn exists(state: &Characters, serial: i64) -> bool {
    let held = state.held.iter().flat_map(|(_, items)| items);
    let banked = state.banked.iter().flat_map(|(_, items)| items);
    let escrowed = state.escrowed.iter().flat_map(|(_, items)| items);
    held.chain(banked)
        .chain(escrowed)
        .any(|item| item.serial == serial)
}

/// Takes `pieces` of the stack `from` out of the state: the item with its amount and serial as they were.
pub(super) fn take_out(
    state: &mut Characters,
    from: Stack,
    pieces: i32,
) -> Result<CharacterItem, MarketError> {
    let items = shelf(state, from.character, from.at)?;
    let Some(index) = items.iter().position(|item| {
        item.serial == from.serial
            && item.container == from.at.container
            && item.slot_number == from.at.slot_number
            && item.amount == from.amount
    }) else {
        return conflict(STACK_MISSED);
    };
    let left = from.amount.saturating_sub(pieces);
    if pieces <= 0 || left < 0 {
        return conflict(WRONG_PIECES);
    }
    if left == 0 {
        return Ok(items.remove(index));
    }
    let Some(item) = items.get_mut(index) else {
        return conflict(STACK_MISSED);
    };
    let before = item.clone();
    item.amount = left;
    Ok(before)
}

/// [`crate::repo::pieces::send`] in memory.
pub(super) fn send(
    state: &mut Characters,
    from: Stack,
    pieces: i32,
    serial: i64,
    taker: CharacterId,
    to: Place,
) -> Result<(), MarketError> {
    if (pieces == from.amount) != (serial == from.serial) {
        return conflict(WRONG_PIECES);
    }
    let item = take_out(state, from, pieces)?;
    if exists(state, serial) {
        return Err(MarketError::SerialTaken(serial));
    }
    shelf(state, taker, to)?.push(CharacterItem {
        serial,
        container: to.container,
        slot_number: to.slot_number,
        amount: pieces,
        ..item
    });
    Ok(())
}

/// [`crate::repo::pieces::pour`] in memory.
pub(super) fn pour(
    state: &mut Characters,
    from: Stack,
    pieces: i32,
    into: Stack,
) -> Result<(), MarketError> {
    let given = take_out(state, from, pieces)?;
    let items = shelf(state, into.character, into.at)?;
    let Some(item) = items
        .iter_mut()
        .find(|item| item.serial == into.serial && from.serial != into.serial)
    else {
        return conflict(OTHER_ITEM);
    };
    // The whole stored item, not the item number alone (P9-605); the duration and the rental time are memory's.
    let is_same = item.item_id == given.item_id
        && item.item_flag == given.item_flag
        && item.is_test_shop_item == given.is_test_shop_item
        && item.expires_at == given.expires_at
        && item.runes == given.runes;
    if !is_same {
        return conflict(OTHER_ITEM);
    }
    if item.container != into.at.container
        || item.slot_number != into.at.slot_number
        || item.amount != into.amount
    {
        return conflict(STACK_MISSED);
    }
    item.amount = into
        .amount
        .checked_add(pieces)
        .ok_or(MarketError::Conflict(WRONG_PIECES))?;
    Ok(())
}

/// [`crate::repo::pieces::receive`] in memory.
pub(super) fn receive(
    state: &mut Characters,
    mut from: Stack,
    pieces: i32,
    taker: CharacterId,
    ops: &[ItemOpRecord],
) -> Result<(), MarketError> {
    if pieces <= 0 || pieces_received(ops) != Some(pieces) {
        return conflict(WRONG_PIECES);
    }
    for (at, serial, arriving, held) in ops.iter().filter_map(received) {
        match held {
            Some(amount) => {
                let into = Stack {
                    character: taker,
                    at,
                    serial,
                    amount,
                };
                pour(state, from, arriving, into)?;
            }
            None => send(state, from, arriving, serial, taker, at)?,
        }
        from.amount = from.amount.saturating_sub(arriving);
    }
    Ok(())
}
