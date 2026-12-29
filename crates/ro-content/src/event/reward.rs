//! What an event pays. Two lists exist (K69): `content.event_completion_reward` holds the rewards of
//! rooms and of every event that is not paid by the calendar, `content.event_calendar_reward` the
//! gifts of the client's calendar, with the operator's rank range and chance beside them (K67). Which
//! of them pays an event is decided by the reward task, not here.
//!
//! A line may name a pseudo item (gold, experience, action points; [`crate::ItemDef::is_pseudo`]):
//! its count is then the amount, and nothing goes into a bag.

use std::collections::BTreeMap;

use ro_protocol::enums::ItemFlag;
use ro_util::{EventId, ItemId};

use super::schedule::EventSchedule;
use super::{EventProblem, above_zero, event_error};
use crate::{ContentError, ItemTable, ValueStatus};

const COMPLETION: &str = "event_completion_reward";
const CALENDAR: &str = "event_calendar_reward";
/// `chance_basis_points` of a reward that always comes.
pub const CERTAIN_BASIS_POINTS: u16 = 10_000;

/// `content.event_completion_reward` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardRow {
    /// The event.
    pub event: EventId,
    /// The number within the event.
    pub reward_number: i16,
    /// `win`, `lose`, `draw`, or `any` for placement and pool rows.
    pub result: String,
    /// The gift group of a result row.
    pub gift_group: Option<i16>,
    /// The difficulty of a result row.
    pub difficulty: Option<i16>,
    /// The lowest gear score of a result row.
    pub minimum_gear_score: Option<i32>,
    /// The highest gear score of a result row.
    pub maximum_gear_score: Option<i32>,
    /// The best place of a placement row.
    pub minimum_rank: Option<i16>,
    /// The worst place of a placement row.
    pub maximum_rank: Option<i16>,
    /// The item.
    pub item: ItemId,
    /// Pieces, or the amount of a pseudo item.
    pub amount: i32,
    /// `duration` of the created item.
    pub duration: i32,
    /// `remaining_rental_time` of the created item.
    pub remaining_rental_time: i32,
    /// `expiration_time` of the created item.
    pub expiration_time: i32,
    /// `ItemFlag` of the created item.
    pub flag: i16,
    /// The rate of a pool row.
    pub drop_rate: Option<i32>,
    /// The status of the row.
    pub row_status: ValueStatus,
}

impl RewardRow {
    pub(super) fn name(&self) -> String {
        format!("event {} reward {}", self.event.0, self.reward_number)
    }
}

/// `content.event_calendar_reward` as stored, with its server setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarRewardRow {
    /// `content.event_calendar.event_key`.
    pub event_key: String,
    /// `RewardWinner.GiftInfo`, `RewardLose.GiftInfo` or `RewardDraw.GiftInfo`.
    pub reward_list: String,
    /// The place in the list, from 0.
    pub position: i32,
    /// The item.
    pub item: ItemId,
    /// The number the calendar shows with it.
    pub count: i32,
    /// `duration` of the created item.
    pub duration: i32,
    /// `expiration_time` of the created item.
    pub expiration_time: i32,
    /// `ItemFlag` of the created item.
    pub flag: i16,
    /// The best place the operator gives it to.
    pub minimum_rank: Option<i16>,
    /// The worst place the operator gives it to.
    pub maximum_rank: Option<i16>,
    /// The operator's chance, basis points.
    pub chance_basis_points: Option<i32>,
}

/// How a match ended for a side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchResult {
    /// Won.
    Win,
    /// Lost.
    Lose,
    /// Neither.
    Draw,
}

/// What a participant reached: the key of the rewards that are given, not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultKey {
    /// The result of the participant's side, with what the reward brackets ask.
    Match {
        /// Won, lost or drawn.
        result: MatchResult,
        /// The gift group (`TeamWarConfig::gift_group`); `None` = no group.
        gift_group: Option<u8>,
        /// The difficulty of the room.
        difficulty: Option<u8>,
        /// The gear score of the participant.
        gear_score: u32,
    },
    /// The place of the participant, 1 = first.
    Placement(u16),
}

/// An item of a reward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardLine {
    /// The number of the row within its event.
    pub number: i16,
    /// The item, or the pseudo item of an amount.
    pub item: ItemId,
    /// Pieces, or the amount of a pseudo item.
    pub amount: u32,
    /// `duration` of the created item, as the item tables use it.
    pub duration: i32,
    /// `remaining_rental_time` of the created item.
    pub remaining_rental_time: i32,
    /// 0 = never, below 10,000,000 = minutes after receipt, else Unix seconds.
    pub expiration_time: i32,
    /// The trade restriction of the created item.
    pub flag: ItemFlag,
    /// The status of the row.
    pub row_status: ValueStatus,
}

/// An item of the pool a finished room draws from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolLine {
    /// The item.
    pub line: RewardLine,
    /// `Droprate` as the client's room holds it. Whether it is a weight or a chance is not proven
    /// (G-P7-03).
    pub drop_rate: u32,
}

/// Which participants a result row is for.
#[derive(Debug, Clone, Copy)]
struct ResultRule {
    result: MatchResult,
    gift_group: Option<u8>,
    difficulty: Option<u8>,
    minimum_gear_score: Option<u32>,
    maximum_gear_score: Option<u32>,
}

impl ResultRule {
    fn matches(&self, key: &ResultKey) -> bool {
        let ResultKey::Match {
            result,
            gift_group,
            difficulty,
            gear_score,
        } = key
        else {
            return false;
        };
        // A bracket the row does not have holds for everybody.
        let open = |bracket: Option<u8>, value: &Option<u8>| bracket.is_none() || bracket == *value;
        // The lists of Inferno Temple carry a difficulty beside their level group, but nobody chooses one there: in a
        // room without a difficulty the group alone decides (docs/phase-7/research-event-reward-bracket.md).
        let is_by_group = difficulty.is_none() && self.gift_group.is_some();
        self.result == *result
            && open(self.gift_group, gift_group)
            && (is_by_group || open(self.difficulty, difficulty))
            && self.minimum_gear_score.is_none_or(|m| *gear_score >= m)
            && self.maximum_gear_score.is_none_or(|m| *gear_score <= m)
    }
}

#[derive(Debug, Default)]
struct EventRewards {
    results: Vec<(ResultRule, RewardLine)>,
    /// (best place, worst place, line).
    placements: Vec<(u16, u16, RewardLine)>,
    pool: Vec<PoolLine>,
}

/// `content.event_completion_reward`, by event.
#[derive(Debug, Default)]
pub struct RewardTable {
    events: BTreeMap<EventId, EventRewards>,
}

fn byte(column: &'static str, value: Option<i16>) -> Result<Option<u8>, EventProblem> {
    value
        .map(|v| {
            u8::try_from(v).map_err(|_| EventProblem::OutOfRange {
                column,
                value: i64::from(v),
            })
        })
        .transpose()
}

fn score(column: &'static str, value: Option<i32>) -> Result<Option<u32>, EventProblem> {
    value
        .map(|v| {
            u32::try_from(v).map_err(|_| EventProblem::OutOfRange {
                column,
                value: i64::from(v),
            })
        })
        .transpose()
}

fn item_flag(value: i16) -> Result<ItemFlag, EventProblem> {
    u8::try_from(value)
        .ok()
        .and_then(|byte| ItemFlag::try_from(byte).ok())
        .ok_or(EventProblem::OutOfRange {
            column: "flag",
            value: i64::from(value),
        })
}

/// A rank range, 1 = first; both ends or none.
fn ranks(minimum: Option<i16>, maximum: Option<i16>) -> Result<Option<(u16, u16)>, EventProblem> {
    let (Some(best), Some(worst)) = (minimum, maximum) else {
        return match minimum.or(maximum) {
            None => Ok(None),
            Some(half) => Err(EventProblem::OutOfRange {
                column: "minimum_rank",
                value: i64::from(half),
            }),
        };
    };
    match (u16::try_from(best), u16::try_from(worst)) {
        (Ok(first), Ok(last)) if first >= 1 && last >= first => Ok(Some((first, last))),
        _ => Err(EventProblem::OutOfRange {
            column: "maximum_rank",
            value: i64::from(worst),
        }),
    }
}

fn reward_line(row: &RewardRow, items: &ItemTable) -> Result<RewardLine, EventProblem> {
    if items.get(row.item).is_none() {
        return Err(EventProblem::UnknownItem(row.item.0));
    }
    Ok(RewardLine {
        number: row.reward_number,
        item: row.item,
        amount: above_zero("amount", row.amount)?,
        duration: row.duration,
        remaining_rental_time: row.remaining_rental_time,
        expiration_time: row.expiration_time,
        flag: item_flag(row.flag)?,
        row_status: row.row_status,
    })
}

impl EventRewards {
    fn add(&mut self, row: &RewardRow, items: &ItemTable) -> Result<(), EventProblem> {
        let line = reward_line(row, items)?;
        let result = match row.result.as_str() {
            "win" => Some(MatchResult::Win),
            "lose" => Some(MatchResult::Lose),
            "draw" => Some(MatchResult::Draw),
            "any" => None,
            _ => {
                return Err(EventProblem::UnknownText {
                    column: "result",
                    value: row.result.clone(),
                });
            }
        };
        let ranks = ranks(row.minimum_rank, row.maximum_rank)?;
        match (result, ranks, row.drop_rate) {
            (Some(result), None, None) => {
                let rule = ResultRule {
                    result,
                    gift_group: byte("gift_group", row.gift_group)?,
                    difficulty: byte("difficulty", row.difficulty)?,
                    minimum_gear_score: score("minimum_gear_score", row.minimum_gear_score)?,
                    maximum_gear_score: score("maximum_gear_score", row.maximum_gear_score)?,
                };
                self.results.push((rule, line));
            }
            (None, Some((best, worst)), None) => self.placements.push((best, worst, line)),
            (None, None, Some(rate)) => self.pool.push(PoolLine {
                line,
                drop_rate: above_zero("drop_rate", rate)?,
            }),
            // The database allows exactly one kind per row.
            _ => {
                return Err(EventProblem::UnknownText {
                    column: "result",
                    value: format!("{} with another kind of reward in one row", row.result),
                });
            }
        }
        Ok(())
    }
}

impl RewardTable {
    pub(super) fn new(rows: Vec<RewardRow>, items: &ItemTable) -> Result<Self, ContentError> {
        let mut events: BTreeMap<EventId, EventRewards> = BTreeMap::new();
        for row in &rows {
            events
                .entry(row.event)
                .or_default()
                .add(row, items)
                .map_err(|problem| event_error(COMPLETION, row.name(), problem))?;
        }
        Ok(Self { events })
    }

    /// Everything the event gives for `key`, in the order of the rows. The pool is not among it.
    pub fn for_result(&self, event: EventId, key: &ResultKey) -> Vec<RewardLine> {
        let Some(rewards) = self.events.get(&event) else {
            return Vec::new();
        };
        match key {
            ResultKey::Match { .. } => rewards
                .results
                .iter()
                .filter(|(rule, _)| rule.matches(key))
                .map(|(_, line)| *line)
                .collect(),
            ResultKey::Placement(place) => rewards
                .placements
                .iter()
                .filter(|(best, worst, _)| (best..=worst).contains(&place))
                .map(|(_, _, line)| *line)
                .collect(),
        }
    }

    /// The last place of the event that gets a prize; 0 = no place does.
    pub fn last_paid_place(&self, event: EventId) -> u16 {
        self.events.get(&event).map_or(0, |rewards| {
            let worst = rewards.placements.iter().map(|(_, worst, _)| *worst);
            worst.max().unwrap_or(0)
        })
    }

    /// What a finished room of the event draws from; empty = nothing is drawn.
    pub fn pool(&self, event: EventId) -> &[PoolLine] {
        self.events.get(&event).map_or(&[], |r| r.pool.as_slice())
    }

    /// Whether the event has any row here.
    pub fn pays(&self, event: EventId) -> bool {
        self.events.contains_key(&event)
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.events
            .values()
            .map(|r| r.results.len() + r.placements.len() + r.pool.len())
            .sum()
    }

    /// `true` without a row.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// A list of a calendar row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CalendarList {
    /// `RewardWinner`.
    Winner,
    /// `RewardLose`.
    Loser,
    /// `RewardDraw`.
    Draw,
}

impl CalendarList {
    /// Every list of a calendar row.
    pub const ALL: [Self; 3] = [Self::Winner, Self::Loser, Self::Draw];

    fn parse(text: &str) -> Option<Self> {
        match text {
            "RewardWinner.GiftInfo" => Some(Self::Winner),
            "RewardLose.GiftInfo" => Some(Self::Loser),
            "RewardDraw.GiftInfo" => Some(Self::Draw),
            _ => None,
        }
    }
}

/// A gift of the client's calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarReward {
    /// The item.
    pub item: ItemId,
    /// The number the calendar shows with it. **For Deathmatch it is the place, not a number of
    /// pieces**: the ten rows count 1 to 10 in order (`docs/data/event-configuration.md`), so this
    /// list must not pay a Deathmatch as it stands.
    pub count: u32,
    /// `duration` of the created item.
    pub duration: i32,
    /// `expiration_time` of the created item.
    pub expiration_time: i32,
    /// The trade restriction of the created item.
    pub flag: ItemFlag,
    /// The places that receive it, best and worst; `None` = everybody of the list.
    pub ranks: Option<(u16, u16)>,
    /// The chance; [`CERTAIN_BASIS_POINTS`] = always.
    pub chance_basis_points: u16,
}

type CalendarLists = BTreeMap<CalendarList, Vec<CalendarReward>>;

/// `content.event_calendar_reward` with the operator's settings, by event.
#[derive(Debug, Default)]
pub struct CalendarRewardTable {
    events: BTreeMap<EventId, CalendarLists>,
    rows: usize,
}

fn calendar_reward(
    row: &CalendarRewardRow,
    items: &ItemTable,
) -> Result<(CalendarList, CalendarReward), EventProblem> {
    let list = CalendarList::parse(&row.reward_list).ok_or_else(|| EventProblem::UnknownText {
        column: "reward_list",
        value: row.reward_list.clone(),
    })?;
    if items.get(row.item).is_none() {
        return Err(EventProblem::UnknownItem(row.item.0));
    }
    let chance_basis_points = match row.chance_basis_points {
        None => CERTAIN_BASIS_POINTS,
        Some(chance) => u16::try_from(chance)
            .ok()
            .filter(|c| (1..=CERTAIN_BASIS_POINTS).contains(c))
            .ok_or(EventProblem::OutOfRange {
                column: "chance_basis_points",
                value: i64::from(chance),
            })?,
    };
    let reward = CalendarReward {
        item: row.item,
        count: above_zero("item_count", row.count)?,
        duration: row.duration,
        expiration_time: row.expiration_time,
        flag: item_flag(row.flag)?,
        ranks: ranks(row.minimum_rank, row.maximum_rank)?,
        chance_basis_points,
    };
    Ok((list, reward))
}

impl CalendarRewardTable {
    /// The rows of one calendar row stay in the order of their position. An event with several
    /// calendar rows must promise the same in each of them, else the event could not say what it pays.
    pub(super) fn new(
        mut rows: Vec<CalendarRewardRow>,
        schedules: &[EventSchedule],
        items: &ItemTable,
    ) -> Result<Self, ContentError> {
        rows.sort_by_key(|row| row.position);
        let mut by_key: BTreeMap<&str, CalendarLists> = BTreeMap::new();
        for row in &rows {
            let name = || format!("{} {} {}", row.event_key, row.reward_list, row.position);
            let (list, reward) = calendar_reward(row, items)
                .map_err(|problem| event_error(CALENDAR, name(), problem))?;
            by_key
                .entry(row.event_key.as_str())
                .or_default()
                .entry(list)
                .or_default()
                .push(reward);
        }
        let mut first_keys: BTreeMap<EventId, &str> = BTreeMap::new();
        for schedule in schedules {
            let Some(key) = schedule.calendar_event_key.as_deref() else {
                continue;
            };
            let first = *first_keys.entry(schedule.event).or_insert(key);
            if by_key.get(first) != by_key.get(key) {
                return Err(event_error(
                    CALENDAR,
                    format!("event {}", schedule.event.0),
                    EventProblem::CalendarRewardsDiffer {
                        first: first.to_owned(),
                        second: key.to_owned(),
                    },
                ));
            }
        }
        let events = first_keys
            .into_iter()
            .filter_map(|(event, key)| Some((event, by_key.get(key)?.clone())))
            .collect();
        Ok(Self {
            events,
            rows: rows.len(),
        })
    }

    /// The gifts of `list` of the event's calendar rows, in their order.
    pub fn for_event(&self, event: EventId, list: CalendarList) -> &[CalendarReward] {
        self.events
            .get(&event)
            .and_then(|lists| lists.get(&list))
            .map_or(&[], Vec::as_slice)
    }

    /// Number of stored rows; the rows of an event with several starts count for each start.
    pub fn len(&self) -> usize {
        self.rows
    }

    /// `true` without a row.
    pub fn is_empty(&self) -> bool {
        self.rows == 0
    }
}
