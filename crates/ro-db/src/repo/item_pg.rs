//! The item repository in Postgres ([`super::item`] has the rules and the record types). Every
//! statement names what it expects to find; a statement that changes no row, or breaks one of the
//! keys the anti-dupe rules rely on, ends the transaction as a conflict.

use std::future::Future;

use jiff::Timestamp;
use sqlx::PgPool;

use super::economy_log;
use super::item::{
    ACTION_POINTS_FULL, AWAKE_REFUSED, AwakeChange, BANK_GOLD_REFUSED, BECOME_MISSED,
    DELETE_MISSED, FLAG_MISSED, GOLD_REFUSED, ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord,
    NewItemRow, Place, REWARD_TAKEN, RewardWrite, SEAL_PASSWORD_EXISTS, bound_form,
};
use super::item_owner::Owners;
use super::violated_constraint;
use crate::DbError;

/// The unique key of a character's slots; deferrable, so two items can change places.
const SLOT_KEY: &str = "inventory_slot_character_id_container_slot_number_key";
/// The same key of an account's bank slots.
const BANK_SLOT_KEY: &str = "inventory_slot_account_id_container_slot_number_key";
/// The deferred foreign key "every item has a place".
const PLACE_KEY: &str = "item_instance_item_serial_fkey";
/// The primary key of the items: a serial exists once.
const SERIAL_KEY: &str = "item_instance_pkey";
/// The primary key of the slots: an item is in one place.
const ONE_PLACE_KEY: &str = "inventory_slot_pkey";

/// Transaction control (K81: runtime statements): the slot keys are checked after every change of
/// the transaction ([`SLOT_KEY`], [`BANK_SLOT_KEY`]).
const DEFER_SLOT_KEYS: &str = "SET CONSTRAINTS game.inventory_slot_character_id_container_slot_number_key, game.inventory_slot_account_id_container_slot_number_key DEFERRED";
/// Transaction control: runs the checks of the slot keys and of "every item has a place"
/// ([`PLACE_KEY`]) now.
const CHECK_DEFERRED_KEYS: &str = "SET CONSTRAINTS game.inventory_slot_character_id_container_slot_number_key, game.inventory_slot_account_id_container_slot_number_key, game.item_instance_item_serial_fkey IMMEDIATE";
/// Transaction control: gives [`PLACE_KEY`] its initial mode back.
const DEFER_PLACE_KEY: &str = "SET CONSTRAINTS game.item_instance_item_serial_fkey DEFERRED";

/// Items in Postgres.
#[derive(Debug, Clone)]
pub struct PgItemRepo {
    pool: PgPool,
}

impl PgItemRepo {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// What a failed statement means for the transaction: a constraint the anti-dupe rules rely on is
/// a conflict or a taken serial, everything else a database error.
fn refusal(error: sqlx::Error, new_serial: Option<i64>) -> ItemRepoError {
    match (violated_constraint(&error), new_serial) {
        (Some(SERIAL_KEY), Some(serial)) => ItemRepoError::SerialTaken(serial),
        (Some(SLOT_KEY | BANK_SLOT_KEY), _) => {
            ItemRepoError::Conflict("the slot holds another item")
        }
        (Some(ONE_PLACE_KEY), _) => ItemRepoError::Conflict("the item already has a place"),
        (Some(PLACE_KEY), _) => ItemRepoError::Conflict("an item would be left without a place"),
        _ => ItemRepoError::from(error),
    }
}

/// `Ok` when the statement changed exactly one row, the conflict `what` otherwise.
fn one_row(done: &sqlx::postgres::PgQueryResult, what: &'static str) -> Result<(), ItemRepoError> {
    if done.rows_affected() == 1 {
        Ok(())
    } else {
        Err(ItemRepoError::Conflict(what))
    }
}

async fn create(
    tx: &mut sqlx::PgConnection,
    owners: Owners,
    at: Place,
    item: &NewItemRow,
) -> Result<(), ItemRepoError> {
    let [r1, r2, r3, r4] = &item.runes;
    let micros = |at: Option<Timestamp>| at.map(|t| t.as_microsecond());
    sqlx::query!(
        r#"INSERT INTO game.item_instance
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
           VALUES ($1, $2, $3, $4, $5,
                   TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond',
                   $7, $8,
                   $9, $10, $11, $12, $13, $14,
                   TIMESTAMPTZ 'epoch' + $15::bigint * INTERVAL '1 microsecond',
                   $16, $17, $18, $19, $20, $21,
                   TIMESTAMPTZ 'epoch' + $22::bigint * INTERVAL '1 microsecond',
                   $23, $24, $25, $26, $27, $28,
                   TIMESTAMPTZ 'epoch' + $29::bigint * INTERVAL '1 microsecond',
                   $30, $31, $32, $33, $34, $35,
                   TIMESTAMPTZ 'epoch' + $36::bigint * INTERVAL '1 microsecond')"#,
        item.serial,
        item.item_id,
        item.amount,
        item.duration,
        item.remaining_rental_time,
        micros(item.expires_at),
        item.item_flag,
        item.is_test_shop_item,
        r1.is_empty,
        r1.is_open,
        r1.kind,
        r1.value,
        r1.limited_slot,
        r1.flag,
        micros(r1.expires_at),
        r2.is_empty,
        r2.is_open,
        r2.kind,
        r2.value,
        r2.limited_slot,
        r2.flag,
        micros(r2.expires_at),
        r3.is_empty,
        r3.is_open,
        r3.kind,
        r3.value,
        r3.limited_slot,
        r3.flag,
        micros(r3.expires_at),
        r4.is_empty,
        r4.is_open,
        r4.kind,
        r4.value,
        r4.limited_slot,
        r4.flag,
        micros(r4.expires_at),
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, Some(item.serial)))?;
    let (character, account) = owners.of(at);
    sqlx::query!(
        "INSERT INTO game.inventory_slot
             (item_serial, container, character_id, slot_number, account_id)
         VALUES ($1, $2, $3, $4, $5)",
        item.serial,
        at.container,
        character,
        at.slot_number,
        account,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    Ok(())
}

/// Moves the slot row of `serial` from `from` to `to`, conditional on the expected place and owner; a
/// move into or out of the bank changes the owner with the place.
async fn relocate(
    tx: &mut sqlx::PgConnection,
    owners: Owners,
    serial: i64,
    from: Place,
    to: Place,
) -> Result<(), ItemRepoError> {
    let (character, account) = owners.of(from);
    let (new_character, new_account) = owners.of(to);
    let done = sqlx::query!(
        "UPDATE game.inventory_slot
         SET container = $5, slot_number = $6, character_id = $8, account_id = $9
         WHERE item_serial = $1 AND character_id IS NOT DISTINCT FROM $2
           AND account_id IS NOT DISTINCT FROM $7 AND container = $3 AND slot_number = $4",
        serial,
        character,
        from.container,
        from.slot_number,
        to.container,
        to.slot_number,
        account,
        new_character,
        new_account,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, "the item is not at the expected place")
}

/// Removes the slot row, then the item, where the item is at `at` and holds exactly `amount`
/// pieces. Both statements ask for the amount: the second one may wait for a writer of the stack, and
/// what that writer added must not go with it (the account's lock keeps such a writer away from the
/// bank; this holds without it).
async fn delete(
    tx: &mut sqlx::PgConnection,
    owners: Owners,
    at: Place,
    serial: i64,
    amount: i32,
) -> Result<(), ItemRepoError> {
    let (character, account) = owners.of(at);
    let done = sqlx::query!(
        "DELETE FROM game.inventory_slot s
         WHERE s.item_serial = $1 AND s.character_id IS NOT DISTINCT FROM $2
           AND s.account_id IS NOT DISTINCT FROM $6 AND s.container = $3 AND s.slot_number = $4
           AND EXISTS (SELECT 1 FROM game.item_instance i
                       WHERE i.item_serial = s.item_serial AND i.amount = $5)",
        serial,
        character,
        at.container,
        at.slot_number,
        amount,
        account,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, DELETE_MISSED)?;
    let done = sqlx::query!(
        "DELETE FROM game.item_instance WHERE item_serial = $1 AND amount = $2",
        serial,
        amount
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, DELETE_MISSED)
}

/// Takes `by` pieces of the item `serial` at `at` of `owners`, relative to the stored amount (two
/// writers of one stack can never take more than it holds); a stack that would reach 0 is removed
/// instead (`item_instance_amount_check`). `Ok(false)`: the item is not there or holds fewer
/// pieces, and nothing changed. The decrement of a transaction ([`ItemOpRecord::Decrement`], the
/// carried uses) and of a save (K173 (1)).
pub(super) async fn take_pieces(
    tx: &mut sqlx::PgConnection,
    owners: Owners,
    at: Place,
    serial: i64,
    by: i32,
) -> Result<bool, sqlx::Error> {
    let (character, account) = owners.of(at);
    let done = sqlx::query!(
        "UPDATE game.item_instance i SET amount = i.amount - $5
                 WHERE i.item_serial = $1 AND i.amount > $5
                   AND EXISTS (SELECT 1 FROM game.inventory_slot s
                               WHERE s.item_serial = i.item_serial
                                 AND s.character_id IS NOT DISTINCT FROM $2
                                 AND s.account_id IS NOT DISTINCT FROM $6
                                 AND s.container = $3 AND s.slot_number = $4)",
        serial,
        character,
        at.container,
        at.slot_number,
        by,
        account,
    )
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 1 {
        return Ok(true);
    }
    let gone = sqlx::query!(
        "DELETE FROM game.inventory_slot s
         WHERE s.item_serial = $1 AND s.character_id IS NOT DISTINCT FROM $2
           AND s.account_id IS NOT DISTINCT FROM $6 AND s.container = $3 AND s.slot_number = $4
           AND EXISTS (SELECT 1 FROM game.item_instance i
                       WHERE i.item_serial = s.item_serial AND i.amount = $5)",
        serial,
        character,
        at.container,
        at.slot_number,
        by,
        account,
    )
    .execute(&mut *tx)
    .await?;
    if gone.rows_affected() != 1 {
        return Ok(false);
    }
    let item = sqlx::query!(
        "DELETE FROM game.item_instance WHERE item_serial = $1",
        serial
    )
    .execute(&mut *tx)
    .await?;
    Ok(item.rows_affected() == 1)
}

pub(super) async fn apply_op(
    tx: &mut sqlx::PgConnection,
    owners: Owners,
    op: &ItemOpRecord,
) -> Result<(), ItemRepoError> {
    match op {
        ItemOpRecord::Create { at, item } => create(tx, owners, *at, item).await,
        ItemOpRecord::Delete { at, serial, amount } => {
            delete(tx, owners, *at, *serial, *amount).await
        }
        ItemOpRecord::Move { serial, from, to } => relocate(tx, owners, *serial, *from, *to).await,
        ItemOpRecord::Swap { a, b } => {
            // The slot key is deferred for the transaction, so the two rows may pass through the
            // same slot.
            relocate(tx, owners, a.1, a.0, b.0).await?;
            relocate(tx, owners, b.1, b.0, a.0).await
        }
        ItemOpRecord::SetAmount {
            at,
            serial,
            from,
            to,
        } => {
            let (character, account) = owners.of(*at);
            let done = sqlx::query!(
                "UPDATE game.item_instance i SET amount = $6
                 WHERE i.item_serial = $1 AND i.amount = $5
                   AND EXISTS (SELECT 1 FROM game.inventory_slot s
                               WHERE s.item_serial = i.item_serial
                                 AND s.character_id IS NOT DISTINCT FROM $2
                                 AND s.account_id IS NOT DISTINCT FROM $7
                                 AND s.container = $3 AND s.slot_number = $4)",
                serial,
                character,
                at.container,
                at.slot_number,
                from,
                to,
                account,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| refusal(e, None))?;
            one_row(&done, "the stack does not hold the expected amount")
        }
        ItemOpRecord::Decrement { at, serial, by } => {
            if *by <= 0 {
                return Err(ItemRepoError::Conflict(
                    "a decrement takes at least one piece",
                ));
            }
            if take_pieces(tx, owners, *at, *serial, *by)
                .await
                .map_err(|e| refusal(e, None))?
            {
                Ok(())
            } else {
                Err(ItemRepoError::Conflict(
                    "the stack holds fewer pieces than the decrement",
                ))
            }
        }
        ItemOpRecord::SetDuration { at, serial, to } => {
            let (character, account) = owners.of(*at);
            let done = sqlx::query!(
                "UPDATE game.item_instance i SET duration = $5
                 WHERE i.item_serial = $1
                   AND EXISTS (SELECT 1 FROM game.inventory_slot s
                               WHERE s.item_serial = i.item_serial
                                 AND s.character_id IS NOT DISTINCT FROM $2
                                 AND s.account_id IS NOT DISTINCT FROM $6
                                 AND s.container = $3 AND s.slot_number = $4)",
                serial,
                character,
                at.container,
                at.slot_number,
                to,
                account,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| refusal(e, None))?;
            one_row(&done, "the item is not at the expected place")
        }
        ItemOpRecord::SetExpiry { at, serial, to } => {
            let (character, account) = owners.of(*at);
            let done = sqlx::query!(
                "UPDATE game.item_instance i
                 SET expires_at = TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond'
                 WHERE i.item_serial = $1
                   AND EXISTS (SELECT 1 FROM game.inventory_slot s
                               WHERE s.item_serial = i.item_serial
                                 AND s.character_id IS NOT DISTINCT FROM $2
                                 AND s.account_id IS NOT DISTINCT FROM $6
                                 AND s.container = $3 AND s.slot_number = $4)",
                serial,
                character,
                at.container,
                at.slot_number,
                to.map(|t| t.as_microsecond()),
                account,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| refusal(e, None))?;
            one_row(&done, "the item is not at the expected place")
        }
        ItemOpRecord::SetFlag {
            at,
            serial,
            from,
            to,
        } => {
            let (character, account) = owners.of(*at);
            let done = sqlx::query!(
                "UPDATE game.item_instance i
                 SET item_flag = $6,
                     remaining_rental_time =
                         CASE WHEN i.item_flag = $5 THEN i.remaining_rental_time ELSE 0 END
                 WHERE i.item_serial = $1
                   AND (i.item_flag = $5
                        OR (i.item_flag = $8 AND i.remaining_rental_time > 0))
                   AND EXISTS (SELECT 1 FROM game.inventory_slot s
                               WHERE s.item_serial = i.item_serial
                                 AND s.character_id IS NOT DISTINCT FROM $2
                                 AND s.account_id IS NOT DISTINCT FROM $7
                                 AND s.container = $3 AND s.slot_number = $4)",
                serial,
                character,
                at.container,
                at.slot_number,
                from,
                to,
                account,
                bound_form(*from),
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| refusal(e, None))?;
            one_row(&done, FLAG_MISSED)
        }
        ItemOpRecord::Become {
            at,
            serial,
            from,
            to,
            duration,
            flag,
        } => {
            let (character, account) = owners.of(*at);
            let done = sqlx::query!(
                "UPDATE game.item_instance i SET item_id = $6, duration = $7, item_flag = $8
                 WHERE i.item_serial = $1 AND i.item_id = $5 AND i.amount = 1
                   AND EXISTS (SELECT 1 FROM game.inventory_slot s
                               WHERE s.item_serial = i.item_serial
                                 AND s.character_id IS NOT DISTINCT FROM $2
                                 AND s.account_id IS NOT DISTINCT FROM $9
                                 AND s.container = $3 AND s.slot_number = $4)",
                serial,
                character,
                at.container,
                at.slot_number,
                from,
                to,
                duration,
                flag,
                account,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| refusal(e, None))?;
            one_row(&done, BECOME_MISSED)
        }
    }
}

/// Transaction control (K81): the slot keys are checked once, after every change of the transaction, so
/// two items can change places (inventory_slot.md section 3).
pub(super) async fn defer_slot_keys(tx: &mut sqlx::PgConnection) -> Result<(), ItemRepoError> {
    sqlx::query(DEFER_SLOT_KEYS).execute(&mut *tx).await?;
    Ok(())
}

/// Runs the deferred checks now, not at the commit: a refusal is then a statement error the caller can
/// name. (Inside an outer transaction a commit is only a savepoint release, which would not run them at
/// all.) The foreign key goes back to its initial mode afterwards.
pub(super) async fn check_deferred_keys(tx: &mut sqlx::PgConnection) -> Result<(), ItemRepoError> {
    sqlx::query(CHECK_DEFERRED_KEYS)
        .execute(&mut *tx)
        .await
        .map_err(|e| refusal(e, None))?;
    sqlx::query(DEFER_PLACE_KEY).execute(&mut *tx).await?;
    Ok(())
}

/// Changes the gold of `character` by `gold`: a loss never below 0, a gain never above the cap (a
/// balance stored above the cap can still pay, Task 15 review M2).
pub(super) async fn change_gold(
    tx: &mut sqlx::PgConnection,
    character: i64,
    gold: super::item::GoldChange,
) -> Result<(), ItemRepoError> {
    let done = sqlx::query!(
        "UPDATE game.character SET gold = gold + $2
         WHERE character_id = $1 AND deleted_at IS NULL
           AND gold + $2 >= 0 AND ($2 < 0 OR gold + $2 <= $3)",
        character,
        gold.delta.get(),
        gold.cap,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, GOLD_REFUSED)
}

/// Carries out the awakening `awake` of `character` (Phase 4 Task 27): conditional on the stored awake
/// level and on action points that cover the cost.
pub(super) async fn change_awake(
    tx: &mut sqlx::PgConnection,
    character: i64,
    awake: AwakeChange,
) -> Result<(), ItemRepoError> {
    let done = sqlx::query!(
        "UPDATE game.character
         SET awake_level = $3, experience = $4, action_points = action_points - $5
         WHERE character_id = $1 AND deleted_at IS NULL
           AND awake_level = $2 AND $5 >= 0 AND action_points >= $5",
        character,
        awake.from,
        awake.to,
        awake.experience,
        awake.action_points,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, AWAKE_REFUSED)
}

/// Writes a web shop order bought with the character's Action Points or gold (Phase 4 Task 28 fix
/// round 1, K203): the points never below 0, the stock never below 0, then the order row and its lines; the gold
/// is the transaction's own gold change, the economy rows are its log.
async fn purchase_order(
    tx: &mut sqlx::PgConnection,
    txn: &ItemTxnRecord,
    order: &super::item::ShopOrderPurchase,
) -> Result<(), ItemRepoError> {
    if let Some(points) = order.action_points {
        let done = sqlx::query!(
            "UPDATE game.character SET action_points = action_points + $2
             WHERE character_id = $1 AND deleted_at IS NULL AND action_points + $2 >= 0",
            txn.character.0,
            i32::try_from(points.get())
                .map_err(|_| ItemRepoError::Conflict(super::item::ACTION_POINTS_REFUSED))?,
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| refusal(e, None))?;
        one_row(&done, super::item::ACTION_POINTS_REFUSED)?;
    }
    if order.limited_stock {
        let done = sqlx::query!(
            "UPDATE content.cash_shop_product SET stock = stock - 1
             WHERE cash_shop_product_id = $1 AND stock > 0",
            order.product,
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| refusal(e, None))?;
        if done.rows_affected() != 1 {
            return Err(ItemRepoError::SoldOut);
        }
    }
    let written = sqlx::query_scalar!(
        "INSERT INTO game.cash_shop_order
             (account_id, character_id, cash_shop_product_id, price, currency, ordered_at)
         SELECT $1, character_id, $3, $4, $5, TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond'
         FROM game.character WHERE character_id = $2 AND account_id = $1
         RETURNING cash_shop_order_id",
        order.account,
        txn.character.0,
        order.product,
        order.price,
        order.currency,
        txn.occurred_at.as_microsecond(),
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?
    .ok_or(ItemRepoError::Conflict(super::item::ORDER_NOT_WAITING))?;
    super::shop_box::insert_rewards(&mut *tx, written, &order.rewards)
        .await
        .map_err(|e| refusal(e, None))?;
    super::cash_shop::write_lines(&mut *tx, written)
        .await
        .map_err(|e| refusal(e, None))
}

/// Marks the web shop order `order` delivered to the transaction's character, once, and writes the
/// premiums it gives (Phase 4 Task 28, K204 (4)).
async fn deliver_order(
    tx: &mut sqlx::PgConnection,
    txn: &ItemTxnRecord,
    order: &super::item::ShopOrderDelivery,
) -> Result<(), ItemRepoError> {
    let done = sqlx::query!(
        "UPDATE game.cash_shop_order
         SET delivered_at = TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond',
             delivered_character_id = $4
         WHERE cash_shop_order_id = $1 AND coalesce(recipient_account_id, account_id) = $2
           AND cash_shop_product_id = $3 AND delivered_at IS NULL AND refused_at IS NULL
           AND reward_item_id IS NOT DISTINCT FROM $6::integer
           AND $2 = (SELECT account_id FROM game.character WHERE character_id = $4)",
        order.order,
        order.account,
        order.product,
        txn.character.0,
        txn.occurred_at.as_microsecond(),
        order.reward,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, super::item::ORDER_NOT_WAITING)?;
    if let Some(premiums) = &order.premiums {
        super::premium::store(&mut *tx, txn.character.0, premiums).await?;
    }
    Ok(())
}

/// Writes what `txn` says of a reward (Phase 7 Task 7). It comes before the items, so that two payments of
/// one reward wait for each other at the claim and the second one has written nothing.
async fn write_reward(
    tx: &mut sqlx::PgConnection,
    txn: &ItemTxnRecord,
    reward: &RewardWrite,
) -> Result<(), ItemRepoError> {
    let character = txn.character;
    match reward {
        RewardWrite::Deliver {
            rows,
            action_points,
        } => {
            if !super::pending_reward::deliver(&mut *tx, character.0, rows, txn.occurred_at).await?
            {
                return Err(ItemRepoError::Conflict(REWARD_TAKEN));
            }
            if *action_points == 0 {
                return Ok(());
            }
            let done = sqlx::query!(
                "UPDATE game.character SET action_points = action_points + $2
                 WHERE character_id = $1 AND deleted_at IS NULL
                   AND $2 > 0 AND action_points::int8 + $2 <= 2147483647",
                character.0,
                action_points,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| refusal(e, None))?;
            one_row(&done, ACTION_POINTS_FULL)
        }
        RewardWrite::Settle { rows } => {
            // The awakening's own conditional update has passed: the counter holds the rows.
            super::pending_reward::settle(&mut *tx, character.0, rows, None).await?;
            Ok(())
        }
        RewardWrite::EnterRoom(batch) => enter_room(tx, batch).await,
        RewardWrite::LuckyTicket(ticket) => {
            if super::lucky_draw::add_ticket(tx, character, ticket).await? {
                Ok(())
            } else {
                Err(ItemRepoError::Conflict(super::item::TICKET_REFUSED))
            }
        }
        RewardWrite::Spin(spin) => count_spin(tx, character, *spin).await,
        RewardWrite::Points { price, spin } => {
            pay_points(tx, character, price).await?;
            match spin {
                Some(spin) => count_spin(tx, character, *spin).await,
                None => Ok(()),
            }
        }
    }
}

/// The day's count of a wheel, or the conflict of its limit (Phase 7 Task 28).
async fn count_spin(
    tx: &mut sqlx::PgConnection,
    character: ro_util::CharacterId,
    spin: super::spin::SpinCount,
) -> Result<(), ItemRepoError> {
    if super::spin::count(tx, character, spin).await? {
        Ok(())
    } else {
        Err(ItemRepoError::Conflict(super::item::SPIN_REFUSED))
    }
}

/// A price in battle points and experience ([`super::item::PricePoints`]): the carried difference first, then
/// the price, each relative to the stored value, only when it covers the price.
async fn pay_points(
    tx: &mut sqlx::PgConnection,
    character: ro_util::CharacterId,
    price: &super::item::PricePoints,
) -> Result<(), ItemRepoError> {
    if let Some(carried) = &price.carried {
        super::points::save(&mut *tx, character, carried).await?;
    }
    let done = sqlx::query!(
        "UPDATE game.character SET loyalty = loyalty - $2::int8, experience = experience - $3::int8
         WHERE character_id = $1 AND deleted_at IS NULL
           AND $2::int8 >= 0 AND $3::int8 >= 0
           AND loyalty >= $2::int8 AND experience >= $3::int8",
        character.0,
        price.battle_points,
        price.experience,
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| refusal(e, None))?;
    one_row(&done, super::item::PRICE_REFUSED)
}

/// The room record of a character whose key leaves the bag with this transaction (Phase 7 Task 10).
async fn enter_room(
    tx: &mut sqlx::PgConnection,
    batch: &super::event_room::EnterBatch,
) -> Result<(), ItemRepoError> {
    use super::event_room::{EnterError, KeyFromTheBag, insert_members};
    insert_members(tx, &KeyFromTheBag, batch)
        .await
        .map_err(|error| match error {
            EnterError::Db(error) => ItemRepoError::Db(error),
            refused => {
                tracing::info!(event_room_run_id = batch.run.0, %refused, "a key opens no room; it stays");
                ItemRepoError::Conflict(super::item::ENTRY_REFUSED)
            }
        })
}

/// Writes the economy log rows of `txn` (D-8).
pub(super) async fn write_log(
    tx: &mut sqlx::PgConnection,
    txn: &ItemTxnRecord,
) -> Result<(), ItemRepoError> {
    for entry in &txn.log {
        economy_log::insert(
            &mut *tx,
            txn.character,
            txn.occurred_at,
            txn.counterpart,
            entry,
        )
        .await?;
    }
    Ok(())
}

/// Commits: an error of the commit itself does not say whether the database committed (the connection
/// may have broken after it did), never "retry me" (Task 15 review C1).
pub(super) async fn commit(tx: sqlx::Transaction<'_, sqlx::Postgres>) -> Result<(), ItemRepoError> {
    tx.commit()
        .await
        .map_err(|error| ItemRepoError::OutcomeUnknown(DbError::from(error)))
}

impl super::event_broken_item::BrokenItemPool for PgItemRepo {
    fn oldest_undrawn(
        &self,
        run: super::event_run::EventRunId,
    ) -> impl Future<Output = Result<Option<super::event_broken_item::PooledItem>, DbError>> + Send
    {
        let pool = self.pool.clone();
        async move { super::event_broken_item::oldest_undrawn(&pool, run).await }
    }
}

impl super::recoverable_item::RecoverableItems for PgItemRepo {
    fn kept(
        &self,
        character: ro_util::CharacterId,
        source: super::recoverable_item::RecoverableSource,
        kept_after: Timestamp,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<super::recoverable_item::RecoverableItem>, DbError>> + Send
    {
        let pool = self.pool.clone();
        async move { super::recoverable_item::kept(&pool, character, source, kept_after, limit).await }
    }
}

/// Every change of `txn` in the caller's transaction, whose slot keys are deferred
/// ([`defer_slot_keys`]): the caller checks them ([`check_deferred_keys`]), writes the log
/// ([`write_log`]) and commits. The clan's records run it beside their own change (`super::clan`,
/// Phase 6 Task 3).
///
/// # Errors
/// [`ItemRepoError::Conflict`] also for an op that names a place of the server's own
/// ([`ItemTxnRecord::touches_server_places`]): only the market moves goods there.
pub(super) async fn apply_in(
    tx: &mut sqlx::PgConnection,
    txn: &ItemTxnRecord,
) -> Result<(), ItemRepoError> {
    if txn.touches_server_places() {
        return Err(ItemRepoError::Conflict(super::item::SERVER_PLACE));
    }
    let owners = Owners::of_txn(tx, txn).await?;
    // First: a nation change locks the account before its characters (Phase 4 Task 34).
    if let Some(service) = &txn.service {
        super::service::apply(tx, txn.character, service, txn.occurred_at).await?;
    }
    // The character's row before its items (Phase 4 Task 10): the lock order of a trade
    // (`super::trade`), so a sale and a trade of the same character never deadlock.
    if let Some(gold) = txn.gold {
        change_gold(tx, txn.character.0, gold).await?;
    }
    if let Some(awake) = txn.awake {
        change_awake(tx, txn.character.0, awake).await?;
    }
    if let Some(reward) = &txn.reward {
        write_reward(tx, txn, reward).await?;
    }
    // K173 (1): the owner's uses kept in memory of the stacks the transaction touches go
    // first, so its own conditions meet the stacks as memory holds them.
    for carried in &txn.carried {
        apply_op(tx, owners, &carried.op()).await?;
    }
    for op in &txn.ops {
        apply_op(tx, owners, op).await?;
    }
    if let Some(gold) = txn.bank_gold {
        // The same rule for the bank's balance (its row is locked above).
        let done = sqlx::query!(
            "UPDATE game.account SET bank_money = bank_money + $2
             WHERE account_id = $1
               AND bank_money + $2 >= 0 AND ($2 < 0 OR bank_money + $2 <= $3)",
            owners.account(),
            gold.delta.get(),
            gold.cap,
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| refusal(e, None))?;
        one_row(&done, BANK_GOLD_REFUSED)?;
    }
    if let Some(password) = &txn.seal_password {
        // Created once, never overwritten (K193 (2)); its row is locked above.
        let done = sqlx::query!(
            "UPDATE game.account SET seal_password_hash = $2
             WHERE account_id = $1 AND seal_password_hash IS NULL",
            owners.account(),
            password.as_str(),
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| refusal(e, None))?;
        one_row(&done, SEAL_PASSWORD_EXISTS)?;
    }
    match txn.shop_order.as_deref() {
        Some(super::item::ShopOrderWrite::Deliver(order)) => {
            deliver_order(tx, txn, order).await?;
        }
        Some(super::item::ShopOrderWrite::Purchase(order)) => {
            purchase_order(tx, txn, order).await?;
        }
        None => {}
    }
    if let Some(animal) = &txn.animal {
        super::animal::insert(tx, txn.character.0, animal, txn.occurred_at)
            .await
            .map_err(|e| refusal(e, None))?;
    }
    if let Some(charge) = txn.helper {
        super::helper::charge(tx, txn.character.0, charge)
            .await
            .map_err(|e| refusal(e, None))?;
    }
    if let Some(change) = &txn.skill_unlock {
        super::skill_unlock::apply(tx, txn.character.0, change, txn.occurred_at)
            .await
            .map_err(|e| refusal(e, None))?
            .map_err(ItemRepoError::Conflict)?;
    }
    if let Some(claim) = txn.sign_in
        && !super::sign_in::claim(tx, txn.character.0, claim, txn.occurred_at)
            .await
            .map_err(|e| refusal(e, None))?
    {
        return Err(ItemRepoError::Conflict(super::sign_in::SIGN_IN_REFUSED));
    }
    if let Some(write) = &txn.bingo
        && !super::bingo::apply(tx, txn.character.0, write, txn.occurred_at)
            .await
            .map_err(|e| refusal(e, None))?
    {
        return Err(ItemRepoError::Conflict(super::bingo::BINGO_REFUSED));
    }
    if let Some(quest) = &txn.quest
        && !super::quest_txn::apply(tx, txn.character.0, quest).await?
    {
        return Err(ItemRepoError::Conflict(super::quest_txn::QUEST_REFUSED));
    }
    // K319: the kept items with the sale or the loss; a claim marks its row once.
    if let Some(recovery) = &txn.recovery {
        super::recoverable_item::write(tx, txn.character, recovery, txn.occurred_at).await?;
    }
    // K412 (3): the item a failed upgrade broke goes into the New Year pool; a draw marks its row once.
    if let Some(write) = &txn.broken_pool {
        super::event_broken_item::write(tx, txn.character, write, txn.occurred_at).await?;
    }
    Ok(())
}

impl ItemRepo for PgItemRepo {
    fn apply_txn(
        &self,
        txn: &ItemTxnRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        let pool = self.pool.clone();
        let txn = txn.clone();
        async move {
            let mut tx = pool.begin().await?;
            defer_slot_keys(&mut tx).await?;
            apply_in(&mut tx, &txn).await?;
            check_deferred_keys(&mut tx).await?;
            write_log(&mut tx, &txn).await?;
            commit(tx).await
        }
    }

    fn apply_trade(
        &self,
        trade: &super::trade::TradeRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        super::trade::apply(self.pool.clone(), trade.clone())
    }
}
