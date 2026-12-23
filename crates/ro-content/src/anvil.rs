//! The upgrade anvils of the levels (`content.map_anvil`, Phase 4 Task 26, K197;
//! `docs/data/tables/map_anvil.md`): a placed `Bp_Anvil_C` or a subclass, by level and actor name, with
//! the location of its root component. An upgrade needs one within reach.

use std::collections::BTreeMap;

use glam::Vec3;

/// One placed anvil.
#[derive(Debug, Clone, PartialEq)]
pub struct Anvil {
    /// The actor name in the level, as the network path names it (`DorionAnvil_2`).
    pub actor_name: String,
    /// The world location of its root component, in cm.
    pub location_cm: Vec3,
}

/// The anvils of every level, each list in actor-name order.
#[derive(Debug, Clone, Default)]
pub struct AnvilTable {
    by_level: BTreeMap<String, Vec<Anvil>>,
}

impl AnvilTable {
    /// The table of `(level_path, anvil)` rows.
    pub fn new(rows: impl IntoIterator<Item = (String, Anvil)>) -> Self {
        let mut by_level: BTreeMap<String, Vec<Anvil>> = BTreeMap::new();
        for (level, anvil) in rows {
            by_level.entry(level).or_default().push(anvil);
        }
        for anvils in by_level.values_mut() {
            anvils.sort_by(|a, b| a.actor_name.cmp(&b.actor_name));
        }
        Self { by_level }
    }

    /// The anvils of the level `level_path`; empty for a level without one.
    pub fn of_level(&self, level_path: &str) -> &[Anvil] {
        self.by_level.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// The levels that have anvils.
    pub fn levels(&self) -> impl Iterator<Item = &str> {
        self.by_level.keys().map(String::as_str)
    }

    /// Number of anvils.
    pub fn len(&self) -> usize {
        self.by_level.values().map(Vec::len).sum()
    }

    /// Whether no level has an anvil.
    pub fn is_empty(&self) -> bool {
        self.by_level.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Anvil, AnvilTable};
    use glam::Vec3;

    fn anvil(name: &str) -> Anvil {
        Anvil {
            actor_name: name.to_owned(),
            location_cm: Vec3::ZERO,
        }
    }

    #[test]
    fn anvils_are_kept_per_level_in_name_order() {
        let table = AnvilTable::new([
            ("/Game/A".to_owned(), anvil("B")),
            ("/Game/A".to_owned(), anvil("A")),
            ("/Game/B".to_owned(), anvil("C")),
        ]);
        let names = |level| -> Vec<&str> {
            table
                .of_level(level)
                .iter()
                .map(|a| a.actor_name.as_str())
                .collect()
        };
        assert_eq!(names("/Game/A"), ["A", "B"]);
        assert_eq!(names("/Game/B"), ["C"]);
        assert!(names("/Game/C").is_empty());
        assert_eq!((table.len(), table.levels().count()), (3, 2));
    }
}
