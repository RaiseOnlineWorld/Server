//! A trade of two characters (Phase 4 Task 10, spec 11.4): both sides' items, gold and economy log rows in
//! one database transaction, or nothing of either.
//!
//! **Order inside the transaction.** Everything either side gives leaves first, then both receive: an item
//! that changes hands keeps its serial, which the primary key allows once only, and a side may receive
//! into a slot it has just emptied. The uses kept in memory go before everything, as in every item
//! transaction (K173 (1)).
//!
//! **Lock order.** The rows of both characters are locked first, the lower id first, before any item. A
//! save locks its character's row first as well, and an item transaction that moves gold does so before
//! its items ([`super::item_pg`]). So two trades, a trade and a save, and a trade and a sale wait for each
//! other and never deadlock. The lock is `FOR NO KEY UPDATE`, the one an update of the row takes: the
//! foreign keys of a row another transaction inserts do not wait for it.
//!
//! **Nothing is made and nothing is lost.** The rows of both sides must cancel out, the pieces of every item
//! and the gold ([`TradeRecord::is_balanced`]); a record that does not is refused before anything is
//! written. Only what a trade may do is accepted: no slot of the bank, no move, no flag, no password.

use std::collections::BTreeMap;

use ro_util::CharacterId;
use sqlx::Postgres;

use super::character::CHARACTER_CONTAINERS;
use super::economy_log::EconomyLogEntry;
use super::item::{ItemOpRecord, ItemRepoError, ItemTxnRecord, NO_CHARACTER};
use super::item_owner::Owners;
use super::item_pg;
use super::market::moves_pieces_and_gold;

/// The conflict of a trade whose record is none: the sides do not cancel out, it names one character
/// twice, or it holds something no trade does.
pub(crate) const NO_TRADE: &str = "the two sides are no trade";

/// A trade as the repository applies it: what each side gives and receives, with its economy log rows and
/// the other side as their counterpart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeRecord {
    /// The two sides. Each one's `ops` hold what it gives ([`ItemOpRecord::Delete`], a smaller amount)
    /// before what it receives ([`ItemOpRecord::Create`], a larger amount).
    pub sides: [ItemTxnRecord; 2],
}

impl TradeRecord {
    /// The two characters.
    pub fn characters(&self) -> [CharacterId; 2] {
        let [a, b] = &self.sides;
        [a.character, b.character]
    }

    /// Whether the log rows of both sides cancel out: the pieces of every item and the gold.
    pub fn is_balanced(&self) -> bool {
        let mut gold = 0i64;
        let mut pieces: BTreeMap<i32, i64> = BTreeMap::new();
        for entry in self.sides.iter().flat_map(|side| &side.log) {
            match *entry {
                EconomyLogEntry::Item {
                    item_id, amount, ..
                } => {
                    let sum = pieces.entry(item_id).or_default();
                    *sum = sum.saturating_add(i64::from(amount.get()));
                }
                EconomyLogEntry::Gold { delta, .. } => gold = gold.saturating_add(delta.get()),
                // A trade moves no Cash and no Action Points (Phase 4 Task 28).
                EconomyLogEntry::Currency { .. } => return false,
            }
        }
        let moved = self.sides.iter().filter_map(|side| side.gold);
        let written = moved.fold(0i64, |sum, change| sum.saturating_add(change.delta.get()));
        gold == 0
            && written == 0
            && pieces.values().all(|sum| *sum == 0)
            && self.sides.iter().all(writes_what_it_logs)
    }

    /// Whether it is a trade (module documentation).
    pub(super) fn is_valid(&self) -> bool {
        let [a, b] = self.characters();
        let own = |container| {
            CHARACTER_CONTAINERS
                .iter()
                .any(|(own, _)| *own == container)
        };
        let allowed = |op: &ItemOpRecord| match op {
            ItemOpRecord::Create { at, .. }
            | ItemOpRecord::Delete { at, .. }
            | ItemOpRecord::SetAmount { at, .. } => own(at.container),
            _ => false,
        };
        a != b
            && self.is_balanced()
            && self.sides.iter().all(|side| {
                // Nothing the apply would leave out without a word.
                moves_pieces_and_gold(side) && side.ops.iter().all(allowed)
            })
    }
}

/// Whether `side` writes exactly what its log rows name: per serial, the pieces its ops make or take equal
/// its item rows, and its gold change equals its gold rows.
pub(super) fn writes_what_it_logs(side: &ItemTxnRecord) -> bool {
    let mut written: BTreeMap<i64, i64> = BTreeMap::new();
    for op in &side.ops {
        let (serial, pieces) = match op {
            ItemOpRecord::Create { item, .. } => (item.serial, i64::from(item.amount)),
            ItemOpRecord::Delete { serial, amount, .. } => (*serial, -i64::from(*amount)),
            ItemOpRecord::SetAmount {
                serial, from, to, ..
            } => (*serial, i64::from(*to) - i64::from(*from)),
            _ => continue,
        };
        let sum = written.entry(serial).or_default();
        *sum = sum.saturating_add(pieces);
    }
    let mut logged: BTreeMap<i64, i64> = BTreeMap::new();
    let mut gold = 0i64;
    for entry in &side.log {
        match *entry {
            EconomyLogEntry::Item { serial, amount, .. } => {
                let sum = logged.entry(serial).or_default();
                *sum = sum.saturating_add(i64::from(amount.get()));
            }
            EconomyLogEntry::Gold { delta, .. } => gold = gold.saturating_add(delta.get()),
            // A trade moves no Cash and no Action Points (Phase 4 Task 28).
            EconomyLogEntry::Currency { .. } => return false,
        }
    }
    written.retain(|_, sum| *sum != 0);
    logged.retain(|_, sum| *sum != 0);
    written == logged && side.gold.map_or(0, |change| change.delta.get()) == gold
}

/// Whether `op` takes pieces from its owner (a trade's first half).
pub(super) fn takes(op: &ItemOpRecord) -> bool {
    match op {
        ItemOpRecord::Delete { .. } => true,
        ItemOpRecord::SetAmount { from, to, .. } => to < from,
        _ => false,
    }
}

/// Locks the rows of the living `characters` (each named once), the lower id first; a conflict when one
/// is not there or deleted.
pub(super) async fn lock_characters(
    tx: &mut sqlx::PgConnection,
    characters: &[CharacterId],
) -> Result<(), ItemRepoError> {
    let ids: Vec<i64> = characters.iter().map(|character| character.0).collect();
    let locked = sqlx::query_scalar!(
        "SELECT character_id FROM game.character
         WHERE character_id = ANY($1) AND deleted_at IS NULL
         ORDER BY character_id
         FOR NO KEY UPDATE",
        &ids[..]
    )
    .fetch_all(&mut *tx)
    .await?;
    if locked.len() == ids.len() {
        Ok(())
    } else {
        Err(ItemRepoError::Conflict(NO_CHARACTER))
    }
}

/// Applies `trade` in one database transaction (module documentation).
pub(super) async fn apply(
    pool: sqlx::Pool<Postgres>,
    trade: TradeRecord,
) -> Result<(), ItemRepoError> {
    if !trade.is_valid() {
        return Err(ItemRepoError::Conflict(NO_TRADE));
    }
    let mut tx = pool.begin().await?;
    lock_characters(&mut tx, &trade.characters()).await?;
    item_pg::defer_slot_keys(&mut tx).await?;
    for side in &trade.sides {
        let owners = Owners::of_character(side.character.0);
        for carried in &side.carried {
            item_pg::apply_op(&mut tx, owners, &carried.op()).await?;
        }
    }
    for first_half in [true, false] {
        for side in &trade.sides {
            let owners = Owners::of_character(side.character.0);
            for op in side.ops.iter().filter(|op| takes(op) == first_half) {
                item_pg::apply_op(&mut tx, owners, op).await?;
            }
        }
    }
    for side in &trade.sides {
        if let Some(gold) = side.gold {
            item_pg::change_gold(&mut tx, side.character.0, gold).await?;
        }
    }
    item_pg::check_deferred_keys(&mut tx).await?;
    for side in &trade.sides {
        item_pg::write_log(&mut tx, side).await?;
    }
    item_pg::commit(tx).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use std::num::{NonZeroI32, NonZeroI64};

    use super::super::economy_log::ReasonCode;
    use super::super::item::{GoldChange, NewItemRow, Place};
    use super::super::skill_unlock::SkillUnlockChange;
    use super::*;

    fn side(character: i64, pieces: i32, gold: i64) -> ItemTxnRecord {
        let reason = ReasonCode::new(3).unwrap();
        let mut log = vec![EconomyLogEntry::Item {
            serial: 7,
            item_id: 1,
            amount: NonZeroI32::new(pieces).unwrap(),
            reason,
        }];
        let gold = NonZeroI64::new(gold);
        log.extend(gold.map(|delta| EconomyLogEntry::Gold { delta, reason }));
        let at = Place {
            container: 2,
            slot_number: 0,
        };
        let op = if pieces > 0 {
            ItemOpRecord::Create {
                at,
                item: NewItemRow {
                    serial: 7,
                    item_id: 1,
                    amount: pieces,
                    duration: 0,
                    remaining_rental_time: 0,
                    expires_at: None,
                    item_flag: 0,
                    is_test_shop_item: false,
                    runes: Default::default(),
                },
            }
        } else {
            ItemOpRecord::Delete {
                at,
                serial: 7,
                amount: -pieces,
            }
        };
        ItemTxnRecord {
            character: CharacterId(character),
            carried: Vec::new(),
            ops: vec![op],
            gold: gold.map(|delta| GoldChange { delta, cap: 100 }),
            bank_gold: None,
            seal_password: None,
            service: None,
            awake: None,
            animal: None,
            helper: None,
            skill_unlock: None,
            quest: None,
            log,
            counterpart: None,
            occurred_at: jiff::Timestamp::UNIX_EPOCH,
            shop_order: None,
            recovery: None,
            broken_pool: None,
            sign_in: None,
            bingo: None,
            reward: None,
        }
    }

    fn trade(a: ItemTxnRecord, b: ItemTxnRecord) -> TradeRecord {
        TradeRecord { sides: [a, b] }
    }

    #[test]
    fn a_trade_moves_everything_from_one_side_to_the_other() {
        assert!(trade(side(1, 5, -10), side(2, -5, 10)).is_valid());
        assert!(trade(side(1, 5, 0), side(2, -5, 0)).is_valid());
        for (what, broken) in [
            ("a piece made", trade(side(1, 5, 0), side(2, -4, 0))),
            ("a piece lost", trade(side(1, 4, 0), side(2, -5, 0))),
            ("gold made", trade(side(1, 5, 11), side(2, -5, -10))),
            ("gold of one side", trade(side(1, 5, 0), side(2, -5, 10))),
            ("one character twice", trade(side(1, 5, 0), side(1, -5, 0))),
        ] {
            assert!(!broken.is_valid(), "{what}");
        }
        // Gold written that no row names.
        let mut unlogged = trade(side(1, 5, 0), side(2, -5, 0));
        unlogged.sides[0].gold = side(1, 5, 10).gold;
        assert!(!unlogged.is_valid());
        // Gold written by both sides that cancels out, without its rows (review M-4).
        let mut rowless = trade(side(1, 5, 0), side(2, -5, 0));
        rowless.sides[0].gold = side(1, 5, 10).gold;
        rowless.sides[1].gold = side(2, -5, -10).gold;
        assert!(!rowless.is_valid(), "gold without rows");
        // An item written that no row names.
        let mut made = trade(side(1, 5, 0), side(2, -5, 0));
        let extra = made.sides[0].ops[0].clone();
        made.sides[0].ops.push(extra);
        assert!(!made.is_valid(), "an op without its row");
        // Rows without the op they name.
        let mut unwritten = trade(side(1, 5, 0), side(2, -5, 0));
        unwritten.sides[1].ops.clear();
        assert!(!unwritten.is_valid(), "a row without its op");
    }

    /// `apply` writes pieces, gold and their rows. A record with more is refused, not half done.
    #[test]
    fn a_trade_carries_nothing_beside_pieces_and_gold() {
        let mut more = trade(side(1, 5, 0), side(2, -5, 0));
        assert!(more.is_valid(), "vacuum guard");
        more.sides[0].skill_unlock = Some(SkillUnlockChange::Give(vec![7]));
        assert!(!more.is_valid());
    }

    #[test]
    fn a_trade_touches_the_characters_own_slots_only() {
        let with = |op: ItemOpRecord| {
            let mut trade = trade(side(1, 5, 0), side(2, -5, 0));
            trade.sides[1].ops = vec![op];
            trade.is_valid()
        };
        let at = |container| Place {
            container,
            slot_number: 0,
        };
        let delete = |container| ItemOpRecord::Delete {
            at: at(container),
            serial: 7,
            amount: 5,
        };
        assert!(with(delete(2)));
        assert!(!with(delete(super::super::character::BANK_CONTAINER.0)));
        assert!(!with(ItemOpRecord::Move {
            serial: 7,
            from: at(2),
            to: at(2),
        }));
        let smaller = |from, to| ItemOpRecord::SetAmount {
            at: at(2),
            serial: 7,
            from,
            to,
        };
        assert!(takes(&delete(2)) && takes(&smaller(5, 4)) && !takes(&smaller(4, 5)));
    }
}
