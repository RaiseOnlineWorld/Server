//! The tables and columns an edit may change. Everything else is refused by name.
//!
//! **What is left out, and why.**
//! - A column that the server does not load, because its meaning is open (R-PROTO-1) or nothing reads it:
//!   an edit would change nothing.
//! - A column that says what a row is, not how strong it is: an item's kind, slot, race, class, stacking
//!   and `duration`, a skill's target, type, group and effect types. Items and stacks that exist were made
//!   under the old value, and a skill would need code that is not built (K224).
//! - Names and texts: the client shows its own.
//!
//! **The bounds** are what the loader accepts of an imported row (`unsigned`, a byte) and the column's own
//! type. Where every imported row of build 2026-12-04 is at least 0 and a negative value would turn a
//! price or a cost into a gift, the lowest value is 0.
//!
//! - Of an item set, what names something else: the class or monster family a bonus counts against, the
//!   skill it starts, the gathering group; and two whose meaning is guessed (`national_point_bonus`,
//!   `trigger_extras_id`).
//!
//! The class damage has no list yet. Of the transformation (`magic_type_6`) only the three columns whose units are
//! resolved (P9-464) may change.
//!
//! **New rows** a GM adds only to the operator's own drop tables ([`EditTable::new_row_columns`], P9-289): the
//! rows of every other table come from the import.

use serde_json::{Map, Value};

use super::value::{ColumnKind, EditColumn};

/// Where an edit of a table is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    /// `content.imported_value_override`: the row itself stays as it was imported or seeded (K52).
    Override,
    /// The row itself: an operator's own table, which no import writes (K51).
    OwnRow,
}

/// A table with columns that an edit may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EditTable {
    /// `content.item`; an NPC's price is its `buy_price`.
    Item,
    /// `content.item_set`: what a worn set gives.
    ItemSet,
    /// `content.item_set_extra`: what a set of one upgrade level gives.
    ItemSetExtra,
    /// `content.magic`.
    Magic,
    /// `content.magic_trigger`.
    MagicTrigger,
    /// `content.magic_type_1` (melee).
    MagicType1,
    /// `content.magic_type_2` (arrows).
    MagicType2,
    /// `content.magic_type_3` (damage and healing).
    MagicType3,
    /// `content.magic_type_4` (buffs).
    MagicType4,
    /// `content.magic_type_5` (cures and revival).
    MagicType5,
    /// `content.magic_type_6` (the transformation).
    MagicType6,
    /// `content.magic_type_7` (control).
    MagicType7,
    /// `content.magic_type_8` (warps).
    MagicType8,
    /// `content.magic_type_9` (stealth).
    MagicType9,
    /// `content.magic_type_18` (actors).
    MagicType18,
    /// `content.npc_stat`: monsters. The table is the server's own, but its rows are observed values with
    /// a status each and migrations add to them, so an edit lies over them.
    NpcStat,
    /// `content.npc_shop_item`: the pieces a row of the test shop gives.
    NpcShopItem,
    /// `content.monster_drop_slot`.
    MonsterDropSlot,
    /// `content.monster_drop_group_item`.
    MonsterDropGroupItem,
}

/// The key of a row: one or two whole numbers, in the order of [`EditTable::key_columns`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowKey {
    /// The first key column.
    pub first: i32,
    /// The second one, of a table that has two.
    pub second: Option<i32>,
}

impl RowKey {
    /// The key of a table with one key column.
    pub const fn one(first: i32) -> Self {
        Self {
            first,
            second: None,
        }
    }

    /// The key of a table with two.
    pub const fn two(first: i32, second: i32) -> Self {
        Self {
            first,
            second: Some(second),
        }
    }
}

/// One column of one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell {
    /// The table.
    pub table: EditTable,
    /// The row.
    pub row: RowKey,
    /// The column: a name of [`EditTable::columns`].
    pub column: &'static str,
}

const fn whole(name: &'static str, minimum: i64, maximum: i64) -> EditColumn {
    EditColumn {
        name,
        kind: ColumnKind::Integer { minimum, maximum },
        nullable: false,
    }
}

/// Every value of an `integer` column.
const fn any(name: &'static str) -> EditColumn {
    whole(name, i32::MIN as i64, i32::MAX as i64)
}

/// An `integer` that is never negative.
const fn count(name: &'static str) -> EditColumn {
    whole(name, 0, i32::MAX as i64)
}

/// A `real` that is never negative.
const fn real(name: &'static str, maximum: f32) -> EditColumn {
    EditColumn {
        name,
        kind: ColumnKind::Real {
            minimum: 0.0,
            maximum,
        },
        nullable: false,
    }
}

/// The longest time a skill's `real` seconds may name (a day). Our bound: the longest imported one is an
/// hour, and a time the clock cannot hold is refused at the cast.
const LONGEST_SECONDS: f32 = 86_400.0;

/// The largest distance `cast_range` may name: 300,000 means "any distance".
const ANY_DISTANCE: f32 = 300_000.0;

/// The rune layout codes of the drop tables (migration content 0022).
const RUNE_CODES: &[i64] = &[
    0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53,
];

const RUNE_TYPE: EditColumn = EditColumn {
    name: "rune_type",
    kind: ColumnKind::Codes(RUNE_CODES),
    nullable: false,
};

const ITEM: &[EditColumn] = &[
    count("damage"),
    count("delay"),
    count("range"),
    // Our bound (the heaviest imported item weighs 320): a full inventory of full stacks still fits the
    // weight sum, which refuses to load a character it cannot hold.
    whole("weight", 0, 1_000),
    whole("buy_price", 0, i64::MAX),
    // 1 = the full price back, 0 and 2 = the normal formula (npc_shop_item.md 2c).
    whole("sell_price", 0, 2),
    any("defense"),
    count("required_level"),
    count("required_maximum_level"),
    count("required_rank"),
    count("required_title"),
    count("required_strength"),
    count("required_stamina"),
    count("required_dexterity"),
    count("required_intelligence"),
    count("required_charisma"),
    any("hit_rate"),
    any("evasion_rate"),
    any("dagger_defense"),
    any("sword_defense"),
    any("mace_defense"),
    any("axe_defense"),
    any("spear_defense"),
    any("bow_defense"),
    any("jamadar_defense"),
    count("fire_damage"),
    count("ice_damage"),
    count("lightning_damage"),
    count("poison_damage"),
    count("health_drain"),
    count("mana_damage"),
    count("mana_drain"),
    count("mirror_damage"),
    any("strength_bonus"),
    any("stamina_bonus"),
    any("dexterity_bonus"),
    any("intelligence_bonus"),
    any("charisma_bonus"),
    any("maximum_health_bonus"),
    any("maximum_mana_bonus"),
    any("fire_resistance"),
    any("cold_resistance"),
    any("lightning_resistance"),
    any("magic_resistance"),
    any("poison_resistance"),
    any("curse_resistance"),
    whole("set_number", 0, 255),
    whole("set_extra_number", 0, 255),
    count("gear_score_warrior"),
    count("gear_score_rogue"),
    count("gear_score_mage"),
    count("gear_score_priest"),
];

/// Of both set tables. No imported row holds a negative value.
const ITEM_SET: &[EditColumn] = &[
    count("health_bonus"),
    count("mana_bonus"),
    count("strength_bonus"),
    count("stamina_bonus"),
    count("dexterity_bonus"),
    count("intelligence_bonus"),
    count("charisma_bonus"),
    count("flame_resistance"),
    count("glacier_resistance"),
    count("lightning_resistance"),
    count("poison_resistance"),
    count("magic_resistance"),
    count("curse_resistance"),
    count("experience_bonus_percent"),
    count("coin_bonus_percent"),
    count("attack_bonus_percent"),
    count("attack_bonus_class_percent"),
    count("defense_bonus"),
    count("defense_bonus_class_percent"),
    count("maximum_weight_bonus"),
    count("attack_bonus_against_family_1"),
    count("attack_bonus_against_family_2"),
    count("attack_bonus_against_family_3"),
    count("attack_bonus_against_family_4"),
    count("defense_bonus_against_family_1"),
    count("defense_bonus_against_family_2"),
    count("defense_bonus_against_family_3"),
    count("defense_bonus_against_family_4"),
    count("all_family_attack_bonus"),
    count("all_family_defense_bonus"),
    count("boss_attack_bonus"),
    count("boss_defense_bonus"),
    count("warrior_attack_bonus"),
    count("warrior_defense_bonus"),
    count("rogue_attack_bonus"),
    count("rogue_defense_bonus"),
    count("mage_attack_bonus"),
    count("mage_defense_bonus"),
    count("priest_attack_bonus"),
    count("priest_defense_bonus"),
    count("health_drain_bonus"),
    count("mana_drain_bonus"),
    count("mana_damage_bonus"),
    count("increase_drop_rate"),
    count("increase_speed_debuff_rate"),
    count("decrease_speed_debuff_rate"),
    count("increase_health_regeneration_value"),
    count("increase_health_potion_recovery_success_rate"),
    count("increase_health_potion_recovery"),
    count("increase_mana_regeneration_value"),
    count("increase_mana_potion_recovery_success_rate"),
    count("increase_mana_potion_recovery"),
    count("increase_damage_success_rate"),
    count("increase_damage_rate"),
    count("increase_mount_speed"),
    count("increase_health_regeneration_success_rate"),
    count("increase_health_regeneration_rate"),
    count("increase_mana_regeneration_success_rate"),
    count("increase_mana_regeneration_rate"),
    count("increase_upgrade_rate"),
    count("increase_rewindable_upgrade_rate"),
    count("increase_dungeon_monster_damage_rate"),
    count("increase_party_member_experience_rate"),
    count("receive_damage_success_rate_monster"),
    count("receive_damage_success_rate_player"),
    count("cause_damage_success_rate_monster"),
    count("cause_damage_success_rate_player"),
    count("reduce_debuff_duration_percent"),
    count("health_leech_success_rate"),
    count("mana_leech_success_rate"),
    count("mana_burn_success_rate"),
    count("gathering_bonus_rate"),
    count("gathering_double_drop_rate"),
    count("gathering_double_experience_rate"),
    count("crafting_double_experience_rate"),
];

const MAGIC: &[EditColumn] = &[
    count("required_skill_points"),
    count("mana_cost"),
    real("cast_time", LONGEST_SECONDS),
    real("cooldown_seconds", LONGEST_SECONDS),
    real("cast_range", ANY_DISTANCE),
];

const MAGIC_TRIGGER: &[EditColumn] = &[
    count("required_charge_count"),
    real("charge_cooldown_seconds", LONGEST_SECONDS),
    whole("trigger_success_rate", 0, 10_000),
    real("charge_lifetime_seconds", LONGEST_SECONDS),
];

const MAGIC_TYPE_1: &[EditColumn] = &[
    count("hit_rate"),
    count("hit"),
    count("hit_against_warriors"),
    count("hit_against_rogues"),
    count("hit_against_mages"),
    count("hit_against_priests"),
    count("hit_against_kurians"),
    count("hit_against_attacker_priests"),
    count("area_range"),
];

const MAGIC_TYPE_2: &[EditColumn] = &[
    count("hit_rate"),
    count("additional_range"),
    count("required_arrow_count"),
    count("additional_damage_against_warriors"),
    count("additional_damage_against_rogues"),
    count("additional_damage_against_mages"),
    count("additional_damage_against_priests"),
    count("additional_damage_against_kurians"),
];

const MAGIC_TYPE_3: &[EditColumn] = &[
    any("first_damage"),
    any("end_damage"),
    any("damage_over_time"),
    count("radius"),
    count("duration_seconds"),
];

const MAGIC_TYPE_4: &[EditColumn] = &[
    count("radius"),
    count("duration_seconds"),
    count("attack_speed_percent"),
    count("movement_speed_percent"),
    any("defense"),
    any("defense_percent"),
    any("maximum_health"),
    any("maximum_health_percent"),
    any("maximum_mana"),
    any("strength"),
    any("stamina"),
    any("dexterity"),
    any("intelligence"),
    any("charisma"),
    any("fire_resistance"),
    any("cold_resistance"),
    any("lightning_resistance"),
    any("magic_resistance"),
    any("disease_resistance"),
    any("poison_resistance"),
    any("attack"),
    any("magic_attack"),
    any("special_amount"),
];

const MAGIC_TYPE_5: &[EditColumn] = &[
    whole("experience_recovery_percent", 0, 100),
    count("required_stone_count"),
];

/// The three columns whose units are resolved (P9-464): the model scale and the chance in percent, the lifetime in
/// seconds. The scale is at least 1, so that a form never shrinks to nothing (guessed).
const MAGIC_TYPE_6: &[EditColumn] = &[
    whole("size", 1, i32::MAX as i64),
    count("duration"),
    whole("skill_success_rate", 0, 100),
];

const MAGIC_TYPE_7: &[EditColumn] = &[count("radius"), count("duration_seconds")];
const MAGIC_TYPE_8: &[EditColumn] = &[count("radius")];
const MAGIC_TYPE_9: &[EditColumn] = &[count("duration_seconds")];
const MAGIC_TYPE_18: &[EditColumn] = &[real("lifetime", LONGEST_SECONDS)];

const NPC_STAT: &[EditColumn] = &[
    whole("level", 1, i32::MAX as i64),
    real("experience", f32::MAX),
    real("loyalty", f32::MAX),
    whole("maximum_health", 1, i32::MAX as i64),
    count("maximum_mana"),
    count("defense"),
    count("hit_rate"),
    count("evade_rate"),
    count("damage"),
    any("fire_resistance"),
    any("cold_resistance"),
    any("lightning_resistance"),
    any("magic_resistance"),
    any("disease_resistance"),
    any("poison_resistance"),
    any("dagger_resistance"),
    any("sword_resistance"),
    any("axe_resistance"),
    any("mace_resistance"),
    any("spear_resistance"),
    any("bow_resistance"),
    any("jamadar_resistance"),
    any("mage_magic_resistance"),
    real("attack_range", ANY_DISTANCE),
    // The amount is an `i32` in the end.
    real("money", 2_000_000_000.0),
    any("maximum_gold_drop_level"),
    any("maximum_experience_drop_level"),
    count("action_point"),
];

const NPC_SHOP_ITEM: &[EditColumn] = &[whole("sell_price", 0, u32::MAX as i64)];

const MONSTER_DROP_SLOT: &[EditColumn] = &[
    EditColumn {
        // Empty: the slot never fires.
        nullable: true,
        ..whole("drop_rate", 1, 10_000)
    },
    RUNE_TYPE,
];

const MONSTER_DROP_GROUP_ITEM: &[EditColumn] = &[
    whole("amount", 1, 9_999),
    whole("weight", 1, 10_000),
    RUNE_TYPE,
];

/// The highest slot number of a drop table: the client's native row has [`super::window::DROP_SLOTS`] slots
/// (migration content 0022).
const LAST_SLOT: i64 = 12;

/// The highest group number a slot can name (content 0022: a slot value up to 1,000,000 names a group).
const LAST_GROUP: i64 = 1_000_000;

/// What a new slot is given besides its key (P9-289): one item or one group (the table's check), its chance
/// and its runes. Its measurement stays empty: a GM's row is no measurement (K239).
const NEW_DROP_SLOT: &[EditColumn] = &[
    EditColumn {
        nullable: true,
        ..whole("item_id", LAST_GROUP + 1, i32::MAX as i64)
    },
    EditColumn {
        nullable: true,
        ..whole("drop_group_id", 1, LAST_GROUP)
    },
    MONSTER_DROP_SLOT[0],
    RUNE_TYPE,
];

/// What a new member of a group is given besides its key. Its ten conditions keep their defaults (no
/// condition, content 0022): the editor changes none of them.
const NEW_DROP_GROUP_ITEM: &[EditColumn] = &[
    whole("item_id", 1, i32::MAX as i64),
    whole("amount", 1, 9_999),
    whole("weight", 1, 10_000),
    RUNE_TYPE,
    // Written into the created item's own duration (`monster_drop_group_item.md`).
    count("duration"),
    // 0 = never expires; below 10,000,000 minutes after the item is received, from then on a Unix time.
    count("expiration_time"),
];

impl EditTable {
    /// Every table.
    pub const ALL: [Self; 19] = [
        Self::Item,
        Self::ItemSet,
        Self::ItemSetExtra,
        Self::Magic,
        Self::MagicTrigger,
        Self::MagicType1,
        Self::MagicType2,
        Self::MagicType3,
        Self::MagicType4,
        Self::MagicType5,
        Self::MagicType6,
        Self::MagicType7,
        Self::MagicType8,
        Self::MagicType9,
        Self::MagicType18,
        Self::NpcStat,
        Self::NpcShopItem,
        Self::MonsterDropSlot,
        Self::MonsterDropGroupItem,
    ];

    /// The table's name in the `content` schema.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::ItemSet => "item_set",
            Self::ItemSetExtra => "item_set_extra",
            Self::Magic => "magic",
            Self::MagicTrigger => "magic_trigger",
            Self::MagicType1 => "magic_type_1",
            Self::MagicType2 => "magic_type_2",
            Self::MagicType3 => "magic_type_3",
            Self::MagicType4 => "magic_type_4",
            Self::MagicType5 => "magic_type_5",
            Self::MagicType6 => "magic_type_6",
            Self::MagicType7 => "magic_type_7",
            Self::MagicType8 => "magic_type_8",
            Self::MagicType9 => "magic_type_9",
            Self::MagicType18 => "magic_type_18",
            Self::NpcStat => "npc_stat",
            Self::NpcShopItem => "npc_shop_item",
            Self::MonsterDropSlot => "monster_drop_slot",
            Self::MonsterDropGroupItem => "monster_drop_group_item",
        }
    }

    /// The table called `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|table| table.name() == name)
    }

    /// Its key columns, one or two.
    pub const fn key_columns(self) -> &'static [&'static str] {
        match self {
            Self::Item => &["item_id"],
            Self::ItemSet => &["item_set_id"],
            Self::ItemSetExtra => &["item_set_extra_id"],
            Self::Magic
            | Self::MagicType1
            | Self::MagicType2
            | Self::MagicType3
            | Self::MagicType4
            | Self::MagicType5
            | Self::MagicType6
            | Self::MagicType7
            | Self::MagicType8
            | Self::MagicType9
            | Self::MagicType18 => &["magic_id"],
            Self::MagicTrigger => &["base_id"],
            Self::NpcStat => &["npc_id"],
            Self::NpcShopItem => &["selling_group_id", "item_id"],
            Self::MonsterDropSlot => &["drop_table_id", "slot_number"],
            Self::MonsterDropGroupItem => &["drop_group_id", "member_number"],
        }
    }

    /// Where an edit of the table is written.
    pub const fn store(self) -> Store {
        match self {
            Self::MonsterDropSlot | Self::MonsterDropGroupItem => Store::OwnRow,
            _ => Store::Override,
        }
    }

    /// The columns an edit may change.
    pub const fn columns(self) -> &'static [EditColumn] {
        match self {
            Self::Item => ITEM,
            Self::ItemSet | Self::ItemSetExtra => ITEM_SET,
            Self::Magic => MAGIC,
            Self::MagicTrigger => MAGIC_TRIGGER,
            Self::MagicType1 => MAGIC_TYPE_1,
            Self::MagicType2 => MAGIC_TYPE_2,
            Self::MagicType3 => MAGIC_TYPE_3,
            Self::MagicType4 => MAGIC_TYPE_4,
            Self::MagicType5 => MAGIC_TYPE_5,
            Self::MagicType6 => MAGIC_TYPE_6,
            Self::MagicType7 => MAGIC_TYPE_7,
            Self::MagicType8 => MAGIC_TYPE_8,
            Self::MagicType9 => MAGIC_TYPE_9,
            Self::MagicType18 => MAGIC_TYPE_18,
            Self::NpcStat => NPC_STAT,
            Self::NpcShopItem => NPC_SHOP_ITEM,
            Self::MonsterDropSlot => MONSTER_DROP_SLOT,
            Self::MonsterDropGroupItem => MONSTER_DROP_GROUP_ITEM,
        }
    }

    /// The column called `name`, if an edit may change it.
    pub fn column(self, name: &str) -> Option<&'static EditColumn> {
        self.columns().iter().find(|column| column.name == name)
    }

    /// What a GM gives a new row of the table besides its key; empty for a table whose rows a GM neither adds
    /// nor removes. Only the operator's own drop tables have rows a GM adds and removes (K51, P9-289): the rows of
    /// the others come from the import.
    pub const fn new_row_columns(self) -> &'static [EditColumn] {
        match self {
            Self::MonsterDropSlot => NEW_DROP_SLOT,
            Self::MonsterDropGroupItem => NEW_DROP_GROUP_ITEM,
            _ => &[],
        }
    }

    /// Whether a GM adds and removes rows of the table.
    pub const fn adds_rows(self) -> bool {
        !self.new_row_columns().is_empty()
    }

    /// The bounds of the key of a new row: a slot of the native row's twelve, a member numbered as a
    /// `smallint`, a group a slot can name.
    pub const fn new_key_bounds(self) -> [(i64, i64); 2] {
        match self {
            Self::MonsterDropSlot => [(1, i32::MAX as i64), (1, LAST_SLOT)],
            Self::MonsterDropGroupItem => [(1, LAST_GROUP), (1, i16::MAX as i64)],
            _ => [(0, -1), (0, -1)],
        }
    }

    /// The columns that say where the value of `column` was measured: the day of the recording and the sample
    /// (K239, K266). A GM's value is a decision, not a measurement, so they become empty in the same write
    /// when it changes; left alone they would claim that the new value was measured on that day. An undo is
    /// a change too: the next measurement writes them again.
    pub fn measured_with(self, column: &str) -> &'static [&'static str] {
        match (self, column) {
            (Self::MonsterDropSlot, "drop_rate") => &[
                "verified_on",
                "measured_kills",
                "measured_boxes",
                "measured_finds",
            ],
            (Self::MonsterDropGroupItem, "weight") => &["verified_on"],
            _ => &[],
        }
    }

    /// `row` as the jsonb column `row_key` stores it, `{"item_id": 110010041}`; `None` when the key has
    /// another number of parts than the table.
    pub fn key_to_json(self, row: RowKey) -> Option<Value> {
        let mut key = Map::new();
        match (self.key_columns(), row.second) {
            ([first], None) => {
                key.insert((*first).to_owned(), Value::from(row.first));
            }
            ([first, second], Some(part)) => {
                key.insert((*first).to_owned(), Value::from(row.first));
                key.insert((*second).to_owned(), Value::from(part));
            }
            _ => return None,
        }
        Some(Value::Object(key))
    }

    /// Reads a stored `row_key`: exactly the table's key columns, each an `integer`.
    pub fn key_from_json(self, json: &Value) -> Option<RowKey> {
        let key = json.as_object()?;
        let part = |name: &str| i32::try_from(key.get(name)?.as_i64()?).ok();
        if key.len() != self.key_columns().len() {
            return None;
        }
        match self.key_columns() {
            [first] => Some(RowKey::one(part(first)?)),
            [first, second] => Some(RowKey::two(part(first)?, part(second)?)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overrides::CellValue;
    use std::collections::BTreeSet;

    #[test]
    fn every_table_has_its_own_name_and_columns() {
        let names: BTreeSet<_> = EditTable::ALL.iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), EditTable::ALL.len());
        for table in EditTable::ALL {
            assert_eq!(EditTable::from_name(table.name()), Some(table));
            let columns: BTreeSet<_> = table.columns().iter().map(|c| c.name).collect();
            assert!(!columns.is_empty(), "{table:?}");
            assert_eq!(columns.len(), table.columns().len(), "{table:?}");
            for key in table.key_columns() {
                assert!(table.column(key).is_none(), "{table:?}: the key {key}");
            }
        }
        assert_eq!(EditTable::from_name("mechanic_setting"), None);
    }

    /// What a row is stays as it was imported: an edit changes only how strong it is.
    #[test]
    fn what_a_row_is_cannot_be_edited() {
        for (table, column) in [
            (EditTable::Item, "kind"),
            (EditTable::Item, "slot"),
            (EditTable::Item, "class"),
            (EditTable::Item, "countable"),
            (EditTable::Item, "duration"),
            (EditTable::Item, "name"),
            (EditTable::Item, "effect1"),
            (EditTable::ItemSet, "attack_bonus_family_1"),
            (EditTable::ItemSetExtra, "use_skill_at_health_10"),
            (EditTable::Magic, "first_effect_type"),
            (EditTable::Magic, "target_type"),
            (EditTable::Magic, "success_rate"),
            (EditTable::MagicType4, "buff_type"),
            (EditTable::NpcStat, "attack_delay"),
            (EditTable::NpcShopItem, "buy_price"),
        ] {
            assert!(table.column(column).is_none(), "{table:?}.{column}");
        }
    }

    #[test]
    fn a_price_or_a_cost_is_never_negative() {
        let negative = CellValue::Integer(-1);
        for (table, column) in [
            (EditTable::Item, "buy_price"),
            (EditTable::Item, "weight"),
            (EditTable::Magic, "mana_cost"),
            (EditTable::MonsterDropSlot, "drop_rate"),
        ] {
            let column = table.column(column).unwrap();
            assert!(column.check(negative).is_err(), "{table:?} {column:?}");
        }
        let defense = EditTable::Item.column("defense").unwrap();
        assert_eq!(
            defense.check(CellValue::Integer(-50)),
            Ok(()),
            "imported rows hold it"
        );
    }

    #[test]
    fn only_the_drop_tables_get_new_rows() {
        let adding: Vec<EditTable> = EditTable::ALL
            .into_iter()
            .filter(|table| table.adds_rows())
            .collect();
        assert_eq!(
            adding,
            [EditTable::MonsterDropSlot, EditTable::MonsterDropGroupItem]
        );
        for table in adding {
            assert_eq!(table.store(), Store::OwnRow);
            assert_eq!(table.key_columns().len(), 2);
            for column in table.new_row_columns() {
                assert!(!table.key_columns().contains(&column.name), "{column:?}");
            }
        }
        let slot = EditTable::MonsterDropSlot;
        assert_eq!(slot.new_key_bounds()[1], (1, 12));
        assert_eq!(
            usize::try_from(slot.new_key_bounds()[1].1).unwrap(),
            crate::overrides::window::DROP_SLOTS
        );
        let item = |table: EditTable| {
            table
                .new_row_columns()
                .iter()
                .find(|c| c.name == "item_id")
                .copied()
                .unwrap()
        };
        // A slot value up to 1,000,000 is a group: an item of a slot is above it.
        assert!(item(slot).check(CellValue::Integer(1_000_000)).is_err());
        assert_eq!(item(slot).check(CellValue::Integer(1_000_001)), Ok(()));
        assert_eq!(item(slot).check(CellValue::Null), Ok(()));
        let member = EditTable::MonsterDropGroupItem;
        assert!(item(member).check(CellValue::Null).is_err());
    }

    /// Only a chance and a weight carry a measurement; the measurement itself is no column an edit names.
    #[test]
    fn a_chance_and_a_weight_carry_their_measurement() {
        let slot = EditTable::MonsterDropSlot;
        assert_eq!(
            slot.measured_with("drop_rate"),
            [
                "verified_on",
                "measured_kills",
                "measured_boxes",
                "measured_finds"
            ]
        );
        let member = EditTable::MonsterDropGroupItem;
        assert_eq!(member.measured_with("weight"), ["verified_on"]);
        for (table, column) in [
            (slot, "rune_type"),
            (member, "amount"),
            (member, "rune_type"),
            (EditTable::Item, "damage"),
        ] {
            assert!(table.measured_with(column).is_empty(), "{table:?}.{column}");
        }
        for table in EditTable::ALL {
            for column in table.columns() {
                for measured in table.measured_with(column.name) {
                    assert_eq!(table.store(), Store::OwnRow, "{table:?}");
                    assert!(table.column(measured).is_none(), "{table:?}.{measured}");
                }
            }
        }
    }

    #[test]
    fn a_key_is_stored_by_its_column_names() {
        let item = EditTable::Item.key_to_json(RowKey::one(110_010_041));
        assert_eq!(item, Some(serde_json::json!({"item_id": 110_010_041})));
        let slot = serde_json::json!({"drop_table_id": 750, "slot_number": 3});
        assert_eq!(
            EditTable::MonsterDropSlot.key_from_json(&slot),
            Some(RowKey::two(750, 3))
        );
        assert_eq!(
            EditTable::MonsterDropSlot.key_to_json(RowKey::two(750, 3)),
            Some(slot)
        );
        assert_eq!(EditTable::MonsterDropSlot.key_to_json(RowKey::one(1)), None);
        for bad in [
            serde_json::json!({"item_id": "1"}),
            serde_json::json!({"item_id": 1, "more": 2}),
            serde_json::json!({"magic_id": 1}),
            serde_json::json!({"item_id": 3_000_000_000_i64}),
            serde_json::json!([1]),
        ] {
            assert_eq!(EditTable::Item.key_from_json(&bad), None, "{bad}");
        }
    }
}
