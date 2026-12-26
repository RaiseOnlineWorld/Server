//! Which edits the content is sound with, when it is not sound with all of them.

use super::layer::{AsideReason, Overrides, SetAside, StoredOverride, cells_of};
use super::table::Cell;
use super::value::CellValue;

type Edit = (Cell, CellValue);

/// Finds the edits that break a rule by halving. The caller loads the content over [`Self::trial`] and says
/// how that went, until there is no trial left. The last trial that passed holds every edit that stays.
///
/// First comes everything together, which is the only load of a sound content. If it fails, the content is
/// loaded without any edit: a fault of the imported tables must not be blamed on an edit. After that the
/// edits come back group by group, the oldest first, so `n` edits with `k` bad ones take about
/// `k * log2(n)` loads more.
#[derive(Debug)]
pub(crate) struct Sieve {
    /// The next trial.
    trial: Option<Overrides>,
    /// What passed so far.
    accepted: Overrides,
    /// The edits the trial has beyond `accepted`.
    group: Vec<Edit>,
    /// Those still to come, the next one last.
    waiting: Vec<Vec<Edit>>,
    /// Whether everything together has failed.
    split: bool,
    set_aside: Vec<SetAside>,
}

impl Sieve {
    /// The enabled ones of `stored`, which is in the order the edits were made. Those that fit no table or
    /// column are set aside at once.
    pub(crate) fn new(stored: &[StoredOverride]) -> Self {
        let (all, set_aside) = Overrides::from_stored(stored);
        Self {
            trial: Some(all),
            accepted: Overrides::default(),
            group: cells_of(stored),
            waiting: Vec::new(),
            split: false,
            set_aside,
        }
    }

    /// The edits to load with next; `None` once every edit is decided.
    pub(crate) fn trial(&self) -> Option<&Overrides> {
        self.trial.as_ref()
    }

    /// The content was sound with the trial.
    pub(crate) fn passed(&mut self) {
        if let Some(trial) = self.trial.take() {
            self.accepted = trial;
        }
        self.next();
    }

    /// The content broke a rule with the trial: `problem`.
    pub(crate) fn failed(&mut self, problem: &str) {
        let group = std::mem::take(&mut self.group);
        let is_first = !std::mem::replace(&mut self.split, true);
        match group.as_slice() {
            [(cell, _)] if !is_first => self
                .set_aside
                .push(SetAside::of(*cell, AsideReason::Rule(problem.to_owned()))),
            [one] => self.waiting.push(vec![*one]),
            more => {
                let (older, newer) = more.split_at(more.len() / 2);
                self.waiting.push(newer.to_vec());
                self.waiting.push(older.to_vec());
            }
        }
        if is_first {
            // The imported tables alone.
            self.waiting.push(Vec::new());
        }
        self.next();
    }

    /// What was set aside, with its reason.
    pub(crate) fn into_set_aside(self) -> Vec<SetAside> {
        self.set_aside
    }

    fn next(&mut self) {
        self.trial = self.waiting.pop().map(|group| {
            let trial = self.accepted.plus(&group);
            self.group = group;
            trial
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overrides::{EditTable, RowKey};
    use serde_json::json;

    fn edits(count: i32) -> Vec<StoredOverride> {
        (1..=count)
            .map(|item| StoredOverride {
                id: i64::from(item),
                table_name: "item".to_owned(),
                row_key: json!({ "item_id": item }),
                column_name: "damage".to_owned(),
                value: json!(item),
                is_enabled: true,
            })
            .collect()
    }

    fn has(trial: &Overrides, item: i32) -> bool {
        let cell = Cell {
            table: EditTable::Item,
            row: RowKey::one(item),
            column: "damage",
        };
        trial.get(cell).is_some()
    }

    /// Runs the sieve with `rule`: the items whose edits stay, those set aside, and the loads it took.
    fn sift(count: i32, rule: impl Fn(&Overrides) -> bool) -> (Vec<i32>, Vec<i64>, usize) {
        let mut sieve = Sieve::new(&edits(count));
        let (mut last, mut loads) = (None, 0);
        while let Some(trial) = sieve.trial() {
            loads += 1;
            assert!(loads < 1_000, "it ends");
            if rule(trial) {
                last = Some(trial.clone());
                sieve.passed();
            } else {
                assert!(!trial.is_empty(), "the import is sound here");
                sieve.failed("a rule");
            }
        }
        let last = last.unwrap();
        let aside = sieve.into_set_aside();
        assert!(
            aside
                .iter()
                .all(|a| a.reason == AsideReason::Rule("a rule".to_owned()))
        );
        (
            (1..=count).filter(|item| has(&last, *item)).collect(),
            aside
                .iter()
                .map(|a| a.row_key["item_id"].as_i64().unwrap())
                .collect(),
            loads,
        )
    }

    #[test]
    fn a_sound_content_is_loaded_once() {
        assert_eq!(sift(0, |_| true), (vec![], vec![], 1));
        assert_eq!(sift(3, |_| true), (vec![1, 2, 3], vec![], 1));
    }

    #[test]
    fn only_the_edits_that_break_a_rule_go() {
        assert_eq!(sift(1, |t| !has(t, 1)), (vec![], vec![1], 3));
        let (stay, aside, loads) = sift(100, |t| !has(t, 7) && !has(t, 64));
        assert_eq!(stay.len(), 98);
        assert_eq!(aside, [7, 64]);
        assert!(loads < 35, "{loads} loads");
        assert_eq!(sift(4, |t| t.is_empty()), (vec![], vec![1, 2, 3, 4], 8));
    }

    /// Two edits that only break a rule together: the older one stays.
    #[test]
    fn of_two_edits_that_do_not_go_together_the_later_one_goes() {
        let (stay, aside, _) = sift(10, |t| !(has(t, 3) && has(t, 9)));
        assert_eq!(stay, [1, 2, 3, 4, 5, 6, 7, 8, 10]);
        assert_eq!(aside, [9]);
    }
}
