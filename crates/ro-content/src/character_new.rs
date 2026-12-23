//! The start template of a new character (K98 O-2, approved by K101): `content.character_new_value`,
//! `content.character_new_item` and `content.character_new_skillbar`, server-owned tables keyed by nation
//! and class (`docs/data/tables/character_new_*.md`). They have no foreign keys (K52, K69), so
//! [`check_start_templates`] makes the checks of the table documents (section 3) at load and the server
//! does not start on a failure.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ro_protocol::enums::{ELogTimingProcessSourceType, EPremiumType, ItemFlag};
use ro_util::ItemId;

use crate::character::ClassTable;
use crate::item::ItemTable;
use crate::{CharacterClass, ContentError, Nation};

/// `content.item.countable` of a single (not stackable) item (item.md).
const COUNTABLE_SINGLE: i32 = 0;
/// `content.item.countable` of a currency or point pseudo item (Coin, EXP, Battle Point; item.md).
const COUNTABLE_CURRENCY: i32 = 2;

/// Start values of one nation and class (`content.character_new_value`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterNewValue {
    /// Nation (key).
    pub nation: Nation,
    /// Class as the client sends it (key).
    pub character_class: CharacterClass,
    /// Written on every new character.
    pub gold: i64,
    /// Added to the account's bank on its first character ever (K101).
    pub bank_money: i64,
    /// Written on every new character.
    pub loyalty: i64,
    /// Written on every new character.
    pub loyalty_monthly: i64,
    /// Written on every new character.
    pub action_points: i32,
    /// Premium granted to the account; [`EPremiumType::None`] = none. Refused by the loader while the
    /// account premium does not exist (K101).
    pub premium_type: EPremiumType,
    /// Lifetime of the granted premium, hours.
    pub premium_hours: i32,
    /// Clan the new character joins; refused by the loader while clans do not exist (Phase 6, K101).
    pub clan_id: Option<i32>,
}

impl CharacterNewValue {
    /// The seeded row of the migration: everything zero or none (K98 O-2: the normal start is empty).
    pub fn empty(nation: Nation, character_class: CharacterClass) -> Self {
        Self {
            nation,
            character_class,
            gold: 0,
            bank_money: 0,
            loyalty: 0,
            loyalty_monthly: 0,
            action_points: 0,
            premium_type: EPremiumType::None,
            premium_hours: 0,
            clan_id: None,
        }
    }
}

/// One start item of a nation and class (`content.character_new_item`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterNewItem {
    /// Nation (key).
    pub nation: Nation,
    /// Class as the client sends it (key).
    pub character_class: CharacterClass,
    /// Inventory, equipment or bag (key).
    pub container: ELogTimingProcessSourceType,
    /// Index inside the container (key).
    pub slot_number: i32,
    /// The item.
    pub item_id: ItemId,
    /// Stack count.
    pub amount: i32,
    /// What is left of the item's duration; `None` = the item's full `content.item.duration`.
    pub duration: Option<i32>,
    /// Binding, trade and seal state.
    pub item_flag: ItemFlag,
    /// Lifetime from the creation, hours; `None` = never expires.
    pub expiration_hours: Option<i32>,
}

/// One start shortcut of a nation and class (`content.character_new_skillbar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterNewShortcut {
    /// Nation (key).
    pub nation: Nation,
    /// Class as the client sends it (key).
    pub character_class: CharacterClass,
    /// Bar 0-7 (key).
    pub bar: i16,
    /// Slot 0-9 (key).
    pub slot: i16,
    /// The skill or usable item, `content.magic.magic_id`.
    pub magic_id: i32,
}

/// The start template of one nation and class.
#[derive(Debug, Clone, Copy)]
pub struct StartTemplate<'a> {
    /// The values.
    pub value: &'a CharacterNewValue,
    /// The items, ordered by container and slot.
    pub items: &'a [CharacterNewItem],
    /// The shortcuts, ordered by bar and slot.
    pub shortcuts: &'a [CharacterNewShortcut],
}

type Pair = (u8, u8);

fn pair(nation: Nation, character_class: CharacterClass) -> Pair {
    (u8::from(nation), u8::from(character_class))
}

/// The three start-template tables by nation and class.
#[derive(Debug, Default)]
pub struct StartTemplateTable {
    values: BTreeMap<Pair, CharacterNewValue>,
    items: BTreeMap<Pair, Vec<CharacterNewItem>>,
    shortcuts: BTreeMap<Pair, Vec<CharacterNewShortcut>>,
}

impl StartTemplateTable {
    /// Rows must come ordered by their keys (the loader's `ORDER BY`).
    pub(crate) fn new(
        values: Vec<CharacterNewValue>,
        items: Vec<CharacterNewItem>,
        shortcuts: Vec<CharacterNewShortcut>,
    ) -> Self {
        let mut table = Self::default();
        for value in values {
            table
                .values
                .insert(pair(value.nation, value.character_class), value);
        }
        for item in items {
            table
                .items
                .entry(pair(item.nation, item.character_class))
                .or_default()
                .push(item);
        }
        for shortcut in shortcuts {
            table
                .shortcuts
                .entry(pair(shortcut.nation, shortcut.character_class))
                .or_default()
                .push(shortcut);
        }
        table
    }

    /// The template of a nation and class; `None` without a value row (the loader refuses that for
    /// every creatable pair).
    pub fn template(
        &self,
        nation: Nation,
        character_class: CharacterClass,
    ) -> Option<StartTemplate<'_>> {
        let key = pair(nation, character_class);
        self.values.get(&key).map(|value| StartTemplate {
            value,
            items: self.items.get(&key).map_or(&[], Vec::as_slice),
            shortcuts: self.shortcuts.get(&key).map_or(&[], Vec::as_slice),
        })
    }

    /// Whether a value row of the pair exists.
    pub(crate) fn has_value(&self, nation: Nation, character_class: CharacterClass) -> bool {
        self.values.contains_key(&pair(nation, character_class))
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &CharacterNewValue> {
        self.values.values()
    }

    pub(crate) fn all_items(&self) -> impl Iterator<Item = &CharacterNewItem> {
        self.items.values().flatten()
    }

    /// Number of value rows.
    pub fn value_count(&self) -> usize {
        self.values.len()
    }

    /// Number of item rows.
    pub fn item_count(&self) -> usize {
        self.items.values().map(Vec::len).sum()
    }

    /// Number of shortcut rows.
    pub fn shortcut_count(&self) -> usize {
        self.shortcuts.values().map(Vec::len).sum()
    }
}

/// What is wrong with a start-template row ([`ContentError::StartTemplate`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartTemplateProblem {
    /// A creatable pair of `content.class_start` has no `character_new_value` row.
    MissingValueRow,
    /// `premium_type` and `premium_hours` are not both zero or both non-zero.
    PremiumTypeAndHoursDisagree,
    /// A non-zero premium: the account premium does not exist yet (K101).
    PremiumNotAvailable,
    /// A clan: clans do not exist yet (Phase 6, K101).
    ClanNotAvailable,
    /// The container is not inventory, equipment or bag.
    ContainerNotForStart(ELogTimingProcessSourceType),
    /// The slot is outside the container (the `game.inventory_slot` limits, K58).
    SlotOutOfRange {
        /// The container.
        container: ELogTimingProcessSourceType,
        /// The slot.
        slot_number: i32,
    },
    /// The item is not in `content.item`.
    UnknownItem(ItemId),
    /// A single item with an amount other than 1.
    SingleItemAmount {
        /// The item.
        item_id: ItemId,
        /// The amount.
        amount: i32,
    },
    /// A currency or point pseudo item (`countable` 2): gold is `character_new_value.gold`.
    CurrencyItem(ItemId),
    /// `duration` above the item's `content.item.duration`.
    DurationAboveItem {
        /// The item.
        item_id: ItemId,
        /// The template's duration.
        duration: i32,
        /// The item's full duration.
        maximum: i32,
    },
    /// An item flag a new item never carries (2, 18, 19; item_instance.md section 4).
    ForbiddenItemFlag(ItemFlag),
    /// The magic is not in `content.magic` (checked by the loader only: `Content` holds no magic table).
    UnknownMagic(i32),
}

impl fmt::Display for StartTemplateProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingValueRow => write!(f, "the creatable pair has no row"),
            Self::PremiumTypeAndHoursDisagree => write!(
                f,
                "premium_type and premium_hours must be both zero or both non-zero"
            ),
            Self::PremiumNotAvailable => write!(
                f,
                "a premium is granted, but account premium does not exist yet (K101)"
            ),
            Self::ClanNotAvailable => write!(
                f,
                "a clan is set, but clans do not exist yet (Phase 6, K101)"
            ),
            Self::ContainerNotForStart(c) => {
                write!(f, "container {c:?} is not inventory, equipment or bag")
            }
            Self::SlotOutOfRange {
                container,
                slot_number,
            } => write!(f, "slot {slot_number} is outside container {container:?}"),
            Self::UnknownItem(id) => write!(f, "item {} is not in content.item", id.0),
            Self::SingleItemAmount { item_id, amount } => write!(
                f,
                "item {} is a single item, amount {amount} is not 1",
                item_id.0
            ),
            Self::CurrencyItem(id) => write!(
                f,
                "item {} is a currency pseudo item (use character_new_value.gold)",
                id.0
            ),
            Self::DurationAboveItem {
                item_id,
                duration,
                maximum,
            } => write!(
                f,
                "duration {duration} is above the {maximum} of item {}",
                item_id.0
            ),
            Self::ForbiddenItemFlag(flag) => {
                write!(f, "item flag {flag:?} is never given to a new item")
            }
            Self::UnknownMagic(id) => write!(f, "magic {id} is not in content.magic"),
        }
    }
}

fn problem(
    table: &'static str,
    nation: Nation,
    character_class: CharacterClass,
    problem: StartTemplateProblem,
) -> ContentError {
    ContentError::StartTemplate {
        table,
        nation: i32::from(u8::from(nation)),
        character_class: i32::from(u8::from(character_class)),
        problem,
    }
}

/// Size of a start container, as the `inventory_slot_slot_number_check` of `game.inventory_slot` (K58);
/// `None` for a container a start item cannot go to (the bank is the account's, K57).
fn start_container_size(container: ELogTimingProcessSourceType) -> Option<i32> {
    ro_db::CHARACTER_CONTAINERS
        .iter()
        .find(|(code, _)| *code == i16::from(u8::from(container)))
        .map(|(_, size)| *size)
}

/// The checks of `character_new_value.md` and `character_new_item.md` section 3 (the magic of the skill
/// bar is checked by the loader's query). Equipment rows are accepted without an equip-rule check until
/// the equipment rules exist (K101). Item rows of pairs that are not creatable are never read and are
/// not checked: the K284 seed (content 0179) names items of the import, and before the first import no
/// pair is creatable (`content.class_start` and `content.item` are imported together).
pub(crate) fn check_start_templates(
    classes: &ClassTable,
    items: &ItemTable,
    templates: &StartTemplateTable,
) -> Result<(), ContentError> {
    const VALUE: &str = "character_new_value";
    const ITEM: &str = "character_new_item";
    for start in classes.starts() {
        if !templates.has_value(start.nation, start.character_class) {
            return Err(problem(
                VALUE,
                start.nation,
                start.character_class,
                StartTemplateProblem::MissingValueRow,
            ));
        }
    }
    for v in templates.values() {
        let fail = |p| problem(VALUE, v.nation, v.character_class, p);
        let has_premium = v.premium_type != EPremiumType::None;
        if has_premium != (v.premium_hours != 0) {
            return Err(fail(StartTemplateProblem::PremiumTypeAndHoursDisagree));
        }
        if has_premium {
            return Err(fail(StartTemplateProblem::PremiumNotAvailable));
        }
        if v.clan_id.is_some() {
            return Err(fail(StartTemplateProblem::ClanNotAvailable));
        }
    }
    let creatable: BTreeSet<Pair> = classes
        .starts()
        .map(|s| pair(s.nation, s.character_class))
        .collect();
    for row in templates
        .all_items()
        .filter(|row| creatable.contains(&pair(row.nation, row.character_class)))
    {
        let fail = |p| problem(ITEM, row.nation, row.character_class, p);
        let size = start_container_size(row.container)
            .ok_or_else(|| fail(StartTemplateProblem::ContainerNotForStart(row.container)))?;
        if !(0..size).contains(&row.slot_number) {
            return Err(fail(StartTemplateProblem::SlotOutOfRange {
                container: row.container,
                slot_number: row.slot_number,
            }));
        }
        let item = items
            .item(row.item_id)
            .ok_or_else(|| fail(StartTemplateProblem::UnknownItem(row.item_id)))?;
        if item.countable == COUNTABLE_CURRENCY {
            return Err(fail(StartTemplateProblem::CurrencyItem(row.item_id)));
        }
        if item.countable == COUNTABLE_SINGLE && row.amount != 1 {
            return Err(fail(StartTemplateProblem::SingleItemAmount {
                item_id: row.item_id,
                amount: row.amount,
            }));
        }
        if let Some(duration) = row.duration
            && duration > item.duration
        {
            return Err(fail(StartTemplateProblem::DurationAboveItem {
                item_id: row.item_id,
                duration,
                maximum: item.duration,
            }));
        }
        let flag = i16::from(u8::from(row.item_flag));
        if ro_db::FORBIDDEN_NEW_ITEM_FLAGS.contains(&flag) {
            return Err(fail(StartTemplateProblem::ForbiddenItemFlag(row.item_flag)));
        }
    }
    Ok(())
}
