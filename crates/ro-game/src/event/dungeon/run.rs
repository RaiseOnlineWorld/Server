//! One run of a dungeon inside its room (Phase 7 Task 11a), as the client's own Blueprint has it
//! (`EventRoom_Dungeon`, verified, `docs/data/event-spawn-model.md`): every body of a `dungeonSpawner_C` slot
//! counts one point. When the points equal the sum of all counts, the final boss appears; its death
//! finishes the run. The user's official play confirms it for Land of Despair (K354 (1): the dragon at 100 %
//! of the progress). The room counts the kills itself, by slot name (`BP_KillPawn(IsSwampMonster, SlotName)`,
//! verified, `docs/phase-7/re-partA-events.md` A9); a slot with `EnableSlot` false never spawns by itself: the
//! room brings the held ones (below), the others stay out of the sum.
//!
//! Held slots (RE P9-015, `docs/phase-9/re-p9-015-dungeon-2ndboss-slots.md`): the switched-off `2ndBoss`
//! slots are brought by the room itself (`ForceSpawn`) when the boss before them is dead, counted by slot.
//! Here each held slot comes once, when every point before it is gone, and its bodies join the sum; the
//! final boss waits for the last of them. That the stage before a held slot is all the points before it, and
//! the order of the held slots, are `guessed` (the bytecode that picks the slot is not traced). The final boss
//! slot is switched off as well where the level says so (Kaleb's `1Goblinler`): the room's begin play skips every
//! final boss slot and `EventRoom_Dungeon_C` force-spawns it once the `2ndBoss2` stage is cleared (RE A1,
//! `docs/phase-11/re-p11-a1-kaleb-final-boss-forcespawn.md` on phase-4-item), which is this run's final boss call.
//!
//! The Darkness Cavern counts its swamp monsters (`IsSwampMonster`) a second time: each of their slots is a
//! source of the poison. A slot whose bodies are all dead is marked on the map; with the last one the
//! poison ends (the counting is verified, what the end of it does is `guessed`).
//!
//! Pure: the instance spawns, tells and reports.

use std::collections::{BTreeMap, VecDeque};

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
    /// The held slot that the room brings now (each once).
    pub calls_held: Option<SpawnPointId>,
}

/// A run of a dungeon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonRun {
    slots: BTreeMap<SpawnPointId, Slot>,
    boss: FinalBoss,
    /// The held slots still to come, in their order.
    held: VecDeque<SpawnPointId>,
    /// A held slot was called and its bodies are not counted yet.
    awaits_held: bool,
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
            held: VecDeque::new(),
            awaits_held: false,
            is_finished: false,
            exp_percent,
            gold_percent,
        }
    }

    /// The run with the held slots of its level, in the order they come.
    #[must_use]
    pub fn with_held(mut self, held: Vec<SpawnPointId>) -> Self {
        self.held = held.into();
        self
    }

    /// The bodies of the held slot `slot` that came; none = the next stage comes at once.
    pub fn held_came(&mut self, slot: SpawnPointId, bodies: u32) -> Killed {
        if !self.awaits_held {
            return Killed::default();
        }
        self.awaits_held = false;
        if bodies > 0 {
            self.slots.insert(
                slot,
                Slot {
                    left: bodies,
                    source: None,
                },
            );
            return Killed::default();
        }
        self.next_stage()
    }

    /// The held slots still to come, in their order.
    pub fn held_slots(&self) -> impl Iterator<Item = &SpawnPointId> {
        self.held.iter()
    }

    /// Takes the held slot `slot` out of the queue so that the room brings it now (a gate of Dragon's Lair, K416):
    /// `false` when it came or is coming already, or the run is over. Its bodies go to [`Self::forced_came`].
    pub fn force_held(&mut self, slot: &SpawnPointId) -> bool {
        if self.is_finished {
            return false;
        }
        let Some(at) = self.held.iter().position(|held| held == slot) else {
            return false;
        };
        self.held.remove(at).is_some()
    }

    /// The bodies of a held slot the room brought by force ([`Self::force_held`]): they join the points.
    pub fn forced_came(&mut self, slot: SpawnPointId, bodies: u32) {
        if bodies == 0 {
            return;
        }
        let entry = self.slots.entry(slot).or_insert(Slot {
            left: 0,
            source: None,
        });
        entry.left = entry.left.saturating_add(bodies);
    }

    /// What comes when every point is gone: the next held slot, else the final boss, else the end.
    fn next_stage(&mut self) -> Killed {
        let mut killed = Killed::default();
        if self.is_finished || self.awaits_held {
            return killed;
        }
        if let Some(slot) = self.held.pop_front() {
            self.awaits_held = true;
            killed.calls_held = Some(slot);
            return killed;
        }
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
        killed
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

    /// A run without a single monster at its start calls its first held slot or its boss at once. A run with
    /// neither ends with its time.
    pub fn opens(&mut self) -> Killed {
        if self.points_left() > 0 || (self.held.is_empty() && self.boss != FinalBoss::Waiting) {
            return Killed::default();
        }
        self.next_stage()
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
            let next = self.next_stage();
            killed.calls_boss = next.calls_boss;
            killed.is_finished = next.is_finished;
            killed.calls_held = next.calls_held;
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

    /// K416: a gate of Dragon's Lair brings a held slot before its stage: once, out of the queue, its bodies counted;
    /// a slot that came already, or a run that is over, brings nothing.
    #[test]
    fn a_gate_brings_a_held_slot_once() {
        let mut run = DungeonRun::new(vec![slot("A", 1, None)], true, 100, 100)
            .with_held(vec![id("2ndBoss")]);
        assert_eq!(run.held_slots().count(), 1);
        assert!(run.force_held(&id("2ndBoss")));
        assert!(!run.force_held(&id("2ndBoss")), "once");
        assert!(!run.force_held(&id("Other")));
        assert_eq!(run.held_slots().count(), 0);
        run.forced_came(id("2ndBoss"), 2);
        run.forced_came(id("Nothing"), 0);
        assert_eq!(run.points_left(), 3);
        // The stage of A ends, but the held slot is in the run now: the final boss waits for it.
        assert_eq!(run.killed(&id("A"), false), Killed::default());
        assert_eq!(run.killed(&id("2ndBoss"), false), Killed::default());
        assert!(run.killed(&id("2ndBoss"), false).calls_boss);
        // A held slot the run called itself is gone from the queue.
        let mut called = DungeonRun::new(vec![slot("A", 1, None)], true, 100, 100)
            .with_held(vec![id("2ndBoss")]);
        assert_eq!(
            called.killed(&id("A"), false).calls_held,
            Some(id("2ndBoss"))
        );
        assert!(!called.force_held(&id("2ndBoss")));
        let mut over = DungeonRun::new(vec![slot("A", 1, None)], false, 100, 100)
            .with_held(vec![id("2ndBoss")]);
        over.is_finished = true;
        assert!(!over.force_held(&id("2ndBoss")));
    }

    #[test]
    fn final_boss_appears_once() {
        let mut run = DungeonRun::new(vec![slot("A", 2, None), slot("B", 1, None)], true, 160, 100);
        assert_eq!(run.opens(), Killed::default());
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
        assert!(run.opens().calls_boss);
        assert_eq!(run.opens(), Killed::default());
        assert!(run.killed(&id("Boss"), true).is_finished);
    }

    #[test]
    fn a_dungeon_with_nothing_at_all_waits_for_its_time() {
        let mut run = DungeonRun::new(Vec::new(), false, 100, 100);
        assert_eq!(run.opens(), Killed::default());
        assert!(!run.is_finished());
    }

    /// RE P9-015: each held slot comes once, after every point before it; the final boss after the last one.
    #[test]
    fn held_slots_come_one_by_one_and_once() {
        let mut run = DungeonRun::new(vec![slot("A", 1, None)], true, 100, 100)
            .with_held(vec![id("2ndBoss"), id("2ndBoss2")]);
        assert_eq!(run.opens(), Killed::default());
        let first = run.killed(&id("A"), false);
        assert_eq!(first.calls_held, Some(id("2ndBoss")));
        assert!(!first.calls_boss);
        // Nothing more while its bodies are on the way.
        assert_eq!(run.opens(), Killed::default());
        assert_eq!(run.held_came(id("2ndBoss"), 2), Killed::default());
        assert_eq!(run.held_came(id("2ndBoss"), 2), Killed::default());
        assert_eq!(run.points_left(), 2);
        // The final boss's slot does not count before it is called.
        assert_eq!(run.killed(&id("Boss"), true), Killed::default());
        assert_eq!(run.killed(&id("2ndBoss"), false), Killed::default());
        let second = run.killed(&id("2ndBoss"), false);
        assert_eq!(second.calls_held, Some(id("2ndBoss2")));
        assert_eq!(run.killed(&id("2ndBoss"), false), Killed::default());
        // A held slot whose bodies cannot come passes on at once.
        let boss = run.held_came(id("2ndBoss2"), 0);
        assert!(boss.calls_boss && boss.calls_held.is_none());
        assert!(run.killed(&id("Boss"), true).is_finished);
    }

    /// RE A1: Kaleb's final boss (`1Goblinler`, switched off) comes when the last body of the `2ndBoss2` stage dies,
    /// not at the start and not after the first held slot.
    #[test]
    fn kalebs_final_boss_comes_after_the_second_held_boss() {
        let mut run = DungeonRun::new(vec![slot("Slot1", 2, None)], true, 100, 100)
            .with_held(vec![id("2ndBoss"), id("2ndBoss2")]);
        assert_eq!(run.opens(), Killed::default());
        assert_eq!(run.killed(&id("Slot1"), false), Killed::default());
        assert_eq!(
            run.killed(&id("Slot1"), false).calls_held,
            Some(id("2ndBoss"))
        );
        assert_eq!(run.held_came(id("2ndBoss"), 1), Killed::default());
        let second = run.killed(&id("2ndBoss"), false);
        assert_eq!(second.calls_held, Some(id("2ndBoss2")));
        assert!(!second.calls_boss);
        assert_eq!(run.held_came(id("2ndBoss2"), 2), Killed::default());
        let first_body = run.killed(&id("2ndBoss2"), false);
        assert!(!first_body.calls_boss);
        let last_body = run.killed(&id("2ndBoss2"), false);
        assert!(last_body.calls_boss && last_body.calls_held.is_none() && !last_body.is_finished);
        assert!(run.killed(&id("1Goblinler"), true).is_finished);
    }

    #[test]
    fn a_run_that_starts_empty_calls_its_first_held_slot() {
        let mut run = DungeonRun::new(Vec::new(), false, 100, 100).with_held(vec![id("2ndBoss")]);
        assert_eq!(run.opens().calls_held, Some(id("2ndBoss")));
        assert_eq!(run.held_came(id("2ndBoss"), 1), Killed::default());
        // Without a final boss, the last held body ends the run.
        assert!(run.killed(&id("2ndBoss"), false).is_finished);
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
