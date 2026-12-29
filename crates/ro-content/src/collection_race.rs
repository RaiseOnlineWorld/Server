//! The Collection Race Plus scenarios (`content.collection_race_scenario` and its six rule tables; K391 (1),
//! `docs/data/tables/collection_race_scenario_rules.md`): the client's `CollectionRacePlusScenario`, written by an
//! operator. Every value is `guessed`.
//!
//! A scenario is a header and its rules. Each rule has the client's rule number (`kill_id`); a kill or consume target
//! has a needed count for a player alone and for each party of 2 to 8. A reward line of a pool is drawn once among the
//! lines of its pool; an item line is paid by its own chance.

use std::collections::BTreeMap;
use std::sync::Arc;

use ro_util::{ItemId, NpcId};

/// The party sizes with a needed count of their own: 1 (alone) to 8.
pub const PARTY_SIZES: usize = 8;
/// A chance that is certain, out of 10 000 (K391 (1)).
pub const CERTAIN_BASIS_POINTS: i32 = 10_000;

/// An inclusive range of a scenario's gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gate {
    /// The lowest value that takes part.
    pub minimum: i32,
    /// The highest value that takes part.
    pub maximum: i32,
}

impl Gate {
    /// Whether `value` lies in the gate.
    pub fn admits(self, value: i32) -> bool {
        (self.minimum..=self.maximum).contains(&value)
    }
}

/// A profession a participant needs (`ReqProfessions`): the craft type and its level range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfessionNeed {
    /// `crafting_type` (enum `CraftSytemType`; K391 (1): the profession is the craft type).
    pub crafting_type: i16,
    /// The profession's level range.
    pub level: Gate,
}

/// A monster to kill (`KillRules[].Targets[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KillTarget {
    /// The rule number.
    pub rule: i32,
    /// The place of the target in its rule, from 1.
    pub number: i16,
    /// The monster.
    pub npc: NpcId,
    /// Only kills inside the bowl count (`BowlOnly`).
    pub is_bowl_only: bool,
    /// The kills needed alone and in a party of 2 to 8.
    pub needed: [i32; PARTY_SIZES],
}

/// An item to use up (`ConsumeRules[].Targets[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsumeTarget {
    /// The rule number.
    pub rule: i32,
    /// The place of the target in its rule, from 1.
    pub number: i16,
    /// The item.
    pub item: ItemId,
    /// The pieces needed alone and in a party of 2 to 8.
    pub needed: [i32; PARTY_SIZES],
}

/// A gathering object to gather from (`GatherRules[].Targets[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatherTarget {
    /// The rule number.
    pub rule: i32,
    /// The place of the target in its rule, from 1.
    pub number: i16,
    /// `gathering_object_id`.
    pub object: i32,
    /// The gatherings needed.
    pub needed: i32,
}

/// The fish of a rule (`FishRules[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishRule {
    /// The rule number.
    pub rule: i32,
    /// Fish to catch.
    pub catches: i32,
    /// Fish that must get away.
    pub escapes: i32,
}

/// How a reward line is paid (`ECollectionRacePlusRewardType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardKind {
    /// 0: by its own chance.
    Item,
    /// 1: one line of the pool is drawn, by the lines' chances.
    Pool(i16),
}

/// A line of a scenario's rewards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardLine {
    /// The rule number the line belongs to.
    pub rule: i32,
    /// The line, from 1.
    pub line: i16,
    /// How it is paid.
    pub kind: RewardKind,
    /// Its chance out of 10 000.
    pub rate_basis_points: i32,
    /// The item.
    pub item: ItemId,
    /// Its pieces.
    pub count: i32,
    /// Its rental time; 0 = for good.
    pub duration_hours: i32,
    /// The item flag.
    pub flag: i16,
}

/// A row of `content.collection_race_scenario`, the header of a scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioHeader {
    /// `scenario_id`.
    pub id: i32,
    /// The title.
    pub title: String,
    /// The length of a race, seconds.
    pub duration_seconds: i32,
    /// The completions of one race in all.
    pub maximum_completions: i32,
    /// The completions of one player.
    pub per_user_limit: i32,
    /// Whether a completion is announced.
    pub is_completion_notice: bool,
    /// How much one completion counts.
    pub count_per_completion: i32,
    /// The level gate.
    pub level: Gate,
    /// The awake level gate.
    pub awake_level: Gate,
    /// The authority gate (`MinGMLevel`, `MaxGMLevel`; guessed: the account's authority value).
    pub game_master_level: Gate,
    /// The gear score gate.
    pub gear_score: Gate,
    /// `created_by`.
    pub created_by: i32,
    /// `created_at`, Unix seconds.
    pub created_at: i64,
    /// `updated_at`, Unix seconds.
    pub updated_at: i64,
}

/// A scenario with its rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    /// The header.
    pub header: ScenarioHeader,
    /// The professions a participant needs.
    pub professions: Vec<ProfessionNeed>,
    /// The monsters to kill, by rule and place.
    pub kills: Vec<KillTarget>,
    /// The items to use up.
    pub consumes: Vec<ConsumeTarget>,
    /// The gathering objects.
    pub gathers: Vec<GatherTarget>,
    /// The fish.
    pub fish: Vec<FishRule>,
    /// The rewards of a completion.
    pub rewards: Vec<RewardLine>,
}

impl Scenario {
    /// `scenario_id`.
    pub fn id(&self) -> i32 {
        self.header.id
    }

    /// Whether the scenario asks for anything: one without a rule is never finished.
    pub fn has_rules(&self) -> bool {
        !(self.kills.is_empty()
            && self.consumes.is_empty()
            && self.gathers.is_empty()
            && self.fish.is_empty())
    }
}

/// The rows of the seven tables, as they are stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScenarioRows {
    /// The headers.
    pub headers: Vec<ScenarioHeader>,
    /// `(scenario_id, need)`.
    pub professions: Vec<(i32, ProfessionNeed)>,
    /// `(scenario_id, target)`.
    pub kills: Vec<(i32, KillTarget)>,
    /// `(scenario_id, target)`.
    pub consumes: Vec<(i32, ConsumeTarget)>,
    /// `(scenario_id, target)`.
    pub gathers: Vec<(i32, GatherTarget)>,
    /// `(scenario_id, rule)`.
    pub fish: Vec<(i32, FishRule)>,
    /// `(scenario_id, line)`.
    pub rewards: Vec<(i32, RewardLine)>,
}

/// Every scenario, by `scenario_id`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScenarioTable {
    scenarios: BTreeMap<i32, Arc<Scenario>>,
}

impl ScenarioTable {
    /// The scenarios of `rows`; a rule row of a scenario without a header is left out (the foreign keys forbid it).
    pub fn new(rows: ScenarioRows) -> Self {
        let mut scenarios: BTreeMap<i32, Scenario> = rows
            .headers
            .into_iter()
            .map(|header| {
                let scenario = Scenario {
                    header,
                    professions: Vec::new(),
                    kills: Vec::new(),
                    consumes: Vec::new(),
                    gathers: Vec::new(),
                    fish: Vec::new(),
                    rewards: Vec::new(),
                };
                (scenario.header.id, scenario)
            })
            .collect();
        for (id, row) in rows.professions {
            if let Some(scenario) = scenarios.get_mut(&id) {
                scenario.professions.push(row);
            }
        }
        for (id, row) in rows.kills {
            if let Some(scenario) = scenarios.get_mut(&id) {
                scenario.kills.push(row);
            }
        }
        for (id, row) in rows.consumes {
            if let Some(scenario) = scenarios.get_mut(&id) {
                scenario.consumes.push(row);
            }
        }
        for (id, row) in rows.gathers {
            if let Some(scenario) = scenarios.get_mut(&id) {
                scenario.gathers.push(row);
            }
        }
        for (id, row) in rows.fish {
            if let Some(scenario) = scenarios.get_mut(&id) {
                scenario.fish.push(row);
            }
        }
        for (id, row) in rows.rewards {
            if let Some(scenario) = scenarios.get_mut(&id) {
                scenario.rewards.push(row);
            }
        }
        for scenario in scenarios.values_mut() {
            scenario.kills.sort_by_key(|t| (t.rule, t.number));
            scenario.consumes.sort_by_key(|t| (t.rule, t.number));
            scenario.gathers.sort_by_key(|t| (t.rule, t.number));
            scenario.fish.sort_by_key(|r| r.rule);
            scenario.rewards.sort_by_key(|r| (r.rule, r.line));
        }
        Self {
            scenarios: scenarios
                .into_iter()
                .map(|(id, scenario)| (id, Arc::new(scenario)))
                .collect(),
        }
    }

    /// The scenario `id`.
    pub fn get(&self, id: i32) -> Option<&Arc<Scenario>> {
        self.scenarios.get(&id)
    }

    /// How many scenarios there are.
    pub fn len(&self) -> usize {
        self.scenarios.len()
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(id: i32) -> ScenarioHeader {
        let all = Gate {
            minimum: 0,
            maximum: i32::MAX,
        };
        ScenarioHeader {
            id,
            title: "Dorion Hunt".to_owned(),
            duration_seconds: 604_800,
            maximum_completions: 500,
            per_user_limit: 1,
            is_completion_notice: true,
            count_per_completion: 1,
            level: Gate {
                minimum: 60,
                maximum: 85,
            },
            awake_level: all,
            game_master_level: all,
            gear_score: all,
            created_by: 0,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn kill(rule: i32, number: i16, npc: i32) -> KillTarget {
        KillTarget {
            rule,
            number,
            npc: NpcId(npc),
            is_bowl_only: false,
            needed: [1; PARTY_SIZES],
        }
    }

    #[test]
    fn the_rules_join_their_scenario_in_order_and_orphans_are_left_out() {
        let rows = ScenarioRows {
            headers: vec![header(1), header(2)],
            kills: vec![
                (1, kill(1, 2, 55_001)),
                (1, kill(1, 1, 50_001)),
                (9, kill(1, 1, 1)),
            ],
            fish: vec![(
                2,
                FishRule {
                    rule: 3,
                    catches: 10,
                    escapes: 0,
                },
            )],
            ..ScenarioRows::default()
        };
        let table = ScenarioTable::new(rows);
        assert_eq!(table.len(), 2);
        let first = table.get(1).unwrap();
        let npcs: Vec<i32> = first.kills.iter().map(|t| t.npc.0).collect();
        assert_eq!(npcs, [50_001, 55_001]);
        assert!(first.has_rules());
        assert_eq!(table.get(2).unwrap().fish.len(), 1);
        assert!(table.get(9).is_none(), "a rule without its header");
    }

    #[test]
    fn a_scenario_without_rules_asks_for_nothing_and_a_gate_is_inclusive() {
        let table = ScenarioTable::new(ScenarioRows {
            headers: vec![header(1)],
            ..ScenarioRows::default()
        });
        assert!(!table.get(1).unwrap().has_rules());
        let level = header(1).level;
        assert!(level.admits(60) && level.admits(85));
        assert!(!level.admits(59) && !level.admits(86));
    }
}
