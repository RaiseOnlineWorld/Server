//! The Clan Bank in Postgres (Phase 6 Task 12c; `docs/data/tables/inventory_slot.md` section 8,
//! `docs/data/tables/clan.md` section 7).
//!
//! **The item's own row travels**, never a copy from the server's memory: a whole stack keeps its serial and
//! only its slot row changes the owner; a part becomes a new item whose row the database copies; pieces that
//! join a stack leave their serial behind. Every statement names the owner, the slot and the pieces it expects.
//!
//! Between two saves the server's memory knows more of an item than its row: what is left of its duration
//! or its uses. So a deposit writes that first ([`pieces::set_duration`]); without it a partly used pack
//! would come back as full as its last save was.
//!
//! Who uses the bank at the moment is not known here: that lock is the server's memory alone.

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};

use super::bank::{move_balances, note_material};
use super::codes::{Balances, ClanAuthority, ClanCurrency, ClanLogEvent};
use super::commit::lock_clan;
use super::{ClanError, refusal};
use crate::repo::character::CLAN_BANK_CONTAINER;
use crate::repo::item::{ItemOpRecord, ItemTxnRecord};
use crate::repo::item_owner::Owners;
use crate::repo::item_pg;
use crate::repo::pieces;
use crate::repo::social::one_row;

/// Pieces in a slot of the bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankItem {
    /// `item_serial`.
    pub serial: i64,
    /// `item_id`.
    pub item_id: i32,
    /// The pieces that move.
    pub amount: i32,
    /// The slot of the bank.
    pub slot: i32,
}

/// What a deposit asks of the clan besides its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankGate {
    /// The lowest grade of the clan. Its Clan Premium has to run too.
    pub minimum_grade: i16,
    /// What is left of the item's duration, as the server's memory knows it.
    pub duration: i32,
}

/// Refused unless `member` may put something in now.
async fn must_take(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    minimum_grade: i16,
    at: Timestamp,
) -> Result<(), ClanError> {
    let is_open = sqlx::query_scalar!(
        r#"SELECT count(*) AS "is_open!"
           FROM game.clan c JOIN game.clan_member m USING (clan_id)
           WHERE c.clan_id = $1 AND m.character_id = $2 AND c.grade >= $3
             AND c.premium_ends_at > TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'"#,
        clan.0,
        member.0,
        minimum_grade,
        at.as_microsecond(),
    )
    .fetch_one(tx)
    .await?;
    if is_open == 1 {
        Ok(())
    } else {
        Err(ClanError::Conflict(refusal::BANK))
    }
}

/// Refused unless `member` is of a rank up to `lowest`.
async fn must_be(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    lowest: ClanAuthority,
) -> Result<(), ClanError> {
    let code = sqlx::query_scalar!(
        "SELECT authority FROM game.clan_member WHERE clan_id = $1 AND character_id = $2",
        clan.0,
        member.0,
    )
    .fetch_optional(tx)
    .await?;
    let rank = code.and_then(ClanAuthority::from_code);
    let may = match lowest {
        ClanAuthority::Member => rank.is_some(),
        _ => matches!(rank, Some(ClanAuthority::Leader | ClanAuthority::Assistant)),
    };
    if may {
        Ok(())
    } else {
        Err(ClanError::Conflict(refusal::NO_MEMBER))
    }
}

/// The pieces that `side` gives go from the member's bag into the bank; `held`: what lies in that slot.
pub(super) async fn deposit(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    side: &ItemTxnRecord,
    (item, held): (BankItem, i32),
    gate: BankGate,
    at: Timestamp,
) -> Result<(), ClanError> {
    let member = side.character;
    let (stack, _) = side
        .ops
        .first()
        .and_then(|op| pieces::taken(member, op))
        .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
    lock_clan(tx, clan).await?;
    must_take(tx, clan, member, gate.minimum_grade, at).await?;
    pieces::set_duration(tx, stack, gate.duration).await?;
    // Nothing that ends by itself or belongs to the test shop may lie here, whatever memory believes.
    let fits = sqlx::query_scalar!(
        r#"SELECT count(*) AS "fits!" FROM game.item_instance
           WHERE item_serial = $1 AND item_id = $2 AND amount = $3
             AND expires_at IS NULL AND NOT is_test_shop_item"#,
        stack.serial,
        item.item_id,
        stack.amount,
    )
    .fetch_one(&mut *tx)
    .await?;
    if fits != 1 {
        return Err(ClanError::Conflict(pieces::STACK_MISSED));
    }
    if held == 0 && item.serial == stack.serial {
        let done = sqlx::query!(
            "UPDATE game.inventory_slot
             SET character_id = NULL, clan_id = $5, container = $6, slot_number = $7
             WHERE item_serial = $1 AND character_id = $2 AND container = $3 AND slot_number = $4",
            stack.serial,
            member.0,
            stack.at.container,
            stack.at.slot_number,
            clan.0,
            CLAN_BANK_CONTAINER.0,
            item.slot,
        )
        .execute(&mut *tx)
        .await?;
        one_row(&done, pieces::STACK_MISSED)?;
    } else {
        if held == 0 {
            // Before the pieces leave: the row may go with the last of them.
            pieces::copy_row(tx, stack.serial, item.serial, item.amount).await?;
            sqlx::query!(
                "INSERT INTO game.inventory_slot (item_serial, container, clan_id, slot_number)
                 VALUES ($1, $2, $3, $4)",
                item.serial,
                CLAN_BANK_CONTAINER.0,
                clan.0,
                item.slot,
            )
            .execute(&mut *tx)
            .await?;
        } else {
            change_held(tx, clan, item, held, held.checked_add(item.amount)).await?;
        }
        let bag = Owners::of_character(member.0);
        if !item_pg::take_pieces(tx, bag, stack.at, stack.serial, item.amount).await? {
            return Err(ClanError::Conflict(pieces::STACK_MISSED));
        }
    }
    let event = ClanLogEvent::ItemDeposited;
    tell(tx, clan, member, event, item, at).await
}

/// The stack `item` of the bank, which holds `from`, holds `to` from now on; the item goes with its last
/// piece.
async fn change_held(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    item: BankItem,
    from: i32,
    to: Option<i32>,
) -> Result<(), ClanError> {
    let to = to.ok_or(ClanError::Conflict(pieces::WRONG_PIECES))?;
    let done = sqlx::query!(
        "UPDATE game.item_instance i SET amount = CASE WHEN $6::int4 > 0 THEN $6 ELSE i.amount END
         WHERE i.item_serial = $1 AND i.item_id = $2 AND i.amount = $5
           AND EXISTS (SELECT 1 FROM game.inventory_slot s
                       WHERE s.item_serial = i.item_serial AND s.clan_id = $3
                         AND s.slot_number = $4)",
        item.serial,
        item.item_id,
        clan.0,
        item.slot,
        from,
        to,
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, pieces::STACK_MISSED)?;
    if to > 0 {
        return Ok(());
    }
    sqlx::query!(
        "DELETE FROM game.inventory_slot WHERE item_serial = $1 AND clan_id = $2",
        item.serial,
        clan.0,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM game.item_instance WHERE item_serial = $1",
        item.serial
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// The pieces that `side` receives come out of the stack `item`, which holds `held`. The one who takes them
/// must be the leader or an assistant.
pub(super) async fn withdraw(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    side: &ItemTxnRecord,
    (item, held): (BankItem, i32),
    at: Timestamp,
) -> Result<(), ClanError> {
    let member = side.character;
    lock_clan(tx, clan).await?;
    must_be(tx, clan, member, ClanAuthority::Assistant).await?;
    if item.amount == held {
        let to = whole(side, item).ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
        let done = sqlx::query!(
            "UPDATE game.inventory_slot s
             SET character_id = $5, clan_id = NULL, container = $6, slot_number = $7
             WHERE s.item_serial = $1 AND s.clan_id = $2 AND s.container = $3
               AND s.slot_number = $4
               AND EXISTS (SELECT 1 FROM game.item_instance i
                           WHERE i.item_serial = s.item_serial AND i.amount = $8 AND i.item_id = $9)",
            item.serial,
            clan.0,
            CLAN_BANK_CONTAINER.0,
            item.slot,
            member.0,
            to.container,
            to.slot_number,
            item.amount,
            item.item_id,
        )
        .execute(&mut *tx)
        .await?;
        one_row(&done, pieces::STACK_MISSED)?;
    } else {
        let bag = Owners::of_character(member.0);
        for op in &side.ops {
            match pieces::received(op) {
                Some((at, serial, arriving, None)) => {
                    pieces::copy_row(tx, item.serial, serial, arriving).await?;
                    sqlx::query!(
                        "INSERT INTO game.inventory_slot
                             (item_serial, container, character_id, slot_number)
                         VALUES ($1, $2, $3, $4)",
                        serial,
                        at.container,
                        member.0,
                        at.slot_number,
                    )
                    .execute(&mut *tx)
                    .await?;
                }
                Some((_, serial, _, Some(_))) => {
                    must_be_alike(tx, item.serial, serial).await?;
                    item_pg::apply_op(tx, bag, op).await?;
                }
                None => return Err(ClanError::Conflict(refusal::NO_CHANGE)),
            }
        }
        change_held(tx, clan, item, held, held.checked_sub(item.amount)).await?;
    }
    let event = ClanLogEvent::ItemWithdrawn;
    tell(tx, clan, member, event, item, at).await
}

/// Refused unless the two stacks are the same item: the server's memory judged the rest.
async fn must_be_alike(tx: &mut sqlx::PgConnection, a: i64, b: i64) -> Result<(), ClanError> {
    let same = sqlx::query_scalar!(
        r#"SELECT count(*) AS "same!" FROM game.item_instance a
           JOIN game.item_instance b ON b.item_id = a.item_id
           WHERE a.item_serial = $1 AND b.item_serial = $2"#,
        a,
        b,
    )
    .fetch_one(tx)
    .await?;
    if same == 1 {
        Ok(())
    } else {
        Err(ClanError::Conflict(pieces::OTHER_ITEM))
    }
}

/// The stack `item` goes to the slot `to`, and the stack `other` there comes to its place.
pub(super) async fn rearrange(
    tx: &mut sqlx::PgConnection,
    (clan, by): (ClanId, CharacterId),
    item: BankItem,
    to: i32,
    other: Option<i64>,
) -> Result<(), ClanError> {
    lock_clan(tx, clan).await?;
    // Only the leader and the assistants move a stack inside the bank (P9-418, memory's MoveItemDenied).
    must_be(tx, clan, by, ClanAuthority::Assistant).await?;
    let in_target = sqlx::query_scalar!(
        "SELECT item_serial FROM game.inventory_slot
         WHERE clan_id = $1 AND container = $2 AND slot_number = $3",
        clan.0,
        CLAN_BANK_CONTAINER.0,
        to,
    )
    .fetch_optional(&mut *tx)
    .await?;
    if in_target != other {
        return Err(ClanError::Conflict(pieces::STACK_MISSED));
    }
    // One statement: the key of the slots is checked at its end.
    let done = sqlx::query!(
        "UPDATE game.inventory_slot SET slot_number = CASE item_serial WHEN $1 THEN $4::int4 ELSE $3::int4 END
         WHERE clan_id = $2 AND container = $6
           AND ((item_serial = $1 AND slot_number = $3) OR (item_serial = $5 AND slot_number = $4))",
        item.serial,
        clan.0,
        item.slot,
        to,
        other,
        CLAN_BANK_CONTAINER.0,
    )
    .execute(tx)
    .await?;
    if done.rows_affected() == 1 + u64::from(other.is_some()) {
        Ok(())
    } else {
        Err(ClanError::Conflict(pieces::STACK_MISSED))
    }
}

/// `delta` coins go into the bank, or come out of it below 0; the character's side has moved them already.
pub(super) async fn coins(
    tx: &mut sqlx::PgConnection,
    (clan, by): (ClanId, CharacterId),
    delta: i64,
    held_before: i64,
    minimum_grade: i16,
    at: Timestamp,
) -> Result<(), ClanError> {
    let held = lock_clan(tx, clan).await?;
    if held.bank_gold != held_before {
        return Err(ClanError::Conflict(refusal::STALE));
    }
    let event = if delta > 0 {
        must_take(tx, clan, by, minimum_grade, at).await?;
        ClanLogEvent::CoinsDeposited
    } else {
        must_be(tx, clan, by, ClanAuthority::Assistant).await?;
        ClanLogEvent::CoinsWithdrawn
    };
    let delta = Balances::of(ClanCurrency::BankGold, delta);
    move_balances(tx, clan, Some(by), event, delta, at).await
}

/// The diary entry: the pieces that moved, and the pieces of this item the bank holds then.
async fn tell(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    event: ClanLogEvent,
    item: BankItem,
    at: Timestamp,
) -> Result<(), ClanError> {
    let held = sqlx::query_scalar!(
        r#"SELECT COALESCE(sum(i.amount), 0)::int8 AS "held!"
           FROM game.inventory_slot s JOIN game.item_instance i USING (item_serial)
           WHERE s.clan_id = $1 AND s.container = $2 AND i.item_id = $3"#,
        clan.0,
        CLAN_BANK_CONTAINER.0,
        item.item_id,
    )
    .fetch_one(&mut *tx)
    .await?;
    let pieces = i64::from(item.amount);
    let delta = if event == ClanLogEvent::ItemDeposited {
        pieces
    } else {
        pieces.saturating_neg()
    };
    note_material(tx, clan, member, event, (item.item_id, delta, held), at).await
}

/// Whether the bank of `clan`, whose row is locked, holds nothing.
pub(super) async fn is_empty(tx: &mut sqlx::PgConnection, clan: ClanId) -> Result<bool, ClanError> {
    let held = sqlx::query_scalar!(
        r#"SELECT count(*) AS "held!" FROM game.inventory_slot WHERE clan_id = $1"#,
        clan.0
    )
    .fetch_one(tx)
    .await?;
    Ok(held == 0)
}

/// Where the whole stack `item` arrives; `None` when the side does anything else.
fn whole(side: &ItemTxnRecord, item: BankItem) -> Option<crate::repo::item::Place> {
    let [op] = side.ops.as_slice() else {
        return None;
    };
    pieces::received(op)
        .filter(|(_, serial, amount, held)| {
            held.is_none() && (*serial, *amount) == (item.serial, item.amount)
        })
        .map(|(at, ..)| at)
}

/// Whether `side` receives exactly the pieces of `item`, which lie in a stack of `held`: the whole stack
/// under its serial, or a part of it that never takes that serial along.
pub(super) fn is_arrival(side: &ItemTxnRecord, item: BankItem, held: i32) -> bool {
    if item.amount == held {
        return whole(side, item).is_some();
    }
    let keeps_serial = |op: &ItemOpRecord| {
        pieces::received(op).is_some_and(|(_, serial, ..)| serial == item.serial)
    };
    item.amount > 0
        && item.amount < held
        && pieces::pieces_received(&side.ops) == Some(item.amount)
        && !side.ops.iter().any(keeps_serial)
}

/// Whether `side` gives exactly the pieces of `item` out of the stack `source`, and the serial they get in the
/// bank fits: `held` pieces lie in that slot.
pub(super) fn is_departure(side: &ItemTxnRecord, source: i64, item: BankItem, held: i32) -> bool {
    let [op] = side.ops.as_slice() else {
        return false;
    };
    let Some((stack, given)) = pieces::taken(side.character, op) else {
        return false;
    };
    let is_whole = given == stack.amount;
    let keeps_serial = item.serial == source;
    (stack.serial, given) == (source, item.amount)
        && held >= 0
        && keeps_serial == (held == 0 && is_whole)
}
