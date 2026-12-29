//! Pieces that change hands inside one database transaction without passing through the server's memory
//! (Phase 6 Task 3): goods into escrow, out of it, into the My Orders box and out of that.
//!
//! The item's own row travels (durability, runes, flag, expiry), never a copy from memory: a whole stack
//! keeps its serial and only its slot row changes ([`hand_over`]); a part becomes a new stack whose row is
//! copied by the database ([`split_off`]); pieces that join a stack of the same item leave their serial
//! behind ([`pour`]). Every statement names the owner, the place and the amount it expects.

use ro_util::CharacterId;

use super::item::{ItemOpRecord, ItemRepoError, Place};
use super::item_owner::Owners;
use super::item_pg;
use super::violated_constraint;

/// A stack in a slot of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stack {
    pub(super) character: CharacterId,
    pub(super) at: Place,
    pub(super) serial: i64,
    /// The pieces it is expected to hold.
    pub(super) amount: i32,
}

/// The conflict of a stack that is not where it is expected or holds another amount.
pub(crate) const STACK_MISSED: &str = "the stack is not at the expected place or amount";
/// The conflict of pieces poured into a stack of another item.
pub(crate) const OTHER_ITEM: &str = "the pieces are another item";
/// The conflict of ops that do not take or give exactly the pieces the record names.
pub(crate) const WRONG_PIECES: &str = "the ops do not move the pieces of the record";

fn moved(done: &sqlx::postgres::PgQueryResult) -> Result<(), ItemRepoError> {
    if done.rows_affected() == 1 {
        Ok(())
    } else {
        Err(ItemRepoError::Conflict(STACK_MISSED))
    }
}

/// The item of `stack` has `duration` left: what the server's memory knows of it before it changes hands.
pub(super) async fn set_duration(
    tx: &mut sqlx::PgConnection,
    stack: Stack,
    duration: i32,
) -> Result<(), ItemRepoError> {
    let op = ItemOpRecord::SetDuration {
        at: stack.at,
        serial: stack.serial,
        to: duration,
    };
    item_pg::apply_op(tx, Owners::of_character(stack.character.0), &op).await
}

/// The whole stack `from` goes to the slot `to` of `taker` and keeps its serial.
pub(super) async fn hand_over(
    tx: &mut sqlx::PgConnection,
    from: Stack,
    taker: CharacterId,
    to: Place,
) -> Result<(), ItemRepoError> {
    let done = sqlx::query!(
        "UPDATE game.inventory_slot s
         SET character_id = $6, container = $7, slot_number = $8
         WHERE s.item_serial = $1 AND s.character_id = $2 AND s.container = $3
           AND s.slot_number = $4
           AND EXISTS (SELECT 1 FROM game.item_instance i
                       WHERE i.item_serial = s.item_serial AND i.amount = $5)",
        from.serial,
        from.character.0,
        from.at.container,
        from.at.slot_number,
        from.amount,
        taker.0,
        to.container,
        to.slot_number,
    )
    .execute(tx)
    .await?;
    moved(&done)
}

/// `pieces` of the stack `from`, fewer than it holds, become the new stack `serial` in the slot `to` of
/// `taker`.
pub(super) async fn split_off(
    tx: &mut sqlx::PgConnection,
    from: Stack,
    pieces: i32,
    serial: i64,
    taker: CharacterId,
    to: Place,
) -> Result<(), ItemRepoError> {
    if pieces <= 0 || pieces >= from.amount {
        return Err(ItemRepoError::Conflict(WRONG_PIECES));
    }
    let done = sqlx::query!(
        "UPDATE game.item_instance i SET amount = i.amount - $6
         WHERE i.item_serial = $1 AND i.amount = $5
           AND EXISTS (SELECT 1 FROM game.inventory_slot s
                       WHERE s.item_serial = i.item_serial AND s.character_id = $2
                         AND s.container = $3 AND s.slot_number = $4)",
        from.serial,
        from.character.0,
        from.at.container,
        from.at.slot_number,
        from.amount,
        pieces,
    )
    .execute(&mut *tx)
    .await?;
    moved(&done)?;
    copy_row(tx, from.serial, serial, pieces).await?;
    sqlx::query!(
        "INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number)
         VALUES ($1, $2, $3, $4)",
        serial,
        to.container,
        taker.0,
        to.slot_number,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The item `serial` with `pieces`, everything else as the row of the item `from` has it. It needs a place in
/// the same transaction.
pub(super) async fn copy_row(
    tx: &mut sqlx::PgConnection,
    from: i64,
    serial: i64,
    pieces: i32,
) -> Result<(), ItemRepoError> {
    sqlx::query!(
        "INSERT INTO game.item_instance
             (item_serial, item_id, amount, duration, remaining_rental_time, expires_at,
              item_flag, is_test_shop_item,
              is_rune1_slot_empty, is_rune1_slot_open, rune1_type, rune1_value,
              rune1_limited_slot, rune1_flag, rune1_expires_at,
              is_rune2_slot_empty, is_rune2_slot_open, rune2_type, rune2_value,
              rune2_limited_slot, rune2_flag, rune2_expires_at,
              is_rune3_slot_empty, is_rune3_slot_open, rune3_type, rune3_value,
              rune3_limited_slot, rune3_flag, rune3_expires_at,
              is_rune4_slot_empty, is_rune4_slot_open, rune4_type, rune4_value,
              rune4_limited_slot, rune4_flag, rune4_expires_at)
         SELECT $2::int8, item_id, $3::int4, duration, remaining_rental_time, expires_at,
                item_flag, is_test_shop_item,
                is_rune1_slot_empty, is_rune1_slot_open, rune1_type, rune1_value,
                rune1_limited_slot, rune1_flag, rune1_expires_at,
                is_rune2_slot_empty, is_rune2_slot_open, rune2_type, rune2_value,
                rune2_limited_slot, rune2_flag, rune2_expires_at,
                is_rune3_slot_empty, is_rune3_slot_open, rune3_type, rune3_value,
                rune3_limited_slot, rune3_flag, rune3_expires_at,
                is_rune4_slot_empty, is_rune4_slot_open, rune4_type, rune4_value,
                rune4_limited_slot, rune4_flag, rune4_expires_at
         FROM game.item_instance WHERE item_serial = $1",
        from,
        serial,
        pieces,
    )
    .execute(&mut *tx)
    .await
    .map_err(|error| match violated_constraint(&error) {
        Some("item_instance_pkey") => ItemRepoError::SerialTaken(serial),
        _ => ItemRepoError::from(error),
    })?;
    Ok(())
}

/// `pieces` of the stack `from` join the stack `into` of the same item; `from` is gone when none is left. The
/// same item is the whole stored item (P9-605): the item number, the flag, the test shop mark, the end of a timed
/// item and the four runes. The duration and the rental time are left out: memory knows them before a save
/// writes them.
pub(super) async fn pour(
    tx: &mut sqlx::PgConnection,
    from: Stack,
    pieces: i32,
    into: Stack,
) -> Result<(), ItemRepoError> {
    let total = into
        .amount
        .checked_add(pieces)
        .filter(|_| pieces > 0 && pieces <= from.amount && from.serial != into.serial)
        .ok_or(ItemRepoError::Conflict(WRONG_PIECES))?;
    let same = sqlx::query_scalar!(
        r#"SELECT count(*) AS "same!" FROM game.item_instance a
           JOIN game.item_instance b
             ON b.item_id = a.item_id AND b.item_flag = a.item_flag
            AND b.is_test_shop_item = a.is_test_shop_item
            AND b.expires_at IS NOT DISTINCT FROM a.expires_at
            AND (a.is_rune1_slot_empty, a.is_rune1_slot_open, a.rune1_type, a.rune1_value,
                  a.rune1_limited_slot, a.rune1_flag, a.rune1_expires_at, a.is_rune2_slot_empty,
                  a.is_rune2_slot_open, a.rune2_type, a.rune2_value, a.rune2_limited_slot,
                  a.rune2_flag, a.rune2_expires_at, a.is_rune3_slot_empty, a.is_rune3_slot_open,
                  a.rune3_type, a.rune3_value, a.rune3_limited_slot, a.rune3_flag,
                  a.rune3_expires_at, a.is_rune4_slot_empty, a.is_rune4_slot_open, a.rune4_type,
                  a.rune4_value, a.rune4_limited_slot, a.rune4_flag, a.rune4_expires_at)
                IS NOT DISTINCT FROM
                (b.is_rune1_slot_empty, b.is_rune1_slot_open, b.rune1_type, b.rune1_value,
                  b.rune1_limited_slot, b.rune1_flag, b.rune1_expires_at, b.is_rune2_slot_empty,
                  b.is_rune2_slot_open, b.rune2_type, b.rune2_value, b.rune2_limited_slot,
                  b.rune2_flag, b.rune2_expires_at, b.is_rune3_slot_empty, b.is_rune3_slot_open,
                  b.rune3_type, b.rune3_value, b.rune3_limited_slot, b.rune3_flag,
                  b.rune3_expires_at, b.is_rune4_slot_empty, b.is_rune4_slot_open, b.rune4_type,
                  b.rune4_value, b.rune4_limited_slot, b.rune4_flag, b.rune4_expires_at)
           WHERE a.item_serial = $1 AND b.item_serial = $2 AND a.amount = $3"#,
        from.serial,
        into.serial,
        from.amount,
    )
    .fetch_one(&mut *tx)
    .await?;
    if same != 1 {
        return Err(ItemRepoError::Conflict(OTHER_ITEM));
    }
    let giver = Owners::of_character(from.character.0);
    if !item_pg::take_pieces(tx, giver, from.at, from.serial, pieces).await? {
        return Err(ItemRepoError::Conflict(STACK_MISSED));
    }
    item_pg::apply_op(
        tx,
        Owners::of_character(into.character.0),
        &ItemOpRecord::SetAmount {
            at: into.at,
            serial: into.serial,
            from: into.amount,
            to: total,
        },
    )
    .await
}

/// What one op takes out of its owner's bags: the stack it names with the amount the server read, and the
/// pieces that leave. `None` for an op that takes nothing.
pub(super) fn taken(owner: CharacterId, op: &ItemOpRecord) -> Option<(Stack, i32)> {
    match *op {
        ItemOpRecord::Delete { at, serial, amount } if amount > 0 => Some((
            Stack {
                character: owner,
                at,
                serial,
                amount,
            },
            amount,
        )),
        ItemOpRecord::SetAmount {
            at,
            serial,
            from,
            to,
        } if to > 0 && to < from => Some((
            Stack {
                character: owner,
                at,
                serial,
                amount: from,
            },
            from.checked_sub(to)?,
        )),
        _ => None,
    }
}

/// What one op puts into its owner's bags: the place, the serial there after it, the pieces that arrive
/// and, for a stack that grows, the pieces it held. `None` for an op that gives nothing.
pub(super) fn received(op: &ItemOpRecord) -> Option<(Place, i64, i32, Option<i32>)> {
    match op {
        ItemOpRecord::Create { at, item } if item.amount > 0 => {
            Some((*at, item.serial, item.amount, None))
        }
        ItemOpRecord::SetAmount {
            at,
            serial,
            from,
            to,
        } if *from > 0 && to > from => Some((*at, *serial, to.checked_sub(*from)?, Some(*from))),
        _ => None,
    }
}

/// The pieces `ops` put into their owner's bags; `None` when one of them does anything else.
pub(super) fn pieces_received(ops: &[ItemOpRecord]) -> Option<i32> {
    ops.iter().try_fold(0i32, |sum, op| {
        received(op).and_then(|(_, _, pieces, _)| sum.checked_add(pieces))
    })
}

/// `pieces` of the stack `from` go to the slot `to` of `taker`: the whole stack under its own serial,
/// which `serial` must then be, or a part under the new serial `serial`.
pub(super) async fn send(
    tx: &mut sqlx::PgConnection,
    from: Stack,
    pieces: i32,
    serial: i64,
    taker: CharacterId,
    to: Place,
) -> Result<(), ItemRepoError> {
    match (pieces == from.amount, serial == from.serial) {
        (true, true) => hand_over(tx, from, taker, to).await,
        (false, false) => split_off(tx, from, pieces, serial, taker, to).await,
        _ => Err(ItemRepoError::Conflict(WRONG_PIECES)),
    }
}

/// `pieces` of the stack `from` go into the bags of `taker` as `ops` say, in their order: into stacks
/// there and into free slots. Refused unless the ops name exactly `pieces`.
pub(super) async fn receive(
    tx: &mut sqlx::PgConnection,
    mut from: Stack,
    pieces: i32,
    taker: CharacterId,
    ops: &[ItemOpRecord],
) -> Result<(), ItemRepoError> {
    if pieces <= 0 || pieces_received(ops) != Some(pieces) {
        return Err(ItemRepoError::Conflict(WRONG_PIECES));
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
                pour(tx, from, arriving, into).await?;
            }
            None => send(tx, from, arriving, serial, taker, at).await?,
        }
        from.amount = from.amount.saturating_sub(arriving);
    }
    Ok(())
}
