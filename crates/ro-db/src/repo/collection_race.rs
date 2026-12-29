//! The state of a running Collection Race Plus (`game.collection_race_run`, `game.character_collection_race` and the
//! four counter tables; `docs/data/tables/collection_race_run.md`, `character_collection_race.md`,
//! `collection_race_scenario_rules.md`; K391 (1)). Written at an acceptance and a completion; the counters are
//! written together once a minute and at the end, never per kill (K171, K393 (6)), and read back when the race goes
//! on after a restart.
//!
//! A completion is one transaction: the total of the run rises only while it stays within the scenario's maximum
//! (a conditional update, so the last place goes to one player), the player's completions rise and its acceptance
//! ends, and the rewards wait as `pending_reward` lines (source `collection_race`).

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::event_run::EventRunId;
use super::pending_reward::{self, RewardLineRow, RewardSource};
use crate::DbError;

/// The run row of a race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceRunRow {
    /// `event_serial`.
    pub serial: i32,
    /// `event_run_id`.
    pub run: EventRunId,
    /// `scenario_id`.
    pub scenario: i32,
    /// `title`.
    pub title: String,
    /// `maximum_completions`.
    pub maximum_completions: i32,
    /// `per_user_limit`.
    pub per_user_limit: i32,
    /// `count_per_completion`.
    pub count_per_completion: i32,
}

/// A player of a race as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RacerRow {
    /// The player.
    pub character: CharacterId,
    /// When it accepted, Unix seconds; `None` = not accepted now.
    pub accepted_at: Option<i64>,
    /// Its completions.
    pub completed: i32,
}

/// The party sizes of a kill counter: alone, then 2 to 8.
pub const COUNTER_PARTY_SIZES: usize = 8;

/// What a stored counter counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceCounter {
    /// `character_collection_race_kill_counter`: the kills of a monster by party size.
    Kill {
        /// `rule_id`.
        rule: i32,
        /// `npc_id`.
        npc: i32,
        /// `solo_count`, `party2_count` .. `party8_count`.
        counts: [i32; COUNTER_PARTY_SIZES],
    },
    /// `character_collection_race_gather_counter`.
    Gather {
        /// `rule_id`.
        rule: i32,
        /// `gathering_object_id`.
        object: i32,
        /// `gathered_count`.
        count: i32,
    },
    /// `character_collection_race_fish_counter`.
    Fish {
        /// `rule_id`.
        rule: i32,
        /// `catch_count`.
        catches: i32,
        /// `escape_count`.
        escapes: i32,
    },
    /// `character_collection_race_consume_counter`.
    Consume {
        /// `rule_id`.
        rule: i32,
        /// `item_id`.
        item: i32,
        /// `consumed_count`.
        count: i32,
    },
}

/// A counter of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterRow {
    /// The player.
    pub character: CharacterId,
    /// `character_class` (`CharacterClass`).
    pub class: i16,
    /// What it counts.
    pub counter: RaceCounter,
}

/// A race as stored: the total, the players and their counters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredRace {
    /// `completed_total`.
    pub completed_total: i32,
    /// The players.
    pub racers: Vec<RacerRow>,
    /// Their counters.
    pub counters: Vec<CounterRow>,
}

/// A completion to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceCompletion {
    /// The race.
    pub serial: i32,
    /// The player.
    pub character: CharacterId,
    /// The player's completions with this one, from 1: it numbers the reward (`pending_reward.source_id`).
    pub number: i32,
    /// How much it counts towards the total.
    pub count: i32,
    /// The reward lines.
    pub lines: Vec<RewardLineRow>,
}

/// The columns of the kill counters of one write.
#[derive(Default)]
struct KillColumns {
    characters: Vec<i64>,
    classes: Vec<i16>,
    rules: Vec<i32>,
    npcs: Vec<i32>,
    counts: [Vec<i32>; COUNTER_PARTY_SIZES],
}

impl KillColumns {
    fn push(
        &mut self,
        character: i64,
        class: i16,
        rule: i32,
        npc: i32,
        counts: [i32; COUNTER_PARTY_SIZES],
    ) {
        self.characters.push(character);
        self.classes.push(class);
        self.rules.push(rule);
        self.npcs.push(npc);
        for (column, count) in self.counts.iter_mut().zip(counts) {
            column.push(count);
        }
    }
}

/// The completions a serial may number in one `source_id` (`serial * this + number`).
const COMPLETIONS_PER_SERIAL: i64 = 1_000_000;

/// The race state in Postgres.
#[derive(Debug, Clone)]
pub struct CollectionRaceRepo {
    pool: PgPool,
}

impl CollectionRaceRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Opens the run row of a race, or finds it after a restart, and reads its state.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe.
    pub async fn open(&self, run: &RaceRunRow) -> Result<StoredRace, DbError> {
        sqlx::query!(
            "INSERT INTO game.collection_race_run
                 (event_serial, event_run_id, scenario_id, title, completed_total, maximum_completions,
                  per_user_limit, count_per_completion)
             VALUES ($1, $2, $3, $4, 0, $5, $6, $7)
             ON CONFLICT (event_serial) DO NOTHING",
            run.serial,
            run.run.0,
            run.scenario,
            run.title,
            run.maximum_completions,
            run.per_user_limit,
            run.count_per_completion,
        )
        .execute(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            "SELECT completed_total FROM game.collection_race_run WHERE event_serial = $1",
            run.serial,
        )
        .fetch_one(&self.pool)
        .await?;
        let racers = sqlx::query!(
            r#"SELECT character_id, extract(epoch FROM accepted_at)::int8 AS "accepted_at?", completed_count
               FROM game.character_collection_race WHERE event_serial = $1 ORDER BY character_id"#,
            run.serial,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| RacerRow {
            character: CharacterId(row.character_id),
            accepted_at: row.accepted_at,
            completed: row.completed_count,
        })
        .collect();
        let counters = self.counters(run.serial).await?;
        Ok(StoredRace {
            completed_total: total,
            racers,
            counters,
        })
    }

    /// Every counter of race `serial`.
    async fn counters(&self, serial: i32) -> Result<Vec<CounterRow>, DbError> {
        let mut rows = Vec::new();
        for r in sqlx::query!(
            "SELECT character_id, character_class, rule_id, npc_id, solo_count, party2_count, party3_count,
                    party4_count, party5_count, party6_count, party7_count, party8_count
             FROM game.character_collection_race_kill_counter WHERE event_serial = $1
             ORDER BY character_id, character_class, rule_id, npc_id",
            serial,
        )
        .fetch_all(&self.pool)
        .await?
        {
            rows.push(CounterRow {
                character: CharacterId(r.character_id),
                class: r.character_class,
                counter: RaceCounter::Kill {
                    rule: r.rule_id,
                    npc: r.npc_id,
                    counts: [
                        r.solo_count,
                        r.party2_count,
                        r.party3_count,
                        r.party4_count,
                        r.party5_count,
                        r.party6_count,
                        r.party7_count,
                        r.party8_count,
                    ],
                },
            });
        }
        for r in sqlx::query!(
            "SELECT character_id, character_class, rule_id, gathering_object_id, gathered_count
             FROM game.character_collection_race_gather_counter WHERE event_serial = $1
             ORDER BY character_id, character_class, rule_id, gathering_object_id",
            serial,
        )
        .fetch_all(&self.pool)
        .await?
        {
            rows.push(CounterRow {
                character: CharacterId(r.character_id),
                class: r.character_class,
                counter: RaceCounter::Gather {
                    rule: r.rule_id,
                    object: r.gathering_object_id,
                    count: r.gathered_count,
                },
            });
        }
        for r in sqlx::query!(
            "SELECT character_id, character_class, rule_id, catch_count, escape_count
             FROM game.character_collection_race_fish_counter WHERE event_serial = $1
             ORDER BY character_id, character_class, rule_id",
            serial,
        )
        .fetch_all(&self.pool)
        .await?
        {
            rows.push(CounterRow {
                character: CharacterId(r.character_id),
                class: r.character_class,
                counter: RaceCounter::Fish {
                    rule: r.rule_id,
                    catches: r.catch_count,
                    escapes: r.escape_count,
                },
            });
        }
        for r in sqlx::query!(
            "SELECT character_id, character_class, rule_id, item_id, consumed_count
             FROM game.character_collection_race_consume_counter WHERE event_serial = $1
             ORDER BY character_id, character_class, rule_id, item_id",
            serial,
        )
        .fetch_all(&self.pool)
        .await?
        {
            rows.push(CounterRow {
                character: CharacterId(r.character_id),
                class: r.character_class,
                counter: RaceCounter::Consume {
                    rule: r.rule_id,
                    item: r.item_id,
                    count: r.consumed_count,
                },
            });
        }
        Ok(rows)
    }

    /// Writes the counters `rows` of race `serial` in one transaction: each replaces its stored value. A counter of a
    /// player without its race row is refused by the foreign key, and nothing is written then.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe.
    pub async fn write_counters(&self, serial: i32, rows: &[CounterRow]) -> Result<(), DbError> {
        let mut kills = KillColumns::default();
        let mut gathers = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut fish = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut consumes = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for row in rows {
            let (character, class) = (row.character.0, row.class);
            match row.counter {
                RaceCounter::Kill { rule, npc, counts } => {
                    kills.push(character, class, rule, npc, counts)
                }
                RaceCounter::Gather {
                    rule,
                    object,
                    count,
                } => {
                    gathers.0.push(character);
                    gathers.1.push(class);
                    gathers.2.push(rule);
                    gathers.3.push(object);
                    gathers.4.push(count);
                }
                RaceCounter::Fish {
                    rule,
                    catches,
                    escapes,
                } => {
                    fish.0.push(character);
                    fish.1.push(class);
                    fish.2.push(rule);
                    fish.3.push(catches);
                    fish.4.push(escapes);
                }
                RaceCounter::Consume { rule, item, count } => {
                    consumes.0.push(character);
                    consumes.1.push(class);
                    consumes.2.push(rule);
                    consumes.3.push(item);
                    consumes.4.push(count);
                }
            }
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "INSERT INTO game.character_collection_race_kill_counter AS k
                 (character_id, event_serial, character_class, rule_id, npc_id, solo_count, party2_count,
                  party3_count, party4_count, party5_count, party6_count, party7_count, party8_count)
             SELECT n.character_id, $1, n.character_class, n.rule_id, n.npc_id, n.solo, n.p2, n.p3, n.p4, n.p5,
                    n.p6, n.p7, n.p8
             FROM unnest($2::int8[], $3::int2[], $4::int4[], $5::int4[], $6::int4[], $7::int4[], $8::int4[],
                         $9::int4[], $10::int4[], $11::int4[], $12::int4[], $13::int4[])
                  AS n(character_id, character_class, rule_id, npc_id, solo, p2, p3, p4, p5, p6, p7, p8)
             ON CONFLICT (character_id, event_serial, character_class, rule_id, npc_id) DO UPDATE
             SET solo_count = excluded.solo_count, party2_count = excluded.party2_count,
                 party3_count = excluded.party3_count, party4_count = excluded.party4_count,
                 party5_count = excluded.party5_count, party6_count = excluded.party6_count,
                 party7_count = excluded.party7_count, party8_count = excluded.party8_count",
            serial,
            &kills.characters,
            &kills.classes,
            &kills.rules,
            &kills.npcs,
            &kills.counts[0],
            &kills.counts[1],
            &kills.counts[2],
            &kills.counts[3],
            &kills.counts[4],
            &kills.counts[5],
            &kills.counts[6],
            &kills.counts[7],
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO game.character_collection_race_gather_counter
                 (character_id, event_serial, character_class, rule_id, gathering_object_id, gathered_count)
             SELECT n.character_id, $1, n.character_class, n.rule_id, n.object_id, n.count
             FROM unnest($2::int8[], $3::int2[], $4::int4[], $5::int4[], $6::int4[])
                  AS n(character_id, character_class, rule_id, object_id, count)
             ON CONFLICT (character_id, event_serial, character_class, rule_id, gathering_object_id) DO UPDATE
             SET gathered_count = excluded.gathered_count",
            serial,
            &gathers.0,
            &gathers.1,
            &gathers.2,
            &gathers.3,
            &gathers.4,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO game.character_collection_race_fish_counter
                 (character_id, event_serial, character_class, rule_id, catch_count, escape_count)
             SELECT n.character_id, $1, n.character_class, n.rule_id, n.catches, n.escapes
             FROM unnest($2::int8[], $3::int2[], $4::int4[], $5::int4[], $6::int4[])
                  AS n(character_id, character_class, rule_id, catches, escapes)
             ON CONFLICT (character_id, event_serial, character_class, rule_id) DO UPDATE
             SET catch_count = excluded.catch_count, escape_count = excluded.escape_count",
            serial,
            &fish.0,
            &fish.1,
            &fish.2,
            &fish.3,
            &fish.4,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO game.character_collection_race_consume_counter
                 (character_id, event_serial, character_class, rule_id, item_id, consumed_count)
             SELECT n.character_id, $1, n.character_class, n.rule_id, n.item_id, n.count
             FROM unnest($2::int8[], $3::int2[], $4::int4[], $5::int4[], $6::int4[])
                  AS n(character_id, character_class, rule_id, item_id, count)
             ON CONFLICT (character_id, event_serial, character_class, rule_id, item_id) DO UPDATE
             SET consumed_count = excluded.consumed_count",
            serial,
            &consumes.0,
            &consumes.1,
            &consumes.2,
            &consumes.3,
            &consumes.4,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// `character` accepted the race at `at` (Unix seconds).
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe.
    pub async fn accept(
        &self,
        serial: i32,
        character: CharacterId,
        at: i64,
    ) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.character_collection_race (character_id, event_serial, is_accepted, accepted_at, completed_count)
             VALUES ($1, $2, true, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 second', 0)
             ON CONFLICT (character_id, event_serial) DO UPDATE
             SET is_accepted = true, accepted_at = excluded.accepted_at",
            character.0,
            serial,
            at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Writes a completion; `false` = the race has no completion left for it, and nothing was written.
    ///
    /// # Errors
    /// [`DbError`]; nothing is written then.
    pub async fn complete(&self, done: &RaceCompletion, at: Timestamp) -> Result<bool, DbError> {
        let mut tx = self.pool.begin().await?;
        let counted = sqlx::query_scalar!(
            "UPDATE game.collection_race_run SET completed_total = completed_total + $2
             WHERE event_serial = $1 AND completed_total + $2 <= maximum_completions
             RETURNING completed_total",
            done.serial,
            done.count,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if counted.is_none() {
            return Ok(false);
        }
        sqlx::query!(
            "UPDATE game.character_collection_race
             SET completed_count = completed_count + 1, is_accepted = false, accepted_at = NULL
             WHERE character_id = $1 AND event_serial = $2",
            done.character.0,
            done.serial,
        )
        .execute(&mut *tx)
        .await?;
        let source = i64::from(done.serial)
            .saturating_mul(COMPLETIONS_PER_SERIAL)
            .saturating_add(i64::from(done.number));
        if !done.lines.is_empty() {
            pending_reward::park(
                &mut tx,
                done.character,
                RewardSource::CollectionRace,
                source,
                &done.lines,
                at,
            )
            .await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(true)
    }
}
