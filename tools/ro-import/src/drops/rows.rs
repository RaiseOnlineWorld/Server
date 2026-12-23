//! The rows the copy reads and writes: the imported display lists (`monster_drop_info`,
//! `monster_drop_pool_item`, `exchange_reward_info`, `exchange_pool_item`) and the seven operator tables
//! it fills (`docs/data/tables/monster_drop_*.md`, `exchange_reward*.md`).
//!
//! Every operator column is either **copied** (it comes from the client lists and the copy compares it)
//! or an **operator value** (the copy writes a start value once, when it inserts the row, and never
//! compares or changes it: chances with the day they were measured, weights, rune types, conditions,
//! descriptions).

use std::fmt;

/// What a lot names (K55, K56): an item or a group, never both and never none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    /// `item_id`: a full item number.
    Item(i32),
    /// `drop_group_id`: a group of the owner's group table.
    Group(i32),
}

impl Target {
    /// The two columns, exactly one of them set. `None` when both or none are set (the tables' target
    /// checks forbid that).
    pub fn from_columns(item_id: Option<i32>, drop_group_id: Option<i32>) -> Option<Self> {
        match (item_id, drop_group_id) {
            (Some(item), None) => Some(Self::Item(item)),
            (None, Some(group)) => Some(Self::Group(group)),
            _ => None,
        }
    }

    /// The `item_id` column.
    pub fn item_id(self) -> Option<i32> {
        match self {
            Self::Item(item) => Some(item),
            Self::Group(_) => None,
        }
    }

    /// The `drop_group_id` column.
    pub fn drop_group_id(self) -> Option<i32> {
        match self {
            Self::Item(_) => None,
            Self::Group(group) => Some(group),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Item(item) => write!(f, "item {item}"),
            Self::Group(group) => write!(f, "group {group}"),
        }
    }
}

/// What a given item carries: pieces, the Duration member and the expiry (minutes, or a Unix time from
/// 10,000,000 on; `monster_drop_group_item.md` section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Attributes {
    pub amount: i32,
    pub duration: i32,
    pub expiration_time: i32,
}

impl fmt::Display for Attributes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "x{} duration {} expiration {}",
            self.amount, self.duration, self.expiration_time
        )
    }
}

/// A row of a display list: `monster_drop_info` or `exchange_reward_info`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayRow {
    /// `monster_drop_info_id` or `exchange_reward_info_id`.
    pub id: i32,
    /// The monster (`npc_id`) or the opened item (`exchange_item_id`).
    pub owner: i32,
    /// Above [`super::POOL_ID_MAXIMUM`] an item, else a pool.
    pub item_or_pool_id: i32,
    pub attributes: Attributes,
    /// `"0"` = every server, else the servers the row is limited to (client parser, E-3).
    pub server_id: String,
}

/// A row of a pool table: `monster_drop_pool_item` or `exchange_pool_item`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolMember {
    /// `monster_drop_pool_item_id` or `exchange_pool_item_id`.
    pub id: i32,
    pub pool_id: i32,
    pub item_id: i32,
    pub attributes: Attributes,
    /// As [`DisplayRow::server_id`].
    pub server_id: String,
}

/// The four imported display lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayLists {
    pub monster_rows: Vec<DisplayRow>,
    pub monster_pools: Vec<PoolMember>,
    pub chest_rows: Vec<DisplayRow>,
    pub chest_pools: Vec<PoolMember>,
}

/// `content.monster_drop_table`. `drop_table_id` is an operator value (several monsters may share a
/// table); the copy writes the monster number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropTableLink {
    pub npc_id: i32,
    pub drop_table_id: i32,
}

/// `content.monster_drop_slot`. Copied: the target. Operator values: `drop_rate`, `rune_type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonsterSlot {
    pub drop_table_id: i32,
    pub slot_number: i16,
    pub target: Target,
    pub drop_rate: Option<i32>,
    pub rune_type: i32,
    /// The day of the recording the chance was measured in, as `YYYY-MM-DD`; `None` = not measured
    /// (K239).
    pub verified_on: Option<String>,
}

/// `content.monster_drop_group` or `content.exchange_reward_group`. Operator value: `description`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropGroup {
    pub drop_group_id: i32,
    pub description: Option<String>,
}

/// `content.monster_drop_group_item` or `content.exchange_reward_group_item`. Copied: the item and its
/// attributes. Operator value: `weight`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupMember {
    pub drop_group_id: i32,
    pub member_number: i16,
    pub item_id: i32,
    pub attributes: Attributes,
    pub weight: i32,
}

/// What a chest candidate gives. An item candidate carries its own attributes, a group candidate none
/// (its members do; K76).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reward {
    /// `item_id` with `item_count`, `item_duration`, `item_expiration`.
    Item {
        item_id: i32,
        attributes: Attributes,
    },
    /// `drop_group_id`.
    Group(i32),
}

impl Reward {
    /// The item or group the candidate names.
    pub fn target(self) -> Target {
        match self {
            Self::Item { item_id, .. } => Target::Item(item_id),
            Self::Group(group) => Target::Group(group),
        }
    }
}

impl fmt::Display for Reward {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Item {
                item_id,
                attributes,
            } => write!(f, "item {item_id} {attributes}"),
            Self::Group(group) => write!(f, "group {group}"),
        }
    }
}

/// The operator values of a chest candidate (`exchange_reward.md` section 2c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateSettings {
    pub group_description: String,
    pub zone_id: i32,
    pub nation: i32,
    pub level_minimum: i16,
    pub level_maximum: i16,
    pub rune_type: i32,
    pub item_flag: i16,
    pub weight: Option<i32>,
    pub chance_basis_points: Option<i32>,
    pub is_active: bool,
    /// The day of the recording the chance was measured in, as `YYYY-MM-DD`; `None` = not measured
    /// (K239).
    pub verified_on: Option<String>,
}

/// `content.exchange_reward`. Copied: the opened item, the slot and the reward. Operator values: the
/// [`CandidateSettings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestCandidate {
    pub exchange_reward_id: i32,
    pub required_item_id: i32,
    pub slot_number: i16,
    pub reward: Reward,
    pub settings: CandidateSettings,
}

/// The rows of the seven operator tables the copy fills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OperatorRows {
    pub links: Vec<DropTableLink>,
    pub slots: Vec<MonsterSlot>,
    pub monster_groups: Vec<DropGroup>,
    pub monster_members: Vec<GroupMember>,
    pub candidates: Vec<ChestCandidate>,
    pub chest_groups: Vec<DropGroup>,
    pub chest_members: Vec<GroupMember>,
}
