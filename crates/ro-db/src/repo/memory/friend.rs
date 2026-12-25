//! Friend lists in memory, with the rules of the Postgres repository ([`crate::repo::friend`]), on the
//! characters of a shared [`MemCharacterRepo`]. A queued fault of the character repository is taken as by
//! any other transaction.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use ro_util::CharacterId;

use super::items::{INJECTED_LOST_ANSWER, INJECTED_REFUSAL, TxnFault};
use super::{MemCharacterRepo, locked};
use crate::DbError;
use crate::repo::friend::{
    FRIENDS_ALREADY, FriendChange, FriendError, FriendRepo, FriendRow, LIST_FULL, NO_FRIENDS,
};
use crate::repo::item::NO_CHARACTER;

/// Friend lists in memory.
#[derive(Debug)]
pub struct MemFriendRepo {
    characters: Arc<MemCharacterRepo>,
    /// (whose list, the friend): since when.
    rows: Mutex<BTreeMap<(CharacterId, CharacterId), Timestamp>>,
}

impl MemFriendRepo {
    /// Friend lists of `characters`.
    pub fn new(characters: Arc<MemCharacterRepo>) -> Self {
        Self {
            characters,
            rows: Mutex::new(BTreeMap::new()),
        }
    }

    fn apply_now(&self, change: FriendChange) -> Result<(), FriendError> {
        let mut rows = locked(&self.rows);
        match change {
            FriendChange::Add { a, b, limit, at } => {
                if a == b || rows.contains_key(&(a, b)) {
                    return Err(FriendError::Conflict(FRIENDS_ALREADY));
                }
                {
                    let characters = locked(&self.characters.state);
                    let lives = |id: CharacterId| {
                        characters.rows.iter().any(|(r, gone)| r.id == id && !*gone)
                    };
                    if !lives(a) || !lives(b) {
                        return Err(FriendError::Conflict(NO_CHARACTER));
                    }
                }
                for who in [a, b] {
                    let friends = rows.keys().filter(|(own, _)| *own == who).count();
                    if i64::try_from(friends).unwrap_or(i64::MAX) >= limit {
                        return Err(FriendError::Conflict(LIST_FULL));
                    }
                }
                rows.insert((a, b), at);
                rows.insert((b, a), at);
                Ok(())
            }
            FriendChange::Remove { a, b } => {
                if a == b || rows.remove(&(a, b)).is_none() {
                    return Err(FriendError::Conflict(NO_FRIENDS));
                }
                rows.remove(&(b, a));
                Ok(())
            }
        }
    }
}

impl FriendRepo for MemFriendRepo {
    fn load(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<FriendRow>, DbError>> + Send {
        let rows = locked(&self.rows);
        let characters = locked(&self.characters.state);
        let friends = rows
            .iter()
            .filter(|((own, _), _)| *own == character)
            .filter_map(|((_, friend), at)| {
                let (row, _) = characters
                    .rows
                    .iter()
                    .find(|(row, gone)| row.id == *friend && !*gone)?;
                Some(FriendRow {
                    friend: *friend,
                    name: row.name.clone(),
                    level: row.level,
                    class: row.class,
                    zone_id: row.zone_id,
                    created_at: *at,
                })
            })
            .collect();
        std::future::ready(Ok(friends))
    }

    /// A change here ends before it answers, so there is nothing to wait for.
    fn load_settled(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<FriendRow>, DbError>> + Send {
        self.load(character)
    }

    fn commit(&self, change: FriendChange) -> impl Future<Output = Result<(), FriendError>> + Send {
        let fault = locked(&self.characters.state).faults.pop_front();
        let result = match fault {
            None => self.apply_now(change),
            Some(TxnFault::Refuse) => Err(FriendError::Conflict(INJECTED_REFUSAL)),
            Some(TxnFault::LoseAnswer) => {
                let _ = self.apply_now(change);
                Err(FriendError::OutcomeUnknown(DbError::Connect(
                    INJECTED_LOST_ANSWER.to_owned(),
                )))
            }
        };
        std::future::ready(result)
    }
}
