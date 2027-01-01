//! The prizes and refunds of a lucky draw round in the My Orders box (K409 (9); official: the Auction House inbox,
//! F19479, and the history of `/events/lucky-draw`; `docs/data/tables/market_claim.md`).
//!
//! **Written by the round's own transaction** ([`super::lucky_draw::LuckyDrawRepo::finish`]): a round pays once, so its
//! entries are made in the same transaction that writes its result. Gold becomes an entry of gold; an item becomes a new
//! item in container 101 of the player ([`crate::MARKET_CLAIM_CONTAINER`]) with an entry that names it, as goods a
//! listing returned. The serials are drawn by the caller (the event service, K58): a serial that exists already fails
//! the transaction (its chance is 2^-63 per item).
//!
//! **A full box** (256 slots): an item that finds no free slot waits in the pending store instead and comes to the bag
//! (`guessed`; what the official server does is not known). The market owns the box in memory: the caller tells it
//! to read the box again ([`super::clan`] does the same for its refunds).

use jiff::Timestamp;
use ro_util::{CharacterId, ItemId};

use super::item::{ItemOpRecord, NewItemRow};
use super::item_owner::Owners;
use super::item_pg::apply_op;
use super::market::{ClaimReason, free_slot, in_box, insert_claim, insert_item_claim};
use super::pending_reward::{self, RewardContent, RewardItem, RewardLineRow, RewardSource};
use super::social::SocialRepoError;
use crate::DbError;
use crate::repo::item::ItemRepoError;
use crate::repo::market::refusal::NO_SLOT;

/// One thing a round puts into the box of a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoxLine {
    /// Gold, above 0: one entry.
    Gold(i64),
    /// A new item with its drawn serial: one slot of the box and one entry (boxed: the row is large beside the gold).
    Item(Box<NewItemRow>),
}

fn as_db(error: SocialRepoError) -> DbError {
    match error {
        SocialRepoError::Db(error) | SocialRepoError::OutcomeUnknown(error) => error,
        SocialRepoError::SerialTaken(_) => DbError::StoredValue("item_instance.item_serial"),
        SocialRepoError::Conflict(what) => DbError::StoredValue(what),
        SocialRepoError::NameTaken => DbError::StoredValue("market_claim"),
    }
}

fn item_as_db(error: ItemRepoError) -> DbError {
    match error {
        ItemRepoError::Db(error) | ItemRepoError::OutcomeUnknown(error) => error,
        ItemRepoError::SerialTaken(_) => DbError::StoredValue("item_instance.item_serial"),
        ItemRepoError::Conflict(what) => DbError::StoredValue(what),
        _ => DbError::StoredValue("item_instance"),
    }
}

/// The pending line of an item that found no slot: the same item, its end as a Unix time.
fn pending_line(number: i16, item: &NewItemRow) -> Result<RewardLineRow, DbError> {
    let expiration_time = match item.expires_at {
        None => 0,
        Some(end) => i32::try_from(end.as_second())
            .map_err(|_| DbError::StoredValue("item_instance.expires_at"))?,
    };
    Ok(RewardLineRow {
        number,
        content: RewardContent::Item(RewardItem {
            item: ItemId(item.item_id),
            count: item.amount,
            duration: item.duration,
            remaining_rental_time: item.remaining_rental_time,
            expiration_time,
            flag: item.item_flag,
        }),
    })
}

/// Puts `lines` into the box of `character` for the round `run`, in the caller's transaction.
///
/// # Errors
/// [`DbError`]; the transaction is then not to be committed.
pub(super) async fn deliver(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    (reason, source): (ClaimReason, RewardSource),
    run: i64,
    lines: &[BoxLine],
    at: Timestamp,
) -> Result<(), DbError> {
    let mut later = Vec::new();
    for line in lines {
        match line {
            BoxLine::Gold(gold) => {
                insert_claim(tx, character, reason, *gold, 0, None, at)
                    .await
                    .map_err(as_db)?;
            }
            BoxLine::Item(item) => {
                let slot = match free_slot(tx, character).await {
                    Ok(slot) => slot,
                    Err(SocialRepoError::Conflict(what)) if what == NO_SLOT => {
                        later.push(item);
                        continue;
                    }
                    Err(error) => return Err(as_db(error)),
                };
                let create = ItemOpRecord::Create {
                    at: in_box(slot),
                    item: (**item).clone(),
                };
                apply_op(tx, Owners::of_character(character.0), &create)
                    .await
                    .map_err(item_as_db)?;
                insert_item_claim(tx, character, reason, item.serial, at)
                    .await
                    .map_err(as_db)?;
            }
        }
    }
    if !later.is_empty() {
        let rows = (1_i16..)
            .zip(later)
            .map(|(number, item)| pending_line(number, item))
            .collect::<Result<Vec<_>, _>>()?;
        tracing::info!(
            character_id = character.0,
            run_id = run,
            items = rows.len(),
            "the box is full: lucky draw items wait for the bag"
        );
        pending_reward::park(tx, character, source, run, &rows, at).await?;
    }
    Ok(())
}
