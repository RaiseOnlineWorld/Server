//! The bingo of the New Year (Phase 7 Task 29, K309 (1); `content.bingo_event`, `content.bingo_reward`,
//! `content.bingo_number_source`; RE B1 to B7 in `docs/phase-9/re-p9-bingo-task29.md`).
//!
//! The tables are operator data: every row is checked here and the server does not start with a wrong one
//! ([`BingoProblem`]). A bingo whose chip could not be held or whose reward could not be given does not run: the
//! boot logs it and starts, as for a sign-in list ([`crate::sign_in`]).

use ro_util::{EventId, Gold, ItemId};

use crate::{ContentError, ItemTable};

/// Rows of a card (official).
pub const CARD_ROWS: i16 = 3;

/// What is wrong with a bingo event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BingoProblem {
    /// A reward names an event without a row.
    #[error("the event has no row in content.bingo_event")]
    UnknownEvent,
    /// A number outside its range.
    #[error("{column} {value} is out of range")]
    OutOfRange {
        /// The column.
        column: &'static str,
        /// The stored number.
        value: i64,
    },
    /// The event ends before it starts.
    #[error("the event ends before it starts")]
    EndsBeforeStart,
}

/// `content.bingo_event` as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct BingoEventRow {
    /// `bingo_event_id`.
    pub id: i32,
    /// `event_id`: the event while which the bingo runs; `None` = it does not wait for one.
    pub event: Option<EventId>,
    /// `starts_at`, Unix seconds.
    pub starts_at_s: Option<i64>,
    /// `ends_at`, Unix seconds.
    pub ends_at_s: Option<i64>,
    /// `number_max`: the highest number of a card.
    pub number_max: i16,
    /// `draw_ticket_price`, gold.
    pub draw_ticket_price: i64,
    /// `chip_item_id`: the chip that registers on this card.
    pub chip: ItemId,
    /// `background_r`, `background_g`, `background_b` (RE B1).
    pub background: [f32; 3],
    /// `is_enabled`.
    pub is_enabled: bool,
}

/// `content.bingo_reward` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BingoRewardRow {
    /// `bingo_event_id`.
    pub event: i32,
    /// `row_number`: 1 to 3, the row that gives it (RE B4); 0 = what a draw ticket gives.
    pub row: i16,
    /// `line_number`.
    pub line: i16,
    /// `item_id`.
    pub item: ItemId,
    /// `item_count`.
    pub count: i32,
    /// `duration`.
    pub duration: i32,
    /// `flag`.
    pub flag: i16,
    /// `drop_rate`, as the client shows it.
    pub drop_rate: i32,
}

/// The rows of the tables; [`BingoTable::new`] checks them.
#[derive(Debug, Clone, Default)]
pub struct BingoRows {
    /// `content.bingo_event`.
    pub events: Vec<BingoEventRow>,
    /// `content.bingo_reward`.
    pub rewards: Vec<BingoRewardRow>,
}

/// A reward of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BingoReward {
    /// The item.
    pub item: ItemId,
    /// Its pieces.
    pub count: u32,
    /// `Duration` of the created item.
    pub duration: i32,
    /// `ItemFlag` as stored.
    pub flag: u8,
    /// `Droprate` as the client shows it.
    pub drop_rate: i32,
}

/// A bingo event that is switched on.
#[derive(Debug, Clone, PartialEq)]
pub struct BingoEvent {
    /// `bingo_event_id`: an account's card is kept under it.
    pub id: i32,
    /// The event while which it runs.
    pub event: Option<EventId>,
    /// The highest number of a card.
    pub number_max: i16,
    /// The price of a draw ticket.
    pub draw_ticket_price: Gold,
    /// The chip that registers on this card (`docs/phase-9/re-p9-bingo-coupon-register.md` Q3: the client's
    /// `IsActiveYearBingoCoupon` tests one exact item id; the chips of older years do not register).
    pub chip: ItemId,
    /// The colour of the card.
    pub background: [f32; 3],
    starts_at_s: Option<i64>,
    ends_at_s: Option<i64>,
    /// The rewards of rows 1 to 3, index 0 = row 1.
    rewards: Vec<Vec<BingoReward>>,
    unusable_items: Vec<ItemId>,
}

impl BingoEvent {
    /// The rewards of row `row` (1 to 3).
    pub fn rewards_of(&self, row: i16) -> &[BingoReward] {
        usize::try_from(row)
            .ok()
            .and_then(|row| row.checked_sub(1))
            .and_then(|index| self.rewards.get(index))
            .map_or(&[], Vec::as_slice)
    }

    /// The rewards of the card, one list per row.
    pub fn all_rewards(&self) -> impl Iterator<Item = &BingoReward> {
        self.rewards.iter().flatten()
    }

    /// The items that cannot be given; with any, the bingo does not run.
    pub fn unusable_items(&self) -> &[ItemId] {
        &self.unusable_items
    }

    /// Whether it runs at `now_s`, when `is_running` says which events run.
    pub fn runs_at(&self, now_s: i64, is_running: impl Fn(EventId) -> bool) -> bool {
        self.unusable_items.is_empty()
            && self.starts_at_s.is_none_or(|start| start <= now_s)
            && self.ends_at_s.is_none_or(|end| now_s < end)
            && self.event.is_none_or(is_running)
    }
}

/// The bingo events that are switched on.
#[derive(Debug, Default)]
pub struct BingoTable {
    events: Vec<BingoEvent>,
}

impl BingoTable {
    /// Checks `rows` against `items`.
    ///
    /// # Errors
    /// [`ContentError::Bingo`], the first wrong row.
    pub fn new(rows: BingoRows, items: &ItemTable) -> Result<Self, ContentError> {
        let wrong = |event: i32, problem| ContentError::Bingo { event, problem };
        if let Some(row) = rows
            .rewards
            .iter()
            .find(|reward| !rows.events.iter().any(|event| event.id == reward.event))
        {
            return Err(wrong(row.event, BingoProblem::UnknownEvent));
        }
        let mut events = Vec::new();
        for row in rows.events {
            if let (Some(start), Some(end)) = (row.starts_at_s, row.ends_at_s)
                && end <= start
            {
                return Err(wrong(row.id, BingoProblem::EndsBeforeStart));
            }
            if !(1..=90).contains(&row.number_max) {
                return Err(wrong(
                    row.id,
                    BingoProblem::OutOfRange {
                        column: "number_max",
                        value: i64::from(row.number_max),
                    },
                ));
            }
            if row.draw_ticket_price <= 0 {
                return Err(wrong(
                    row.id,
                    BingoProblem::OutOfRange {
                        column: "draw_ticket_price",
                        value: row.draw_ticket_price,
                    },
                ));
            }
            let mut rewards = vec![Vec::new(); usize::try_from(CARD_ROWS).unwrap_or(0)];
            let mut unusable_items = Vec::new();
            if !items.is_reachable(row.chip) {
                unusable_items.push(row.chip);
            }
            let mut own: Vec<&BingoRewardRow> =
                rows.rewards.iter().filter(|r| r.event == row.id).collect();
            own.sort_by_key(|r| (r.row, r.line));
            for reward in own {
                let out_of_range =
                    |column, value: i64| wrong(row.id, BingoProblem::OutOfRange { column, value });
                let count = u32::try_from(reward.count)
                    .ok()
                    .filter(|count| *count > 0)
                    .ok_or_else(|| out_of_range("item_count", i64::from(reward.count)))?;
                let flag = u8::try_from(reward.flag)
                    .map_err(|_| out_of_range("flag", i64::from(reward.flag)))?;
                let given = BingoReward {
                    item: reward.item,
                    count,
                    duration: reward.duration,
                    flag,
                    drop_rate: reward.drop_rate,
                };
                let is_usable = items.is_reachable(reward.item)
                    && items.get(reward.item).is_some_and(|def| !def.is_pseudo());
                if !is_usable {
                    unusable_items.push(reward.item);
                }
                // Row 0 (a draw ticket's gift) is not given yet: buying a ticket only counts it (RE B2).
                let Some(list) = usize::try_from(reward.row)
                    .ok()
                    .and_then(|row| row.checked_sub(1))
                    .and_then(|index| rewards.get_mut(index))
                else {
                    if reward.row == 0 {
                        continue;
                    }
                    return Err(out_of_range("row_number", i64::from(reward.row)));
                };
                list.push(given);
            }
            if row.is_enabled {
                events.push(BingoEvent {
                    id: row.id,
                    event: row.event,
                    number_max: row.number_max,
                    draw_ticket_price: Gold(row.draw_ticket_price),
                    chip: row.chip,
                    background: row.background,
                    starts_at_s: row.starts_at_s,
                    ends_at_s: row.ends_at_s,
                    rewards,
                    unusable_items,
                });
            }
        }
        Ok(Self { events })
    }

    /// The bingo that runs at `now_s`; the first by number when several do.
    pub fn running(&self, now_s: i64, is_running: impl Fn(EventId) -> bool) -> Option<&BingoEvent> {
        self.events
            .iter()
            .find(|event| event.runs_at(now_s, &is_running))
    }

    /// Every bingo event that is switched on.
    pub fn events(&self) -> &[BingoEvent] {
        &self.events
    }
}
