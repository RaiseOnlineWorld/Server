//! The party and the dungeon (Phase 7 Task 10; K223 (3), plan review I8): who stops being one of the group
//! while the room is open.
//!
//! | What happens | Inside the dungeon |
//! |---|---|
//! | a member leaves the party or is kicked | told, and sent home [`HOME_NOTICE`] later (`guessed`). Back in the party before that: it stays |
//! | the leader disbands the party | the same for everybody |
//! | the last but one leaves, so the party ends | who is left did nothing: it stays (`guessed`) |
//! | a member loses the connection | nothing: the party keeps its place for 60 seconds, the room until it ends |
//! | after these 60 seconds | still nothing. When it comes back into the room, the server asks it into the party again; if the party is full or gone, or it does not answer within [`ANSWER_TIME`], it is sent home (`guessed`) |
//! | the leader loses the connection | the same as for any member. The party has a new leader after 60 seconds, the room does not care |
//!
//! A group of the pool is no party, so nothing of this concerns it.
//!
//! The desk sees the parties of World through [`Groups`] ([`super::parties`]).

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

use ro_util::CharacterId;

use crate::deadline::lock_until;

/// The time between the notice and the way home (`guessed`).
pub const HOME_NOTICE: Duration = Duration::from_secs(10);
/// How long a member that came back may take to join the party again: the life of a party invite (`guessed`).
pub const ANSWER_TIME: Duration = Duration::from_secs(30);

/// A party, as far as dungeons care.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Its number (`PartyId`).
    pub id: i32,
    /// Its leader.
    pub leader: CharacterId,
    /// Everybody, the leader included, also who has no connection now.
    pub members: Vec<CharacterId>,
}

/// The answer of [`Groups`].
pub type GroupFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Where the desk finds the parties.
pub trait Groups: Send + Sync {
    /// The party of `character` now.
    fn of(&self, character: CharacterId) -> GroupFuture<'_, Option<Group>>;

    /// Asks `character` into the party `group` in its leader's name; `false` = the party is full or gone,
    /// or it cannot be asked.
    fn invite(&self, group: i32, character: CharacterId) -> GroupFuture<'_, bool>;
}

/// A server without parties: everybody is alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGroups;

impl Groups for NoGroups {
    fn of(&self, _character: CharacterId) -> GroupFuture<'_, Option<Group>> {
        Box::pin(async { None })
    }

    fn invite(&self, _group: i32, _character: CharacterId) -> GroupFuture<'_, bool> {
        Box::pin(async { false })
    }
}

/// What happened to a party.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupChange {
    /// A player joined it.
    Joined {
        /// The party.
        group: i32,
        /// The player.
        who: CharacterId,
    },
    /// A member left on purpose or was kicked.
    Left {
        /// The party.
        group: i32,
        /// The member.
        who: CharacterId,
    },
    /// A member without a connection did not come back in time.
    Lost {
        /// The party.
        group: i32,
        /// The member.
        who: CharacterId,
    },
    /// The leader disbanded it.
    Disbanded {
        /// The party.
        group: i32,
        /// Its members at the end.
        members: Vec<CharacterId>,
    },
}

impl GroupChange {
    /// The party.
    pub const fn group(&self) -> i32 {
        match self {
            Self::Joined { group, .. }
            | Self::Left { group, .. }
            | Self::Lost { group, .. }
            | Self::Disbanded { group, .. } => *group,
        }
    }
}

/// What the desk has to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchAction {
    /// Tell the player that it goes home after [`HOME_NOTICE`].
    Warn(CharacterId),
    /// Send it home.
    SendHome(CharacterId),
    /// Ask it into the party again.
    Invite(CharacterId),
}

/// The members of one room that are no members of its party any more. Pure: the desk tells the time.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct GroupWatch {
    /// On the way out, with the moment they go.
    leaving: BTreeMap<CharacterId, Instant>,
    /// Lost by the party while they had no connection.
    lost: BTreeSet<CharacterId>,
    /// Asked into the party again, with the moment the answer must be there.
    asked: BTreeMap<CharacterId, Instant>,
}

impl GroupWatch {
    /// The party of the room changed.
    pub fn changed(&mut self, change: &GroupChange, now: Instant) -> Vec<WatchAction> {
        match change {
            GroupChange::Joined { who, .. } => {
                self.forget(*who);
                Vec::new()
            }
            GroupChange::Left { who, .. } => self.warn(*who, now).into_iter().collect(),
            GroupChange::Lost { who, .. } => {
                self.lost.insert(*who);
                Vec::new()
            }
            GroupChange::Disbanded { members, .. } => members
                .iter()
                .filter_map(|who| self.warn(*who, now))
                .collect(),
        }
    }

    /// `who` is in the room again after a lost connection.
    pub fn came_back(&mut self, who: CharacterId, now: Instant) -> Option<WatchAction> {
        if !self.lost.remove(&who) {
            return None;
        }
        self.asked.insert(who, lock_until(now, ANSWER_TIME));
        Some(WatchAction::Invite(who))
    }

    /// `who` could not be asked: the party is full or gone.
    pub fn not_asked(&mut self, who: CharacterId, now: Instant) -> Option<WatchAction> {
        self.asked.remove(&who)?;
        self.warn(who, now)
    }

    /// What is due at `now`.
    pub fn due(&mut self, now: Instant) -> Vec<WatchAction> {
        let silent = take_due(&mut self.asked, now);
        let mut actions: Vec<WatchAction> = take_due(&mut self.leaving, now)
            .into_iter()
            .map(WatchAction::SendHome)
            .collect();
        actions.extend(silent.into_iter().filter_map(|who| self.warn(who, now)));
        actions
    }

    /// `who` is a member again, or is in this room no more.
    pub fn forget(&mut self, who: CharacterId) {
        self.leaving.remove(&who);
        self.lost.remove(&who);
        self.asked.remove(&who);
    }

    /// Starts the way out, once.
    fn warn(&mut self, who: CharacterId, now: Instant) -> Option<WatchAction> {
        self.lost.remove(&who);
        self.asked.remove(&who);
        if self.leaving.contains_key(&who) {
            return None;
        }
        self.leaving.insert(who, lock_until(now, HOME_NOTICE));
        Some(WatchAction::Warn(who))
    }
}

fn take_due(waiting: &mut BTreeMap<CharacterId, Instant>, now: Instant) -> Vec<CharacterId> {
    let due: Vec<CharacterId> = waiting
        .iter()
        .filter(|(_, at)| **at <= now)
        .map(|(who, _)| *who)
        .collect();
    for who in &due {
        waiting.remove(who);
    }
    due
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUP: i32 = 7;
    const ALI: CharacterId = CharacterId(1);
    const KAAN: CharacterId = CharacterId(2);

    fn left(who: CharacterId) -> GroupChange {
        GroupChange::Left { group: GROUP, who }
    }

    fn lost(who: CharacterId) -> GroupChange {
        GroupChange::Lost { group: GROUP, who }
    }

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn kicked_party_member_leaves_the_dungeon() {
        let start = Instant::now();
        let mut watch = GroupWatch::default();
        assert_eq!(watch.changed(&left(ALI), start), [WatchAction::Warn(ALI)]);
        // Told once, whatever else the party reports.
        assert_eq!(watch.changed(&left(ALI), after(start, 5)), []);
        assert_eq!(watch.due(after(start, 9)), []);
        assert_eq!(watch.due(after(start, 10)), [WatchAction::SendHome(ALI)]);
        assert_eq!(watch.due(after(start, 60)), []);
    }

    #[test]
    fn who_joins_again_in_time_stays() {
        let start = Instant::now();
        let mut watch = GroupWatch::default();
        watch.changed(&left(ALI), start);
        let joined = GroupChange::Joined {
            group: GROUP,
            who: ALI,
        };
        assert_eq!(watch.changed(&joined, after(start, 9)), []);
        assert_eq!(watch.due(after(start, 60)), []);
        assert_eq!(watch, GroupWatch::default());
    }

    #[test]
    fn a_disbanded_party_leaves_together() {
        let start = Instant::now();
        let mut watch = GroupWatch::default();
        let ended = GroupChange::Disbanded {
            group: GROUP,
            members: vec![ALI, KAAN],
        };
        assert_eq!(
            watch.changed(&ended, start),
            [WatchAction::Warn(ALI), WatchAction::Warn(KAAN)]
        );
        assert_eq!(
            watch.due(after(start, 10)),
            [WatchAction::SendHome(ALI), WatchAction::SendHome(KAAN)]
        );
    }

    #[test]
    fn returning_member_after_the_party_timeout() {
        let start = Instant::now();
        let mut watch = GroupWatch::default();
        // Lost by the party: nothing happens before it is back.
        assert_eq!(watch.changed(&lost(ALI), start), []);
        assert_eq!(watch.due(after(start, 3_600)), []);
        let back = after(start, 3_600);
        assert_eq!(watch.came_back(ALI, back), Some(WatchAction::Invite(ALI)));
        assert_eq!(watch.came_back(ALI, back), None);
        // No answer: 30 seconds, then the notice, then home.
        assert_eq!(watch.due(after(back, 29)), []);
        assert_eq!(watch.due(after(back, 30)), [WatchAction::Warn(ALI)]);
        assert_eq!(watch.due(after(back, 40)), [WatchAction::SendHome(ALI)]);
        // The party is full or gone: the notice at once.
        watch.changed(&lost(KAAN), start);
        watch.came_back(KAAN, back);
        assert_eq!(watch.not_asked(KAAN, back), Some(WatchAction::Warn(KAAN)));
        assert_eq!(watch.due(after(back, 10)), [WatchAction::SendHome(KAAN)]);
    }

    #[test]
    fn who_was_never_lost_is_not_asked() {
        // A member, the leader too, that is back within the 60 seconds of the party.
        let mut watch = GroupWatch::default();
        assert_eq!(watch.came_back(ALI, Instant::now()), None);
        assert_eq!(watch.not_asked(ALI, Instant::now()), None);
    }
}
