//! A trade in the in-memory repository, with the rules of the Postgres one ([`crate::repo::trade`]): both
//! sides or nothing, what is given leaves before anything is received, the rows of both sides cancel out.

use std::future::Future;

use super::items::{
    INJECTED_LOST_ANSWER, INJECTED_REFUSAL, TxnFault, gold_after, slots_shared, step, store,
    stored, write_log,
};
use super::{MemCharacterRepo, locked};
use crate::DbError;
use crate::repo::character::CharacterItem;
use crate::repo::item::{ItemRepoError, NO_CHARACTER};
use crate::repo::trade::{NO_TRADE, TradeRecord, takes};

impl MemCharacterRepo {
    fn apply_trade_now(&self, trade: &TradeRecord) -> Result<(), ItemRepoError> {
        if !trade.is_valid() {
            return Err(ItemRepoError::Conflict(NO_TRADE));
        }
        let mut state = locked(&self.state);
        let characters = trade.characters();
        let rows = characters.map(|character| {
            state
                .rows
                .iter()
                .position(|(row, deleted)| !*deleted && row.id == character)
        });
        let [Some(first), Some(second)] = rows else {
            return Err(ItemRepoError::Conflict(NO_CHARACTER));
        };
        let mut items: [Vec<CharacterItem>; 2] =
            characters.map(|character| stored(&state.held, &character));
        let held = &state.held;
        let others = |serial: i64| {
            held.iter()
                .filter(|(owner, _)| !characters.contains(owner))
                .flat_map(|(_, items)| items)
                .chain(state.banked.iter().flat_map(|(_, items)| items))
                .chain(state.escrowed.iter().flat_map(|(_, items)| items))
                .any(|item| item.serial == serial)
        };
        for (side, own) in trade.sides.iter().zip(items.iter_mut()) {
            for carried in &side.carried {
                step(own, &carried.op(), &others)?;
            }
        }
        for first_half in [true, false] {
            for index in 0..2 {
                let (side, partner) = match index {
                    0 => (&trade.sides[0], 1),
                    _ => (&trade.sides[1], 0),
                };
                let theirs: Vec<i64> = items[partner].iter().map(|item| item.serial).collect();
                let taken = |serial: i64| others(serial) || theirs.contains(&serial);
                for op in side.ops.iter().filter(|op| takes(op) == first_half) {
                    step(&mut items[index], op, &taken)?;
                }
            }
        }
        if items.iter().any(|own| slots_shared(own)) {
            return Err(ItemRepoError::Conflict("the slot holds another item"));
        }
        let gold = [first, second].map(|row| state.rows.get(row).map(|(row, _)| row.gold));
        let mut after = [None, None];
        for ((side, gold), after) in trade.sides.iter().zip(gold).zip(after.iter_mut()) {
            if let (Some(change), Some(gold)) = (side.gold, gold) {
                *after = Some(gold_after(gold, change)?);
            }
        }
        // Nothing can fail from here on.
        let [a, b] = items;
        store(&mut state.held, characters[0], a);
        store(&mut state.held, characters[1], b);
        for (row, gold) in [first, second].into_iter().zip(after) {
            if let (Some(gold), Some((row, _))) = (gold, state.rows.get_mut(row)) {
                row.gold = gold;
            }
        }
        for side in &trade.sides {
            write_log(&mut state.economy_log, side);
        }
        Ok(())
    }

    /// [`crate::ItemRepo::apply_trade`] of the memory repository: the oldest queued [`TxnFault`] is taken,
    /// as by a transaction of one character.
    pub(super) fn apply_trade_faulted(
        &self,
        trade: &TradeRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        let fault = locked(&self.state).faults.pop_front();
        let result = match fault {
            None => self.apply_trade_now(trade),
            Some(TxnFault::Refuse) => Err(ItemRepoError::Conflict(INJECTED_REFUSAL)),
            Some(TxnFault::LoseAnswer) => {
                let _ = self.apply_trade_now(trade);
                Err(ItemRepoError::OutcomeUnknown(DbError::Connect(
                    INJECTED_LOST_ANSWER.to_owned(),
                )))
            }
        };
        async move { result }
    }
}
