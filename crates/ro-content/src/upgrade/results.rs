//! Which item an upgrade gives (`docs/data/tables/upgrade_rate.md` §7d, §7e). No table and no client
//! code names the result: the client reads the grade from the item's name, and the server sends the
//! new number.
//!
//! - A step of a ladder (the anvil, the refined ladder, an accessory up or down) is the next or the
//!   previous item number, taken only when that item is the same name, class and kind at the next or
//!   previous grade.
//! - A refinement, a restoration: the item of the same name and kind at the same grade in the other
//!   class; several: the one with the same stats; still several: the one `effect1` links.
//! - An enchant (guessed, §7e, Q-UP-8): the item of the same name, grade, class and kind that has
//!   exactly the scroll's stat. Only an item without a stat is enchanted.
//!
//! Everything is computed once from the loaded items; an operation that finds no item, or still
//! finds several, has no result.

use std::collections::{HashMap, HashSet};

use ro_util::ItemId;

use crate::item::{Item, ItemDef, ItemTable};

use super::UpgradeGroup;

/// The class pairs of a refinement: plain, refined (`EItemClassQuality`: epic 3 and 5, unique 33 and
/// 35, legendary 36 and 38, mythic 39 and 41).
const REFINED_CLASSES: [(i32, i32); 4] = [(3, 5), (33, 35), (36, 38), (39, 41)];

/// The lowest grade a refinement takes: the refined ladder starts at +7.1.
const FIRST_REFINED_GRADE: i32 = 7;
/// The top grade, which has no sub grades.
const TOP_GRADE: i32 = 10;

/// The stat an enchant scroll gives, by the name of the scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnchantStat {
    /// "Strength": `strength_bonus`.
    Strength,
    /// "Health": `stamina_bonus`.
    Health,
    /// "Dexterity": `dexterity_bonus`.
    Dexterity,
    /// "Intelligence": `intelligence_bonus`; the client offers no such scroll.
    Intelligence,
    /// "Magic": `charisma_bonus`.
    Magic,
}

/// Which of the five stat bonuses of an item are above 0: strength, stamina, dexterity,
/// intelligence, charisma.
type Stats = [bool; 5];

impl EnchantStat {
    /// Every stat with the stats of an item that has it alone.
    const ALONE: [(Self, Stats); 5] = [
        (Self::Strength, [true, false, false, false, false]),
        (Self::Health, [false, true, false, false, false]),
        (Self::Dexterity, [false, false, true, false, false]),
        (Self::Intelligence, [false, false, false, true, false]),
        (Self::Magic, [false, false, false, false, true]),
    ];

    /// The stat `name` names in its last brackets ("Common Enchant Scroll (Strength)").
    pub fn of_scroll_name(name: &str) -> Option<Self> {
        let (_, rest) = name.rsplit_once('(')?;
        match rest.split_once(')')?.0 {
            "Strength" => Some(Self::Strength),
            "Health" => Some(Self::Health),
            "Dexterity" => Some(Self::Dexterity),
            "Intelligence" => Some(Self::Intelligence),
            "Magic" => Some(Self::Magic),
            _ => None,
        }
    }
}

fn stats_of(item: &Item) -> Stats {
    [
        item.strength_bonus,
        item.stamina_bonus,
        item.dexterity_bonus,
        item.intelligence_bonus,
        item.charisma_bonus,
    ]
    .map(|bonus| bonus > 0)
}

/// `Sunshard (+7.1)` as its family, grade and sub grade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GradedName {
    /// The name before the grade, in lower case, white space folded.
    pub(super) family: String,
    pub(super) grade: i32,
    pub(super) sub_grade: i32,
}

/// The grade in an item's name; `None` for a name without one.
pub(super) fn graded_name(name: &str) -> Option<GradedName> {
    let (family, rest) = name.split_once("(+")?;
    let (grade, _) = rest.split_once(')')?;
    let (grade, sub_grade) = grade.split_once('.').unwrap_or((grade, "0"));
    Some(GradedName {
        family: folded(family),
        grade: grade.parse().ok()?,
        sub_grade: sub_grade.parse().ok()?,
    })
}

fn folded(family: &str) -> String {
    family
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The name of an item as a step of a ladder: an accessory below its first grade has no number in its
/// name and is grade 0.
fn step_of(def: &ItemDef) -> GradedName {
    graded_name(&def.item.name).unwrap_or_else(|| GradedName {
        family: folded(&def.item.name),
        grade: 0,
        sub_grade: 0,
    })
}

/// How many results of each kind were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResultCounts {
    /// Items the anvil or the refined ladder raises.
    pub raised: usize,
    /// Accessories with a higher grade (as many have a lower one).
    pub accessories: usize,
    /// Refinements.
    pub refined: usize,
    /// Restorations.
    pub restored: usize,
    /// Enchants: pairs of an item and a stat.
    pub enchanted: usize,
}

/// An item with its grade.
type Found = (ItemId, i32);

/// The result items, each with its grade.
#[derive(Debug, Default)]
pub(super) struct Results {
    raised: HashMap<ItemId, Found>,
    lowered: HashMap<ItemId, Found>,
    refined: HashMap<ItemId, Found>,
    restored: HashMap<ItemId, Found>,
    enchanted: HashMap<(ItemId, EnchantStat), Found>,
    /// The step below every step of a ladder (the inverse of `raised`, every group).
    previous: HashMap<ItemId, ItemId>,
    /// The items at grade 1 (no sub grade) that start a ladder.
    first_grades: HashSet<ItemId>,
}

/// Family, grade, sub grade, class, kind.
type Key = (String, i32, i32, i32, i32);

/// An armor, weapon or tool whose name carries a grade.
struct Graded<'a> {
    def: &'a ItemDef,
    name: GradedName,
    stats: Stats,
}

impl<'a> Graded<'a> {
    fn of(def: &'a ItemDef) -> Option<Self> {
        UpgradeGroup::of_kind(def.item.kind).filter(|g| *g != UpgradeGroup::Accessory)?;
        Some(Self {
            def,
            name: graded_name(&def.item.name)?,
            stats: stats_of(&def.item),
        })
    }

    /// The key of this item at another sub grade and class.
    fn key(&self, sub_grade: i32, class: i32) -> Key {
        (
            self.name.family.clone(),
            self.name.grade,
            sub_grade,
            class,
            self.def.item.kind,
        )
    }

    fn own_key(&self) -> Key {
        self.key(self.name.sub_grade, self.def.gear.quality)
    }

    fn id(&self) -> ItemId {
        self.def.item.item_id
    }
}

/// The graded items with their index by [`Key`].
struct GradedItems<'a> {
    all: Vec<Graded<'a>>,
    by_key: HashMap<Key, Vec<usize>>,
    /// The `effect1` values of the graded items.
    links: HashMap<ItemId, i32>,
}

impl<'a> GradedItems<'a> {
    fn new(items: &'a ItemTable, links: &[(ItemId, i32)]) -> Self {
        let all: Vec<Graded<'a>> = items.iter().filter_map(Graded::of).collect();
        let mut by_key: HashMap<Key, Vec<usize>> = HashMap::new();
        for (index, item) in all.iter().enumerate() {
            by_key.entry(item.own_key()).or_default().push(index);
        }
        Self {
            all,
            by_key,
            links: links.iter().copied().collect(),
        }
    }

    fn at(&self, key: &Key) -> Vec<&Graded<'a>> {
        self.by_key
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|index| self.all.get(*index))
            .collect()
    }

    /// The one item at `key` that `item` becomes: the only one, else the only one with the same stats,
    /// else the only one of those that `effect1` links with it (from either side).
    fn one_at(&self, key: &Key, item: &Graded<'_>) -> Option<ItemId> {
        let mut found = self.at(key);
        if found.len() > 1 {
            found.retain(|other| other.stats == item.stats);
        }
        if found.len() > 1 {
            let names = |from: ItemId, to: ItemId| self.links.get(&from) == Some(&to.0);
            found.retain(|other| names(other.id(), item.id()) || names(item.id(), other.id()));
        }
        match found.as_slice() {
            [one] => Some(one.id()),
            _ => None,
        }
    }
}

/// Whether `next` is the step after `step` on its ladder: the next sub grade, or the next grade at its
/// beginning (+3 → +4, +7.4 → +8.1, +9.10 → +10).
fn follows(step: &GradedName, next: &GradedName) -> bool {
    if next.grade == step.grade {
        return step.sub_grade > 0 && next.sub_grade == step.sub_grade.saturating_add(1);
    }
    let first_sub_grade = i32::from(step.sub_grade > 0 && next.grade < TOP_GRADE);
    next.grade == step.grade.saturating_add(1) && next.sub_grade == first_sub_grade
}

/// Whether two items are one item at two grades: the name ("Supreme Ring" and "SupremeRing" are one),
/// the class and the kind.
fn one_ladder(a: (&ItemDef, &GradedName), b: (&ItemDef, &GradedName)) -> bool {
    let bare = |name: &GradedName| name.family.replace(' ', "");
    a.0.gear.quality == b.0.gear.quality && a.0.item.kind == b.0.item.kind && bare(a.1) == bare(b.1)
}

impl Results {
    /// The results of `items`; `links` are the `effect1` values of the graded items.
    pub(super) fn new(items: &ItemTable, links: &[(ItemId, i32)]) -> Self {
        let graded = GradedItems::new(items, links);
        let mut out = Self::default();
        out.ladders(items);
        for item in &graded.all {
            out.class_change(item, &graded);
            out.enchants(item, &graded);
        }
        out
    }

    /// The next and, for an accessory, the previous item number of every item.
    fn ladders(&mut self, items: &ItemTable) {
        for def in items.iter() {
            let Some(group) = UpgradeGroup::of_kind(def.item.kind) else {
                continue;
            };
            let id = def.item.item_id;
            let Some(next) = id.0.checked_add(1).and_then(|n| items.get(ItemId(n))) else {
                continue;
            };
            let (step, next_step) = (step_of(def), step_of(next));
            if !follows(&step, &next_step) || !one_ladder((def, &step), (next, &next_step)) {
                continue;
            }
            let next_id = next.item.item_id;
            self.raised.insert(id, (next_id, next_step.grade));
            self.previous.insert(next_id, id);
            if step.grade == 1 && step.sub_grade == 0 {
                self.first_grades.insert(id);
            }
            if group == UpgradeGroup::Accessory {
                self.lowered.insert(next_id, (id, step.grade));
            }
        }
    }

    /// The refinement of a plain item and the restoration of a first refined step.
    fn class_change(&mut self, item: &Graded<'_>, graded: &GradedItems<'_>) {
        let class = item.def.gear.quality;
        let grade = item.name.grade;
        if let Some((_, refined)) = REFINED_CLASSES.iter().find(|(plain, _)| *plain == class)
            && item.name.sub_grade == 0
            && grade >= FIRST_REFINED_GRADE
        {
            let sub_grade = i32::from(grade < TOP_GRADE);
            if let Some(result) = graded.one_at(&item.key(sub_grade, *refined), item) {
                self.refined.insert(item.id(), (result, grade));
            }
        }
        if let Some((plain, _)) = REFINED_CLASSES
            .iter()
            .find(|(_, refined)| *refined == class)
            && item.name.sub_grade == 1
            && let Some(result) = graded.one_at(&item.key(0, *plain), item)
        {
            self.restored.insert(item.id(), (result, grade));
        }
    }

    /// The enchants of an item without a stat.
    fn enchants(&mut self, item: &Graded<'_>, graded: &GradedItems<'_>) {
        if item.stats.contains(&true) {
            return;
        }
        let found = graded.at(&item.own_key());
        for (stat, alone) in EnchantStat::ALONE {
            let mut with_stat = found.iter().filter(|other| other.stats == alone);
            if let (Some(one), None) = (with_stat.next(), with_stat.next()) {
                self.enchanted
                    .insert((item.id(), stat), (one.id(), item.name.grade));
            }
        }
    }

    pub(super) fn raised(&self, item: ItemId) -> Option<Found> {
        self.raised.get(&item).copied()
    }

    pub(super) fn lowered(&self, item: ItemId) -> Option<Found> {
        self.lowered.get(&item).copied()
    }

    pub(super) fn refined(&self, item: ItemId) -> Option<Found> {
        self.refined.get(&item).copied()
    }

    pub(super) fn restored(&self, item: ItemId) -> Option<Found> {
        self.restored.get(&item).copied()
    }

    pub(super) fn enchanted(&self, item: ItemId, stat: EnchantStat) -> Option<Found> {
        self.enchanted.get(&(item, stat)).copied()
    }

    /// The +1 form of `item` (K412 (3)): down its ladder to grade 1; a refined step goes down its refined steps and
    /// is restored to its plain form at the first one, then goes on down. `None` when no plain +1 is reached.
    pub(super) fn first_grade(&self, item: ItemId) -> Option<ItemId> {
        let mut at = item;
        // Every step goes one item down or back to the plain class; more steps than there are links is a loop.
        let most = self
            .previous
            .len()
            .saturating_add(self.restored.len())
            .saturating_add(1);
        for _ in 0..most {
            if self.first_grades.contains(&at) {
                return Some(at);
            }
            at = match self.previous.get(&at) {
                Some(below) => *below,
                None => self.restored.get(&at)?.0,
            };
        }
        None
    }

    pub(super) fn counts(&self) -> ResultCounts {
        ResultCounts {
            raised: self.raised.len().saturating_sub(self.lowered.len()),
            accessories: self.lowered.len(),
            refined: self.refined.len(),
            restored: self.restored.len(),
            enchanted: self.enchanted.len(),
        }
    }
}
