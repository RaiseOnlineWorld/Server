//! `save_storm`: the final saves of a full server, through the real persistence writer into a real
//! test database. It answers two questions of limit L8: how long one save holds the writer, and how
//! many saves run at once.
//!
//! Needs `RO_TEST_DB_URL`. The rows go into a leased test database (`TestDb::pooled`), which the next
//! lease cleans.

use crate::report::{SaveReport, nanos};
use anyhow::{Context, Result, anyhow, bail};
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterProgress, CharacterRepo, CharacterRow, CharacterShortcut,
    CharacterSnapshot, ItemDuration, MORPH_ARRAY_LEN, NewCharacter, PasswordHash, PgAccountRepo,
    PgCharacterRepo, PgItemRepo, PgPool, PoolSettings, SKILL_POINT_COLUMNS, SKILLBAR_SLOTS,
    SavedSkill, StartGrant, StartItem, connect_with,
};
use ro_game::persist::{PersistConfig, PersistJob, spawn_writer};
use ro_game::world::SaveCommitted;
use ro_util::{Clock, SystemClock};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// The zone, race, class and item of the made-up rows.
const ZONE: i32 = 7000;
const RACE: i32 = 8;
const CLASS: i32 = 106;
const KARUS: i32 = 1;
const ITEM: i32 = 110_010_041;
/// The first magic id of the made-up skills.
const FIRST_MAGIC: i32 = 105_001_001;
/// The size of a played character, chosen (nobody has counted one yet): every slot of the inventory
/// full, 14 worn pieces whose wear is written, two bars of skills, eight running buffs.
const INVENTORY_ITEMS: i32 = 32;
const WORN_ITEMS: i32 = 14;
const SHORTCUT_BARS: i16 = 2;
const RUNNING_BUFFS: i32 = 8;
/// `ELogTimingProcessSourceType` of the inventory and of the equipment.
const INVENTORY: i16 = 2;
const EQUIPMENT: i16 = 3;
/// How often the busy connections are counted.
const SAMPLE: Duration = Duration::from_millis(1);
/// A well-formed Argon2id string that hashes nothing.
const NO_PASSWORD: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU";

/// Creates `characters` characters, then queues the final save of each at once and waits for the
/// last. Creating them is most of the run and is not measured. Call it on a multi-thread runtime, as
/// the server runs.
///
/// # Errors
/// A database that refuses the rows, or a writer that ends.
pub async fn save_storm(characters: usize) -> Result<SaveReport> {
    if characters == 0 {
        bail!("save_storm needs at least one character");
    }
    let db = TestDb::pooled().await;
    seed(db.pool()).await?;
    let mut saves = Vec::with_capacity(characters);
    for n in 0..characters {
        saves.push(final_save(&create(db.pool(), n).await?, n)?);
    }

    let settings = PoolSettings::for_writer();
    let pool = connect_with(db.url(), &settings).await?;
    let config = PersistConfig::default();
    let (persist, writer) = spawn_writer(
        Arc::new(PgCharacterRepo::new(pool.clone())),
        Arc::new(PgItemRepo::new(pool.clone())),
        config,
        Arc::new(SystemClock) as Arc<dyn Clock>,
    );
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = tokio::spawn(count_busy(pool, Arc::clone(&stop)));

    let began = Instant::now();
    let mut answers = Vec::with_capacity(characters);
    for snapshot in saves {
        let (done, answer) = oneshot::channel();
        // Waits while the queue is full, as an instance offers a refused save again.
        persist
            .enqueue(PersistJob::FinalSave { snapshot, done })
            .await
            .map_err(|e| anyhow!("the writer refused a save: {e}"))?;
        answers.push(answer);
    }
    let mut failed = 0_usize;
    for answer in answers {
        if answer.await != Ok(SaveCommitted::Saved) {
            failed = failed.saturating_add(1);
        }
    }
    let total = began.elapsed();

    stop.store(true, Ordering::Relaxed);
    let (most_at_once, samples) = sampler.await.context("the sampler ended early")?;
    persist
        .drain()
        .await
        .map_err(|e| anyhow!("draining the writer: {e}"))?;
    writer.await.context("the writer ended badly")?;
    let count = u64::try_from(characters)?;
    Ok(SaveReport {
        characters,
        items_per_character: usize::try_from(INVENTORY_ITEMS.saturating_add(WORN_ITEMS))?,
        total_ns: nanos(total),
        per_save_ns: nanos(total) / count.max(1),
        failed,
        most_at_once,
        samples,
        pool_connections: settings.max_connections,
        queue_capacity: config.queue_capacity.get(),
    })
}

/// Counts, until `stop`, the connections of the writer's pool that are in use, which is the number of
/// saves that run at once: the most seen and the number of looks.
async fn count_busy(pool: PgPool, stop: Arc<AtomicBool>) -> (usize, u64) {
    let (mut most, mut samples) = (0_usize, 0_u64);
    while !stop.load(Ordering::Relaxed) {
        let open = usize::try_from(pool.size()).unwrap_or(usize::MAX);
        most = most.max(open.saturating_sub(pool.num_idle()));
        samples = samples.saturating_add(1);
        tokio::time::sleep(SAMPLE).await;
    }
    (most, samples)
}

/// The content rows the characters' foreign keys need: made-up rows of a test database, from the
/// constants above (R-DATA-3: runtime SQL as in the database tests).
async fn seed(pool: &PgPool) -> Result<()> {
    let statements = [
        format!(
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO content.class_start VALUES ({RACE}, {KARUS}, 0, {CLASS}, 70, 70, 60, 50, \
             40, 10, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING"
        ),
        "INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned(),
        format!(
            "INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, \
             1, 100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING"
        ),
        blank_row("item", "item_id", ITEM),
    ];
    let skills = (0..skill_count()).map(|n| blank_row("magic", "magic_id", magic(n)));
    for sql in statements.into_iter().chain(skills) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(pool)
            .await
            .context("a content row for the characters")?;
    }
    Ok(())
}

/// Skills the bars and the buffs name.
fn skill_count() -> i32 {
    i32::from(SHORTCUT_BARS.saturating_mul(SKILLBAR_SLOTS)).max(RUNNING_BUFFS)
}

fn magic(n: i32) -> i32 {
    FIRST_MAGIC.saturating_add(n)
}

/// A row of `content.<table>` with `key` = `id` and zero, false or empty text in every other column
/// that must hold something.
fn blank_row(table: &str, key: &str, id: i32) -> String {
    format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = '{key}' THEN '{id}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = '{table}' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.{table} (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
         END $$"
    )
}

/// The serial of item `n` of character `character`.
fn serial(character: usize, n: i32) -> Result<i64> {
    let first = i64::try_from(character)?.saturating_mul(1_000);
    Ok(first.saturating_add(i64::from(n)).saturating_add(1))
}

async fn create(pool: &PgPool, n: usize) -> Result<CharacterRow> {
    let hash = PasswordHash::new(NO_PASSWORD).map_err(|e| anyhow!("password hash: {e}"))?;
    let account = PgAccountRepo::new(pool.clone())
        .create(&format!("storm{n:05}"), &hash)
        .await?;
    let mut items = Vec::new();
    for i in 0..INVENTORY_ITEMS.saturating_add(WORN_ITEMS) {
        let (container, slot_number) = if i < WORN_ITEMS {
            (EQUIPMENT, i)
        } else {
            (INVENTORY, i.saturating_sub(WORN_ITEMS))
        };
        items.push(StartItem {
            serial: serial(n, i)?,
            item_id: ITEM,
            container,
            slot_number,
            amount: 1,
            duration: 5_000,
            item_flag: 0,
            expiration_hours: None,
        });
    }
    let new = NewCharacter {
        account: account.id,
        name: format!("Storm{n:05}"),
        nation: KARUS,
        race: RACE,
        class: CLASS,
        level: 1,
        experience: 0,
        health: 41,
        mana: 21,
        strength: 70,
        stamina: 70,
        dexterity: 60,
        intelligence: 50,
        charisma: 40,
        stat_points: 10,
        skill_points: [0; SKILL_POINT_COLUMNS],
        zone_id: ZONE,
        position: glam::Vec3::ZERO,
        rotation_yaw: 0.0,
        appearance: Appearance {
            skin_color_index: 0,
            eye_index: 0,
            hair_index: 0,
            hair_color: 0,
            eye_color: 0,
            lip_edge_color: 0,
            lip_center_color: 0,
            eye_shadow_color: 0,
            eyelash_color: 0,
            head_tattoo_image_index: 255,
            tattoo_color: 0,
            mask_scalar: 10,
            fade_distance: 100,
            morph_array: vec![0; MORPH_ARRAY_LEN],
        },
        start: StartGrant {
            items,
            ..StartGrant::default()
        },
        guessed_fields: Vec::new(),
    };
    Ok(PgCharacterRepo::new(pool.clone()).create(&new).await?)
}

/// What a leaving player's instance writes: where it stands, its progress, its bars, its buffs and
/// the wear of its gear.
fn final_save(row: &CharacterRow, n: usize) -> Result<CharacterSnapshot> {
    let left = Timestamp::from_second(1_796_000_000)?;
    let buffs_end = Timestamp::from_second(1_796_003_600)?;
    let shortcuts = (0..SHORTCUT_BARS)
        .flat_map(|bar| (0..SKILLBAR_SLOTS).map(move |slot| (bar, slot)))
        .zip(0_i32..)
        .map(|((bar, slot), at)| CharacterShortcut {
            bar,
            slot,
            magic_id: magic(at),
        })
        .collect();
    let item_durations = (0..WORN_ITEMS)
        .map(|i| {
            Ok(ItemDuration {
                serial: serial(n, i)?,
                duration: 4_900,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(CharacterSnapshot {
        id: row.id,
        zone_id: ZONE,
        channel: Some(1),
        position: glam::Vec3::new(100.0, 200.0, 300.0),
        rotation_yaw: 45.0,
        level: 1,
        experience: 500,
        writes_level_and_experience: true,
        health: 40,
        mana: 20,
        appearance: row.appearance.clone(),
        game_total_seconds: 3_600,
        logged_out_at: Some(left),
        shortcuts: Some(shortcuts),
        saved_skills: Some(
            (0..RUNNING_BUFFS)
                .map(|n| SavedSkill {
                    magic_id: magic(n),
                    expires_at: buffs_end,
                })
                .collect(),
        ),
        professions: None,
        progress: Some(CharacterProgress {
            strength: 70,
            stamina: 70,
            dexterity: 60,
            intelligence: 50,
            charisma: 40,
            stat_points: 10,
            skill_points: [0; SKILL_POINT_COLUMNS],
            awake_level: 0,
            class: CLASS,
        }),
        item_durations,
        item_decrements: Vec::new(),
        item_rune_flags: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: None,
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn no_two_characters_share_a_serial() {
        let last = INVENTORY_ITEMS + WORN_ITEMS - 1;
        assert_eq!(serial(0, 0).unwrap(), 1);
        assert!(serial(0, last).unwrap() < serial(1, 0).unwrap());
        assert_eq!(serial(4_999, last).unwrap(), 4_999_046);
    }

    #[test]
    fn every_named_skill_is_seeded() {
        assert_eq!(skill_count(), 20);
    }
}
