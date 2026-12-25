//! What a level's client loads beside the level, and what the level forbids (Phase 5 Task 5c):
//! `content.map_sublevel` and `content.map_level_setting.is_teleport_skill`. Only Narun Tower has rows
//! of either kind in build 2026-12-04 (`docs/phase-5/narun-tower.md`).

use std::collections::{BTreeMap, BTreeSet};

/// The streaming sublevels of the levels and the levels without teleport skills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelRuleTable {
    sublevels: BTreeMap<String, Vec<String>>,
    without_teleport_skills: BTreeSet<String>,
}

impl LevelRuleTable {
    /// The table of `(level_path, package_name)` rows and of the level names (`WordName`: the last part
    /// of a level's path) whose `isTeleportSkill` is false.
    pub fn new(
        sublevels: impl IntoIterator<Item = (String, String)>,
        without_teleport_skills: impl IntoIterator<Item = String>,
    ) -> Self {
        let mut by_level: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (level, package) in sublevels {
            by_level.entry(level).or_default().push(package);
        }
        Self {
            sublevels: by_level,
            without_teleport_skills: without_teleport_skills.into_iter().collect(),
        }
    }

    /// The packages of the level's streaming sublevels; empty for a level without any.
    pub fn sublevels(&self, level_path: &str) -> &[String] {
        self.sublevels.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// Whether the level allows teleport skills. A level without a row does: every row of the client
    /// but one says so.
    pub fn allows_teleport_skills(&self, level_path: &str) -> bool {
        let name = level_path.rsplit('/').next().unwrap_or(level_path);
        !self.without_teleport_skills.contains(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_found_by_its_path_and_by_the_last_part_of_it() {
        let tower = "/Game/Maps/NarunTower/L_NarunTower";
        let table = LevelRuleTable::new(
            [
                (tower.to_owned(), "/Game/A".to_owned()),
                (tower.to_owned(), "/Game/B".to_owned()),
            ],
            ["L_NarunTower".to_owned()],
        );
        assert_eq!(table.sublevels(tower), ["/Game/A", "/Game/B"]);
        assert!(table.sublevels("/Game/Maps/Dorion/L_Dorion").is_empty());
        assert!(!table.allows_teleport_skills(tower));
        assert!(table.allows_teleport_skills("/Game/Maps/Dorion/L_Dorion"));
        assert!(table.allows_teleport_skills("/Game/Maps/NarunTower/L_NarunTowerOld"));
    }
}
