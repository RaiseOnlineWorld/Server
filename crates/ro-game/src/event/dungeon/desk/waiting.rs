//! The desk's side of the pool ([`crate::event::dungeon::pool`]): who joins, who leaves, what they are told,
//! and the way in of a group that is complete.

use std::sync::Arc;

use ro_protocol::enums::EDungeonDifficulty;
use ro_util::CharacterId;

use super::door::Entry;
use super::{Desk, Done};
use crate::event::dungeon::entry::{DungeonRefusal, EntryRefusal};
use crate::event::dungeon::pool::{PoolKey, PoolNotice, PoolRefusal};
use crate::event::dungeon::port::DungeonNotice;
use crate::event::dungeon::wire::DungeonLine;

impl Desk {
    pub(super) async fn pool_checked(&mut self, by: CharacterId, entry: Entry, needed: usize) {
        let key = PoolKey {
            zone: entry.zone,
            difficulty: entry.difficulty,
        };
        let joined = match self.pool.join(key, needed, entry.characters.clone()) {
            Ok(joined) => joined,
            Err(refusal) => {
                self.line(by, line_of(refusal, needed)).await;
                return;
            }
        };
        if let Some(notice) = joined.notice {
            self.tell_pool(key, &notice).await;
        }
        let Some(characters) = joined.group else {
            for character in entry.characters {
                self.line(character, DungeonLine::PoolJoined).await;
            }
            return;
        };
        for character in &characters {
            self.door.tell(*character, DungeonNotice::Called).await;
        }
        // They left the pool with this, so nobody of them is registered any more. A failed entry tells all
        // of them, and they register again (`guessed`).
        self.entering.insert(by);
        let door = Arc::clone(&self.door);
        let entry = Entry {
            characters,
            registered: Vec::new(),
            ..entry
        };
        // A task that panics tells every one of them that the entry failed (P9-286).
        let if_lost = Done::Entry {
            by,
            entry: entry.clone(),
            group: None,
            result: Err(DungeonLine::Failed),
        };
        self.spawn(
            async move {
                let result = door.enter(&entry).await;
                Done::Entry {
                    by,
                    entry,
                    group: None,
                    result,
                }
            },
            if_lost,
        );
    }

    pub(super) async fn leave_pool(&mut self, character: CharacterId) {
        let Some(left) = self.pool.leave(character) else {
            return;
        };
        self.line(character, DungeonLine::PoolLeft).await;
        for other in left.removed {
            self.line(other, DungeonLine::PoolLeft).await;
        }
        if let Some(notice) = left.notice {
            self.tell_pool(left.key, &notice).await;
        }
    }

    async fn tell_pool(&self, key: PoolKey, notice: &PoolNotice) {
        let Ok(difficulty) = EDungeonDifficulty::try_from(key.difficulty) else {
            return;
        };
        let state = DungeonNotice::Pool {
            current: u32::try_from(notice.current).unwrap_or(u32::MAX),
            maximum: u32::try_from(notice.maximum).unwrap_or(u32::MAX),
            difficulty,
        };
        for character in &notice.waiting {
            self.door.tell(*character, state).await;
        }
    }

    /// After lost updates: whoever waits and is not in the game any more leaves the pool.
    pub(super) async fn sweep_pool(&mut self) {
        let waiting: Vec<CharacterId> = self.pool.waiting().collect();
        for character in waiting {
            if matches!(self.door.world.instance_of(character).await, Ok(None)) {
                self.leave_pool(character).await;
            }
        }
    }
}

fn line_of(refusal: PoolRefusal, needed: usize) -> DungeonLine {
    DungeonLine::Refused(match refusal {
        PoolRefusal::Waiting(character) => DungeonRefusal::Member {
            character,
            why: EntryRefusal::Registered,
        },
        PoolRefusal::TooLarge => DungeonRefusal::TooMany(u32::try_from(needed).unwrap_or(u32::MAX)),
        PoolRefusal::Empty => DungeonRefusal::TooFew(1),
    })
}
