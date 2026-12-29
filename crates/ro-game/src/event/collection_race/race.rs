//! A running Collection Race Plus as the event service keeps it (K391 (1), Phase 7 Task 31): the scenario, the
//! completions in all, and every player that accepted, with its counters ([`super::progress`]). No clock, no
//! database and no wire here: the service gives the time and the dice.
//!
//! **Accepting** needs a race with completions left, a player under its own limit and inside every gate of the
//! scenario (level, awake level, authority, gear score, professions), in that order of the client's result codes.
//! **Completing** needs the acceptance and every target done; it counts `CountPerCompletion` towards the total,
//! draws the rewards and clears the counters and the acceptance, so a player under its limit accepts again
//! (`guessed`).
//!
//! **Rewards**: an item line comes true by its own chance out of 10 000; of each pool one line is drawn, weighted by
//! the lines' chances (K391 (1); the draw is `guessed`).
//!
//! **Used-up items** count with the needed number of a player alone (`guessed`, as [`super::progress`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rand::RngExt;
use ro_content::collection_race::{CERTAIN_BASIS_POINTS, RewardKind, RewardLine, Scenario};
use ro_protocol::enums::ECollectionRacePlusResultCode as Code;
use ro_util::{CharacterId, ItemId, NpcId};

use super::progress::{PARTY_SIZES, Progress, ProgressChange, RaceEvent, RaceTarget};

/// The race of one run of a `collection_race` event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceSetup {
    /// The scenario.
    pub scenario: Arc<Scenario>,
    /// `EventSerial`: the number of the run (`game.collection_race_run.event_serial`).
    pub serial: i32,
    /// When the race began, Unix seconds.
    pub starts_at: i64,
    /// When it ends, Unix seconds.
    pub expires_at: i64,
}

/// What the instance knows of a player when it asks to take part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RacerFacts {
    /// The level.
    pub level: i32,
    /// The awake level.
    pub awake_level: i32,
    /// The account's authority value (`AuthorityTypes`; `guessed` for the scenario's GM levels).
    pub authority: i32,
    /// The gear score.
    pub gear_score: i32,
    /// `(crafting_type, level)` of every profession.
    pub professions: Vec<(i16, i32)>,
    /// The class family (`CharacterClass`, 0 warrior to 3 priest): the counter tables keep one set per family.
    pub class: i16,
}

/// Where a target of the race comes from, for the client's counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSource {
    /// A kill target of a rule.
    Kill {
        /// The rule number.
        rule: i32,
        /// The monster.
        npc: NpcId,
        /// Only kills inside the bowl count.
        is_bowl_only: bool,
    },
    /// A gather target of a rule.
    Gather {
        /// The rule number.
        rule: i32,
        /// The gathering object.
        object: i32,
    },
    /// The fish rule.
    Fish {
        /// The rule number.
        rule: i32,
    },
    /// A consume target of a rule.
    Consume {
        /// The rule number.
        rule: i32,
        /// The item.
        item: ItemId,
    },
}

/// What a race asks the instances to report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RaceWatch {
    /// The monsters whose kills count.
    pub npcs: BTreeSet<NpcId>,
    /// The gathering objects that count.
    pub objects: BTreeSet<i32>,
    /// Whether fish count.
    pub fish: bool,
    /// The items whose use counts.
    pub items: BTreeSet<ItemId>,
}

/// A player of the race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Racer {
    /// When it accepted, Unix seconds; `None` = not accepted now.
    pub accepted_at: Option<i64>,
    /// Its completions.
    pub completed: i32,
    /// Its class family when it accepted (`CharacterClass`), the key of its stored counters.
    pub class: i16,
    progress: Progress,
}

impl Racer {
    /// Its counters.
    pub fn progress(&self) -> &Progress {
        &self.progress
    }
}

/// A completion that was counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The player's completions with it, from 1.
    pub number: i32,
    /// The completions of the race in all with it.
    pub total: i32,
    /// The reward lines that came true.
    pub rewards: Vec<RewardLine>,
}

/// One running race.
#[derive(Debug, Clone)]
pub struct Race {
    setup: RaceSetup,
    targets: Vec<RaceTarget>,
    sources: Vec<TargetSource>,
    completed_total: i32,
    racers: BTreeMap<CharacterId, Racer>,
}

fn count(needed: i32) -> u32 {
    u32::try_from(needed).unwrap_or(0)
}

/// The targets of `scenario` in the client's order: kills, gathering, fish, used-up items.
fn targets_of(scenario: &Scenario) -> (Vec<RaceTarget>, Vec<TargetSource>) {
    let mut targets = Vec::new();
    let mut sources = Vec::new();
    for kill in &scenario.kills {
        targets.push(RaceTarget::Kill {
            npc: kill.npc,
            needed: kill.needed.map(count),
        });
        sources.push(TargetSource::Kill {
            rule: kill.rule,
            npc: kill.npc,
            is_bowl_only: kill.is_bowl_only,
        });
    }
    for gather in &scenario.gathers {
        targets.push(RaceTarget::Gather {
            object: gather.object,
            needed: count(gather.needed),
        });
        sources.push(TargetSource::Gather {
            rule: gather.rule,
            object: gather.object,
        });
    }
    for fish in &scenario.fish {
        targets.push(RaceTarget::Fish {
            catches: count(fish.catches),
            escapes: count(fish.escapes),
        });
        sources.push(TargetSource::Fish { rule: fish.rule });
    }
    for consume in &scenario.consumes {
        let [alone, ..] = consume.needed;
        targets.push(RaceTarget::Consume {
            item: consume.item,
            needed: count(alone),
        });
        sources.push(TargetSource::Consume {
            rule: consume.rule,
            item: consume.item,
        });
    }
    (targets, sources)
}

impl Race {
    /// A race of `setup` that nobody accepted yet.
    pub fn new(setup: RaceSetup) -> Self {
        let (targets, sources) = targets_of(&setup.scenario);
        Self {
            setup,
            targets,
            sources,
            completed_total: 0,
            racers: BTreeMap::new(),
        }
    }

    /// Its setup.
    pub fn setup(&self) -> &RaceSetup {
        &self.setup
    }

    /// The completions in all.
    pub fn completed_total(&self) -> i32 {
        self.completed_total
    }

    /// The targets, in the client's order.
    pub fn targets(&self) -> &[RaceTarget] {
        &self.targets
    }

    /// Where each target comes from.
    pub fn sources(&self) -> &[TargetSource] {
        &self.sources
    }

    /// The player `who`, if it ever accepted.
    pub fn racer(&self, who: CharacterId) -> Option<&Racer> {
        self.racers.get(&who)
    }

    /// What the instances report.
    pub fn watch(&self) -> RaceWatch {
        let mut watch = RaceWatch::default();
        for source in &self.sources {
            match *source {
                TargetSource::Kill { npc, .. } => {
                    watch.npcs.insert(npc);
                }
                TargetSource::Gather { object, .. } => {
                    watch.objects.insert(object);
                }
                TargetSource::Fish { .. } => watch.fish = true,
                TargetSource::Consume { item, .. } => {
                    watch.items.insert(item);
                }
            }
        }
        watch
    }

    /// The state a restart read back: the total and each player's acceptance and completions (its counters
    /// start again).
    pub fn restore(
        &mut self,
        total: i32,
        racers: impl IntoIterator<Item = (CharacterId, Option<i64>, i32)>,
    ) {
        self.completed_total = total.max(0);
        for (who, accepted_at, completed) in racers {
            let racer = Racer {
                accepted_at,
                completed: completed.max(0),
                class: 0,
                progress: Progress::new(self.targets.len()),
            };
            self.racers.insert(who, racer);
        }
    }

    fn has_completions_left(&self) -> bool {
        self.completed_total < self.setup.scenario.header.maximum_completions
    }

    /// `who` asks to take part at `now` (Unix seconds).
    pub fn accept(&mut self, who: CharacterId, facts: &RacerFacts, now: i64) -> Code {
        let header = &self.setup.scenario.header;
        let racer = self.racers.get(&who);
        let has_professions = self.setup.scenario.professions.iter().all(|need| {
            facts
                .professions
                .iter()
                .any(|(kind, level)| *kind == need.crafting_type && need.level.admits(*level))
        });
        let code = if racer.is_some_and(|r| r.accepted_at.is_some()) {
            Code::AlreadyAccepted
        } else if !self.has_completions_left() {
            Code::MaxCompletionsReached
        } else if racer.is_some_and(|r| r.completed >= header.per_user_limit) {
            Code::PerUserLimitReached
        } else if !header.level.admits(facts.level) {
            Code::LevelNotMet
        } else if !header.awake_level.admits(facts.awake_level) {
            Code::AwakeLevelNotMet
        } else if !header.game_master_level.admits(facts.authority) {
            Code::GmLevelNotMet
        } else if !header.gear_score.admits(facts.gear_score) {
            Code::GearScoreNotMet
        } else if !has_professions {
            Code::ProfessionNotMet
        } else {
            Code::Success
        };
        if code == Code::Success {
            let completed = racer.map_or(0, |r| r.completed);
            self.racers.insert(
                who,
                Racer {
                    accepted_at: Some(now),
                    completed,
                    class: facts.class,
                    progress: Progress::new(self.targets.len()),
                },
            );
        }
        code
    }

    /// The place of the target that `key` names, if the scenario has it.
    fn target_of(&self, key: TargetSource) -> Option<usize> {
        self.sources.iter().position(|source| match (*source, key) {
            (
                TargetSource::Kill { rule, npc, .. },
                TargetSource::Kill {
                    rule: r, npc: n, ..
                },
            ) => rule == r && npc == n,
            (
                TargetSource::Gather { rule, object },
                TargetSource::Gather { rule: r, object: o },
            ) => rule == r && object == o,
            (TargetSource::Fish { rule }, TargetSource::Fish { rule: r }) => rule == r,
            (TargetSource::Consume { rule, item }, TargetSource::Consume { rule: r, item: i }) => {
                rule == r && item == i
            }
            _ => false,
        })
    }

    /// A stored counter of `who` read back after a restart: `key` names the target, `class` its class family. A
    /// counter of a target the scenario no longer has, or of a player without its race row, is left out.
    pub fn restore_counter(
        &mut self,
        who: CharacterId,
        class: i16,
        key: TargetSource,
        counts: [u32; PARTY_SIZES],
    ) {
        let Some(index) = self.target_of(key) else {
            return;
        };
        if let Some(racer) = self.racers.get_mut(&who) {
            racer.class = class;
            racer.progress.set_counters(index, counts);
        }
    }

    /// The counters of `who` with the target each belongs to, for the counter tables.
    pub fn counters(&self, who: CharacterId) -> Vec<(TargetSource, [u32; PARTY_SIZES])> {
        let Some(racer) = self.racers.get(&who) else {
            return Vec::new();
        };
        self.sources
            .iter()
            .enumerate()
            .filter_map(|(index, source)| Some((*source, *racer.progress.counters(index)?)))
            .collect()
    }

    /// Why `who` cannot complete now; `None` = it can.
    pub fn refusal(&self, who: CharacterId) -> Option<Code> {
        let header = &self.setup.scenario.header;
        let Some(racer) = self.racers.get(&who).filter(|r| r.accepted_at.is_some()) else {
            return Some(Code::NotAccepted);
        };
        if !self.has_completions_left() {
            return Some(Code::MaxCompletionsReached);
        }
        if racer.completed >= header.per_user_limit {
            return Some(Code::PerUserLimitReached);
        }
        if self.targets.is_empty() {
            // A scenario without a rule pays for nothing (`guessed`: the client has no code for it).
            return Some(Code::KillNotCompleted);
        }
        let missing = racer.progress.first_missing(&self.targets)?;
        Some(
            match (self.targets.get(missing), racer.progress.counters(missing)) {
                (Some(RaceTarget::Gather { .. }), _) => Code::GatherNotCompleted,
                (Some(RaceTarget::Consume { .. }), _) => Code::ConsumeNotEnough,
                (Some(RaceTarget::Fish { catches, .. }), Some([caught, ..]))
                    if caught < catches =>
                {
                    Code::FishCatchNotCompleted
                }
                (Some(RaceTarget::Fish { .. }), _) => Code::FishEscapeNotCompleted,
                (Some(RaceTarget::Kill { .. }) | None, _) => Code::KillNotCompleted,
            },
        )
    }

    /// `who` completes: counted, its rewards drawn with `rng`, its counters and its acceptance cleared.
    ///
    /// # Errors
    /// The client's code of why not ([`Self::refusal`]).
    pub fn complete(
        &mut self,
        who: CharacterId,
        rng: &mut dyn rand::Rng,
    ) -> Result<Completion, Code> {
        if let Some(code) = self.refusal(who) {
            return Err(code);
        }
        let header = &self.setup.scenario.header;
        let total = self
            .completed_total
            .saturating_add(header.count_per_completion.max(1));
        let rewards = draw(&self.setup.scenario.rewards, rng);
        let targets = self.targets.len();
        let Some(racer) = self.racers.get_mut(&who) else {
            return Err(Code::NotAccepted);
        };
        racer.completed = racer.completed.saturating_add(1);
        racer.accepted_at = None;
        racer.progress = Progress::new(targets);
        let number = racer.completed;
        self.completed_total = total;
        Ok(Completion {
            number,
            total,
            rewards,
        })
    }

    /// `who` did something, in a party of `party_size` (1 = alone): the counters that changed; none when it has
    /// not accepted.
    pub fn record(
        &mut self,
        who: CharacterId,
        event: RaceEvent,
        party_size: usize,
    ) -> Vec<ProgressChange> {
        match self.racers.get_mut(&who) {
            Some(racer) if racer.accepted_at.is_some() => {
                racer.progress.apply(&self.targets, event, party_size)
            }
            _ => Vec::new(),
        }
    }
}

/// Whether a chance out of 10 000 comes true; a certain one draws nothing.
fn comes_true(chance: i32, rng: &mut dyn rand::Rng) -> bool {
    chance >= CERTAIN_BASIS_POINTS
        || (chance > 0 && rng.random_range(0..CERTAIN_BASIS_POINTS) < chance)
}

/// The reward lines that come true: every item line by its chance, one line of each pool by weight.
fn draw(lines: &[RewardLine], rng: &mut dyn rand::Rng) -> Vec<RewardLine> {
    let mut won: Vec<RewardLine> = lines
        .iter()
        .filter(|line| line.kind == RewardKind::Item && comes_true(line.rate_basis_points, rng))
        .copied()
        .collect();
    let pools: BTreeSet<i16> = lines
        .iter()
        .filter_map(|line| match line.kind {
            RewardKind::Pool(pool) => Some(pool),
            RewardKind::Item => None,
        })
        .collect();
    for pool in pools {
        let members: Vec<&RewardLine> = lines
            .iter()
            .filter(|line| line.kind == RewardKind::Pool(pool) && line.rate_basis_points > 0)
            .collect();
        let weight: i64 = members
            .iter()
            .map(|line| i64::from(line.rate_basis_points))
            .sum();
        if weight <= 0 {
            continue;
        }
        let mut roll = rng.random_range(0..weight);
        for line in members {
            let share = i64::from(line.rate_basis_points);
            if roll < share {
                won.push(*line);
                break;
            }
            roll = roll.saturating_sub(share);
        }
    }
    won
}

#[cfg(test)]
mod tests;
