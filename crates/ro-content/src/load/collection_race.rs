//! Loading the Collection Race Plus scenarios and their rules (K391 (1), [`crate::collection_race`]). `timestamptz`
//! is read as Unix seconds.

use ro_util::{ItemId, NpcId};
use sqlx::PgConnection;

use crate::ContentError;
use crate::collection_race::{
    ConsumeTarget, FishRule, Gate, GatherTarget, KillTarget, ProfessionNeed, RewardKind,
    RewardLine, ScenarioHeader, ScenarioRows, ScenarioTable,
};

/// Every scenario with its rules.
pub(super) async fn read_collection_races(
    conn: &mut PgConnection,
) -> Result<ScenarioTable, ContentError> {
    let headers = sqlx::query!(
        "SELECT scenario_id, title, duration_seconds, maximum_completions, per_user_limit, is_completion_notice, \
                count_per_completion, minimum_level, maximum_level, minimum_awake_level, maximum_awake_level, \
                minimum_game_master_level, maximum_game_master_level, minimum_gear_score, maximum_gear_score, \
                created_by, extract(epoch FROM created_at)::bigint AS \"created_at!\", \
                extract(epoch FROM updated_at)::bigint AS \"updated_at!\" \
         FROM content.collection_race_scenario ORDER BY scenario_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| ScenarioHeader {
        id: r.scenario_id,
        title: r.title,
        duration_seconds: r.duration_seconds,
        maximum_completions: r.maximum_completions,
        per_user_limit: r.per_user_limit,
        is_completion_notice: r.is_completion_notice,
        count_per_completion: r.count_per_completion,
        level: Gate {
            minimum: r.minimum_level,
            maximum: r.maximum_level,
        },
        awake_level: Gate {
            minimum: r.minimum_awake_level,
            maximum: r.maximum_awake_level,
        },
        game_master_level: Gate {
            minimum: r.minimum_game_master_level,
            maximum: r.maximum_game_master_level,
        },
        gear_score: Gate {
            minimum: r.minimum_gear_score,
            maximum: r.maximum_gear_score,
        },
        created_by: r.created_by,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
    .collect();
    let professions = sqlx::query!(
        "SELECT scenario_id, crafting_type, minimum_level, maximum_level \
         FROM content.collection_race_scenario_profession ORDER BY scenario_id, crafting_type"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let need = ProfessionNeed {
            crafting_type: r.crafting_type,
            level: Gate {
                minimum: r.minimum_level,
                maximum: r.maximum_level,
            },
        };
        (r.scenario_id, need)
    })
    .collect();
    let kills = sqlx::query!(
        "SELECT scenario_id, kill_id, target_number, npc_id, is_bowl_only, solo_count, party2_count, party3_count, \
                party4_count, party5_count, party6_count, party7_count, party8_count \
         FROM content.collection_race_scenario_kill_target ORDER BY scenario_id, kill_id, target_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let target = KillTarget {
            rule: r.kill_id,
            number: r.target_number,
            npc: NpcId(r.npc_id),
            is_bowl_only: r.is_bowl_only,
            needed: [
                r.solo_count,
                r.party2_count,
                r.party3_count,
                r.party4_count,
                r.party5_count,
                r.party6_count,
                r.party7_count,
                r.party8_count,
            ],
        };
        (r.scenario_id, target)
    })
    .collect();
    let consumes = sqlx::query!(
        "SELECT scenario_id, kill_id, target_number, item_id, solo_count, party2_count, party3_count, \
                party4_count, party5_count, party6_count, party7_count, party8_count \
         FROM content.collection_race_scenario_consume_target ORDER BY scenario_id, kill_id, target_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let target = ConsumeTarget {
            rule: r.kill_id,
            number: r.target_number,
            item: ItemId(r.item_id),
            needed: [
                r.solo_count,
                r.party2_count,
                r.party3_count,
                r.party4_count,
                r.party5_count,
                r.party6_count,
                r.party7_count,
                r.party8_count,
            ],
        };
        (r.scenario_id, target)
    })
    .collect();
    let gathers = sqlx::query!(
        "SELECT scenario_id, kill_id, target_number, gathering_object_id, required_count \
         FROM content.collection_race_scenario_gather_target ORDER BY scenario_id, kill_id, target_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let target = GatherTarget {
            rule: r.kill_id,
            number: r.target_number,
            object: r.gathering_object_id,
            needed: r.required_count,
        };
        (r.scenario_id, target)
    })
    .collect();
    let fish = sqlx::query!(
        "SELECT scenario_id, kill_id, catch_count, escape_count \
         FROM content.collection_race_scenario_fish_rule ORDER BY scenario_id, kill_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let rule = FishRule {
            rule: r.kill_id,
            catches: r.catch_count,
            escapes: r.escape_count,
        };
        (r.scenario_id, rule)
    })
    .collect();
    let rewards = sqlx::query!(
        "SELECT scenario_id, kill_id, line_number, reward_type, rate_basis_points, item_id, item_count, \
                duration_hours, item_flag, pool_number \
         FROM content.collection_race_scenario_reward ORDER BY scenario_id, kill_id, line_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .filter_map(|r| {
        // The check constraint ties the pool to type 1; a row that slips past it is not paid.
        let kind = match (r.reward_type, r.pool_number) {
            (0, None) => RewardKind::Item,
            (1, Some(pool)) => RewardKind::Pool(pool),
            _ => return None,
        };
        let line = RewardLine {
            rule: r.kill_id,
            line: r.line_number,
            kind,
            rate_basis_points: r.rate_basis_points,
            item: ItemId(r.item_id),
            count: r.item_count,
            duration_hours: r.duration_hours,
            flag: r.item_flag,
        };
        Some((r.scenario_id, line))
    })
    .collect();
    Ok(ScenarioTable::new(ScenarioRows {
        headers,
        professions,
        kills,
        consumes,
        gathers,
        fish,
        rewards,
    }))
}
