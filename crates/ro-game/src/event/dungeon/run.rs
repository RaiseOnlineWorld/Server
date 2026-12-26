//! One run of a dungeon inside its room (Phase 7 Task 11a), as the client's own Blueprint has it
//! (`EventRoom_Dungeon`, verified, `docs/data/event-spawn-model.md`): every body of a `dungeonSpawner_C` slot
//! counts one point. When the points equal the sum of all counts, the final boss appears; its death
//! finishes the run. The user's official play confirms it for Land of Despair (K354 (1): the dragon at 100 %
//! of the progress). The room counts the kills itself, by slot name (`BP_KillPawn(IsSwampMonster, SlotName)`,
//! verified, `docs/phase-7/re-partA-events.md` A9); a slot with `EnableSlot` false never spawns by itself, and
//! who switches it on is not in the Blueprint tree, so such slots stay out of the sum.
//!
//! The Darkness Cavern counts its swamp monsters (`IsSwampMonster`) a second time: each of their slots is a
//! source of the poison. A slot whose bodies are all dead is marked on the map; with the last one the
//! poison ends (the counting is verified, what the end of it does is `guessed`).
//!
//! Pure: the instance spawns, tells and reports.

use std::collections::BTreeMap;

use ro_content::SpawnPointId;

/// The final boss of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinalBoss {
    /// It waits for the last point.
    Waiting,
    /// It was called.
    Called,
    /// The level has none that can be spawned: the last point finishes the run (`guessed`).
    None,
}

/// A slot of the dungeon that is in this run.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    /// The bodies that still live or have not come yet.
    left: u32,
    /// `SlotName`, for a source of the poison.
    source: Option<String>,
}

/// What a death changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Killed {
    /// A source of the poison is defeated: its name on the map.
    pub source: Option<String>,
    /// It was the last source.
    pub poison_ends: bool,
    /// The final boss appears now.
    pub calls_boss: bool,
    /// The run is finished.
    pub is_finished: bool,
}

/// A run of a dungeon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonRun {
    slots: BTreeMap<SpawnPointId, Slot>,
    boss: FinalBoss,
    is_finished: bool,
    /// Percent of the normal experience inside.
    pub exp_percent: u32,
    /// Percent of the normal gold inside.
    pub gold_percent: u32,
}

/// A slot whose bodies come at the start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedSlot {
    /// The slot.
    pub id: SpawnPointId,
    /// Its bodies.
    pub bodies: u32,
    /// `SlotName`, for a source of the poison.
    pub source: Option<String>,
}

impl DungeonRun {
    /// The run with the bodies that were spawned at its start.
    pub fn new(
        slots: Vec<StartedSlot>,
        has_final_boss: bool,
        exp_percent: u32,
        gold_percent: u32,
    ) -> Self {
        Self {
            slots: slots
                .into_iter()
                .filter(|slot| slot.bodies > 0)
                .map(|slot| {
                    (
                        slot.id,
                        Slot {
                            left: slot.bodies,
                            source: slot.source,
                        },
                    )
                })
                .collect(),
            boss: if has_final_boss {
                FinalBoss::Waiting
            } else {
                FinalBoss::None
            },
            is_finished: false,
            exp_percent,
            gold_percent,
        }
    }

    /// The points that are missing.
    pub fn points_left(&self) -> u32 {
        self.slots
            .values()
            .fold(0_u32, |sum, slot| sum.saturating_add(slot.left))
    }

    /// Whether the run is finished.
    pub fn is_finished(&self) -> bool {
        self.is_finished
    }

    /// Whether a source of the poison is left.
    pub fn is_poisoned(&self) -> bool {
        self.slots
            .values()
            .any(|slot| slot.left > 0 && slot.source.is_some())
    }

    /// A run without a single monster beside its boss calls it at once.
    pub fn starts_with_the_boss(&mut self) -> bool {
        if self.points_left() > 0 || self.boss != FinalBoss::Waiting {
            return false;
        }
        self.boss = FinalBoss::Called;
        true
    }

    /// A body of `slot` died; `is_final_boss` = the slot is the final boss's.
    pub fn killed(&mut self, slot: &SpawnPointId, is_final_boss: bool) -> Killed {
        let mut killed = Killed::default();
        if self.is_finished {
            return killed;
        }
        if is_final_boss {
            if self.boss == FinalBoss::Called {
                self.is_finished = true;
                killed.is_finished = true;
            }
            return killed;
        }
        let was_poisoned = self.is_poisoned();
        // A body of a slot that is not in the run (a GM's spawn, a field slot) gives no point.
        let Some(slot) = self.slots.get_mut(slot).filter(|slot| slot.left > 0) else {
            return killed;
        };
        slot.left = slot.left.saturating_sub(1);
        if slot.left == 0 {
            killed.source.clone_from(&slot.source);
        }
        killed.poison_ends = was_poisoned && !self.is_poisoned();
        if self.points_left() == 0 {
            match self.boss {
                FinalBoss::Waiting => {
                    self.boss = FinalBoss::Called;
                    killed.calls_boss = true;
                }
                FinalBoss::None => {
                    self.is_finished = true;
                    killed.is_finished = true;
                }
                FinalBoss::Called => {}
            }
        }
        killed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> SpawnPointId {
        SpawnPointId {
            level_path: "/Game/Maps/L_Test".to_owned(),
            slot_object_name: name.to_owned(),
        }
    }

    fn slot(name: &str, bodies: u32, source: Option<&str>) -> StartedSlot {
        StartedSlot {
            id: id(name),
            bodies,
            source: source.map(str::to_owned),
        }
    }

    #[test]
    fn final_boss_appears_once() {
        let mut run = DungeonRun::new(vec![slot("A", 2, None), slot("B", 1, None)], true, 160, 100);
        assert!(!run.starts_with_the_boss());
        assert_eq!(run.points_left(), 3);
        assert_eq!(run.killed(&id("A"), false), Killed::default());
        // A body that is not of the dungeon.
        assert_eq!(run.killed(&id("GM"), false), Killed::default());
        assert_eq!(run.killed(&id("B"), false), Killed::default());
        let last = run.killed(&id("A"), false);
        assert!(last.calls_boss && !last.is_finished);
        assert_eq!(run.killed(&id("A"), false), Killed::default());
        assert!(!run.is_finished());
    }

    #[test]
    fn boss_death_finishes_the_run() {
        let mut run = DungeonRun::new(vec![slot("A", 1, None)], true, 100, 100);
        // Not before it was called.
        assert_eq!(run.killed(&id("Boss"), true), Killed::default());
        assert!(run.killed(&id("A"), false).calls_boss);
        assert!(run.killed(&id("Boss"), true).is_finished);
        assert!(run.is_finished());
        assert_eq!(run.killed(&id("Boss"), true), Killed::default());
    }

    #[test]
    fn a_dungeon_without_a_boss_ends_with_the_last_monster() {
        let mut run = DungeonRun::new(vec![slot("A", 2, None)], false, 100, 100);
        assert!(!run.killed(&id("A"), false).is_finished);
        let last = run.killed(&id("A"), false);
        assert!(last.is_finished && !last.calls_boss);
    }

    #[test]
    fn a_dungeon_with_nothing_but_a_boss_starts_with_it() {
        let mut run = DungeonRun::new(vec![slot("A", 0, None)], true, 100, 100);
        assert!(run.starts_with_the_boss());
        assert!(!run.starts_with_the_boss());
        assert!(run.killed(&id("Boss"), true).is_finished);
    }

    #[test]
    fn defeated_sources_are_named_and_the_last_one_ends_the_poison() {
        let mut run = DungeonRun::new(
            vec![
                slot("A", 1, None),
                slot("S1", 2, Some("Source1")),
                slot("S2", 1, Some("Source2")),
            ],
            true,
            100,
            100,
        );
        assert!(run.is_poisoned());
        assert_eq!(run.killed(&id("S1"), false), Killed::default());
        let first = run.killed(&id("S1"), false);
        assert_eq!(first.source.as_deref(), Some("Source1"));
        assert!(!first.poison_ends);
        let second = run.killed(&id("S2"), false);
        assert_eq!(second.source.as_deref(), Some("Source2"));
        assert!(second.poison_ends && !second.calls_boss);
        assert!(!run.is_poisoned());
        assert!(run.killed(&id("A"), false).calls_boss);
    }
}
