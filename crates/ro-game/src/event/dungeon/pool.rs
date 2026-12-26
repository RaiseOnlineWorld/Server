//! The group pool (Phase 7 Task 10): players without a full group wait here, per dungeon and difficulty,
//! until enough of them stand together. In memory only (K171); a restart empties it.
//!
//! A player waits alone, a party waits as one. A group is made of whole entries whose sizes add up to
//! exactly the number the dungeon needs; among several such groups whoever came first goes. A party that
//! loses a member loses its place (guessed): the party the leader registered is no more.

use std::collections::BTreeMap;

use ro_util::{CharacterId, ZoneId};

/// The dungeon and difficulty a pool belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PoolKey {
    /// The dungeon.
    pub zone: ZoneId,
    /// `EDungeonDifficulty`.
    pub difficulty: u8,
}

/// `ClientGroupDungeonPoolNotify` for everybody who waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolNotice {
    /// Who is told: everybody in the pool.
    pub waiting: Vec<CharacterId>,
    /// The players of the fullest group the pool could make now.
    pub current: usize,
    /// The players a group needs.
    pub maximum: usize,
}

/// What a join did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolJoined {
    /// The group that is complete now, in the order its players came. They are out of the pool.
    pub group: Option<Vec<CharacterId>>,
    /// For those who still wait; `None` = nobody does.
    pub notice: Option<PoolNotice>,
}

/// What a leave did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolLeft {
    /// The pool.
    pub key: PoolKey,
    /// The other members of the party that lost its place.
    pub removed: Vec<CharacterId>,
    /// For those who still wait; `None` = nobody does.
    pub notice: Option<PoolNotice>,
}

/// Why an entry is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PoolRefusal {
    /// Nobody is in it.
    #[error("no players")]
    Empty,
    /// More players than a group has.
    #[error("the party is larger than the group")]
    TooLarge,
    /// The character waits already, in this pool or another, alone or with a party, or stands in the entry
    /// twice.
    #[error("character {} waits already", .0.0)]
    Waiting(CharacterId),
}

#[derive(Debug, Default)]
struct Pool {
    needed: usize,
    entries: Vec<Vec<CharacterId>>,
}

/// The pools of every dungeon.
#[derive(Debug, Default)]
pub struct GroupPool {
    pools: BTreeMap<PoolKey, Pool>,
}

impl GroupPool {
    /// Puts a player or a party into the pool of `key`, whose groups need `needed` players.
    ///
    /// # Errors
    /// [`PoolRefusal`]; nothing changes then.
    pub fn join(
        &mut self,
        key: PoolKey,
        needed: usize,
        members: Vec<CharacterId>,
    ) -> Result<PoolJoined, PoolRefusal> {
        if members.is_empty() {
            return Err(PoolRefusal::Empty);
        }
        if members.len() > needed {
            return Err(PoolRefusal::TooLarge);
        }
        for (index, member) in members.iter().enumerate() {
            if self.key_of(*member).is_some() || members.iter().take(index).any(|m| m == member) {
                return Err(PoolRefusal::Waiting(*member));
            }
        }
        let pool = self.pools.entry(key).or_default();
        pool.needed = needed;
        pool.entries.push(members);
        let group = pool.take_group();
        let notice = pool.notice();
        if notice.is_none() {
            self.pools.remove(&key);
        }
        Ok(PoolJoined { group, notice })
    }

    /// Takes a character out: it left, logged out, changed the zone or its party. `None` = it did not
    /// wait.
    pub fn leave(&mut self, character: CharacterId) -> Option<PoolLeft> {
        let key = self.key_of(character)?;
        let pool = self.pools.get_mut(&key)?;
        let index = pool.entries.iter().position(|e| e.contains(&character))?;
        let mut removed = pool.entries.remove(index);
        removed.retain(|member| *member != character);
        let notice = pool.notice();
        if notice.is_none() {
            self.pools.remove(&key);
        }
        Some(PoolLeft {
            key,
            removed,
            notice,
        })
    }

    /// Everybody who waits, in any pool.
    pub fn waiting(&self) -> impl Iterator<Item = CharacterId> + '_ {
        self.pools
            .values()
            .flat_map(|pool| pool.entries.iter().flatten().copied())
    }

    /// The pool the character waits in.
    pub fn key_of(&self, character: CharacterId) -> Option<PoolKey> {
        self.pools
            .iter()
            .find(|(_, pool)| pool.entries.iter().any(|e| e.contains(&character)))
            .map(|(key, _)| *key)
    }
}

impl Pool {
    /// What everybody in the pool is told; `None` for an empty one.
    fn notice(&self) -> Option<PoolNotice> {
        if self.entries.is_empty() {
            return None;
        }
        Some(PoolNotice {
            waiting: self.entries.iter().flatten().copied().collect(),
            current: self.fullest().1,
            maximum: self.needed,
        })
    }

    fn take_group(&mut self) -> Option<Vec<CharacterId>> {
        let (chosen, players) = self.fullest();
        if players != self.needed {
            return None;
        }
        let mut group = Vec::with_capacity(players);
        let mut index = 0;
        self.entries.retain_mut(|entry| {
            let goes = chosen.contains(&index);
            if goes {
                group.append(entry);
            }
            index += 1;
            !goes
        });
        Some(group)
    }

    /// The entries of the fullest group of at most `needed` players, and its size: a table of the sizes
    /// the first n entries can fill, read backwards. A later entry goes only when the earlier ones cannot
    /// fill the same size without it.
    fn fullest(&self) -> (Vec<usize>, usize) {
        let mut empty = vec![false; self.needed.saturating_add(1)];
        if let Some(nobody) = empty.first_mut() {
            *nobody = true;
        }
        let mut layers = vec![empty];
        for entry in &self.entries {
            let Some(before) = layers.last() else {
                break;
            };
            let layer = before
                .iter()
                .enumerate()
                .map(|(size, reached)| {
                    *reached
                        || size
                            .checked_sub(entry.len())
                            .and_then(|rest| before.get(rest))
                            .copied()
                            .unwrap_or(false)
                })
                .collect();
            layers.push(layer);
        }
        let players = layers
            .last()
            .and_then(|layer| layer.iter().rposition(|reached| *reached))
            .unwrap_or(0);
        let mut left = players;
        let mut chosen = Vec::new();
        for (index, entry) in self.entries.iter().enumerate().rev() {
            let could = layers
                .get(index)
                .and_then(|before| before.get(left))
                .copied()
                .unwrap_or(false);
            if !could {
                chosen.push(index);
                left = left.saturating_sub(entry.len());
            }
        }
        (chosen, players)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const KALEB: PoolKey = PoolKey {
        zone: ZoneId(9000),
        difficulty: 0,
    };

    fn ids(range: impl IntoIterator<Item = i64>) -> Vec<CharacterId> {
        range.into_iter().map(CharacterId).collect()
    }

    fn notice(waiting: Vec<CharacterId>, current: usize) -> Option<PoolNotice> {
        Some(PoolNotice {
            waiting,
            current,
            maximum: 8,
        })
    }

    #[test]
    fn pool_fills_by_port_and_difficulty() {
        let harder = PoolKey {
            difficulty: 1,
            ..KALEB
        };
        let mut pool = GroupPool::default();
        for id in 1..=7 {
            let joined = pool.join(KALEB, 8, ids([id])).unwrap();
            assert_eq!(joined.group, None);
            assert_eq!(
                joined.notice,
                notice(ids(1..=id), usize::try_from(id).unwrap())
            );
        }
        // The eighth player wants another difficulty.
        let other = pool.join(harder, 8, ids([20])).unwrap();
        assert_eq!(other.notice, notice(ids([20]), 1));
        assert_eq!(
            pool.join(KALEB, 8, ids([8])).unwrap(),
            PoolJoined {
                group: Some(ids(1..=8)),
                notice: None
            }
        );
        assert_eq!(pool.key_of(CharacterId(1)), None);
        assert_eq!(pool.key_of(CharacterId(20)), Some(harder));
    }

    #[test]
    fn a_party_waits_as_one() {
        let mut pool = GroupPool::default();
        pool.join(KALEB, 8, ids(1..=5)).unwrap();
        // 5 + 4 are too many; the notice shows the fullest group, not everybody.
        let joined = pool.join(KALEB, 8, ids(11..=14)).unwrap();
        assert_eq!(joined.group, None);
        assert_eq!(joined.notice.unwrap().current, 5);
        let joined = pool.join(KALEB, 8, ids(21..=23)).unwrap();
        assert_eq!(joined.group, Some(ids([1, 2, 3, 4, 5, 21, 22, 23])));
        assert_eq!(joined.notice, notice(ids(11..=14), 4));
    }

    #[test]
    fn whoever_came_first_goes() {
        let mut pool = GroupPool::default();
        pool.join(KALEB, 8, ids(1..=6)).unwrap();
        pool.join(KALEB, 8, ids([7])).unwrap();
        pool.join(KALEB, 8, ids(11..=14)).unwrap();
        let joined = pool.join(KALEB, 8, ids([8])).unwrap();
        assert_eq!(joined.group, Some(ids(1..=8)));
        assert_eq!(joined.notice, notice(ids(11..=14), 4));
    }

    #[test]
    fn a_full_party_goes_at_once() {
        let mut pool = GroupPool::default();
        pool.join(KALEB, 8, ids([99])).unwrap();
        let joined = pool.join(KALEB, 8, ids(1..=8)).unwrap();
        assert_eq!(joined.group, Some(ids(1..=8)));
        assert_eq!(joined.notice, notice(ids([99]), 1));
    }

    #[test]
    fn leaving_the_pool_updates_the_others() {
        let mut pool = GroupPool::default();
        pool.join(KALEB, 8, ids([1])).unwrap();
        pool.join(KALEB, 8, ids(2..=4)).unwrap();
        assert_eq!(
            pool.leave(CharacterId(3)),
            Some(PoolLeft {
                key: KALEB,
                removed: ids([2, 4]),
                notice: notice(ids([1]), 1),
            })
        );
        assert_eq!(pool.leave(CharacterId(2)), None);
        assert_eq!(pool.leave(CharacterId(1)).unwrap().notice, None);
        assert!(pool.pools.is_empty());
    }

    #[test]
    fn a_player_waits_once_alone_or_with_a_party() {
        let harder = PoolKey {
            difficulty: 1,
            ..KALEB
        };
        let mut pool = GroupPool::default();
        pool.join(KALEB, 8, ids([1])).unwrap();
        let refused = Err(PoolRefusal::Waiting(CharacterId(1)));
        assert_eq!(pool.join(KALEB, 8, ids([1])), refused);
        assert_eq!(pool.join(harder, 8, ids([5, 1])), refused);
        assert_eq!(pool.key_of(CharacterId(5)), None);
        assert_eq!(
            pool.join(harder, 8, ids([6, 6])),
            Err(PoolRefusal::Waiting(CharacterId(6)))
        );
        assert_eq!(pool.join(KALEB, 8, ids([])), Err(PoolRefusal::Empty));
        assert_eq!(
            pool.join(KALEB, 8, ids(10..=18)),
            Err(PoolRefusal::TooLarge)
        );
    }
}
