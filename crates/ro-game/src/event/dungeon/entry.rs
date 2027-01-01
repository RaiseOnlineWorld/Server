//! Who may enter a dungeon and what it costs (Phase 7 Task 10).
//!
//! Entries count **per account** (K229 (1)) and renew at the dungeon reset, 12:00 in Turkey (K226 (1)):
//! [`game_day`](crate::game_day::game_day) with the setting `dungeon_reset_minute_utc` = 540. Without a
//! premium they do not renew (official, a setting). A key dungeon counts nothing and takes one key.
//!
//! These checks answer the player; they are not the guard. The guard is the conditional write of the
//! entry, one transaction for the whole group with the accounts locked in the order of their numbers.

use ro_content::Dungeon;
use ro_content::event::config::{DungeonConfig, DungeonEntryRule};
use ro_protocol::enums::EDungeonType;
use ro_util::{AccountId, CharacterId, ItemId};

use crate::daily::count::DayCount;
use crate::game_day::GameDay;

/// Whether entries renew without a premium (official: they do not).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renewal {
    /// Only for an account with a premium.
    NeedsPremium,
    /// For everybody.
    Always,
}

/// The entries of an account in one dungeon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryCount(
    /// The stored count; `None` = the account never entered.
    pub Option<DayCount>,
);

impl EntryCount {
    /// The entries used on `today`. Without a premium the count of an earlier day stays.
    pub fn used(&self, today: GameDay, has_premium: bool, renewal: Renewal) -> u32 {
        let Some(stored) = self.0 else {
            return 0;
        };
        if has_premium || renewal == Renewal::Always {
            stored.on(today)
        } else {
            stored.count
        }
    }

    /// The row after one more entry; `None` = the day has none left.
    #[must_use]
    pub fn entered(
        &self,
        today: GameDay,
        has_premium: bool,
        renewal: Renewal,
        limit: u32,
    ) -> Option<DayCount> {
        let used = self.used(today, has_premium, renewal);
        let count = used.checked_add(1).filter(|count| *count <= limit)?;
        Some(match self.0 {
            Some(stored) => stored.written(today, count),
            None => DayCount { day: today, count },
        })
    }

    /// The row after an unused entry came back. `charged` is the row as [`Self::entered`] wrote it: once
    /// the account's row belongs to a later day, that entry is history and nothing changes.
    #[must_use]
    pub fn returned(&self, charged: DayCount) -> Self {
        Self(self.0.map(|stored| {
            if stored.day == charged.day {
                DayCount {
                    count: stored.count.saturating_sub(1),
                    ..stored
                }
            } else {
                stored
            }
        }))
    }
}

/// What the window of remaining entries is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemainingEntries {
    /// No dungeon has this number.
    UnknownDungeon,
    /// So many today.
    Today(u32),
    /// No daily limit; each entry takes a key.
    PerKey,
}

impl RemainingEntries {
    /// The entries left of `limit`; a limit that was lowered since leaves none, never a negative number.
    pub fn of(rule: Option<&DungeonEntryRule>, used: u32) -> Self {
        match rule {
            None => Self::UnknownDungeon,
            Some(DungeonEntryRule::Daily(limit)) => {
                Self::Today(u32::from(limit.get()).saturating_sub(used))
            }
            Some(DungeonEntryRule::Key { .. }) => Self::PerKey,
        }
    }

    /// `ClientGetDungoenRemainingEntrance(ok, count)`, as the official body answers. `None` for a key
    /// dungeon: what the window shows there is not known, so nothing is sent.
    pub fn answer(self) -> Option<(bool, u32)> {
        match self {
            Self::UnknownDungeon => Some((false, 0)),
            Self::Today(left) => Some((true, left)),
            Self::PerKey => None,
        }
    }
}

/// A member of the group that wants to enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryMember {
    /// The character.
    pub character: CharacterId,
    /// Its account.
    pub account: AccountId,
    /// It is in the game, on this server.
    pub is_online: bool,
    /// Its level.
    pub level: u32,
    /// It lives.
    pub is_alive: bool,
    /// It trades.
    pub is_trading: bool,
    /// It fights a duel.
    pub is_in_duel: bool,
    /// It is in a room already.
    pub is_in_room: bool,
    /// It is registered for an event or in another pool.
    pub is_registered: bool,
    /// A punishment keeps it out of this kind of dungeon.
    pub is_punished: bool,
    /// Its account has a premium.
    pub has_premium: bool,
    /// The entries of its account in this dungeon.
    pub entries: EntryCount,
    /// The keys of this dungeon in its bag.
    pub keys: u32,
}

/// What is known about the entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryFacts<'group> {
    /// Alone, as a group, as a clan or as a raid.
    pub kind: EDungeonType,
    /// The dungeon's event is switched on.
    pub is_enabled: bool,
    /// Its settings.
    pub config: DungeonConfig,
    /// The members, the leader first.
    pub members: &'group [EntryMember],
    /// The game day of the dungeon reset.
    pub today: GameDay,
    /// The premium rule.
    pub renewal: Renewal,
}

/// Why nobody of the group enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DungeonRefusal {
    /// No such dungeon, or it is switched off.
    #[error("the dungeon is closed")]
    Closed,
    /// The key of the dungeon is not known, so no player can have it.
    #[error("the key of the dungeon is not known")]
    KeyUnknown,
    /// The difficulty does not exist or is not active.
    #[error("the difficulty is not active")]
    Difficulty,
    /// The dungeon does not take this kind of group.
    #[error("the dungeon does not take this kind of group")]
    Kind,
    /// More players than it takes.
    #[error("at most {0} players")]
    TooMany(u32),
    /// Fewer players than it needs.
    #[error("at least {0} players")]
    TooFew(u32),
    /// One member cannot enter.
    #[error("character {}: {why}", .character.0)]
    Member {
        /// The character.
        character: CharacterId,
        /// Why.
        why: EntryRefusal,
    },
}

/// Why a member cannot enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EntryRefusal {
    /// It is not in the game.
    #[error("not in the game")]
    Offline,
    /// A punishment forbids it.
    #[error("punished")]
    Punished,
    /// Its level is outside the difficulty's.
    #[error("wrong level")]
    Level,
    /// It is dead.
    #[error("dead")]
    Dead,
    /// It trades.
    #[error("trading")]
    Trading,
    /// It fights a duel.
    #[error("in a duel")]
    Duel,
    /// It is in a room.
    #[error("in a room")]
    Room,
    /// It is registered elsewhere.
    #[error("registered elsewhere")]
    Registered,
    /// Its account has no entry left, or two of its characters stand in the group.
    #[error("no entry left")]
    NoEntries,
    /// It has no key.
    #[error("no key")]
    NoKey,
    /// Its account has no premium, which the clan boss asks of everybody who enters (official: one entry a day with a
    /// premium, F 17971 edited 2025-10-09; WP-2.7).
    #[error("no premium")]
    NoPremium,
}

/// What each member pays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCost {
    /// One of this many entries of the day, on the account.
    DailyEntry {
        /// The limit the write is conditional on.
        limit: u32,
    },
    /// One key from the bag.
    Key(ItemId),
}

/// Checks a group for a dungeon; `None` for a number no dungeon has. Answers what each member pays.
///
/// # Errors
/// [`DungeonRefusal`]: first what the group lacks, then the first member that cannot enter.
pub fn check_entry(
    dungeon: Option<&Dungeon>,
    difficulty: u8,
    facts: &EntryFacts<'_>,
) -> Result<EntryCost, DungeonRefusal> {
    let dungeon = dungeon
        .filter(|_| facts.is_enabled)
        .ok_or(DungeonRefusal::Closed)?;
    let cost = match facts.config.entry {
        DungeonEntryRule::Daily(limit) => EntryCost::DailyEntry {
            limit: u32::from(limit.get()),
        },
        DungeonEntryRule::Key { item_id, .. } => {
            EntryCost::Key(ItemId(item_id.ok_or(DungeonRefusal::KeyUnknown)?))
        }
    };
    let levels = dungeon
        .difficulty(difficulty)
        .and_then(|difficulty| difficulty.level_range)
        .ok_or(DungeonRefusal::Difficulty)?;
    let most = dungeon.maximum_players(facts.kind);
    if most == 0 {
        return Err(DungeonRefusal::Kind);
    }
    let players = u32::try_from(facts.members.len()).unwrap_or(u32::MAX);
    if players > most {
        return Err(DungeonRefusal::TooMany(most));
    }
    let least = u32::from(facts.config.minimum_players.get());
    if players < least {
        return Err(DungeonRefusal::TooFew(least));
    }
    for (index, member) in facts.members.iter().enumerate() {
        let is_account_twice = facts
            .members
            .iter()
            .take(index)
            .any(|other| other.account == member.account);
        check_member(member, levels, cost, facts, is_account_twice).map_err(|why| {
            DungeonRefusal::Member {
                character: member.character,
                why,
            }
        })?;
    }
    Ok(cost)
}

fn check_member(
    member: &EntryMember,
    (lowest, highest): (u8, u8),
    cost: EntryCost,
    facts: &EntryFacts<'_>,
    is_account_twice: bool,
) -> Result<(), EntryRefusal> {
    if !member.is_online {
        return Err(EntryRefusal::Offline);
    }
    if member.is_punished {
        return Err(EntryRefusal::Punished);
    }
    if !(u32::from(lowest)..=u32::from(highest)).contains(&member.level) {
        return Err(EntryRefusal::Level);
    }
    for (is_so, why) in [
        (!member.is_alive, EntryRefusal::Dead),
        (member.is_trading, EntryRefusal::Trading),
        (member.is_in_duel, EntryRefusal::Duel),
        (member.is_in_room, EntryRefusal::Room),
        (member.is_registered, EntryRefusal::Registered),
        (is_account_twice, EntryRefusal::NoEntries),
    ] {
        if is_so {
            return Err(why);
        }
    }
    if facts.kind == EDungeonType::Clan && !member.has_premium {
        return Err(EntryRefusal::NoPremium);
    }
    match cost {
        EntryCost::Key(_) if member.keys == 0 => Err(EntryRefusal::NoKey),
        EntryCost::Key(_) => Ok(()),
        EntryCost::DailyEntry { limit } => member
            .entries
            .entered(facts.today, member.has_premium, facts.renewal, limit)
            .map(|_| ())
            .ok_or(EntryRefusal::NoEntries),
    }
}

#[cfg(test)]
mod tests;
