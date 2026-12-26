//! From what the content promises to the lines that are stored: a pseudo item becomes its amount, and an
//! item becomes lines that fit one slot each, so that a reward of many pieces can be delivered bit by bit.

use ro_content::event::reward::{CalendarReward, RewardLine};
use ro_content::{ItemDef, ItemTable};
use ro_db::{RewardContent, RewardItem, RewardLineRow};
use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use crate::awake::ACTION_POINT_ITEM;
use crate::loot::GOLD_ITEM;

/// The pseudo item of experience (`content.item` "EXP", `docs/data/event-configuration.md`).
pub const EXPERIENCE_ITEM: ItemId = ItemId(900_001_000);
/// The pseudo item of battle points (`content.item` "Battle Point").
pub const BATTLE_POINT_ITEM: ItemId = ItemId(900_002_000);

/// The most lines of one reward (`guessed`): a row of the content that would need more is a mistake.
const MAX_LINES: usize = 64;

/// One promise of the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Promise {
    /// The item, or the pseudo item of an amount.
    pub item: ItemId,
    /// Pieces, or the amount.
    pub amount: u32,
    /// `duration` of the created item; 0 = the item's own (`guessed`: the rows of places hold none).
    pub duration: i32,
    /// `remaining_rental_time` of the created item.
    pub remaining_rental_time: i32,
    /// 0 = never, below 10,000,000 = minutes after the receipt, else Unix seconds.
    pub expiration_time: i32,
    /// The trade restriction of the created item.
    pub flag: ItemFlag,
}

impl From<&RewardLine> for Promise {
    fn from(line: &RewardLine) -> Self {
        Self {
            item: line.item,
            amount: line.amount,
            duration: line.duration,
            remaining_rental_time: line.remaining_rental_time,
            expiration_time: line.expiration_time,
            flag: line.flag,
        }
    }
}

impl From<&CalendarReward> for Promise {
    fn from(reward: &CalendarReward) -> Self {
        Self {
            item: reward.item,
            amount: reward.count,
            duration: reward.duration,
            remaining_rental_time: 0,
            expiration_time: reward.expiration_time,
            flag: reward.flag,
        }
    }
}

/// Why a promise cannot be paid. A mistake of the content: the other promises are paid all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PromiseError {
    /// `content.item` has no such row.
    #[error("no such item")]
    UnknownItem,
    /// The client cannot show the item, so the server never makes one.
    #[error("the client does not know the item")]
    UnreachableItem,
    /// A pseudo item whose value this server does not keep.
    #[error("a pseudo item that names no value of a character")]
    UnknownValue,
    /// An amount or a time outside its range, or too many pieces.
    #[error("an amount out of range")]
    OutOfRange,
}

/// What `promise` gives, one entry per line.
///
/// # Errors
/// [`PromiseError`].
pub fn contents(promise: &Promise, items: &ItemTable) -> Result<Vec<RewardContent>, PromiseError> {
    if promise.amount == 0 {
        return Err(PromiseError::OutOfRange);
    }
    let amount = i64::from(promise.amount);
    match promise.item {
        GOLD_ITEM => return Ok(vec![RewardContent::Gold(amount)]),
        EXPERIENCE_ITEM => return Ok(vec![RewardContent::Experience(amount)]),
        BATTLE_POINT_ITEM => return Ok(vec![RewardContent::Loyalty(amount)]),
        ACTION_POINT_ITEM => {
            let points = i32::try_from(promise.amount).map_err(|_| PromiseError::OutOfRange)?;
            return Ok(vec![RewardContent::ActionPoints(points)]);
        }
        _ => {}
    }
    let def = items.get(promise.item).ok_or(PromiseError::UnknownItem)?;
    if def.is_pseudo() {
        return Err(PromiseError::UnknownValue);
    }
    if !items.is_reachable(promise.item) {
        return Err(PromiseError::UnreachableItem);
    }
    item_lines(promise, def)
}

fn item_lines(promise: &Promise, def: &ItemDef) -> Result<Vec<RewardContent>, PromiseError> {
    let duration = if promise.duration > 0 {
        promise.duration
    } else {
        def.item.duration
    };
    if duration < 0 || promise.expiration_time < 0 {
        return Err(PromiseError::OutOfRange);
    }
    let per_slot = def.stack_limit().unwrap_or(1).max(1);
    let slots = usize::try_from(promise.amount.div_ceil(per_slot)).unwrap_or(usize::MAX);
    if slots > MAX_LINES {
        return Err(PromiseError::OutOfRange);
    }
    let mut lines = Vec::with_capacity(slots);
    let mut left = promise.amount;
    while left > 0 {
        let count = left.min(per_slot);
        left = left.saturating_sub(count);
        lines.push(RewardContent::Item(RewardItem {
            item: promise.item,
            count: i32::try_from(count).map_err(|_| PromiseError::OutOfRange)?,
            duration,
            remaining_rental_time: promise.remaining_rental_time,
            expiration_time: promise.expiration_time,
            flag: i16::from(u8::from(promise.flag)),
        }));
    }
    Ok(lines)
}

/// The numbered lines of a reward, from 1. A promise that cannot be paid is an `error` line and left out.
pub fn numbered(promises: &[Promise], items: &ItemTable) -> Vec<RewardLineRow> {
    let mut rows = Vec::with_capacity(promises.len());
    for promise in promises {
        match contents(promise, items) {
            Ok(contents) => rows.extend(contents),
            Err(error) => tracing::error!(
                item_id = promise.item.0,
                amount = promise.amount,
                %error,
                "a line of a reward cannot be paid and is left out"
            ),
        }
    }
    (1_i16..)
        .zip(rows)
        .map(|(number, content)| RewardLineRow { number, content })
        .collect()
}
