//! Reading the placed event rooms (`EventRoom*_C`) of a level line: running time, winning score and
//! every reward list (`event_completion_reward.md` 1a). Every member of a room is read or dropped with
//! a reason (`dropped.rs`); a member a client patch adds stops the seed.

use std::collections::BTreeMap;

use serde_json::{Map, Number, Value};

use super::dropped::ROOM_DROPS;
use super::export::DroppedMember;
use super::props::Props;
use crate::error::ImportError;
use crate::extract::{EnumCatalog, Node};
use crate::value::Scalar;

/// The prefix and suffix of an event room's class.
const ROOM_PREFIX: &str = "EventRoom";
const CLASS_SUFFIX: &str = "_C";
/// The value of every layer that is the level itself in the export's `origins`.
const INSTANCE_ORIGIN: &str = "instance";
/// The reward lists keyed by result, with or without a group (`EGiftGroupTypes`).
pub const RESULT_LISTS: [&str; 3] = ["WinGift", "LostGift", "BeraberGift"];
pub const GROUPS: [i16; 3] = [1, 2, 3];
const DIFFICULTY_ENUM: &str = "EDungeonDifficulty";
const RANGE_INCLUSIVE: &str = "ERangeBoundTypes::Inclusive";
const RANGE_OPEN: &str = "ERangeBoundTypes::Open";
/// The members that hold the running time of a room, minutes.
const END_TIME_MEMBERS: [&str; 2] = ["EventEndTime", "EventEndTime(DK)"];

/// `true` for the class of an event room actor.
pub fn is_room_class(class: &str) -> bool {
    class.starts_with(ROOM_PREFIX) && class.ends_with(CLASS_SUFFIX)
}

/// One item of a reward list (EventGift, or ExchangeRewardItemInfo in the pool).
#[derive(Debug, Clone, PartialEq)]
pub struct Gift {
    pub item_id: i32,
    pub amount: i32,
    pub duration: i32,
    /// 0 for EventGift (no such member).
    pub remaining_rental_time: i32,
    pub expiration_time: i32,
    pub flag: i16,
    /// Pool items only.
    pub drop_rate: Option<i32>,
    /// Pool items only: ItemRuinSlot, verbatim.
    pub rune_details: Option<Value>,
    /// `ItemName` of an EventGift: a display copy of the item name, not stored; only the evidence of a
    /// K90 icon reading names it.
    pub display_name: Option<String>,
}

/// A reward list and whether the level sets it (else it comes from a class default).
#[derive(Debug, Clone, PartialEq)]
pub struct GiftList {
    pub gifts: Vec<Gift>,
    pub placed: bool,
}

/// One bracket of `GiftsData.LevelBasedGift`.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelGifts {
    pub difficulty: i16,
    /// Win, lose, draw.
    pub lists: [Vec<Gift>; 3],
}

/// One bracket of `GiftsData.GearScoreBasedGift`; bounds inclusive, `None` = open.
#[derive(Debug, Clone, PartialEq)]
pub struct GearGifts {
    pub minimum: Option<i32>,
    pub maximum: Option<i32>,
    /// Win, lose, draw.
    pub lists: [Vec<Gift>; 3],
}

/// A placed event room.
#[derive(Debug, Clone, PartialEq)]
pub struct EventRoom {
    pub class: String,
    pub name: String,
    /// `EventEndTime` or `EventEndTime(DK)`, minutes; `None` when the class has neither.
    pub end_time_minutes: Option<i32>,
    /// The member it was read from and whether the level sets it (else a class default).
    pub end_time_source: Option<(&'static str, bool)>,
    pub winning_score: i32,
    /// The lists of [`RESULT_LISTS`] and their `_Group<n>` forms the class has, by member name.
    pub lists: BTreeMap<String, GiftList>,
    pub level_gifts: Vec<LevelGifts>,
    pub gear_gifts: Vec<GearGifts>,
    /// `GiftsData` is set on the level.
    pub gifts_data_placed: bool,
    /// `MatchCompleteGiftsArray`, if the class has it.
    pub pool: Option<GiftList>,
    /// `MatchCompleteGiftRewardCount`.
    pub pool_draws: Option<i32>,
    pub dropped: Vec<DroppedMember>,
}

/// Reads one room actor.
pub fn read_room(
    export: &Node,
    class: String,
    name: String,
    at: &str,
) -> Result<EventRoom, ImportError> {
    let props = Props::new(export.field("properties")?, at);
    let origins = export.get("origins")?;
    let placed = |key: &str| -> Result<bool, ImportError> {
        let Some(layers) = origins.map(|o| o.get(key)).transpose()?.flatten() else {
            return Ok(false);
        };
        let mut all = true;
        for layer in layers.items()? {
            all &= matches!(layer.scalar()?, Scalar::Text(t) if t == INSTANCE_ORIGIN);
        }
        Ok(all)
    };
    let mut lists = BTreeMap::new();
    let mut keys: Vec<String> = RESULT_LISTS.iter().map(|k| (*k).to_owned()).collect();
    for group in GROUPS {
        keys.extend(RESULT_LISTS.iter().map(|k| format!("{k}_Group{group}")));
    }
    for key in keys {
        if let Some(node) = props.optional(&key)? {
            lists.insert(
                key.clone(),
                GiftList {
                    gifts: gift_list(node, at)?,
                    placed: placed(&key)?,
                },
            );
        }
    }
    let (level_gifts, gear_gifts) = match props.optional("GiftsData")? {
        Some(data) => gifts_data(data, at)?,
        None => (Vec::new(), Vec::new()),
    };
    let pool = match props.optional("MatchCompleteGiftsArray")? {
        Some(node) => Some(GiftList {
            gifts: node
                .items()?
                .iter()
                .map(|item| pool_gift(item, at))
                .collect::<Result<_, _>>()?,
            placed: placed("MatchCompleteGiftsArray")?,
        }),
        None => None,
    };
    let pool_draws = match props.optional("MatchCompleteGiftRewardCount")? {
        Some(node) => Some(Props::scalar_i32(node, at)?),
        None => None,
    };
    // EventRoom_Mount calls the running time `EventEndTime(DK)` (Turkish dakika = minutes; K88)
    let mut end_time_minutes = None;
    let mut end_time_source = None;
    for key in END_TIME_MEMBERS {
        if let Some(node) = props.optional(key)? {
            if end_time_minutes.is_some() {
                return Err(node.error(format!("{at}: two running-time members")));
            }
            end_time_minutes = Some(Props::scalar_i32(node, at)?);
            end_time_source = Some((key, placed(key)?));
        }
    }
    let room = EventRoom {
        gifts_data_placed: placed("GiftsData")?,
        winning_score: props.i32("WinningScore")?,
        dropped: Vec::new(),
        class,
        name,
        end_time_minutes,
        end_time_source,
        lists,
        level_gifts,
        gear_gifts,
        pool,
        pool_draws,
    };
    let dropped = props.finish(ROOM_DROPS)?;
    Ok(EventRoom {
        dropped: dropped
            .into_iter()
            .map(|(member, reason)| DroppedMember {
                owner: room.class.clone(),
                member,
                reason,
            })
            .collect(),
        ..room
    })
}

/// The members of a reward struct: every member must be one of `known` or `ignored` (display copies
/// such as `ItemName`).
struct Members<'n> {
    node: &'n Node,
    found: BTreeMap<String, &'n Node>,
}

impl<'n> Members<'n> {
    fn read(
        node: &'n Node,
        known: &[&str],
        ignored: &[&str],
        at: &str,
    ) -> Result<Self, ImportError> {
        let mut found = BTreeMap::new();
        for (key, value) in node.entries()? {
            if known.contains(&key.as_str()) {
                found.insert(key.clone(), value);
            } else if !ignored.contains(&key.as_str()) {
                return Err(value.error(format!("{at}: unknown reward member `{key}`")));
            }
        }
        Ok(Self { node, found })
    }

    /// A member that must be present.
    fn get(&self, key: &str) -> Result<&'n Node, ImportError> {
        self.found
            .get(key)
            .copied()
            .ok_or_else(|| self.node.error(format!("reward member `{key}` is missing")))
    }
}

fn small(node: &Node, at: &str) -> Result<i16, ImportError> {
    let value = Props::scalar_i32(node, at)?;
    i16::try_from(value)
        .map_err(|_| node.error(format!("{at}: {value} is out of range for smallint")))
}

/// An EventGift list: `ItemId`, `Count`, `Duration`, `ExpirationTime`, `bFlag` (`ItemName`, a display
/// copy of the item name, is not read: event_completion_reward.md 2b).
fn gift_list(node: &Node, at: &str) -> Result<Vec<Gift>, ImportError> {
    let mut gifts = Vec::new();
    for item in node.items()? {
        let m = Members::read(
            item,
            &[
                "ItemId",
                "ItemName",
                "Count",
                "Duration",
                "ExpirationTime",
                "bFlag",
            ],
            &[],
            at,
        )?;
        gifts.push(Gift {
            item_id: Props::scalar_i32(m.get("ItemId")?, at)?,
            amount: Props::scalar_i32(m.get("Count")?, at)?,
            duration: Props::scalar_i32(m.get("Duration")?, at)?,
            remaining_rental_time: 0,
            expiration_time: Props::scalar_i32(m.get("ExpirationTime")?, at)?,
            flag: small(m.get("bFlag")?, at)?,
            drop_rate: None,
            rune_details: None,
            display_name: Some(Props::scalar_text(m.get("ItemName")?, at)?),
        });
    }
    Ok(gifts)
}

/// A `MatchCompleteGiftsArray` element (ExchangeRewardItemInfo).
fn pool_gift(item: &Node, at: &str) -> Result<Gift, ImportError> {
    let m = Members::read(
        item,
        &[
            "ItemNum",
            "Amount",
            "Duration",
            "RemainingRentalTime",
            "ExpirationTime",
            "bFlag",
            "RuneDetails",
            "Droprate",
        ],
        &[],
        at,
    )?;
    Ok(Gift {
        item_id: Props::scalar_i32(m.get("ItemNum")?, at)?,
        amount: Props::scalar_i32(m.get("Amount")?, at)?,
        duration: Props::scalar_i32(m.get("Duration")?, at)?,
        remaining_rental_time: Props::scalar_i32(m.get("RemainingRentalTime")?, at)?,
        expiration_time: Props::scalar_i32(m.get("ExpirationTime")?, at)?,
        flag: small(m.get("bFlag")?, at)?,
        drop_rate: Some(Props::scalar_i32(m.get("Droprate")?, at)?),
        rune_details: Some(json(m.get("RuneDetails")?)?),
        display_name: None,
    })
}

/// The win, lose and draw lists of a GiftsData bracket.
fn bracket_lists(m: &Members<'_>, at: &str) -> Result<[Vec<Gift>; 3], ImportError> {
    Ok([
        gift_list(m.get("WinGift")?, at)?,
        gift_list(m.get("LossGift")?, at)?,
        gift_list(m.get("BeraberGift")?, at)?,
    ])
}

type Brackets = (Vec<LevelGifts>, Vec<GearGifts>);

/// `GiftsData` (Inferno): brackets by difficulty and by gear score.
fn gifts_data(node: &Node, at: &str) -> Result<Brackets, ImportError> {
    let data = Members::read(node, &["LevelBasedGift", "GearScoreBasedGift"], &[], at)?;
    let catalog = EnumCatalog::get().map_err(|e| node.error(e))?;
    let mut levels = Vec::new();
    for bracket in data.get("LevelBasedGift")?.items()? {
        let m = Members::read(
            bracket,
            &["Level", "WinGift", "LossGift", "BeraberGift"],
            &[],
            at,
        )?;
        let level = m.get("Level")?;
        let Scalar::Text(member) = level.scalar()? else {
            return Err(level.error(format!("{at}: expected a {DIFFICULTY_ENUM} member")));
        };
        let value = catalog
            .value(DIFFICULTY_ENUM, &member)
            .map_err(|e| level.error(format!("{at}: {e}")))?;
        let difficulty = i16::try_from(value)
            .map_err(|_| level.error(format!("{at}: difficulty {value} out of range")))?;
        levels.push(LevelGifts {
            difficulty,
            lists: bracket_lists(&m, at)?,
        });
    }
    let mut gear = Vec::new();
    for bracket in data.get("GearScoreBasedGift")?.items()? {
        let m = Members::read(
            bracket,
            &["GearScore", "WinGift", "LossGift", "BeraberGift"],
            &[],
            at,
        )?;
        let range = Members::read(m.get("GearScore")?, &["LowerBound", "UpperBound"], &[], at)?;
        gear.push(GearGifts {
            minimum: bound(range.get("LowerBound")?, at)?,
            maximum: bound(range.get("UpperBound")?, at)?,
            lists: bracket_lists(&m, at)?,
        });
    }
    Ok((levels, gear))
}

/// An Int32Range bound: inclusive value, or `None` when open. An exclusive bound has no column form.
fn bound(node: &Node, at: &str) -> Result<Option<i32>, ImportError> {
    let m = Members::read(node, &["Type", "Value"], &[], at)?;
    let kind = m.get("Type")?;
    match kind.scalar()? {
        Scalar::Text(t) if t == RANGE_INCLUSIVE => {
            Ok(Some(Props::scalar_i32(m.get("Value")?, at)?))
        }
        Scalar::Text(t) if t == RANGE_OPEN => Ok(None),
        other => Err(kind.error(format!(
            "{at}: gear-score bound {} is neither inclusive nor open",
            other.describe()
        ))),
    }
}

/// A JSON value as written, numbers kept as their text.
fn json(node: &Node) -> Result<Value, ImportError> {
    if let Ok(entries) = node.entries() {
        let mut map = Map::new();
        for (key, value) in entries {
            map.insert(key.clone(), json(value)?);
        }
        return Ok(Value::Object(map));
    }
    if let Ok(items) = node.items() {
        return items
            .iter()
            .map(json)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array);
    }
    Ok(match node.scalar()? {
        Scalar::Null => Value::Null,
        Scalar::Bool(b) => Value::Bool(b),
        Scalar::Text(t) => Value::String(t),
        Scalar::Number(n) => Value::Number(
            n.parse::<Number>()
                .map_err(|_| node.error(format!("{n} is not a JSON number")))?,
        ),
    })
}
