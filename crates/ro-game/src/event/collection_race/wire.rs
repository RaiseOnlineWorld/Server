//! The records of a running Collection Race Plus (K391 (1); RE 7-25, Q4 and row 14): the race writes them itself
//! (R-PROTO-6) for the event service, which hands them to the player's instance.
//!
//! - `SendClinetUpdateCollectionRacePlusAll`: the race, the scenario and the player's counters, for the window;
//! - `SendClinetUpdateCollectionRacePlusTask` / `…Gather` / `…Fish`: the one counter that changed;
//! - `SendClinetCollectionRacePlusPartyCountChange`: the player's party size changed, with the kill targets as that
//!   size needs and counts them (`guessed`: sent with the first counted kill after the change);
//! - the results of an acceptance and a completion.
//!
//! Every time is Unix seconds, UTC (`…UnixTimeUTC`); the scenario's dates are the engine's ticks.

use ro_content::collection_race::{CERTAIN_BASIS_POINTS, RewardKind, RewardLine, Scenario};
use ro_protocol::FString;
use ro_protocol::enums::{ECollectionRacePlusResultCode as Code, ECollectionRacePlusRewardType};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::{
    CollectionRacePlusClientStatus, CollectionRacePlusConsumeRule, CollectionRacePlusConsumeTarget,
    CollectionRacePlusFishCounter, CollectionRacePlusFishRule, CollectionRacePlusGatherCounter,
    CollectionRacePlusGatherRule, CollectionRacePlusGatherTarget, CollectionRacePlusKillCounter,
    CollectionRacePlusKillProgress, CollectionRacePlusKillRule, CollectionRacePlusKillTarget,
    CollectionRacePlusReqProfession, CollectionRacePlusReward, CollectionRacePlusRewardItem,
    CollectionRacePlusRewardRule, CollectionRacePlusScenario,
};
use ro_protocol::ue::DateTime;
use ro_util::CharacterId;

use super::progress::{PARTY_SIZES, ProgressChange, RaceTarget};
use super::race::{Race, TargetSource};
use crate::event::notice::EventCall;

/// The milliseconds of a second.
const MS_PER_SECOND: i64 = 1000;

fn wire(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn unix(seconds: i64) -> i32 {
    i32::try_from(seconds).unwrap_or(0)
}

/// The engine's ticks of `seconds` (Unix, UTC); 0 when they do not fit.
fn date_time(seconds: i64) -> DateTime {
    let ticks = seconds
        .checked_mul(MS_PER_SECOND)
        .and_then(|ms| ms.checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS))
        .and_then(|ticks| ticks.checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS));
    DateTime {
        ticks: ticks.unwrap_or(0),
    }
}

/// A reward line as the client shows it: `Duration` is the rental time in hours (K391 (1)).
fn reward_item(line: &RewardLine) -> CollectionRacePlusRewardItem {
    CollectionRacePlusRewardItem {
        rate: line.rate_basis_points,
        num: line.item.0,
        count: line.count,
        duration: line.duration_hours,
        item_flag: i32::from(line.flag),
        expiration: 0,
    }
}

/// The reward rules: an item line is one reward; the lines of a pool are one reward with the pool's items.
fn reward_rules(scenario: &Scenario) -> Vec<CollectionRacePlusRewardRule> {
    let mut rules: Vec<CollectionRacePlusRewardRule> = Vec::new();
    for line in &scenario.rewards {
        let rule = match rules.iter_mut().position(|r| r.kill_id == line.rule) {
            Some(place) => place,
            None => {
                rules.push(CollectionRacePlusRewardRule {
                    kill_id: line.rule,
                    rewards: Vec::new(),
                });
                rules.len().saturating_sub(1)
            }
        };
        let Some(rule) = rules.get_mut(rule) else {
            continue;
        };
        match line.kind {
            RewardKind::Item => rule.rewards.push(CollectionRacePlusReward {
                collection_race_plus_reward_type: ECollectionRacePlusRewardType::Item,
                rate: line.rate_basis_points,
                item: reward_item(line),
                items: Vec::new(),
            }),
            RewardKind::Pool(pool) => {
                let same_pool = |other: &RewardLine| other.kind == RewardKind::Pool(pool);
                // The first line of a pool writes it; its other lines are its items.
                if scenario
                    .rewards
                    .iter()
                    .find(|other| other.rule == line.rule && same_pool(other))
                    .is_some_and(|first| first.line == line.line)
                {
                    let items: Vec<CollectionRacePlusRewardItem> = scenario
                        .rewards
                        .iter()
                        .filter(|other| other.rule == line.rule && same_pool(other))
                        .map(reward_item)
                        .collect();
                    rule.rewards.push(CollectionRacePlusReward {
                        collection_race_plus_reward_type: ECollectionRacePlusRewardType::Pool,
                        rate: CERTAIN_BASIS_POINTS,
                        item: empty_item(),
                        items,
                    });
                }
            }
        }
    }
    rules
}

/// The `Item` of a pool reward, which carries its lines in `Items`: empty. A pool is drawn once for certain
/// (`guessed`); its items carry their weights.
fn empty_item() -> CollectionRacePlusRewardItem {
    CollectionRacePlusRewardItem {
        rate: 0,
        num: 0,
        count: 0,
        duration: 0,
        item_flag: 0,
        expiration: 0,
    }
}

/// The scenario as the client's window shows it.
pub fn scenario(scenario: &Scenario) -> CollectionRacePlusScenario {
    let header = &scenario.header;
    let mut kill_rules: Vec<CollectionRacePlusKillRule> = Vec::new();
    for kill in &scenario.kills {
        let [solo, party2, party3, party4, party5, party6, party7, party8] = kill.needed;
        let target = CollectionRacePlusKillTarget {
            bowl_only: kill.is_bowl_only,
            ssid: kill.npc.0,
            solo,
            party2,
            party3,
            party4,
            party5,
            party6,
            party7,
            party8,
        };
        match kill_rules.iter_mut().find(|r| r.kill_id == kill.rule) {
            Some(rule) => rule.targets.push(target),
            None => kill_rules.push(CollectionRacePlusKillRule {
                kill_id: kill.rule,
                targets: vec![target],
            }),
        }
    }
    let mut consume_rules: Vec<CollectionRacePlusConsumeRule> = Vec::new();
    for consume in &scenario.consumes {
        let [solo, party2, party3, party4, party5, party6, party7, party8] = consume.needed;
        let target = CollectionRacePlusConsumeTarget {
            num: consume.item.0,
            solo,
            party2,
            party3,
            party4,
            party5,
            party6,
            party7,
            party8,
        };
        match consume_rules.iter_mut().find(|r| r.kill_id == consume.rule) {
            Some(rule) => rule.targets.push(target),
            None => consume_rules.push(CollectionRacePlusConsumeRule {
                kill_id: consume.rule,
                targets: vec![target],
            }),
        }
    }
    let mut gather_rules: Vec<CollectionRacePlusGatherRule> = Vec::new();
    for gather in &scenario.gathers {
        let target = CollectionRacePlusGatherTarget {
            object_id: gather.object,
            count: gather.needed,
        };
        match gather_rules.iter_mut().find(|r| r.kill_id == gather.rule) {
            Some(rule) => rule.targets.push(target),
            None => gather_rules.push(CollectionRacePlusGatherRule {
                kill_id: gather.rule,
                targets: vec![target],
            }),
        }
    }
    CollectionRacePlusScenario {
        id: header.id,
        title: FString::new(&header.title),
        duration_sec: header.duration_seconds,
        max_completions: header.maximum_completions,
        per_user_limit: header.per_user_limit,
        completion_notice: header.is_completion_notice,
        count_per_completion: header.count_per_completion,
        min_level: header.level.minimum,
        max_level: header.level.maximum,
        min_awake_level: header.awake_level.minimum,
        max_awake_level: header.awake_level.maximum,
        min_gm_level: header.game_master_level.minimum,
        max_gm_level: header.game_master_level.maximum,
        min_gear_score: header.gear_score.minimum,
        max_gear_score: header.gear_score.maximum,
        req_professions: scenario
            .professions
            .iter()
            .map(|need| CollectionRacePlusReqProfession {
                profession: i32::from(need.crafting_type),
                min_level: need.level.minimum,
                max_level: need.level.maximum,
            })
            .collect(),
        kill_rules,
        consume_rules,
        gather_rules,
        fish_rules: scenario
            .fish
            .iter()
            .map(|fish| CollectionRacePlusFishRule {
                kill_id: fish.rule,
                catch_count: fish.catches,
                escape_count: fish.escapes,
            })
            .collect(),
        reward_rules: reward_rules(scenario),
        created_by: header.created_by,
        created_at: date_time(header.created_at),
        updated_at: date_time(header.updated_at),
    }
}

/// The counters of `who` for target `index`, zero when it has none.
fn counters_of(race: &Race, who: CharacterId, index: usize) -> [u32; PARTY_SIZES] {
    race.racer(who)
        .and_then(|racer| racer.progress().counters(index).copied())
        .unwrap_or([0; PARTY_SIZES])
}

fn kill_counter(rule: i32, npc: i32, counts: [u32; PARTY_SIZES]) -> CollectionRacePlusKillCounter {
    let [solo, party2, party3, party4, party5, party6, party7, party8] = counts.map(wire);
    CollectionRacePlusKillCounter {
        kill_id: rule,
        ssid: npc,
        solo,
        party2,
        party3,
        party4,
        party5,
        party6,
        party7,
        party8,
    }
}

/// `SendClinetUpdateCollectionRacePlusAll` for `who`.
pub fn status(race: &Race, who: CharacterId) -> EventCall {
    let setup = race.setup();
    let racer = race.racer(who);
    let mut kills = Vec::new();
    let mut gathers = Vec::new();
    let mut fish = Vec::new();
    for (index, source) in race.sources().iter().enumerate() {
        let counts = counters_of(race, who, index);
        let [first, second, ..] = counts;
        match *source {
            TargetSource::Kill { rule, npc, .. } => kills.push(kill_counter(rule, npc.0, counts)),
            TargetSource::Gather { rule, object } => {
                gathers.push(CollectionRacePlusGatherCounter {
                    kill_id: rule,
                    object_id: object,
                    count: wire(first),
                })
            }
            TargetSource::Fish { rule } => fish.push(CollectionRacePlusFishCounter {
                kill_id: rule,
                catch_count: wire(first),
                escape_count: wire(second),
            }),
            // The client has no counter of used-up items.
            TargetSource::Consume { .. } => {}
        }
    }
    // `guessed`: the rule the kill counters are for, the first kill rule (catalog ClientStatus.KillId).
    let kill_id = setup.scenario.kills.first().map_or(0, |kill| kill.rule);
    let status = CollectionRacePlusClientStatus {
        scenario_id: setup.scenario.id(),
        event_start_unix_time_utc: unix(setup.starts_at),
        event_expire_unix_time_utc: unix(setup.expires_at),
        b_accepted: racer.is_some_and(|r| r.accepted_at.is_some()),
        completed_count: racer.map_or(0, |r| r.completed),
        event_completed_total: race.completed_total(),
        accept_unix_time_utc: racer.and_then(|r| r.accepted_at).map_or(0, unix),
        kill_id,
        kill_counters: kills,
        gather_counters: gathers,
        fish_counters: fish,
        scenario: scenario(&setup.scenario),
    };
    EventCall::RaceStatus(Box::new(
        pawn::SendClinetUpdateCollectionRacePlusAllParams {
            update_status: Some(status),
        },
    ))
}

/// The record of the counter `change` of `who`; `None` for a used-up item (the client has no counter of it).
pub fn counter(race: &Race, who: CharacterId, change: &ProgressChange) -> Option<EventCall> {
    let scenario_id = Some(race.setup().scenario.id());
    let counts = counters_of(race, who, change.target);
    let [first, second, ..] = counts;
    Some(match *race.sources().get(change.target)? {
        TargetSource::Kill { rule, npc, .. } => {
            EventCall::RaceTask(pawn::SendClinetUpdateCollectionRacePlusTaskParams {
                scenario_id,
                update_counter: Some(kill_counter(rule, npc.0, counts)),
            })
        }
        TargetSource::Gather { rule, object } => {
            EventCall::RaceGather(pawn::SendClinetUpdateCollectionRacePlusGatherParams {
                scenario_id,
                update_counter: Some(CollectionRacePlusGatherCounter {
                    kill_id: rule,
                    object_id: object,
                    count: wire(first),
                }),
            })
        }
        TargetSource::Fish { rule } => {
            EventCall::RaceFish(pawn::SendClinetUpdateCollectionRacePlusFishParams {
                scenario_id,
                update_counter: Some(CollectionRacePlusFishCounter {
                    kill_id: rule,
                    catch_count: wire(first),
                    escape_count: wire(second),
                }),
            })
        }
        TargetSource::Consume { .. } => return None,
    })
}

/// `SendClinetCollectionRacePlusPartyCountChange`: the kill targets of `who` as a party of `party_size` needs and
/// counts them.
pub fn party_size(race: &Race, who: CharacterId, party_size: usize) -> EventCall {
    let size = party_size.clamp(1, PARTY_SIZES);
    let place = size.saturating_sub(1);
    let progress: Vec<CollectionRacePlusKillProgress> = race
        .sources()
        .iter()
        .zip(race.targets())
        .enumerate()
        .filter_map(|(index, (source, target))| {
            let TargetSource::Kill {
                npc, is_bowl_only, ..
            } = *source
            else {
                return None;
            };
            let counts = counters_of(race, who, index);
            Some(CollectionRacePlusKillProgress {
                ssid: npc.0,
                required_kills: wire(target_needed(target, size)),
                current_kills: wire(counts.get(place).copied().unwrap_or(0)),
                bowl_only: is_bowl_only,
            })
        })
        .collect();
    EventCall::RaceParty(pawn::SendClinetCollectionRacePlusPartyCountChangeParams {
        scenario_id: Some(race.setup().scenario.id()),
        party_size: Some(wire(u32::try_from(size).unwrap_or(1))),
        kill_progress: Some(progress),
    })
}

fn target_needed(target: &RaceTarget, size: usize) -> u32 {
    target.needed(size)
}

/// The answer to an acceptance of the running race.
pub fn accepted(race: &Race, code: Code) -> EventCall {
    EventCall::race_accepted(race.setup().scenario.id(), code)
}

/// The answer to a completion: the rewards that came true when it succeeded.
pub fn completed(race: &Race, code: Code, rewards: &[RewardLine]) -> EventCall {
    EventCall::RaceCompleted(pawn::SendClinetCollectionRacePlusCompleteResultParams {
        scenario_id: Some(race.setup().scenario.id()),
        result_code: Some(code),
        rewards: Some(rewards.iter().map(reward_item).collect()),
    })
}

#[cfg(test)]
mod tests;
