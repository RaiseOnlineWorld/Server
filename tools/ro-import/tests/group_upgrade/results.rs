//! Which item an upgrade gives (`docs/data/tables/upgrade_rate.md` section 7d), measured on the imported
//! items. No table and no client code names the result: the client reads grade and sub grade from the
//! item name, and the server sends the new number. The rule is pinned here for every item an upgrade row
//! can take; Task 11b builds its lookup by it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::common::shared::ImportedGroup;
use super::common::texts;

/// An item whose name carries a grade.
struct Graded {
    id: i64,
    /// The name before the grade, in lower case, white space folded.
    family: String,
    grade: u32,
    sub_grade: u32,
    class: i64,
    kind: i64,
    effect1: i64,
    /// Which of the five stat bonuses are above 0.
    stats: [bool; 5],
}

/// `Sunshard (+7.1)` as its family, grade and sub grade.
fn parse_name(name: &str) -> Option<(String, u32, u32)> {
    let (family, rest) = name.split_once("(+")?;
    let (grade, _) = rest.split_once(')')?;
    let (grade, sub_grade) = grade.split_once('.').unwrap_or((grade, "0"));
    let family = family.split_whitespace().collect::<Vec<_>>().join(" ");
    Some((
        family.to_lowercase(),
        grade.parse().ok()?,
        sub_grade.parse().ok()?,
    ))
}

/// What settled a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum By {
    Name,
    Stats,
    Effect1,
    Nothing,
    StillSeveral,
}

type Key = (String, u32, u32, i64, i64);

struct Items {
    all: Vec<Graded>,
    by_key: HashMap<Key, Vec<usize>>,
}

impl Items {
    async fn load(group: &ImportedGroup) -> Self {
        let rows = texts(
            group.db.pool(),
            "SELECT concat_ws('|', item_id, item_class, kind, effect1, strength_bonus, stamina_bonus, \
             dexterity_bonus, intelligence_bonus, charisma_bonus, name) FROM content.item",
        )
        .await;
        let all: Vec<Graded> = rows
            .iter()
            .filter_map(|row| {
                let fields: Vec<&str> = row.splitn(10, '|').collect();
                let number = |i: usize| fields[i].parse::<i64>().unwrap();
                let (family, grade, sub_grade) = parse_name(fields[9])?;
                Some(Graded {
                    id: number(0),
                    family,
                    grade,
                    sub_grade,
                    class: number(1),
                    kind: number(2),
                    effect1: number(3),
                    stats: std::array::from_fn(|i| number(4 + i) > 0),
                })
            })
            .collect();
        let mut by_key: HashMap<Key, Vec<usize>> = HashMap::new();
        for (index, item) in all.iter().enumerate() {
            let key = (
                item.family.clone(),
                item.grade,
                item.sub_grade,
                item.class,
                item.kind,
            );
            by_key.entry(key).or_default().push(index);
        }
        Self { all, by_key }
    }

    /// The item of the same family and kind at `grade`.`sub_grade` in `class`. Several: the one with
    /// the same stats; still several: the one that `effect1` links with `item`.
    fn result(&self, item: &Graded, grade: u32, sub_grade: u32, class: i64) -> (Option<i64>, By) {
        let key = (item.family.clone(), grade, sub_grade, class, item.kind);
        let found: Vec<&Graded> = self
            .by_key
            .get(&key)
            .into_iter()
            .flatten()
            .map(|index| &self.all[*index])
            .collect();
        match found.as_slice() {
            [] => return (None, By::Nothing),
            [one] => return (Some(one.id), By::Name),
            _ => {}
        }
        let same_stats: Vec<&Graded> = found
            .iter()
            .copied()
            .filter(|other| other.stats == item.stats)
            .collect();
        if let [one] = same_stats.as_slice() {
            return (Some(one.id), By::Stats);
        }
        let linked: Vec<&Graded> = same_stats
            .iter()
            .copied()
            .filter(|other| other.effect1 == item.id || item.effect1 == other.id)
            .collect();
        match linked.as_slice() {
            [one] => (Some(one.id), By::Effect1),
            _ => (None, By::StillSeveral),
        }
    }

    /// Whether the number `id` is this item at another grade: family, class, kind.
    fn is_ladder_step(&self, item: &Graded, id: i64, grade: u32, sub_grade: u32) -> bool {
        self.all.iter().any(|other| {
            other.id == id
                && (other.grade, other.sub_grade) == (grade, sub_grade)
                && (other.class, other.kind) == (item.class, item.kind)
                // `Supreme Ring` and `SupremeRing` are one item
                && other.family.replace(' ', "") == item.family.replace(' ', "")
        })
    }
}

const JEWELRY: std::ops::RangeInclusive<i64> = 91..=94;
const TOOLS: std::ops::RangeInclusive<i64> = 150..=157;

/// The last sub grade of a refined main grade: +7.4, +8.6, +9.10.
fn last_sub_grade(grade: u32) -> u32 {
    match grade {
        7 => 4,
        8 => 6,
        _ => 10,
    }
}

fn counted(results: &[(i64, Option<i64>, By)]) -> BTreeMap<By, usize> {
    let mut counts = BTreeMap::new();
    for (_, _, by) in results {
        *counts.entry(*by).or_insert(0) += 1;
    }
    counts
}

/// The names of the items without a result.
fn without_result(items: &Items, results: &[(i64, Option<i64>, By)]) -> BTreeSet<String> {
    results
        .iter()
        .filter(|(_, result, _)| result.is_none())
        .map(|(id, _, _)| {
            let item = items.all.iter().find(|item| item.id == *id).unwrap();
            item.family.clone()
        })
        .collect()
}

pub async fn every_upgradeable_item_has_one_result(group: &ImportedGroup) {
    let items = Items::load(group).await;
    // vacuum guard
    assert_eq!(items.all.len(), 20760);
    let by_id: HashMap<i64, &Graded> = items.all.iter().map(|item| (item.id, item)).collect();
    let next = |item: &Graded| by_id.get(&(item.id + 1)).copied();

    // anvil: the next number is the next grade
    let anvil: Vec<&Graded> = items
        .all
        .iter()
        .filter(|i| [1, 2, 3, 33, 36, 39].contains(&i.class) && !JEWELRY.contains(&i.kind))
        .filter(|i| (1..=9).contains(&i.grade) && i.sub_grade == 0)
        .collect();
    let holds = anvil.iter().filter(|i| {
        next(i).is_some_and(|n| {
            (n.grade, n.sub_grade, n.class, n.kind) == (i.grade + 1, 0, i.class, i.kind)
                && n.family == i.family
        })
    });
    assert_eq!((anvil.len(), holds.count()), (8973, 8973));

    // accessories: one number up or down
    let jewelry: Vec<&Graded> = items
        .all
        .iter()
        .filter(|i| JEWELRY.contains(&i.kind) && [2, 3, 34].contains(&i.class))
        .collect();
    let up: Vec<_> = jewelry
        .iter()
        .filter(|i| i.grade < if i.class == 2 { 3 } else { 5 })
        .collect();
    let down: Vec<_> = jewelry.iter().filter(|i| i.grade >= 2).collect();
    let up_holds = up
        .iter()
        .filter(|i| items.is_ladder_step(i, i.id + 1, i.grade + 1, 0));
    let down_holds = down
        .iter()
        .filter(|i| items.is_ladder_step(i, i.id - 1, i.grade - 1, 0));
    assert_eq!((up.len(), up_holds.count()), (482, 482));
    assert_eq!((down.len(), down_holds.count()), (482, 482));

    // the refined ladder +7.1 .. +9.10, +10: the next number too
    let refined: Vec<&Graded> = items
        .all
        .iter()
        .filter(|i| [5, 35].contains(&i.class) && i.sub_grade > 0)
        .collect();
    let holds = refined.iter().filter(|i| {
        let step = if i.sub_grade < last_sub_grade(i.grade) {
            (i.grade, i.sub_grade + 1)
        } else if i.grade == 9 {
            (10, 0)
        } else {
            (i.grade + 1, 1)
        };
        next(i).is_some_and(|n| {
            (n.grade, n.sub_grade) == step
                && (&n.family, n.class, n.kind) == (&i.family, i.class, i.kind)
        })
    });
    assert_eq!((refined.len(), holds.count()), (9500, 9500));

    // refinement: the first sub grade of the same grade in the refined class
    let refinement: Vec<(i64, Option<i64>, By)> = items
        .all
        .iter()
        .filter(|i| [3, 33].contains(&i.class) && i.grade >= 7)
        .filter(|i| !JEWELRY.contains(&i.kind) && !TOOLS.contains(&i.kind))
        .map(|i| {
            let sub_grade = u32::from(i.grade < 10);
            let class = if i.class == 3 { 5 } else { 35 };
            let (result, by) = items.result(i, i.grade, sub_grade, class);
            (i.id, result, by)
        })
        .collect();
    assert_eq!(
        counted(&refinement),
        BTreeMap::from([
            (By::Name, 1248),
            (By::Stats, 620),
            (By::Effect1, 16),
            (By::Nothing, 36),
        ])
    );
    assert_eq!(
        without_result(&items, &refinement),
        [
            "e axe",
            "e bow",
            "e dagger",
            "e long spear",
            "e mace",
            "e shiled",
            "e spear",
            "e staff",
            "e sword"
        ]
        .map(str::to_owned)
        .into()
    );
    let targets: BTreeSet<i64> = refinement.iter().filter_map(|(_, r, _)| *r).collect();
    assert_eq!(targets.len(), 1884, "no two items refine into the same one");

    // restoration: back to the grade without a sub grade
    let restoration: Vec<(i64, Option<i64>, By)> = refined
        .iter()
        .filter(|i| i.sub_grade == 1)
        .map(|i| {
            let class = if i.class == 5 { 3 } else { 33 };
            let (result, by) = items.result(i, i.grade, 0, class);
            (i.id, result, by)
        })
        .collect();
    assert_eq!(
        counted(&restoration),
        BTreeMap::from([
            (By::Name, 936),
            (By::Stats, 465),
            (By::Effect1, 12),
            (By::Nothing, 12),
        ])
    );
    assert_eq!(
        without_result(&items, &restoration),
        [
            "enhanced ruby axe",
            "test dagger",
            "test pole arm",
            "test shield"
        ]
        .map(str::to_owned)
        .into()
    );
    // refining and restoring gives the first item again
    let back: HashMap<i64, i64> = restoration
        .iter()
        .filter_map(|(id, result, _)| Some((*id, (*result)?)))
        .collect();
    let round_trips = refinement
        .iter()
        .filter(|(id, result, _)| result.and_then(|r| back.get(&r)) == Some(id))
        .count();
    assert_eq!((back.len(), round_trips), (1413, 1413));

    // K188: a gathering tool has no refined class, so 904 start chances became 888
    assert!(
        !items
            .all
            .iter()
            .any(|i| TOOLS.contains(&i.kind) && [5, 35, 38, 41].contains(&i.class))
    );
}
