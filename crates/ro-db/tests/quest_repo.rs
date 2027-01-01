//! The quest rows and the unlocked quest skills in Postgres (Phase 5 Tasks 8, 9b, 11, 14 and 16): what a
//! save may and may not write of a quest, the quest jobs with the spin of the wheel, the owed points, the
//! load, and the accept, the turn-in and the unlock inside an item transaction. The rules are run on the
//! in-memory repository as well, so the two cannot drift apart. `RO_TEST_DB_URL` is mandatory (db category,
//! never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountQuestReset, AccountRepo, Appearance, CharacterProgress, CharacterRepo, CharacterRow,
    CharacterSnapshot, DailyQuestReset, GoldChange, ItemRepo, ItemRepoError, ItemTxnRecord,
    MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo, NewCharacter, OpenQuestRow, OwedCleared,
    OwedMark, OwedPoints, PasswordHash, PgAccountRepo, PgCharacterRepo, PgItemRepo, PgPool,
    QUEST_REFUSED, QuestChange, QuestCompletion, QuestCount, QuestJobError, QuestJobRecord,
    QuestResets, QuestRow, QuestSave, QuestWrite, SKILL_NOT_UNLOCKED, SKILL_UNLOCKED, SkillMove,
    SkillUnlock, SkillUnlockChange, SkillUnlockSource, StartGrant, WheelSpin,
};
use ro_util::{AccountId, CharacterId, ManualClock, QuestHash, QuestId};

const KARUS: i32 = 1;
const RACE: i32 = 8;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
/// Two quests of one hash, one of another, and one no table has.
const WOLVES: QuestId = QuestId(1);
const WOLVES_TOO: QuestId = QuestId(2);
const BEARS: QuestId = QuestId(3);
const UNKNOWN: QuestId = QuestId(9_999);
const SAME: QuestHash = QuestHash(10);
const OTHER: QuestHash = QuestHash(20);
/// The quest skills of the content rows.
const SKILLS: [i32; 4] = [501, 502, 503, 504];

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_765_000_000 + second).unwrap()
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Inserts a row into `content.<table>`: `set` names columns with their SQL literals, every other NOT
/// NULL column without a default gets 0, '' or false.
async fn insert(pool: &PgPool, table: &str, set: &[(&str, String)]) {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'content' AND table_name = $1 AND is_nullable = 'NO' \
         AND column_default IS NULL ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!columns.is_empty(), "no table content.{table}");
    let (names, values): (Vec<String>, Vec<String>) = columns
        .into_iter()
        .map(|(name, data_type)| {
            let given = set.iter().find(|(n, _)| *n == name);
            let value = match (given, data_type.as_str()) {
                (Some((_, literal)), _) => literal.clone(),
                (None, "text") => "''".to_owned(),
                (None, "boolean") => "false".to_owned(),
                (None, _) => "0".to_owned(),
            };
            (name, value)
        })
        .unzip();
    exec(
        pool,
        &format!(
            "INSERT INTO content.{table} ({}) VALUES ({}) ON CONFLICT DO NOTHING",
            names.join(", "),
            values.join(", ")
        ),
    )
    .await;
}

/// The content rows the foreign keys need: a class to start with, three quests, four skill quests.
async fn seed(pool: &PgPool) {
    exec(
        pool,
        &format!(
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING; \
             INSERT INTO content.class_start VALUES ({RACE}, {KARUS}, 0, {CLASS}, 100, 60, 60, 40, \
             40, 0, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING; \
             INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING; \
             INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, \
             1, 100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING"
        ),
    )
    .await;
    for (quest, hash) in [(WOLVES, SAME), (WOLVES_TOO, SAME), (BEARS, OTHER)] {
        let set = [
            ("quest_id", quest.0.to_string()),
            (
                "quest_path",
                format!("'/Game/Test/Quest{0}.Quest{0}'", quest.0),
            ),
            ("quest_hash", hash.0.to_string()),
        ];
        insert(pool, "quest_map", &set).await;
    }
    for magic in SKILLS {
        let id = ("magic_id", magic.to_string());
        insert(pool, "magic", std::slice::from_ref(&id)).await;
        let path = (
            "asset_path",
            format!("'/Game/Test/Skill{magic}.Skill{magic}'"),
        );
        insert(pool, "skill_quest", &[id, path]).await;
    }
}

fn hash() -> PasswordHash {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

async fn hero(
    accounts: &impl AccountRepo,
    characters: &impl CharacterRepo,
    login: &str,
) -> CharacterRow {
    let account = accounts.create(login, &hash()).await.unwrap();
    character_of(characters, account.id, format!("{login}Hero")).await
}

async fn character_of(
    characters: &impl CharacterRepo,
    account: AccountId,
    name: String,
) -> CharacterRow {
    characters
        .create(&NewCharacter {
            account,
            name,
            nation: KARUS,
            race: RACE,
            class: CLASS,
            level: 1,
            experience: 0,
            health: 41,
            mana: 21,
            strength: 100,
            stamina: 60,
            dexterity: 60,
            intelligence: 40,
            charisma: 40,
            stat_points: 0,
            skill_points: [0; 11],
            zone_id: ZONE,
            position: Vec3::new(1.0, 2.0, 3.0),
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
                head_tattoo_image_index: 0,
                tattoo_color: 0,
                mask_scalar: 0,
                fade_distance: 0,
                morph_array: vec![0; MORPH_ARRAY_LEN],
            },
            start: StartGrant::default(),
            guessed_fields: vec![],
        })
        .await
        .unwrap()
}

/// A save of `row` with `experience`, the awake level `awake` (`None`: no progression) and `quests`.
fn save(
    row: &CharacterRow,
    experience: i64,
    awake: Option<i32>,
    quests: QuestSave,
) -> CharacterSnapshot {
    CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: row.position.as_vec3(),
        rotation_yaw: row.rotation_yaw,
        level: row.level,
        experience,
        writes_level_and_experience: true,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: 1,
        logged_out_at: None,
        shortcuts: None,
        saved_skills: None,
        professions: None,
        progress: awake.map(|awake_level| CharacterProgress {
            strength: row.strength,
            stamina: row.stamina,
            dexterity: row.dexterity,
            intelligence: row.intelligence,
            charisma: row.charisma,
            stat_points: row.stat_points,
            skill_points: row.skill_points,
            awake_level,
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
        quests,
        settled_rewards: Vec::new(),
    }
}

/// `quest` accepted at `second` with `kills` in the first counter, `count` completions known.
fn open(quest: QuestId, hash: QuestHash, second: i64, kills: i32, count: i32) -> OpenQuestRow {
    OpenQuestRow {
        quest,
        hash,
        tasks: [kills, 0, 0, 0, 0],
        accepted_at: at(second),
        expires_at: Some(at(second + 1000)),
        count,
    }
}

fn accepted(rows: &[OpenQuestRow]) -> QuestSave {
    QuestSave {
        rows: rows.to_vec(),
        owed: Vec::new(),
    }
}

/// The stored row of [`open`].
fn stored(row: &OpenQuestRow) -> QuestRow {
    QuestRow {
        quest: row.quest,
        hash: row.hash,
        completed: false,
        tasks: row.tasks,
        accepted_at: row.accepted_at,
        completed_at: None,
        count: 0,
        repeatable_at: None,
        expires_at: row.expires_at,
        owed: OwedPoints::default(),
    }
}

/// `quest` finished `count` times, the last at `second`, accepted 5 seconds before.
fn finished(quest: QuestId, hash: QuestHash, second: i64, count: i32) -> QuestRow {
    QuestRow {
        quest,
        hash,
        completed: true,
        tasks: [0; 5],
        accepted_at: at(second - 5),
        completed_at: Some(at(second)),
        count,
        repeatable_at: Some(at(second + 60)),
        expires_at: None,
        owed: OwedPoints::default(),
    }
}

/// Both repositories, each with one character of its own.
struct Both {
    db: TestDb,
    pg: PgCharacterRepo,
    pg_row: CharacterRow,
    mem: MemCharacterRepo,
    mem_row: CharacterRow,
}

impl Both {
    async fn new(login: &str) -> Self {
        let db = TestDb::tx().await;
        seed(db.pool()).await;
        let pg = PgCharacterRepo::new(db.pool().clone());
        let pg_row = hero(&PgAccountRepo::new(db.pool().clone()), &pg, login).await;
        let clock = Arc::new(ManualClock::new(1_765_000_000_000));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let mem = MemCharacterRepo::new(accounts.clone(), clock);
        let mem_row = hero(accounts.as_ref(), &mem, login).await;
        Self {
            db,
            pg,
            pg_row,
            mem,
            mem_row,
        }
    }

    /// Stores `row` as another writer did (a turn-in).
    async fn put(&self, row: &QuestRow) {
        let micros = |t: Option<Timestamp>| t.map(Timestamp::as_microsecond);
        sqlx::query(
            "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, \
             task1, task2, task3, task4, task5, count, owed_experience, owed_battle_points, \
             accepted_at, completed_at, repeatable_at, expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, \
             TIMESTAMPTZ 'epoch' + $13::bigint * INTERVAL '1 microsecond', \
             TIMESTAMPTZ 'epoch' + $14::bigint * INTERVAL '1 microsecond', \
             TIMESTAMPTZ 'epoch' + $15::bigint * INTERVAL '1 microsecond', \
             TIMESTAMPTZ 'epoch' + $16::bigint * INTERVAL '1 microsecond')",
        )
        .bind(self.pg_row.id.0)
        .bind(row.quest.0)
        .bind(row.hash.0)
        .bind(i32::from(row.completed))
        .bind(row.tasks[0])
        .bind(row.tasks[1])
        .bind(row.tasks[2])
        .bind(row.tasks[3])
        .bind(row.tasks[4])
        .bind(row.count)
        .bind(row.owed.experience)
        .bind(row.owed.battle_points)
        .bind(row.accepted_at.as_microsecond())
        .bind(micros(row.completed_at))
        .bind(micros(row.repeatable_at))
        .bind(micros(row.expires_at))
        .execute(self.db.pool())
        .await
        .unwrap();
        self.mem.set_quest(self.mem_row.id, row.clone());
    }

    /// Saves on both; the quests both say were written.
    async fn save(&self, quests: &QuestSave) -> Vec<QuestId> {
        let pg = save(&self.pg_row, 0, Some(0), quests.clone());
        let mem = save(&self.mem_row, 0, Some(0), quests.clone());
        let pg = self.pg.save_snapshot(&pg).await.unwrap();
        let mem = self.mem.save_snapshot(&mem).await.unwrap();
        assert_eq!(pg, mem, "the repositories agree");
        pg.quests
    }

    /// The rows of both.
    async fn rows(&self) -> Vec<QuestRow> {
        let entry = self.pg.load_entry(self.pg_row.id).await.unwrap().unwrap();
        assert_eq!(entry.quests, self.mem.quests(self.mem_row.id));
        entry.quests
    }

    /// Runs a job on both; `None` once done, else what refused it.
    async fn job(&self, change: QuestChange) -> Option<&'static str> {
        let mut answers = Vec::new();
        let record = |character: CharacterId| QuestJobRecord {
            character,
            change: change.clone(),
        };
        let pg = self.pg.run_quest_job(&record(self.pg_row.id)).await;
        let mem = self.mem.run_quest_job(&record(self.mem_row.id)).await;
        for answer in [pg, mem] {
            answers.push(match answer {
                Ok(()) => None,
                Err(QuestJobError::Conflict(_)) => Some("conflict"),
                Err(QuestJobError::Owed(_)) => Some("owed"),
                Err(error) => panic!("{error}"),
            });
        }
        assert_eq!(answers[0], answers[1], "the repositories agree");
        answers[0]
    }
}

fn known(quest: QuestId, count: i32) -> QuestCount {
    QuestCount { quest, count }
}

#[tokio::test]
async fn an_accepted_quest_is_inserted_then_updated() {
    let b = Both::new("QuestIns").await;
    let first = open(WOLVES, SAME, 10, 2, 0);
    assert_eq!(
        b.save(&accepted(std::slice::from_ref(&first))).await,
        [WOLVES]
    );
    assert_eq!(b.rows().await, [stored(&first)]);
    let later = open(WOLVES, SAME, 10, 5, 0);
    let bears = open(BEARS, OTHER, 11, 0, 0);
    let both = accepted(&[later.clone(), bears.clone()]);
    assert_eq!(b.save(&both).await, [WOLVES, BEARS]);
    assert_eq!(b.rows().await, [stored(&later), stored(&bears)]);
}

#[tokio::test]
async fn a_snapshot_cannot_reopen_a_completed_quest() {
    let b = Both::new("QuestReo").await;
    let row = finished(WOLVES, SAME, 100, 1);
    b.put(&row).await;
    // Memory from before the completion; memory that knows it but accepted earlier; at the same moment.
    for late in [
        open(WOLVES, SAME, 95, 9, 0),
        open(WOLVES, SAME, 95, 9, 1),
        open(WOLVES, SAME, 100, 9, 1),
        open(WOLVES, SAME, 200, 9, 0),
        open(WOLVES, SAME, 200, 9, 2),
    ] {
        assert_eq!(
            b.save(&accepted(std::slice::from_ref(&late))).await,
            [],
            "{late:?}"
        );
        assert_eq!(b.rows().await, std::slice::from_ref(&row), "{late:?}");
    }
}

#[tokio::test]
async fn a_repeated_quest_can_be_reopened_and_keeps_its_past() {
    let b = Both::new("QuestRep").await;
    // Its hash was another one when it was finished.
    let row = QuestRow {
        owed: OwedPoints {
            experience: 5,
            battle_points: 6,
        },
        ..finished(WOLVES, QuestHash(77), 100, 3)
    };
    b.put(&row).await;
    let again = open(WOLVES, SAME, 101, 4, 3);
    assert_eq!(
        b.save(&accepted(std::slice::from_ref(&again))).await,
        [WOLVES]
    );
    let reopened = QuestRow {
        completed: false,
        tasks: again.tasks,
        accepted_at: again.accepted_at,
        expires_at: again.expires_at,
        ..row
    };
    assert_eq!(b.rows().await, [reopened]);
}

#[tokio::test]
async fn an_older_save_takes_nothing_back() {
    let b = Both::new("QuestOld").await;
    b.save(&accepted(&[open(WOLVES, SAME, 50, 7, 0)])).await;
    // The same acceptance with fewer kills, then an older acceptance.
    b.save(&accepted(&[open(WOLVES, SAME, 50, 3, 0)])).await;
    assert_eq!(b.rows().await[0].tasks[0], 7);
    let older = accepted(&[open(WOLVES, SAME, 40, 9, 0)]);
    assert_eq!(b.save(&older).await, []);
    assert_eq!(b.rows().await, [stored(&open(WOLVES, SAME, 50, 7, 0))]);
    // Vacuum guard: a later acceptance starts at its own counters.
    b.save(&accepted(&[open(WOLVES, SAME, 60, 1, 0)])).await;
    assert_eq!(b.rows().await, [stored(&open(WOLVES, SAME, 60, 1, 0))]);
}

#[tokio::test]
async fn a_stale_open_row_of_the_same_hash_does_not_fail_the_save() {
    let b = Both::new("QuestSta").await;
    let stale = open(WOLVES, SAME, 10, 1, 0);
    b.save(&accepted(std::slice::from_ref(&stale))).await;
    let bears = open(BEARS, OTHER, 20, 1, 0);
    let quests = accepted(&[open(WOLVES_TOO, SAME, 20, 1, 0), bears.clone()]);
    assert_eq!(b.save(&quests).await, [BEARS], "the rest is written");
    assert_eq!(b.rows().await, [stored(&stale), stored(&bears)]);
}

/// The update breaks the index of the open hashes, an error and not a skipped insert: only the
/// savepoint keeps the save alive.
#[tokio::test]
async fn a_stale_open_row_does_not_fail_the_save_that_reopens_a_quest() {
    let b = Both::new("QuestSav").await;
    let done = finished(WOLVES_TOO, SAME, 5, 1);
    b.put(&done).await;
    let stale = open(WOLVES, SAME, 10, 1, 0);
    b.save(&accepted(std::slice::from_ref(&stale))).await;
    let bears = open(BEARS, OTHER, 20, 1, 0);
    let quests = accepted(&[open(WOLVES_TOO, SAME, 20, 1, 1), bears.clone()]);
    assert_eq!(b.save(&quests).await, [BEARS]);
    assert_eq!(b.rows().await, [stored(&stale), done, stored(&bears)]);
}

#[tokio::test]
async fn a_quest_no_table_knows_does_not_fail_the_save() {
    let db = TestDb::tx().await;
    seed(db.pool()).await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = hero(&PgAccountRepo::new(db.pool().clone()), &repo, "QuestUnk").await;
    let quests = accepted(&[open(UNKNOWN, OTHER, 10, 1, 0), open(WOLVES, SAME, 11, 1, 0)]);
    let report = repo
        .save_snapshot(&save(&row, 123, Some(0), quests))
        .await
        .unwrap();
    assert_eq!(report.quests, [WOLVES]);
    let entry = repo.load_entry(row.id).await.unwrap().unwrap();
    assert_eq!(entry.row.experience, 123, "the save went through");
}

#[tokio::test]
async fn an_abandon_never_deletes_a_finished_row() {
    let b = Both::new("QuestAba").await;
    b.save(&accepted(&[open(WOLVES, SAME, 10, 1, 0)])).await;
    let done = finished(BEARS, OTHER, 100, 2);
    b.put(&done).await;
    b.save(&accepted(&[open(BEARS, OTHER, 200, 4, 2)])).await;

    // The wrong count changes nothing.
    assert_eq!(
        b.job(QuestChange::Abandon(known(BEARS, 0))).await,
        Some("conflict")
    );
    assert_eq!(b.rows().await.len(), 2);
    // Twice each: a job whose commit answer was lost runs again.
    for _ in 0..2 {
        assert_eq!(b.job(QuestChange::Abandon(known(WOLVES, 0))).await, None);
        assert_eq!(b.job(QuestChange::Abandon(known(BEARS, 2))).await, None);
        let again = QuestRow {
            accepted_at: at(200),
            ..done.clone()
        };
        assert_eq!(b.rows().await, [again], "finished as before");
    }
}

#[tokio::test]
async fn a_reset_is_whole_or_nothing_and_waits_for_what_is_owed() {
    let b = Both::new("QuestRes").await;
    b.put(&finished(WOLVES, SAME, 100, 1)).await;
    let owing = QuestRow {
        owed: OwedPoints {
            experience: 0,
            battle_points: 1,
        },
        ..finished(BEARS, OTHER, 100, 1)
    };
    b.put(&owing).await;
    let all = QuestChange::Reset(vec![known(WOLVES, 1), known(BEARS, 1)]);
    assert_eq!(b.job(all.clone()).await, Some("owed"));
    assert_eq!(b.rows().await.len(), 2, "nothing of it");
    let wrong = QuestChange::Reset(vec![known(WOLVES, 2)]);
    assert_eq!(b.job(wrong).await, Some("conflict"));

    let cleared = QuestSave {
        rows: Vec::new(),
        owed: vec![OwedMark {
            quest: BEARS,
            count: 1,
        }],
    };
    b.save(&cleared).await;
    assert_eq!(b.job(all.clone()).await, None);
    assert_eq!(b.rows().await, []);
    assert_eq!(b.job(all).await, None, "it may run twice");
}

/// What of the owed values is left after two saves under the awake level `awake` for completion `count`,
/// the owed marks written, and the character's experience and battle points then.
async fn owed_after(awake: Option<i32>, count: i32, login: &str) -> (OwedPoints, usize, i64, i64) {
    let b = Both::new(login).await;
    let owing = QuestRow {
        owed: OwedPoints {
            experience: 500,
            battle_points: 7,
        },
        ..finished(WOLVES, SAME, 100, 2)
    };
    b.put(&owing).await;
    let quests = QuestSave {
        rows: Vec::new(),
        owed: vec![OwedMark {
            quest: WOLVES,
            count,
        }],
    };
    let again = quests.clone();
    let pg = save(&b.pg_row, 900, awake, quests.clone());
    let mem = save(&b.mem_row, 900, awake, quests);
    let pg = b.pg.save_snapshot(&pg).await.unwrap();
    assert_eq!(pg, b.mem.save_snapshot(&mem).await.unwrap());
    let left = b.rows().await[0].owed;
    for OwedCleared {
        experience,
        battle_points,
        ..
    } in &pg.owed
    {
        assert_eq!(*experience, left.experience == 0);
        assert_eq!(*battle_points, left.battle_points == 0);
    }
    // The retry of a save whose answer was lost: nothing is paid a second time.
    let again = save(&b.pg_row, 900, awake, again.clone());
    b.pg.save_snapshot(&again).await.unwrap();
    b.mem
        .save_snapshot(&CharacterSnapshot {
            id: b.mem_row.id,
            ..again
        })
        .await
        .unwrap();
    let entry = b.pg.load_entry(b.pg_row.id).await.unwrap().unwrap().row;
    let mem = b.mem.load(b.mem_row.id).await.unwrap().unwrap();
    let paid = entry.loyalty - b.pg_row.loyalty;
    assert_eq!(paid, entry.loyalty_monthly - b.pg_row.loyalty_monthly);
    assert_eq!(paid, mem.loyalty - b.mem_row.loyalty);
    (left, pg.owed.len(), entry.experience, paid)
}

#[tokio::test]
async fn a_save_clears_exactly_the_owed_values_it_wrote() {
    let points = |experience, battle_points| OwedPoints {
        experience,
        battle_points,
    };
    assert_eq!(
        owed_after(Some(0), 2, "OwedAll").await,
        (points(0, 0), 1, 900, 7)
    );
    // Built before an awakening: the experience is not written, so it stays owed. The battle points are
    // paid out of the row by any save that names it.
    assert_eq!(
        owed_after(Some(1), 2, "OwedAwa").await,
        (points(500, 0), 1, 0, 7)
    );
    assert_eq!(
        owed_after(None, 2, "OwedNop").await,
        (points(0, 0), 1, 900, 7)
    );
    // The mark of an older completion clears nothing of the newer one.
    assert_eq!(
        owed_after(Some(0), 1, "OwedCnt").await,
        (points(500, 7), 0, 900, 0)
    );
}

#[tokio::test]
async fn clearing_touches_no_other_character() {
    let db = TestDb::tx().await;
    seed(db.pool()).await;
    let accounts = PgAccountRepo::new(db.pool().clone());
    let repo = PgCharacterRepo::new(db.pool().clone());
    let first = hero(&accounts, &repo, "OwedOne").await;
    let second = hero(&accounts, &repo, "OwedTwo").await;
    for id in [first.id.0, second.id.0] {
        exec(
            db.pool(),
            &format!(
                "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, \
                 task1, task2, task3, task4, task5, accepted_at, completed_at, count, \
                 owed_experience) VALUES ({id}, 1, 10, 1, 0, 0, 0, 0, 0, now(), now(), 1, 500)"
            ),
        )
        .await;
    }
    let mark = QuestSave {
        rows: Vec::new(),
        owed: vec![OwedMark {
            quest: WOLVES,
            count: 1,
        }],
    };
    repo.save_snapshot(&save(&first, 500, Some(0), mark))
        .await
        .unwrap();
    let mut left = Vec::new();
    for id in [first.id, second.id] {
        let entry = repo.load_entry(id).await.unwrap().unwrap();
        left.push(entry.quests[0].owed.experience);
    }
    assert_eq!(left, [0, 500]);
}

#[tokio::test]
async fn a_row_that_breaks_the_rules_fails_the_load() {
    for (completed, completed_at, count) in [(7, "now()", 1), (1, "now()", 0), (1, "NULL", 1)] {
        let db = TestDb::tx().await;
        seed(db.pool()).await;
        let accounts = PgAccountRepo::new(db.pool().clone());
        let repo = PgCharacterRepo::new(db.pool().clone());
        let row = hero(&accounts, &repo, "QuestBad").await;
        assert!(repo.load_entry(row.id).await.is_ok(), "vacuum guard");
        exec(
            db.pool(),
            &format!(
                "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, \
                 task1, task2, task3, task4, task5, accepted_at, completed_at, count) \
                 VALUES ({}, 1, 10, {completed}, 0, 0, 0, 0, 0, now(), {completed_at}, {count})",
                row.id.0
            ),
        )
        .await;
        let loaded = repo.load_entry(row.id).await;
        assert!(loaded.is_err(), "{completed} {completed_at} {count}");
    }
}

/// The load waits for a save that is under way, so it never reads the old experience with owed values
/// that are cleared already. Real commits and two sessions: a pooled database.
#[tokio::test]
async fn the_load_sees_a_save_whole() {
    let db = TestDb::pooled().await;
    seed(db.pool()).await;
    let accounts = PgAccountRepo::new(db.pool().clone());
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = hero(&accounts, &repo, "OwedLock").await;
    let id = row.id.0;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, \
             task2, task3, task4, task5, accepted_at, completed_at, count, owed_experience) \
             VALUES ({id}, 1, 10, 1, 0, 0, 0, 0, 0, now(), now(), 1, 500)"
        ),
    )
    .await;
    let mut under_way = db.pool().begin().await.unwrap();
    sqlx::query("UPDATE game.character SET experience = 500 WHERE character_id = $1")
        .bind(id)
        .execute(&mut *under_way)
        .await
        .unwrap();
    let loading = tokio::spawn({
        let repo = repo.clone();
        async move { repo.load_entry(CharacterId(id)).await }
    });
    // Until the load waits for the row.
    let mut waits = false;
    for _ in 0..500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(db.pool())
        .await
        .unwrap();
        if waiting > 0 {
            waits = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(waits, "the load does not wait for the save");
    sqlx::query("UPDATE game.quest_progress SET owed_experience = 0 WHERE character_id = $1")
        .bind(id)
        .execute(&mut *under_way)
        .await
        .unwrap();
    under_way.commit().await.unwrap();
    let entry = loading.await.unwrap().unwrap().unwrap();
    assert_eq!(
        (entry.row.experience, entry.quests[0].owed.experience),
        (500, 0)
    );
}

/// An item transaction that costs `gold` and changes the unlocked skills.
fn txn(character: CharacterId, gold: Option<i64>, change: SkillUnlockChange) -> ItemTxnRecord {
    ItemTxnRecord {
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: gold.map(|delta| GoldChange {
            delta: delta.try_into().unwrap(),
            cap: 2_100_000_000,
        }),
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        skill_unlock: Some(change),
        quest: None,
        service: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(300),
        shop_order: None,
        recovery: None,
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
    }
}

fn unlock(magic: i32, source: SkillUnlockSource) -> SkillUnlock {
    SkillUnlock { magic, source }
}

/// Runs `change` on both; what refused it, and the skills after it.
async fn change_skills(
    b: &Both,
    gold: Option<i64>,
    change: SkillUnlockChange,
) -> (Option<&'static str>, Vec<SkillUnlock>) {
    let refusal = |answer: Result<(), ItemRepoError>| match answer {
        Ok(()) => None,
        Err(ItemRepoError::Conflict(why)) => Some(why),
        Err(error) => panic!("{error}"),
    };
    let items = PgItemRepo::new(b.db.pool().clone());
    let pg = refusal(
        items
            .apply_txn(&txn(b.pg_row.id, gold, change.clone()))
            .await,
    );
    let mem = refusal(b.mem.apply_txn(&txn(b.mem_row.id, gold, change)).await);
    assert_eq!(pg, mem, "the repositories agree");
    let entry = b.pg.load_entry(b.pg_row.id).await.unwrap().unwrap();
    assert_eq!(entry.unlocked_skills, b.mem.unlocked_skills(b.mem_row.id));
    (pg, entry.unlocked_skills)
}

#[tokio::test]
async fn gold_and_unlock_commit_together_and_a_skill_is_paid_once() {
    use SkillUnlockSource::{PrimaryCost, SecondaryCost};
    let b = Both::new("SkillPay").await;
    exec(
        b.db.pool(),
        &format!(
            "UPDATE game.character SET gold = 100 WHERE character_id = {}",
            b.pg_row.id.0
        ),
    )
    .await;
    let gold = async || {
        let row = b.pg.load(b.pg_row.id).await.unwrap().unwrap();
        row.gold
    };
    let items = PgItemRepo::new(b.db.pool().clone());
    let pay = |amount: i64| {
        let open = SkillUnlockChange::Open(unlock(SKILLS[0], PrimaryCost));
        txn(b.pg_row.id, Some(-amount), open)
    };
    // Too poor: no unlock either.
    assert!(items.apply_txn(&pay(101)).await.is_err());
    let entry = b.pg.load_entry(b.pg_row.id).await.unwrap().unwrap();
    assert_eq!((entry.unlocked_skills.len(), gold().await), (0, 100));
    items.apply_txn(&pay(40)).await.unwrap();
    let again = items.apply_txn(&pay(40)).await;
    assert!(
        matches!(again, Err(ItemRepoError::Conflict(why)) if why == SKILL_UNLOCKED),
        "{again:?}"
    );
    assert_eq!(gold().await, 60, "paid once");
    let entry = b.pg.load_entry(b.pg_row.id).await.unwrap().unwrap();
    assert_eq!(entry.unlocked_skills, [unlock(SKILLS[0], PrimaryCost)]);
    let (at_us, source): (i64, i16) = sqlx::query_as(
        "SELECT (extract(epoch FROM unlocked_at) * 1000000)::bigint, unlock_source \
         FROM game.character_skill_quest WHERE character_id = $1",
    )
    .bind(b.pg_row.id.0)
    .fetch_one(b.db.pool())
    .await
    .unwrap();
    assert_eq!((at_us, source), (at(300).as_microsecond(), 1));
    assert_eq!(SecondaryCost.code(), 2);
}

#[tokio::test]
async fn skills_are_given_and_moved_without_a_second_worth() {
    use SkillUnlockSource::{ClassChange, PrimaryCost, SecondaryCost};
    let b = Both::new("SkillMov").await;
    let [first, second, third, fourth] = SKILLS;
    let open = |magic, source| SkillUnlockChange::Open(unlock(magic, source));
    change_skills(&b, None, open(first, PrimaryCost)).await;
    let given = SkillUnlockChange::Give(vec![second]);
    let (refused, skills) = change_skills(&b, None, given).await;
    assert_eq!(refused, None);
    let held = [unlock(first, PrimaryCost), unlock(second, ClassChange)];
    assert_eq!(skills, held);
    // Given twice, or moved without being there: refused whole.
    let twice = SkillUnlockChange::Give(vec![third, second]);
    let (refused, skills) = change_skills(&b, None, twice).await;
    assert_eq!((refused, &skills[..]), (Some(SKILL_UNLOCKED), &held[..]));
    let step = |from, to| SkillMove { from, to };
    let missing = SkillUnlockChange::Move(vec![step(first, third), step(fourth, third)]);
    let (refused, skills) = change_skills(&b, None, missing).await;
    assert_eq!(
        (refused, &skills[..]),
        (Some(SKILL_NOT_UNLOCKED), &held[..])
    );

    // The whole set moves; the counterpart of the free one was paid for before and stays paid.
    change_skills(&b, None, open(fourth, SecondaryCost)).await;
    let all = SkillUnlockChange::Move(vec![step(first, third), step(second, fourth)]);
    let (refused, skills) = change_skills(&b, None, all).await;
    assert_eq!(refused, None);
    assert_eq!(
        skills,
        [unlock(third, PrimaryCost), unlock(fourth, SecondaryCost)]
    );
}

#[tokio::test]
async fn a_late_save_changes_no_unlock() {
    let b = Both::new("SkillSav").await;
    let open = SkillUnlockChange::Open(unlock(SKILLS[0], SkillUnlockSource::PrimaryCost));
    change_skills(&b, None, open).await;
    b.save(&QuestSave::default()).await;
    let entry = b.pg.load_entry(b.pg_row.id).await.unwrap().unwrap();
    assert_eq!(entry.unlocked_skills.len(), 1);
}

/// An item transaction that gives `gold` and writes `quest`.
fn quest_txn(character: CharacterId, gold: i64, quest: QuestWrite) -> ItemTxnRecord {
    ItemTxnRecord {
        skill_unlock: None,
        quest: Some(quest),
        ..txn(character, Some(gold), SkillUnlockChange::Give(Vec::new()))
    }
}

/// `quest` accepted at `second` and finished 100 seconds later, with `count` completions before.
fn completion(quest: QuestId, hash: QuestHash, second: i64, count: i32) -> QuestCompletion {
    QuestCompletion {
        quest,
        hash,
        accepted_at: at(second),
        count,
        completed_at: at(second + 100),
        repeatable_at: Some(at(second + 700)),
        owed: OwedPoints {
            experience: 500,
            battle_points: 7,
        },
        next_spin: None,
    }
}

impl Both {
    /// Runs the transaction of `quest` with 40 gold on both; whether it was written.
    async fn write(&self, quest: QuestWrite) -> bool {
        let items = PgItemRepo::new(self.db.pool().clone());
        let pg = quest_txn(self.pg_row.id, 40, quest.clone());
        let mem = quest_txn(self.mem_row.id, 40, quest);
        let mut written = Vec::new();
        for answer in [items.apply_txn(&pg).await, self.mem.apply_txn(&mem).await] {
            written.push(match answer {
                Ok(()) => true,
                Err(ItemRepoError::Conflict(why)) => {
                    assert_eq!(why, QUEST_REFUSED);
                    false
                }
                Err(error) => panic!("{error}"),
            });
        }
        assert_eq!(written[0], written[1], "the repositories agree");
        written[0]
    }

    async fn finish(&self, done: QuestCompletion) -> bool {
        self.write(QuestWrite::Complete(done)).await
    }

    async fn accept(&self, row: OpenQuestRow) -> bool {
        self.write(QuestWrite::Accept(row)).await
    }

    /// The gold of both.
    async fn gold(&self) -> i64 {
        let row = self.pg.load(self.pg_row.id).await.unwrap().unwrap();
        assert_eq!(Some(row.gold), self.mem.gold(self.mem_row.id));
        row.gold
    }

    /// The earliest next spin of both.
    async fn next_spin(&self) -> Option<Timestamp> {
        let entry = self.pg.load_entry(self.pg_row.id).await.unwrap().unwrap();
        let mem = self.mem.next_wheel_spin(self.mem_row.id);
        assert_eq!(entry.next_wheel_spin, mem);
        entry.next_wheel_spin
    }
}

/// The turn-in is written over the row memory knows and over no other; what is refused moves no gold.
#[tokio::test]
async fn two_turn_ins_pay_once() {
    let b = Both::new("TurnTwice").await;
    let start = b.gold().await;
    b.save(&accepted(&[open(WOLVES, SAME, 10, 3, 0)])).await;
    let done = completion(WOLVES, SAME, 10, 0);
    assert!(b.finish(done).await);
    let row = QuestRow {
        accepted_at: at(10),
        repeatable_at: Some(at(710)),
        owed: done.owed,
        ..finished(WOLVES, SAME, 110, 1)
    };
    assert_eq!(b.rows().await, std::slice::from_ref(&row));
    // The same once more; the next one while the points of the first are owed; other numbers of
    // completions; a quest whose row is gone.
    for again in [
        done,
        completion(WOLVES, SAME, 200, 1),
        completion(WOLVES, SAME, 200, 0),
        completion(WOLVES, SAME, 200, 2),
        completion(BEARS, OTHER, 10, 1),
    ] {
        assert!(!b.finish(again).await, "{again:?}");
        assert_eq!(b.rows().await, std::slice::from_ref(&row));
    }
    assert_eq!(b.gold().await, start + 40);
}

/// The accept was never saved: the turn-in makes the row, once. A quest no table knows is a refusal, not a
/// failure that is tried again for ever.
#[tokio::test]
async fn a_turn_in_makes_the_row_the_accept_did_not() {
    let b = Both::new("TurnFresh").await;
    let done = completion(WOLVES, SAME, 10, 0);
    assert!(b.finish(done).await);
    assert!(!b.finish(done).await);
    let rows = b.rows().await;
    assert_eq!((rows.len(), rows[0].count, rows[0].completed), (1, 1, true));
    assert_eq!(b.next_spin().await, None);

    let items = PgItemRepo::new(b.db.pool().clone());
    let unknown = QuestWrite::Complete(completion(UNKNOWN, OTHER, 10, 0));
    let refused = items.apply_txn(&quest_txn(b.pg_row.id, 40, unknown)).await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(QUEST_REFUSED))),
        "{refused:?}"
    );
}

/// A quest taken again, whose accept no save has written yet.
#[tokio::test]
async fn a_repeated_quest_is_finished_once_more() {
    let b = Both::new("TurnAgain").await;
    b.put(&finished(WOLVES, SAME, 100, 2)).await;
    let early = completion(WOLVES, SAME, 100, 2);
    assert!(!b.finish(early).await, "accepted before it was finished");
    assert!(b.finish(completion(WOLVES, SAME, 101, 2)).await);
    assert_eq!(b.rows().await[0].count, 3);
}

/// An accept writes a new row, or over a finished one; never over an open one.
#[tokio::test]
async fn item_and_quest_commit_together() {
    let b = Both::new("AcceptItem").await;
    let start = b.gold().await;
    let row = open(WOLVES, SAME, 10, 0, 0);
    assert!(b.accept(row.clone()).await);
    assert_eq!(b.rows().await, [stored(&row)]);
    for refused in [
        row,
        open(WOLVES, SAME, 20, 0, 0),
        open(BEARS, OTHER, 20, 0, 1),
    ] {
        assert!(!b.accept(refused).await);
    }
    assert_eq!(b.gold().await, start + 40, "once");
    b.put(&finished(BEARS, OTHER, 100, 2)).await;
    assert!(!b.accept(open(BEARS, OTHER, 100, 0, 2)).await);
    assert!(b.accept(open(BEARS, OTHER, 101, 0, 2)).await);
    let bears = b.rows().await[1].clone();
    assert!(!bears.completed);
    assert_eq!(
        (bears.count, bears.completed_at, bears.repeatable_at),
        (2, Some(at(100)), Some(at(160))),
        "its past stays"
    );
}

/// Another open quest has the hash: the index refuses it, and that is a conflict.
#[tokio::test]
async fn an_open_quest_of_the_same_hash_refuses_the_accept() {
    let b = Both::new("AcceptHash").await;
    assert!(b.accept(open(WOLVES, SAME, 10, 0, 0)).await);
    assert!(!b.accept(open(WOLVES_TOO, SAME, 11, 0, 0)).await);
    assert_eq!(b.rows().await.len(), 1);
}

fn spin(row: OpenQuestRow, known_next: Option<Timestamp>, next: i64) -> QuestChange {
    QuestChange::Spin(WheelSpin {
        row,
        known_next,
        next_spin: at(next),
    })
}

/// A spin may run twice, and none is written over a wait memory does not know.
#[tokio::test]
async fn a_spin_writes_quest_and_wait_once() {
    let b = Both::new("Spin").await;
    let first = open(WOLVES, SAME, 10, 0, 0);
    // The second time is the job whose answer was lost.
    for _ in 0..2 {
        assert_eq!(b.job(spin(first.clone(), None, 5_000)).await, None);
        assert_eq!(b.rows().await, [stored(&first)]);
        assert_eq!(b.next_spin().await, Some(at(5_000)));
    }
    let other = open(BEARS, OTHER, 20, 0, 0);
    let blind = spin(other.clone(), None, 6_000);
    assert_eq!(b.job(blind).await, Some("conflict"));
    // It knows the wait, but its quest is open already.
    let wait = Some(at(5_000));
    let again = spin(open(WOLVES, SAME, 20, 0, 0), wait, 6_000);
    assert_eq!(b.job(again).await, Some("conflict"));
    assert_eq!(b.next_spin().await, wait, "a refused spin starts no wait");
    assert_eq!(b.job(spin(other, wait, 6_000)).await, None);
    assert_eq!(b.rows().await.len(), 2);
}

/// The turn-in and the abandon of a wheel quest write the wait in their own transactions.
#[tokio::test]
async fn the_end_of_a_wheel_quest_sets_the_wait() {
    let b = Both::new("SpinEnd").await;
    b.job(spin(open(WOLVES, SAME, 10, 0, 0), None, 5_000)).await;
    let done = QuestCompletion {
        next_spin: Some(at(900)),
        ..completion(WOLVES, SAME, 10, 0)
    };
    let wrong = QuestCompletion { count: 1, ..done };
    assert!(!b.finish(wrong).await);
    assert_eq!(b.next_spin().await, Some(at(5_000)), "refused");
    assert!(b.finish(done).await);
    assert_eq!(b.next_spin().await, Some(at(900)));

    let bears = spin(open(BEARS, OTHER, 1_000, 0, 0), Some(at(900)), 9_000);
    assert_eq!(b.job(bears).await, None);
    let given_up = QuestChange::AbandonWheel(known(BEARS, 0), at(4_000));
    for _ in 0..2 {
        assert_eq!(b.job(given_up.clone()).await, None);
        assert_eq!(b.next_spin().await, Some(at(4_000)));
        assert_eq!(b.rows().await.len(), 1);
    }
}

/// The last resets both hold.
async fn resets(b: &Both) -> QuestResets {
    let entry = b.pg.load_entry(b.pg_row.id).await.unwrap().unwrap();
    let mem = b.mem.quest_resets(b.mem_row.id, b.mem_row.account);
    assert_eq!(entry.quest_resets, mem);
    mem
}

fn daily(quests: Vec<QuestCount>, second: i64) -> DailyQuestReset {
    DailyQuestReset {
        quests,
        at: at(second),
        character: true,
        account: None,
    }
}

/// The rows and the day are written together or not at all, and a repeated job changes nothing more.
#[tokio::test]
async fn a_daily_reset_writes_its_day_with_its_rows() {
    let b = Both::new("QuestDay").await;
    assert_eq!(resets(&b).await, QuestResets::default());
    let owing = QuestRow {
        owed: OwedPoints {
            experience: 5,
            battle_points: 0,
        },
        ..finished(BEARS, OTHER, 100, 1)
    };
    b.put(&finished(WOLVES, SAME, 100, 1)).await;
    b.put(&owing).await;
    let both = daily(vec![known(WOLVES, 1), known(BEARS, 1)], 200);
    assert_eq!(b.job(QuestChange::Daily(both)).await, Some("owed"));
    let wrong = daily(vec![known(WOLVES, 2)], 200);
    assert_eq!(b.job(QuestChange::Daily(wrong)).await, Some("conflict"));
    assert_eq!(b.rows().await.len(), 2);
    assert_eq!(resets(&b).await, QuestResets::default());
    for _ in 0..2 {
        let wolves = daily(vec![known(WOLVES, 1)], 200);
        assert_eq!(b.job(QuestChange::Daily(wolves)).await, None);
        assert_eq!(b.rows().await, std::slice::from_ref(&owing));
        let day = QuestResets {
            character: Some(at(200)),
            account: None,
        };
        assert_eq!(resets(&b).await, day);
    }
    // The next day takes the place of the last one.
    let next = daily(Vec::new(), 90_000);
    assert_eq!(b.job(QuestChange::Daily(next)).await, None);
    assert_eq!(resets(&b).await.character, Some(at(90_000)));
}

/// The account's part reaches its other characters: the listed quests, from before the day, with nothing
/// owed. Another account keeps everything.
#[tokio::test]
async fn an_account_reset_reaches_the_other_characters_of_the_account_only() {
    let db = TestDb::tx().await;
    seed(db.pool()).await;
    let pg = PgCharacterRepo::new(db.pool().clone());
    let accounts = PgAccountRepo::new(db.pool().clone());
    let first = hero(&accounts, &pg, "QuestAcc").await;
    let other = hero(&accounts, &pg, "QuestOth").await;
    let second = character_of(&pg, first.account, "QuestAccTwo".to_owned()).await;
    let second = second.id;
    let put = async |character: CharacterId, quest: QuestId, second: i64, owed: i64| {
        sqlx::query(
            "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, count, \
             owed_experience, task1, task2, task3, task4, task5, accepted_at, completed_at) \
             VALUES ($1, $2, $2, 1, 1, $3, 0, 0, 0, 0, 0, \
             TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond', \
             TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond')",
        )
        .bind(character.0)
        .bind(quest.0)
        .bind(owed)
        .bind(at(second).as_microsecond())
        .execute(db.pool())
        .await
        .unwrap();
    };
    put(second, WOLVES, 100, 0).await;
    put(second, WOLVES_TOO, 300, 0).await;
    put(second, BEARS, 100, 0).await;
    put(other.id, WOLVES, 100, 0).await;
    let reset = DailyQuestReset {
        quests: Vec::new(),
        at: at(200),
        character: false,
        account: Some(AccountQuestReset {
            account: first.account,
            quests: vec![WOLVES, WOLVES_TOO],
            before: at(150),
        }),
    };
    let job = QuestJobRecord {
        character: first.id,
        change: QuestChange::Daily(reset),
    };
    pg.run_quest_job(&job).await.unwrap();
    let left = async |character: CharacterId| {
        let entry = pg.load_entry(character).await.unwrap().unwrap();
        let quests: Vec<QuestId> = entry.quests.iter().map(|row| row.quest).collect();
        (quests, entry.quest_resets)
    };
    let done = QuestResets {
        character: None,
        account: Some(at(200)),
    };
    assert_eq!(left(second).await, (vec![WOLVES_TOO, BEARS], done));
    assert_eq!(left(first.id).await, (vec![], done));
    assert_eq!(left(other.id).await, (vec![WOLVES], QuestResets::default()));
    // Owed points keep a row.
    put(second, WOLVES, 100, 7).await;
    pg.run_quest_job(&job).await.unwrap();
    assert_eq!(left(second).await.0, [WOLVES, WOLVES_TOO, BEARS]);
}
