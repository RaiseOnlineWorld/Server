//! The rewards of a placed event room as `event_completion_reward` rows (`event_completion_reward.md`,
//! K69, K64). Pure.
//!
//! Numbering: 1, 2, … within the event, in this order (Rise array order kept within each list):
//! result rows (`WinGift`, `LostGift`, `BeraberGift`; then `*_Group1..3`, which carry `gift_group` and,
//! where the room has `GiftsData.LevelBasedGift`, the difficulty of that bracket; then the
//! `GearScoreBasedGift` brackets), placement rows (`WinGift` of the rooms that rank individuals: place
//! i + 1 for element i), pool rows (`MatchCompleteGiftsArray`). Rows of lists the level sets are
//! verified; rows of lists that come from a class default are guessed (decision 4: may be a placeholder).

use std::collections::BTreeSet;

use super::rooms::{EventRoom, GROUPS, Gift, GiftList, RESULT_LISTS};
use super::rows::{EventReward, Provenance, RowStatus};
use super::seed::Context;

/// K88/K89/K90: the former item numbers of the class-default runes of EventRoom_Dungeon (named beside
/// them in the level export: 100 Rare Rune, 200 Epic Rune, 300 Basic Rune). Read through the icon:
/// Rise keeps the convention icon = item number / [`ICON_DIVISOR`], and the item that carries that
/// icon (`content.item.icon_id`, Rise IconID) is the reward. When several items carry the icon, only
/// those of the kind the other numbers of this family resolve to uniquely remain (the rune kind); exactly
/// one must remain. Only these numbers; any other unknown item is a seed error.
const ICON_ITEM_IDS: [i32; 3] = [701_100_100, 701_100_200, 701_100_300];
/// icon = item number / 10 (K89, K90).
const ICON_DIVISOR: i32 = 10;

/// The rows of one event and what was not written.
#[derive(Debug, Default)]
pub struct RewardOutcome {
    pub rows: Vec<EventReward>,
    /// Rows that are not written: a difference (exit 1).
    pub errors: Vec<String>,
}
/// `result` of the three lists of [`RESULT_LISTS`] and of each GiftsData bracket.
const RESULTS: [&str; 3] = ["win", "lose", "draw"];
/// Placement and pool rows are not keyed by result.
const ANY: &str = "any";
/// Rooms whose `WinGift` holds one element per place (EventRoom_DM: GetLeaderBoardArray;
/// EventRoom_Mount: PlayerRaceFinished(PlayerId, GiftIndex)).
const PLACEMENT_CLASSES: [&str; 2] = ["EventRoom_DM_C", "EventRoom_Mount_C"];
const PLACEMENT_LIST: &str = "WinGift";
const POOL_LIST: &str = "MatchCompleteGiftsArray";

/// What a row is, besides its item.
#[derive(Default)]
struct Kind {
    result: &'static str,
    gift_group: Option<i16>,
    difficulty: Option<i16>,
    minimum_gear_score: Option<i32>,
    maximum_gear_score: Option<i32>,
    rank: Option<i16>,
}

struct Builder<'c> {
    event_id: i32,
    /// The elements numbered so far (skipped ones keep their number).
    numbered: usize,
    at: String,
    context: &'c Context,
    outcome: RewardOutcome,
}

impl Builder<'_> {
    /// The items that carry the icon of a K88 number.
    fn carriers(&self, number: i32) -> (i32, Vec<i32>) {
        let icon = number / ICON_DIVISOR;
        let items = self
            .context
            .item_icons
            .get(&icon)
            .map(|items| items.iter().copied().collect())
            .unwrap_or_default();
        (icon, items)
    }

    /// The one item a K88 number stands for, with the evidence for `row_basis`; `None` when no single
    /// item remains.
    fn icon_item(&self, number: i32, display_name: Option<&str>) -> Option<(i32, String)> {
        let (icon, carriers) = self.carriers(number);
        let named = display_name.map_or_else(String::new, |n| {
            format!("; the level export names it \"{n}\" beside the number")
        });
        if let [item] = carriers.as_slice() {
            return Some((
                *item,
                format!(
                    "K88/K90: {number} is no item; icon = number / {ICON_DIVISOR} = {icon} (content.item.icon_id), which exactly one item carries: {item}{named}"
                ),
            ));
        }
        // the kind of the items the other numbers of the family resolve to uniquely
        let mut family = Vec::new();
        let mut kinds = BTreeSet::new();
        for other in ICON_ITEM_IDS.iter().filter(|n| **n != number) {
            let (_, items) = self.carriers(*other);
            if let [item] = items.as_slice() {
                family.push(*item);
                kinds.insert(self.context.item_kinds.get(item).copied());
            }
        }
        let kinds: Vec<Option<i32>> = kinds.into_iter().collect();
        let [Some(kind)] = kinds.as_slice() else {
            return None;
        };
        let kind = *kind;
        let same_kind: Vec<i32> = carriers
            .iter()
            .copied()
            .filter(|i| self.context.item_kinds.get(i) == Some(&kind))
            .collect();
        let [item] = same_kind.as_slice() else {
            return None;
        };
        let family: Vec<String> = family.iter().map(ToString::to_string).collect();
        Some((
            *item,
            format!(
                "K90: {number} is no item; icon = number / {ICON_DIVISOR} = {icon} (content.item.icon_id) is carried by {} items; only {item} has kind {kind}, the kind of the items the other numbers of the family resolve to ({}){named}",
                carriers.len(),
                family.join(", ")
            ),
        ))
    }

    /// The item a reward row names, with the K88 icon mapping if one was applied; `None` when the row
    /// is not written (listed as an error).
    fn item(
        &mut self,
        item_id: i32,
        display_name: Option<&str>,
        number: i16,
        source: &str,
    ) -> Option<(i32, Option<String>)> {
        if self.context.known_items.contains(&item_id) {
            return Some((item_id, None));
        }
        let what = format!("event {} reward {number} ({source})", self.event_id);
        if ICON_ITEM_IDS.contains(&item_id)
            && let Some((item, evidence)) = self.icon_item(item_id, display_name)
        {
            return Some((item, Some(evidence)));
        }
        self.outcome.errors.push(format!(
            "{what}: item {item_id} is not in content.item; not seeded"
        ));
        None
    }

    fn push(&mut self, kind: Kind, gift: &Gift, placed: bool, source: &str) {
        self.numbered = self.numbered.saturating_add(1);
        let number = self.numbered;
        let Ok(reward_number) = i16::try_from(number) else {
            self.outcome.errors.push(format!(
                "event {}: more rewards than smallint numbers",
                self.event_id
            ));
            return;
        };
        let Some((item_id, mapping)) = self.item(
            gift.item_id,
            gift.display_name.as_deref(),
            reward_number,
            source,
        ) else {
            return;
        };
        if gift.amount < 1 || gift.drop_rate.is_some_and(|r| r < 0) {
            self.outcome.errors.push(format!(
                "event {} reward {reward_number} ({source}): amount {} or drop rate below the table's minimum; not seeded",
                self.event_id, gift.amount
            ));
            return;
        }
        let provenance = if let Some(mapping) = mapping {
            Provenance::new(
                RowStatus::Guessed,
                format!("{} {source}; {mapping}", self.at),
            )
        } else if placed {
            Provenance::new(
                RowStatus::Verified,
                format!("{} {source}, as placed in the level", self.at),
            )
        } else {
            Provenance::new(
                RowStatus::Guessed,
                format!(
                    "{} {source} from the class default (the level sets no list); may be a placeholder (event_completion_reward.md decision 4)",
                    self.at
                ),
            )
        };
        self.outcome.rows.push(EventReward {
            event_id: self.event_id,
            reward_number,
            result: kind.result.to_owned(),
            gift_group: kind.gift_group,
            difficulty: kind.difficulty,
            minimum_gear_score: kind.minimum_gear_score,
            maximum_gear_score: kind.maximum_gear_score,
            minimum_rank: kind.rank,
            maximum_rank: kind.rank,
            item_id,
            amount: gift.amount,
            duration: gift.duration,
            remaining_rental_time: gift.remaining_rental_time,
            expiration_time: gift.expiration_time,
            flag: gift.flag,
            drop_rate: gift.drop_rate,
            rune_details: gift.rune_details.clone(),
            is_enabled: true,
            provenance,
        });
    }
}

/// The reward rows of event `event_id` from its room in `level` (if any), and the rows that are skipped.
pub fn rewards(
    event_id: i32,
    room: Option<(&str, &EventRoom)>,
    context: &Context,
) -> RewardOutcome {
    let mut b = Builder {
        numbered: 0,
        event_id,
        at: room.map_or_else(String::new, |(level, r)| {
            format!("{level}:{} ({})", r.name, r.class)
        }),
        context,
        outcome: RewardOutcome::default(),
    };
    if let Some((_, room)) = room {
        room_rewards(&mut b, room);
    }
    b.outcome
}

/// The rows of the room's reward lists.
fn room_rewards(b: &mut Builder<'_>, room: &EventRoom) {
    let event_id = b.event_id;
    let placement = PLACEMENT_CLASSES.contains(&room.class.as_str());
    for (key, result) in RESULT_LISTS.iter().zip(RESULTS) {
        if placement && *key == PLACEMENT_LIST {
            continue;
        }
        if let Some(list) = room.lists.get(*key) {
            each(b, list, key, |_| Kind {
                result,
                ..Kind::default()
            });
        }
    }
    for group in GROUPS {
        let bracket = usize::try_from(group.saturating_sub(1))
            .ok()
            .and_then(|i| room.level_gifts.get(i));
        if !room.level_gifts.is_empty() && bracket.is_none() {
            b.outcome.errors.push(format!(
                "event {event_id}: GiftsData has no difficulty bracket for group {group}"
            ));
            continue;
        }
        for (index, (key, result)) in RESULT_LISTS.iter().zip(RESULTS).enumerate() {
            let name = format!("{key}_Group{group}");
            let Some(list) = room.lists.get(&name) else {
                continue;
            };
            if let Some(bracket) = bracket
                && bracket.lists.get(index) != Some(&list.gifts)
            {
                b.outcome.errors.push(format!(
                    "event {event_id}: {name} differs from GiftsData.LevelBasedGift bracket {group}; one row cannot carry both (decision 3), not seeded"
                ));
                continue;
            }
            let difficulty = bracket.map(|l| l.difficulty);
            each(b, list, &name, |_| Kind {
                result,
                gift_group: Some(group),
                difficulty,
                ..Kind::default()
            });
        }
    }
    for (number, bracket) in room.gear_gifts.iter().enumerate() {
        for ((list, result), key) in
            bracket
                .lists
                .iter()
                .zip(RESULTS)
                .zip(["WinGift", "LossGift", "BeraberGift"])
        {
            let list = GiftList {
                gifts: list.clone(),
                placed: room.gifts_data_placed,
            };
            let name = format!("GiftsData.GearScoreBasedGift[{number}].{key}");
            each(b, &list, &name, |_| Kind {
                result,
                minimum_gear_score: bracket.minimum,
                maximum_gear_score: bracket.maximum,
                ..Kind::default()
            });
        }
    }
    if placement && let Some(list) = room.lists.get(PLACEMENT_LIST) {
        if i16::try_from(list.gifts.len()).is_ok() {
            each(b, list, PLACEMENT_LIST, |index| Kind {
                result: ANY,
                rank: i16::try_from(index.saturating_add(1)).ok(),
                ..Kind::default()
            });
        } else {
            b.outcome.errors.push(format!(
                "event {event_id}: {} places exceed smallint; the placement rows are not seeded",
                list.gifts.len()
            ));
        }
    }
    if let Some(pool) = &room.pool {
        each(b, pool, POOL_LIST, |_| Kind {
            result: ANY,
            ..Kind::default()
        });
    }
}

/// One row per element of `list`; `kind` gets the element's index.
fn each(b: &mut Builder<'_>, list: &GiftList, name: &str, kind: impl Fn(usize) -> Kind) {
    for (index, gift) in list.gifts.iter().enumerate() {
        b.push(kind(index), gift, list.placed, &format!("{name}[{index}]"));
    }
}
