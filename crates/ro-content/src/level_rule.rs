//! What a level's client loads beside the level, and what the level forbids (Phase 5 Task 5c):
//! `content.map_sublevel` and `content.map_level_setting.is_teleport_skill`. Only Narun Tower has rows
//! of either kind in build 2026-12-04 (`docs/phase-5/narun-tower.md`).
//!
//! **The two position columns** (P9-532): the client never reads `IsResetPosition` or `IsAlwaysSpawnTown`
//! (`re-p6c11-p8t1-3-live-reflection.md`). `IsAlwaysSpawnTown` is used by its name (K404 (3), `guessed`): a level
//! where it is true revives a dead player in town only (L_RiseOfChampions). `IsResetPosition` is loaded and used by
//! nothing: K406 (official play) says a player who logs out and back in continues where it left on every map, so it
//! does not choose the login place, and its meaning stays open (true in build 2026-12-23 on every row but
//! L_ClanDungeon and L_Dorion).

use std::collections::{BTreeMap, BTreeSet};

/// The streaming sublevels of the levels and the levels without teleport skills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelRuleTable {
    sublevels: BTreeMap<String, Vec<String>>,
    without_teleport_skills: BTreeSet<String>,
    /// `IsResetPosition` true.
    resetting_position: BTreeSet<String>,
    /// `IsAlwaysSpawnTown` true.
    town_revive_only: BTreeSet<String>,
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
            resetting_position: BTreeSet::new(),
            town_revive_only: BTreeSet::new(),
        }
    }

    /// The table with the level names whose `IsResetPosition` is true and those whose `IsAlwaysSpawnTown` is true.
    #[must_use]
    pub fn with_position_rules(
        mut self,
        resetting_position: impl IntoIterator<Item = String>,
        town_revive_only: impl IntoIterator<Item = String>,
    ) -> Self {
        self.resetting_position = resetting_position.into_iter().collect();
        self.town_revive_only = town_revive_only.into_iter().collect();
        self
    }

    /// Whether the level's `IsResetPosition` is true. Nothing uses it: it does not choose the login place (K406),
    /// and its meaning is open.
    pub fn resets_position(&self, level_path: &str) -> bool {
        self.resetting_position.contains(level_name(level_path))
    }

    /// Whether a dead player of the level revives in town only.
    pub fn revives_in_town_only(&self, level_path: &str) -> bool {
        self.town_revive_only.contains(level_name(level_path))
    }

    /// The packages of the level's streaming sublevels; empty for a level without any.
    pub fn sublevels(&self, level_path: &str) -> &[String] {
        self.sublevels.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// Whether the level allows teleport skills. A level without a row does: every row of the client
    /// but one says so.
    pub fn allows_teleport_skills(&self, level_path: &str) -> bool {
        !self
            .without_teleport_skills
            .contains(level_name(level_path))
    }
}

/// The level's name (`WordName`): the last part of its path.
fn level_name(level_path: &str) -> &str {
    level_path.rsplit('/').next().unwrap_or(level_path)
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

    /// The two position columns by the level's name; a level without a row has neither.
    #[test]
    fn the_position_rules_are_read_by_the_levels_name() {
        let table = LevelRuleTable::new([], []).with_position_rules(
            ["L_LunaskarKingdom".to_owned()],
            ["L_RiseOfChampions".to_owned()],
        );
        assert!(table.resets_position("/Game/Maps/Lunaskar/L_LunaskarKingdom"));
        assert!(!table.resets_position("/Game/Maps/Dorion/L_Dorion"));
        assert!(table.revives_in_town_only("/Game/Maps/Roba/L_RiseOfChampions"));
        assert!(!table.revives_in_town_only("/Game/Maps/Lunaskar/L_LunaskarKingdom"));
    }
}
