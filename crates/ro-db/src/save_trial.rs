//! The proof, before players are let in, that this binary can load and save a character of this
//! database with the rights it has (Phase 8 Task 7, health check of a deployment).
//!
//! It runs the repository's own load and save inside a transaction that is never committed: the
//! connection opens a transaction before the repository gets it, so the repository's `begin` and
//! `commit` only make and release savepoints, and closing the connection rolls everything back.
//!
//! **The points** (battle points `loyalty`, `loyalty_monthly`, action points) are no part of the
//! snapshot's own UPDATE since Phase 6: a save adds what the character earned as a difference
//! ([`CharacterSnapshot::points`], [`PointDelta`]). So the trial saves twice with one point of each
//! earned, and reads back the stored values plus two: a points path that writes nothing, writes the
//! difference as the value, or writes it once, fails it. The action points are earned in the period of
//! their stored game day, a day long; a character that never had one gets the day it was created.

use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, PgPool};

use ro_util::CharacterId;

use crate::{
    CharacterEntry, CharacterProgress, CharacterRepo, CharacterSnapshot, DbError, PgCharacterRepo,
    PointDelta, PointPeriod,
};

/// How long the trial waits for its connection.
const CONNECT_LIMIT: Duration = Duration::from_secs(5);

/// How often the trial saves the points it earned: twice, so a difference written as the value fails.
const POINT_SAVES: i32 = 2;

/// What a value read back has to be that is not.
const READ_BACK: &str = "a character saved and read back";

/// Loads the character that played last, saves it with points earned, loads it again and compares.
/// Nothing is kept.
/// `None`: the database holds no character yet, so there was nothing to try.
///
/// # Errors
/// The load or the save failed (a missing right, a table that does not fit this binary), or the
/// character read back differs.
pub async fn try_character_save(pool: &PgPool) -> Result<Option<CharacterId>, DbError> {
    let options = pool.connect_options().as_ref().clone();
    let trial = PgPoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .acquire_timeout(CONNECT_LIMIT)
        .after_connect(|conn, _meta| {
            Box::pin(async move {
                // The outer transaction. Its guard is forgotten on purpose: only the end of the
                // connection may end it, and that rolls it back.
                let outer = conn.begin().await?;
                std::mem::forget(outer);
                Ok(())
            })
        })
        .connect_with(options)
        .await?;
    let result = load_save_load(&trial).await;
    trial.close().await;
    result
}

async fn load_save_load(trial: &PgPool) -> Result<Option<CharacterId>, DbError> {
    let last = sqlx::query_scalar!(
        "SELECT character_id FROM game.character WHERE deleted_at IS NULL
         ORDER BY logged_out_at DESC NULLS LAST, character_id LIMIT 1"
    )
    .fetch_optional(trial)
    .await?;
    let Some(id) = last.map(CharacterId) else {
        return Ok(None);
    };
    let repo = PgCharacterRepo::new(trial.clone());
    let before = repo
        .load_entry(id)
        .await?
        .ok_or(DbError::NoSuchRow("character"))?;
    let (delta, expected) = earned(&before)?;
    let save = CharacterSnapshot {
        points: Some(delta),
        ..unchanged(&before)
    };
    for _ in 0..POINT_SAVES {
        repo.save_snapshot(&save).await?;
    }
    let after = repo
        .load_entry(id)
        .await?
        .ok_or(DbError::NoSuchRow("character"))?;
    if after == expected {
        Ok(Some(id))
    } else {
        Err(DbError::StoredValue(READ_BACK))
    }
}

/// One point of each kind earned in the period of the stored game day, and the entry after
/// [`POINT_SAVES`] saves of it. An action point is lost instead where more would not fit.
fn earned(before: &CharacterEntry) -> Result<(PointDelta, CharacterEntry), DbError> {
    let row = &before.row;
    let day = row
        .action_points_reset_day
        .unwrap_or_else(|| creation_day(row.created_at));
    let next = day
        .tomorrow()
        .map_err(|_| DbError::StoredValue("action_points_reset_day"))?;
    let period =
        PointPeriod::new(day, day, next).ok_or(DbError::StoredValue("action_points_reset_day"))?;
    let action_point = if row.action_points <= i32::MAX.saturating_sub(POINT_SAVES) {
        1
    } else {
        -1
    };
    let delta = PointDelta {
        battle_points: 1,
        battle_points_monthly: 1,
        action_points: action_point,
        period,
        brings_month: false,
        // No season: the points go to whatever season the row stores (`PointDelta::season`).
        season: None,
    };
    let times = i64::from(POINT_SAVES);
    let mut expected = before.clone();
    let out = &mut expected.row;
    out.loyalty = row
        .loyalty
        .checked_add(times)
        .ok_or(DbError::StoredValue("loyalty"))?;
    out.loyalty_monthly = row
        .loyalty_monthly
        .checked_add(times)
        .ok_or(DbError::StoredValue("loyalty_monthly"))?;
    out.action_points = action_point
        .checked_mul(POINT_SAVES)
        .and_then(|moved| row.action_points.checked_add(moved))
        .map(|points| points.max(0))
        .ok_or(DbError::StoredValue("action_points"))?;
    out.action_points_reset_day = Some(day);
    Ok((delta, expected))
}

/// The UTC date of `created_at`: a day of the past, which nobody sees, since nothing is kept.
fn creation_day(created_at: jiff::Timestamp) -> Date {
    created_at.to_zoned_datetime(TimeZone::UTC).date()
}

/// The save of a character nobody touched.
fn unchanged(entry: &CharacterEntry) -> CharacterSnapshot {
    let row = &entry.row;
    CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: row.channel,
        position: row.position.as_vec3(),
        rotation_yaw: row.rotation_yaw,
        level: row.level,
        experience: row.experience,
        writes_level_and_experience: true,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: row.game_total_seconds,
        logged_out_at: row.logged_out_at,
        shortcuts: Some(entry.shortcuts.clone()),
        saved_skills: Some(entry.saved_skills.clone()),
        professions: Some(entry.professions.clone()),
        progress: Some(CharacterProgress {
            strength: row.strength,
            stamina: row.stamina,
            dexterity: row.dexterity,
            intelligence: row.intelligence,
            charisma: row.charisma,
            stat_points: row.stat_points,
            skill_points: row.skill_points,
            awake_level: row.awake_level,
            class: row.class,
        }),
        item_durations: Vec::new(),
        item_decrements: Vec::new(),
        item_rune_flags: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: None,
        quests: crate::QuestSave::default(),
        settled_rewards: Vec::new(),
    }
}
