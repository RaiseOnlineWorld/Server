//! The daily sign-in (Phase 7 Task 27, K217): the lists of gifts a character takes one a day, in order
//! (`content.sign_in_event`, `content.sign_in_reward`; the client's `SequentialRewardModule`, whose
//! content the client does not ship).
//!
//! The tables are operator data, so every row is checked here and the server does not start with a
//! wrong one ([`SignInProblem`]). A list with an item that could not be given does not run at all, since
//! the gifts after it would never come ([`SignInEvent::unusable_items`]); the boot logs it
//! ([`crate::ContentGap`]) and starts, as for a web shop product with an unknown item: the item table is
//! imported, the list is not.

use std::collections::BTreeMap;

use ro_util::ItemId;

use crate::{ContentError, ItemTable};

/// `ExpirationTime` from here on is a date for the client, below it minutes after the receipt
/// (`docs/phase-7/re-daily.md` 7-30 addendum (c)).
const EXPIRY_IS_A_DATE_FROM: i32 = 10_000_000;

/// What is wrong with a sign-in event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SignInProblem {
    /// A gift names an event without a row.
    #[error("the event has no row in content.sign_in_event")]
    UnknownEvent,
    /// The event has no gift.
    #[error("the list is empty")]
    NoReward,
    /// The indexes of the gifts do not count 0, 1, 2 ...: the first one that is missing.
    #[error("gift {0} is missing")]
    MissingReward(i16),
    /// A number outside its range.
    #[error("gift {index}: {column} {value} is out of range")]
    OutOfRange {
        /// The gift.
        index: i16,
        /// The column.
        column: &'static str,
        /// The stored number.
        value: i32,
    },
    /// The event ends before it starts.
    #[error("the event ends before it starts")]
    EndsBeforeStart,
    /// Two events that are switched on run at the same time; the client's window shows one.
    #[error("runs at the same time as event {0}")]
    Overlap(i32),
}

/// `content.sign_in_event` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInEventRow {
    /// `sign_in_event_id`.
    pub event: i32,
    /// `event_name`.
    pub name: String,
    /// `event_hash`.
    pub event_hash: i32,
    /// `starts_at`, Unix seconds; `None` = has always run.
    pub starts_at_s: Option<i64>,
    /// `completes_at`, Unix seconds; `None` = does not end.
    pub completes_at_s: Option<i64>,
    /// `is_enabled`.
    pub is_enabled: bool,
}

/// `content.sign_in_reward` as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInRewardRow {
    /// `sign_in_event_id`.
    pub event: i32,
    /// `reward_index`, from 0.
    pub index: i16,
    /// `item_id`.
    pub item: ItemId,
    /// `item_count`.
    pub count: i32,
    /// `duration`.
    pub duration: i32,
    /// `unused_expiry_minutes`; `None` = never expires.
    pub unused_expiry_minutes: Option<i32>,
}

/// The rows of both tables; [`SignInTable::new`] checks them.
#[derive(Debug, Clone, Default)]
pub struct SignInRows {
    /// `content.sign_in_event`.
    pub events: Vec<SignInEventRow>,
    /// `content.sign_in_reward`.
    pub rewards: Vec<SignInRewardRow>,
}

/// A gift of the list: one item or one stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInReward {
    /// The item.
    pub item: ItemId,
    /// Its pieces; 1 for an item that does not stack.
    pub count: u32,
    /// `Duration` of the created item: uses of a scroll or potion, hours of a pet, mount or dance.
    pub duration: i32,
    /// Minutes after the receipt until the item disappears; `None` = never.
    pub unused_expiry_minutes: Option<i32>,
}

/// A sign-in event with its gifts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInEvent {
    /// `sign_in_event_id`: a character's place in the list is kept under it.
    pub id: i32,
    /// The operator's name of the event.
    pub name: String,
    /// `EventHash` as sent; the client does not use it.
    pub event_hash: i32,
    starts_at_s: Option<i64>,
    completes_at_s: Option<i64>,
    rewards: Vec<SignInReward>,
    unusable_items: Vec<ItemId>,
}

impl SignInEvent {
    /// The gifts in their order, at least one.
    pub fn rewards(&self) -> &[SignInReward] {
        &self.rewards
    }

    /// The items of the list that cannot be given: unknown, a currency, one the client cannot show, or
    /// several pieces of an item that does not stack. With any, the event does not run.
    pub fn unusable_items(&self) -> &[ItemId] {
        &self.unusable_items
    }

    /// Whether the event runs at `now_s` (Unix seconds): from its start up to, not including, its end.
    pub fn runs_at(&self, now_s: i64) -> bool {
        self.unusable_items.is_empty()
            && self.starts_at_s.is_none_or(|start| start <= now_s)
            && self.completes_at_s.is_none_or(|end| now_s < end)
    }

    fn overlaps(&self, other: &Self) -> bool {
        let before = |end: Option<i64>, start: Option<i64>| match (end, start) {
            (Some(end), Some(start)) => end <= start,
            _ => false,
        };
        !before(self.completes_at_s, other.starts_at_s)
            && !before(other.completes_at_s, self.starts_at_s)
    }
}

/// The sign-in events that are switched on.
#[derive(Debug, Default)]
pub struct SignInTable {
    events: Vec<SignInEvent>,
}

/// Whether a character can receive `reward`. A single item is one piece: the window shows one item a day.
fn can_be_given(reward: &SignInReward, items: &ItemTable) -> bool {
    items.is_reachable(reward.item)
        && items
            .get(reward.item)
            .is_some_and(|def| !def.is_pseudo() && reward.count <= def.stack_limit().unwrap_or(1))
}

fn reward(row: &SignInRewardRow) -> Result<SignInReward, SignInProblem> {
    let out_of_range = |column, value| SignInProblem::OutOfRange {
        index: row.index,
        column,
        value,
    };
    let count = u32::try_from(row.count)
        .ok()
        .filter(|count| *count > 0)
        .ok_or(out_of_range("item_count", row.count))?;
    if row.duration < 0 {
        return Err(out_of_range("duration", row.duration));
    }
    if let Some(minutes) = row.unused_expiry_minutes
        && !(1..EXPIRY_IS_A_DATE_FROM).contains(&minutes)
    {
        return Err(out_of_range("unused_expiry_minutes", minutes));
    }
    Ok(SignInReward {
        item: row.item,
        count,
        duration: row.duration,
        unused_expiry_minutes: row.unused_expiry_minutes,
    })
}

fn rewards(mut rows: Vec<SignInRewardRow>) -> Result<Vec<SignInReward>, SignInProblem> {
    if rows.is_empty() {
        return Err(SignInProblem::NoReward);
    }
    rows.sort_by_key(|row| row.index);
    (0i16..)
        .zip(&rows)
        .map(|(expected, row)| {
            if row.index == expected {
                reward(row)
            } else {
                Err(SignInProblem::MissingReward(expected))
            }
        })
        .collect()
}

impl SignInTable {
    /// The events of `rows` that are switched on. Those switched off are checked like the others, so
    /// that switching one on never stops the server.
    ///
    /// # Errors
    /// [`ContentError::SignIn`].
    pub fn new(rows: SignInRows, items: &ItemTable) -> Result<Self, ContentError> {
        let wrong = |event, problem| ContentError::SignIn { event, problem };
        let mut lists: BTreeMap<i32, Vec<SignInRewardRow>> = BTreeMap::new();
        for row in rows.rewards {
            lists.entry(row.event).or_default().push(row);
        }
        let mut events: Vec<SignInEvent> = Vec::new();
        for row in rows.events {
            let list = lists.remove(&row.event).unwrap_or_default();
            let rewards = rewards(list).map_err(|problem| wrong(row.event, problem))?;
            let unusable_items = rewards
                .iter()
                .filter(|reward| !can_be_given(reward, items))
                .map(|reward| reward.item)
                .collect();
            let event = SignInEvent {
                id: row.event,
                name: row.name,
                event_hash: row.event_hash,
                starts_at_s: row.starts_at_s,
                completes_at_s: row.completes_at_s,
                rewards,
                unusable_items,
            };
            if let (Some(start), Some(end)) = (event.starts_at_s, event.completes_at_s)
                && end <= start
            {
                return Err(wrong(event.id, SignInProblem::EndsBeforeStart));
            }
            if !row.is_enabled {
                continue;
            }
            if let Some(other) = events.iter().find(|other| other.overlaps(&event)) {
                return Err(wrong(event.id, SignInProblem::Overlap(other.id)));
            }
            events.push(event);
        }
        match lists.into_keys().next() {
            Some(event) => Err(wrong(event, SignInProblem::UnknownEvent)),
            None => Ok(Self { events }),
        }
    }

    /// The event that runs at `now_s` (Unix seconds), if any; never two ([`SignInProblem::Overlap`]).
    pub fn running(&self, now_s: i64) -> Option<&SignInEvent> {
        self.events.iter().find(|event| event.runs_at(now_s))
    }

    /// The events that are switched on, those with an unusable item included.
    pub fn events(&self) -> &[SignInEvent] {
        &self.events
    }
}
