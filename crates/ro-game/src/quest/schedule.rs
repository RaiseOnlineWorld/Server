//! The times of a quest (Phase 5 Task 13): when an accepted one runs out, when a finished one may come
//! again, and which quests a daily reset clears. Every date is UTC and comes from the injected clock.
//!
//! - **Expiry.** An accepted quest is over after its `expires_at`; at that very moment it can still be
//!   turned in (`IsHourlyQuestsAndTurnableQuest`: `QuestExpirationDate >= Now`).
//! - **Repetition.** `repeat_hours` counts from the completion (K214 (6)), so the two quests about the elite
//!   monsters come again a week after their turn-in (K228 (3)). The finished quest stays in the log; it only
//!   leaves the list the client is sent.
//! - **Daily reset** (K219 (5)). At the change of the game day the quests whose hash stands in
//!   `content.quest_reset_hash` are forgotten, accepted and finished ones, if they date from before that day.
//!   Once per character, and once per account for the quests of the account. The table is empty in build
//!   2026-12-04, and then nothing is read, written or counted.

use std::collections::BTreeSet;

use jiff::Timestamp;
use ro_content::quest::{Quest, QuestCatalog};
use ro_db::QuestResets;
use ro_util::QuestId;

use super::log::{AcceptedQuest, LogHash, QuestLog};
use super::rules::may_come_again;
use crate::game_day::{game_day, is_reset_due};

/// Whether `quest` ran out before `now`.
pub fn is_expired(quest: &AcceptedQuest, now: Timestamp) -> bool {
    quest.expires_at.is_some_and(|end| now > end)
}

/// The accepted quests that ran out before `now`, in the order of the list. One that a turn-in or a reset
/// holds, or whose last completion is not saved yet, is left for later.
pub fn expired(log: &QuestLog, now: Timestamp) -> Vec<QuestId> {
    log.accepted()
        .iter()
        .filter(|quest| is_expired(quest, now))
        .map(|quest| quest.quest)
        .filter(|quest| log.may_abandon(*quest).is_ok() && !log.is_owed(*quest))
        .collect()
}

/// From when on `quest`, finished at `completed_at`, may be taken again; `None` when waiting does not open
/// it.
pub fn repeatable_at(quest: &Quest, completed_at: Timestamp) -> Option<Timestamp> {
    const SECONDS_PER_HOUR: i64 = 3_600;
    let hours = i64::from(quest.repeat_hours?);
    let wait = jiff::SignedDuration::from_secs(hours.saturating_mul(SECONDS_PER_HOUR));
    // A wait beyond the calendar never ends.
    Some(completed_at.checked_add(wait).unwrap_or(Timestamp::MAX))
}

/// The finished quests whose wait is over at `now`: the client's list leaves them out, so that it offers
/// them again.
pub fn open_again(log: &QuestLog, catalog: &QuestCatalog, now: Timestamp) -> BTreeSet<QuestId> {
    log.completed()
        .filter(|finished| finished.repeatable_at.is_some())
        .filter(|finished| {
            catalog
                .quest(finished.quest)
                .is_some_and(|quest| may_come_again(quest, finished, now))
        })
        .map(|finished| finished.quest)
        .collect()
}

/// What a daily reset has to do for a character.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DailyReset {
    /// The quests of the character's log to forget.
    pub quests: BTreeSet<QuestId>,
    /// The reset of the character is done with it.
    pub character: bool,
    /// The reset of the account is done with it, and these quests go from all its characters.
    pub account: Option<Vec<QuestId>>,
}

impl DailyReset {
    /// Whether there is nothing to write.
    pub fn is_empty(&self) -> bool {
        !self.character && self.account.is_none()
    }
}

/// The daily reset that is due at `now` for the character of `log`, whose last resets were `last`. A day
/// that begins `reset_minute_utc` after midnight UTC.
///
/// A character without a quest to clear is not written (K171): a quest of the present day is never cleared,
/// so nothing is lost when the same question is asked again later.
pub fn daily_reset(
    log: &QuestLog,
    catalog: &QuestCatalog,
    last: &QuestResets,
    now: Timestamp,
    reset_minute_utc: u16,
) -> DailyReset {
    let hashes: BTreeSet<_> = catalog.reset_hashes().collect();
    if hashes.is_empty() {
        return DailyReset::default();
    }
    let today = game_day(now, reset_minute_utc).starts_at(reset_minute_utc);
    let is_of_account = |quest: QuestId| {
        catalog
            .quest(quest)
            .is_some_and(|quest| quest.is_account_quest)
    };
    let is_listed = |hash: &LogHash| hashes.iter().any(|listed| hash.is(*listed));
    let accepted = log
        .accepted()
        .iter()
        .map(|quest| (quest.quest, quest.hash, quest.accepted_at));
    let finished = log
        .completed()
        .map(|quest| (quest.quest, quest.hash, quest.completed_at));
    let (of_account, of_character): (BTreeSet<QuestId>, BTreeSet<QuestId>) = accepted
        .chain(finished)
        .filter(|(_, hash, at)| is_listed(hash) && *at < today)
        .map(|(quest, ..)| quest)
        .partition(|quest| is_of_account(*quest));

    let mut due = DailyReset::default();
    if !of_character.is_empty() && is_reset_due(last.character, now, reset_minute_utc) {
        due.quests.extend(of_character);
        due.character = true;
    }
    let account_quests: Vec<QuestId> = catalog
        .iter()
        .filter(|quest| quest.is_account_quest && hashes.contains(&quest.hash))
        .map(|quest| quest.id)
        .collect();
    // The other characters of the account may have one where this one has none, so its day is written also
    // without a quest here, once the account had a reset. An account that never had one is reset first by the
    // character that has a quest of it to clear (K171: nothing is written for nothing): its other characters'
    // rows of a former day go with that reset, or with their own entry.
    let account_due = match last.account {
        None => !of_account.is_empty(),
        Some(_) => is_reset_due(last.account, now, reset_minute_utc),
    };
    if !account_quests.is_empty() && account_due {
        due.quests.extend(of_account);
        due.account = Some(account_quests);
    }
    due
}
