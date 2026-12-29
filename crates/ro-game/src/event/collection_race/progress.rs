//! The progress of a player in a `CollectionRacePlus` scenario, the client's own form of a race.
//!
//! **Kills count per party size** (RE 7-25: `CollectionRacePlusKillCounter` has one counter for a solo kill and
//! one for each party of 2 to 8, and a rule has a needed number for each). A kill adds to the counter of
//! the party size at that moment; a change of the party changes the needed number shown and keeps every
//! counter. A target is done when one of its counters has reached its own needed number (guessed: the
//! client shows only the counter of the current size).
//!
//! Gathering, fishing and used-up items have one counter each (`guessed` for used-up items, whose party
//! columns the client has but no evidence explains).
//!
//! The server alone counts: no call of the client carries a number.

use ro_util::{ItemId, NpcId};

/// The party sizes with a counter of their own: 1 (solo) to 8.
pub const PARTY_SIZES: usize = 8;

/// One thing a scenario asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceTarget {
    /// Kill a monster.
    Kill {
        /// The monster.
        npc: NpcId,
        /// The kills needed solo, in a party of 2, … of 8.
        needed: [u32; PARTY_SIZES],
    },
    /// Gather from an object.
    Gather {
        /// `object_id` of the gathering object.
        object: i32,
        /// How often.
        needed: u32,
    },
    /// Fish.
    Fish {
        /// Fish to catch.
        catches: u32,
        /// Fish that got away.
        escapes: u32,
    },
    /// Use up an item.
    Consume {
        /// The item.
        item: ItemId,
        /// Pieces.
        needed: u32,
    },
}

/// Something the player did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceEvent {
    /// A kill the player is credited with.
    Kill(NpcId),
    /// A finished gathering.
    Gather(i32),
    /// A caught fish.
    FishCaught,
    /// A fish that got away.
    FishEscaped,
    /// Pieces of an item used up.
    Consume(ItemId, u32),
}

/// The counters of one target. Kills use the place of the party size; gathering and consuming the first;
/// fishing the first for catches and the second for escapes.
type Counters = [u32; PARTY_SIZES];

/// A counter that changed: what goes to the client and into the save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressChange {
    /// The place of the target in the scenario.
    pub target: usize,
    /// The place of the counter within the target.
    pub counter: usize,
    /// Its new value.
    pub value: u32,
}

/// The counters of a player in a scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    counters: Vec<Counters>,
}

/// The place of the counter of a party of `size` players; a size out of range counts as the nearest.
fn size_index(size: usize) -> usize {
    size.clamp(1, PARTY_SIZES) - 1
}

impl RaceTarget {
    /// The counter `event` raises in a party of `party_size`, and by how much.
    fn counted(&self, event: RaceEvent, party_size: usize) -> Option<(usize, u32)> {
        match (self, event) {
            (Self::Kill { npc, .. }, RaceEvent::Kill(killed)) if *npc == killed => {
                Some((size_index(party_size), 1))
            }
            (Self::Gather { object, .. }, RaceEvent::Gather(used)) if *object == used => {
                Some((0, 1))
            }
            (Self::Fish { .. }, RaceEvent::FishCaught) => Some((0, 1)),
            (Self::Fish { .. }, RaceEvent::FishEscaped) => Some((1, 1)),
            (Self::Consume { item, .. }, RaceEvent::Consume(used, pieces))
                if *item == used && pieces > 0 =>
            {
                Some((0, pieces))
            }
            _ => None,
        }
    }

    fn is_done(&self, counters: &Counters) -> bool {
        let [first, second, ..] = counters;
        match self {
            Self::Kill { needed, .. } => counters
                .iter()
                .zip(needed)
                .any(|(counted, needed)| counted >= needed),
            Self::Gather { needed, .. } | Self::Consume { needed, .. } => first >= needed,
            Self::Fish { catches, escapes } => first >= catches && second >= escapes,
        }
    }

    /// The needed number a party of `party_size` is shown; for fishing the catches.
    pub fn needed(&self, party_size: usize) -> u32 {
        match self {
            Self::Kill { needed, .. } => needed.get(size_index(party_size)).copied().unwrap_or(0),
            Self::Gather { needed, .. } | Self::Consume { needed, .. } => *needed,
            Self::Fish { catches, .. } => *catches,
        }
    }
}

impl Progress {
    /// A player who has just accepted a scenario with `targets` targets.
    pub fn new(targets: usize) -> Self {
        Self {
            counters: vec![[0; PARTY_SIZES]; targets],
        }
    }

    /// Counts `event` for every target it fits, in a party of `party_size` (1 = alone).
    pub fn apply(
        &mut self,
        targets: &[RaceTarget],
        event: RaceEvent,
        party_size: usize,
    ) -> Vec<ProgressChange> {
        let mut changes = Vec::new();
        for (index, (target, counters)) in targets.iter().zip(&mut self.counters).enumerate() {
            let Some((counter, amount)) = target.counted(event, party_size) else {
                continue;
            };
            if let Some(value) = counters.get_mut(counter) {
                *value = value.saturating_add(amount);
                changes.push(ProgressChange {
                    target: index,
                    counter,
                    value: *value,
                });
            }
        }
        changes
    }

    /// The counters of target `index`: kills by party size, fishing catches then escapes, the rest first.
    pub fn counters(&self, index: usize) -> Option<&[u32; PARTY_SIZES]> {
        self.counters.get(index)
    }

    /// Sets the counters of target `index` (read back after a restart); an index beyond the targets is ignored.
    pub fn set_counters(&mut self, index: usize, counters: [u32; PARTY_SIZES]) {
        if let Some(held) = self.counters.get_mut(index) {
            *held = counters;
        }
    }

    /// The first target that is not done yet; `None` when every one is (or the counters do not fit `targets`).
    pub fn first_missing(&self, targets: &[RaceTarget]) -> Option<usize> {
        targets
            .iter()
            .zip(&self.counters)
            .position(|(target, counters)| !target.is_done(counters))
    }

    /// Whether every target is done. A scenario without a target, or with other targets than the counters
    /// were made for, is never done: it would pay for nothing.
    pub fn is_complete(&self, targets: &[RaceTarget]) -> bool {
        !targets.is_empty()
            && targets.len() == self.counters.len()
            && targets
                .iter()
                .zip(&self.counters)
                .all(|(target, counters)| target.is_done(counters))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANDIT: NpcId = NpcId(5605);

    /// 10 kills alone, 20 as a pair, 30, 40 … 80 as a party of eight.
    fn hunt() -> [RaceTarget; 1] {
        [RaceTarget::Kill {
            npc: BANDIT,
            needed: [10, 20, 30, 40, 50, 60, 70, 80],
        }]
    }

    fn kill(progress: &mut Progress, times: u32, party_size: usize) {
        for _ in 0..times {
            progress.apply(&hunt(), RaceEvent::Kill(BANDIT), party_size);
        }
    }

    #[test]
    fn party_size_changes_the_target_and_keeps_the_counters() {
        let [target] = hunt();
        assert_eq!((target.needed(1), target.needed(8)), (10, 80));
        let mut progress = Progress::new(1);
        kill(&mut progress, 9, 1);
        kill(&mut progress, 5, 2);
        assert!(!progress.is_complete(&hunt()), "9 alone and 5 as a pair");
        kill(&mut progress, 1, 1);
        assert!(progress.is_complete(&hunt()));
    }

    #[test]
    fn a_change_names_its_counter() {
        let mut progress = Progress::new(1);
        kill(&mut progress, 1, 3);
        let change = progress.apply(&hunt(), RaceEvent::Kill(BANDIT), 3);
        assert_eq!(
            change,
            [ProgressChange {
                target: 0,
                counter: 2,
                value: 2
            }]
        );
        assert!(
            progress
                .apply(&hunt(), RaceEvent::Kill(NpcId(1)), 3)
                .is_empty()
        );
    }

    #[test]
    fn a_party_size_out_of_range_counts_as_the_nearest() {
        let mut progress = Progress::new(1);
        let first = progress.apply(&hunt(), RaceEvent::Kill(BANDIT), 0);
        let last = progress.apply(&hunt(), RaceEvent::Kill(BANDIT), 99);
        assert_eq!((first[0].counter, last[0].counter), (0, 7));
    }

    #[test]
    fn every_kind_of_target_must_be_done() {
        let bait = ItemId(508_210_007);
        let targets = [
            RaceTarget::Gather {
                object: 3,
                needed: 1,
            },
            RaceTarget::Fish {
                catches: 1,
                escapes: 1,
            },
            RaceTarget::Consume {
                item: bait,
                needed: 5,
            },
        ];
        let mut progress = Progress::new(3);
        let steps = [
            RaceEvent::Gather(3),
            RaceEvent::FishCaught,
            RaceEvent::Consume(bait, 5),
            RaceEvent::FishEscaped,
        ];
        for step in steps {
            assert!(!progress.is_complete(&targets), "before {step:?}");
            assert_eq!(progress.apply(&targets, step, 1).len(), 1);
        }
        assert!(progress.is_complete(&targets));
    }

    #[test]
    fn complete_without_progress_is_refused() {
        assert!(!Progress::new(1).is_complete(&hunt()));
        assert!(!Progress::new(0).is_complete(&[]), "nothing asked for");
        assert!(
            !Progress::new(0).is_complete(&hunt()),
            "counters of another scenario"
        );
    }

    #[test]
    fn a_counter_does_not_overflow() {
        let item = ItemId(1);
        let targets = [RaceTarget::Consume { item, needed: 5 }];
        let mut progress = Progress::new(1);
        for _ in 0..2 {
            progress.apply(&targets, RaceEvent::Consume(item, u32::MAX), 1);
        }
        assert!(progress.is_complete(&targets));
        assert!(
            progress
                .apply(&targets, RaceEvent::Consume(item, 0), 1)
                .is_empty()
        );
    }
}
