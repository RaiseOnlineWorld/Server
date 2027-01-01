//! Occurrences, rooms and room records in the database (Phase 7 Task 4a; `docs/data/tables/event_run.md`,
//! `event_room_run.md`, `character_event_room.md`): a schedule starts once, rooms never collide, a group
//! pays and enters as one, an entry is used or given back but never both, and a room ends once.
//!
//! Rollback-mode database (`TestDb::tx`): the code under test never makes a statement fail, it asks with
//! `ON CONFLICT` and row counts. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "event_rooms/castle_tax.rs"]
mod castle_tax;
#[path = "event_rooms/collection_race.rs"]
mod collection_race;
#[path = "event_rooms/dungeon_entries.rs"]
mod dungeon_entries;
#[path = "event_rooms/elections.rs"]
mod elections;
#[path = "event_rooms/hunting.rs"]
mod hunting;
#[path = "event_rooms/king_titles.rs"]
mod king_titles;
#[path = "event_rooms/kingdom.rs"]
mod kingdom;
#[path = "event_rooms/lucky_draw.rs"]
mod lucky_draw;
#[path = "event_rooms/ranking.rs"]
mod ranking;
#[path = "event_rooms/rewards.rs"]
mod rewards;
#[path = "event_rooms/spins.rs"]
mod spins;

use glam::Vec3;
use jiff::{SignedDuration, Timestamp};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, BonusPlace, BonusRateRepo, CharacterRepo, ChargeBook, ChargedEntry,
    DbError, EndReason, EnterBatch, EnterError, EnteringCharacter, EntryCharge, EventBanRepo,
    EventLeaves, EventRoomRepo, EventRoomRunId, EventRoomRunRepo, EventRunId, EventRunRepo,
    LeavesOf, MORPH_ARRAY_LEN, NewCharacter, NewEventRun, NewRoomRun, NoCharges, OpenRoomRunError,
    OpenRunError, PasswordHash, PgAccountRepo, PgCharacterRepo, Release, RoomEnd, RoomOpener,
    RunStart, StartGrant,
};
use ro_util::{CharacterId, EventId, ItemId, ZoneId};

const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const OLD_ZONE: i32 = 7000;
const ROOM_ZONE: ZoneId = ZoneId(17_000);
/// Two team events and a dungeon; the numbers no real event has.
const BLOOD_VALLEY: EventId = EventId(-9001);
const CRYSTAL_FORTRESS: EventId = EventId(-9002);
const DUNGEON: EventId = EventId(-9003);
const WAITING: i16 = 1;
const COMPLETED: i16 = 10;
const DAY: i32 = 20_000;
/// What one counted entry costs the test's charge book, in gold.
const PRICE: i64 = 10;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_765_000_000 + seconds).unwrap()
}

/// Takes a counted entry as [`PRICE`] gold, so that every charge can be read back from a table that exists.
#[derive(Debug, Clone, Copy)]
struct GoldBook;

impl GoldBook {
    async fn change(
        tx: &mut sqlx::PgConnection,
        character: CharacterId,
        gold: i64,
    ) -> Result<bool, DbError> {
        // runtime: test support (K81)
        let done = sqlx::query(
            "UPDATE game.character SET gold = gold + $2 WHERE character_id = $1 AND gold + $2 >= 0",
        )
        .bind(character.0)
        .bind(gold)
        .execute(tx)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}

impl ChargeBook for GoldBook {
    async fn take(
        &self,
        tx: &mut sqlx::PgConnection,
        entry: &ChargedEntry,
        _at: Timestamp,
    ) -> Result<bool, DbError> {
        assert_eq!(entry.zone, ROOM_ZONE);
        match entry.charge {
            EntryCharge::Free => Ok(true),
            _ => Self::change(tx, entry.character, -PRICE).await,
        }
    }

    async fn give_back(
        &self,
        tx: &mut sqlx::PgConnection,
        entry: &ChargedEntry,
    ) -> Result<(), DbError> {
        assert_eq!(entry.zone, ROOM_ZONE);
        if entry.charge != EntryCharge::Free {
            assert!(Self::change(tx, entry.character, PRICE).await?);
        }
        Ok(())
    }
}

struct World {
    db: TestDb,
    occurrences: EventRunRepo,
    runs: EventRoomRunRepo<GoldBook>,
    members: EventRoomRepo<GoldBook>,
}

async fn world() -> World {
    world_in(TestDb::tx().await).await
}

async fn world_in(db: TestDb) -> World {
    let zone = |zone: i32| {
        format!(
            "INSERT INTO content.zone_definition VALUES ({zone}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
             100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING"
        )
    };
    let event = |event: EventId, group: &str| {
        format!(
            "INSERT INTO content.event_definition (event_id, code, name, module, room_type, run_mode, \
             priority, exclusive_group, rule_override, configuration, configuration_version, row_status, \
             row_basis) VALUES ({0}, 'test_{0}', 'Test', 'team_war', 3, 'instance', 0, {group}, '{{}}', \
             '{{}}', 1, 'guessed', 'test')",
            event.0
        )
    };
    let statements = [
        format!(
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO content.class_start VALUES ({RACE}, {KARUS}, 0, {CLASS}, 100, 60, 60, 40, 40, \
             0, 'guessed', 41, 21, 'guessed', {OLD_ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING"
        ),
        "INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned(),
        zone(OLD_ZONE),
        zone(ROOM_ZONE.0),
        event(BLOOD_VALLEY, "'test_group'"),
        event(CRYSTAL_FORTRESS, "'test_group'"),
        event(DUNGEON, "NULL"),
        format!(
            "INSERT INTO content.event_schedule (event_id, schedule_number, kind, weekday_mask, \
             start_minute_of_day, channel_scope, missed_start, row_status, row_basis) \
             VALUES ({}, 1, 'weekly', 4, 1320, 'all', 'skip', 'guessed', 'test')",
            BLOOD_VALLEY.0
        ),
    ];
    for sql in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(db.pool())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let pool = db.pool().clone();
    World {
        db,
        occurrences: EventRunRepo::new(pool.clone()),
        runs: EventRoomRunRepo::new(pool.clone(), GoldBook),
        members: EventRoomRepo::new(pool, GoldBook),
    }
}

impl World {
    /// A character with `gold` that is saved in the old zone.
    async fn character(&self, name: &str, gold: i64) -> CharacterId {
        // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let pool = self.db.pool();
        let account = PgAccountRepo::new(pool.clone())
            .create(&format!("Rooms{name}"), &hash)
            .await
            .unwrap();
        let character = PgCharacterRepo::new(pool.clone())
            .create(&NewCharacter {
                account: account.id,
                name: format!("Rooms{name}Hero"),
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
                zone_id: OLD_ZONE,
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
            .expect(
                "the test character is created: its name is within the 20 bytes of the name rule",
            )
            .id;
        // runtime: test support (K81)
        sqlx::query("UPDATE game.character SET gold = $2 WHERE character_id = $1")
            .bind(character.0)
            .bind(gold)
            .execute(pool)
            .await
            .unwrap();
        character
    }

    async fn gold(&self, character: CharacterId) -> i64 {
        // runtime: test support (K81)
        sqlx::query_scalar("SELECT gold FROM game.character WHERE character_id = $1")
            .bind(character.0)
            .fetch_one(self.db.pool())
            .await
            .unwrap()
    }

    /// `(room run, old zone, arrived at in seconds)` of a character's room record.
    async fn record(&self, character: CharacterId) -> Option<(i64, i32, Option<i64>)> {
        // runtime: test support (K81)
        sqlx::query_as(
            "SELECT event_room_run_id, old_zone_id, extract(epoch FROM arrived_at)::bigint \
             FROM game.character_event_room WHERE character_id = $1",
        )
        .bind(character.0)
        .fetch_optional(self.db.pool())
        .await
        .unwrap()
    }

    async fn end_of(&self, run: EventRoomRunId) -> (Option<String>, i16) {
        // runtime: test support (K81)
        sqlx::query_as(
            "SELECT end_reason, state FROM game.event_room_run WHERE event_room_run_id = $1",
        )
        .bind(run.0)
        .fetch_one(self.db.pool())
        .await
        .unwrap()
    }

    async fn occurrence(&self, event: EventId, group: Option<&str>) -> EventRunId {
        self.occurrence_started(event, group, at(0)).await
    }

    /// [`Self::occurrence`] that starts at `started`.
    async fn occurrence_started(
        &self,
        event: EventId,
        group: Option<&str>,
        started: Timestamp,
    ) -> EventRunId {
        self.occurrences
            .open(&NewEventRun {
                event,
                start: RunStart::Admin {
                    user: "test".to_owned(),
                },
                zone: None,
                channel: None,
                exclusive_group: group.map(str::to_owned),
                state: WAITING,
                ends_at: None,
                at: started,
            })
            .await
            .unwrap()
    }

    async fn room(
        &self,
        event: EventId,
        occurrence: Option<EventRunId>,
        room: i32,
    ) -> Result<EventRoomRunId, OpenRoomRunError> {
        self.runs
            .open(&NewRoomRun {
                event,
                occurrence,
                zone: ROOM_ZONE,
                room,
                difficulty: Some(0),
                opened_by: if occurrence.is_some() {
                    RoomOpener::Match
                } else {
                    RoomOpener::Player
                },
                state: WAITING,
                ends_at: Some(at(3600)),
                at: at(0),
            })
            .await
    }

    async fn enter(
        &self,
        run: EventRoomRunId,
        members: &[(CharacterId, EntryCharge)],
    ) -> Result<(), EnterError> {
        self.members.enter(&batch(run, members)).await
    }
}

fn batch(run: EventRoomRunId, members: &[(CharacterId, EntryCharge)]) -> EnterBatch {
    EnterBatch {
        run,
        room_type: 4,
        members: members
            .iter()
            .map(|&(character, charge)| EnteringCharacter {
                character,
                team: 0,
                charge,
            })
            .collect(),
        at: at(10),
    }
}

const COUNTED: EntryCharge = EntryCharge::Count { day: DAY };

fn scheduled(planned: Timestamp) -> NewEventRun {
    NewEventRun {
        event: BLOOD_VALLEY,
        start: RunStart::Schedule {
            number: 1,
            planned_start_at: planned,
        },
        zone: None,
        channel: None,
        exclusive_group: None,
        state: WAITING,
        ends_at: Some(at(1800)),
        at: at(1),
    }
}

#[tokio::test]
async fn restart_does_not_repeat_an_occurrence() {
    let w = world().await;
    let run = w.occurrences.open(&scheduled(at(0))).await.unwrap();
    assert!(matches!(
        w.occurrences.open(&scheduled(at(0))).await,
        Err(OpenRunError::AlreadyRan)
    ));
    let open = w.occurrences.open_ones().await.unwrap();
    let mine: Vec<_> = open.iter().filter(|o| o.run == run).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].schedule_number, Some(1));
    assert_eq!(mine[0].planned_start_at, Some(at(0)));
    assert_eq!(mine[0].ends_at, Some(at(1800)));
    // Closed by the boot, the same start stays taken; the next one of the schedule is free.
    assert!(
        w.occurrences
            .close(run, EndReason::ServerStop, COMPLETED, at(60))
            .await
            .unwrap()
    );
    assert!(
        !w.occurrences
            .close(run, EndReason::Completed, COMPLETED, at(61))
            .await
            .unwrap(),
        "it ends once"
    );
    assert!(matches!(
        w.occurrences.open(&scheduled(at(0))).await,
        Err(OpenRunError::AlreadyRan)
    ));
    let next = at(0) + SignedDuration::from_hours(24 * 7);
    assert!(w.occurrences.open(&scheduled(next)).await.is_ok());
}

/// The answer of a start that was lost: the row is found by what it was written with, and only while it is open.
#[tokio::test]
async fn a_start_with_a_lost_answer_is_found_again() {
    let w = world().await;
    let by_schedule = scheduled(at(0));
    let by_operator = NewEventRun {
        start: RunStart::Admin {
            user: "loopback".to_owned(),
        },
        ..scheduled(at(0))
    };
    for new in [&by_schedule, &by_operator] {
        assert_eq!(w.occurrences.written(new).await.unwrap(), None);
        let run = w.occurrences.open(new).await.unwrap();
        assert_eq!(w.occurrences.written(new).await.unwrap(), Some(run));
        let later = NewEventRun {
            at: at(2),
            ..new.clone()
        };
        assert_eq!(w.occurrences.written(&later).await.unwrap(), None);
        w.occurrences
            .close(run, EndReason::Stopped, COMPLETED, at(9))
            .await
            .unwrap();
        assert_eq!(w.occurrences.written(new).await.unwrap(), None);
    }
}

#[tokio::test]
async fn the_latest_planned_start_of_a_schedule_is_known_after_its_end() {
    let w = world().await;
    for start in [at(0), at(7_200), at(3_600)] {
        let run = w.occurrences.open(&scheduled(start)).await.unwrap();
        w.occurrences
            .close(run, EndReason::Completed, COMPLETED, at(9_000))
            .await
            .unwrap();
    }
    w.occurrence(BLOOD_VALLEY, None).await;
    let latest = w.occurrences.latest_planned().await.unwrap();
    let mine: Vec<_> = latest
        .iter()
        .filter(|l| l.event == scheduled(at(0)).event)
        .map(|l| (l.schedule_number, l.planned_start_at))
        .collect();
    assert_eq!(mine, [(1, at(7_200))]);
}

#[tokio::test]
async fn a_moved_end_is_what_the_next_boot_reads() {
    let w = world().await;
    let run = w.occurrences.open(&scheduled(at(0))).await.unwrap();
    assert!(w.occurrences.set_end(run, at(600), at(5)).await.unwrap());
    let open = w.occurrences.open_ones().await.unwrap();
    let ends = open.iter().find(|o| o.run == run).unwrap().ends_at;
    assert_eq!(ends, Some(at(600)));
    w.occurrences
        .close(run, EndReason::Stopped, COMPLETED, at(9))
        .await
        .unwrap();
    assert!(!w.occurrences.set_end(run, at(700), at(10)).await.unwrap());
}

/// Phase 7 Task 14: a leave is counted once, and the occurrences after a ban are counted without the
/// cancelled ones.
#[tokio::test]
async fn a_leave_counts_once_and_a_ban_counts_later_occurrences() {
    let w = world().await;
    let ali = w.character("Ali", 0).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let of = || async {
        repo.leaves_of(&[ali], ROOM_ZONE, BLOOD_VALLEY)
            .await
            .unwrap()
    };
    assert_eq!(of().await, []);
    let run = w.occurrence(BLOOD_VALLEY, None).await;
    let one_more = |leaves: &EventLeaves| {
        Some(EventLeaves {
            escape_count: leaves.escape_count + 1,
            ban_count: 1,
            last_escape_at: Some(at(10)),
            banned_after: Some(run),
        })
    };
    for _ in 0..2 {
        repo.count_leave(ali, ROOM_ZONE, at(10), &one_more)
            .await
            .unwrap();
    }
    let expected = |escape_count, occurrences_since| LeavesOf {
        character: ali,
        leaves: EventLeaves {
            escape_count,
            ban_count: 1,
            last_escape_at: Some(at(10)),
            banned_after: Some(run),
        },
        occurrences_since,
    };
    assert_eq!(of().await, [expected(1, 0)]);
    repo.count_leave(ali, ROOM_ZONE, at(11), &one_more)
        .await
        .unwrap();
    repo.count_leave(ali, ROOM_ZONE, at(12), &|_| None)
        .await
        .unwrap();
    for (event, reason) in [
        (BLOOD_VALLEY, EndReason::Completed),
        (BLOOD_VALLEY, EndReason::Cancelled),
        (CRYSTAL_FORTRESS, EndReason::Completed),
    ] {
        let next = w.occurrence(event, None).await;
        w.occurrences
            .close(next, reason, COMPLETED, at(20))
            .await
            .unwrap();
    }
    assert_eq!(of().await, [expected(2, 1)]);
}

#[tokio::test]
async fn exclusive_group_refuses_the_second_run() {
    let w = world().await;
    let first = w.occurrence(BLOOD_VALLEY, Some("test_group")).await;
    let second = NewEventRun {
        event: CRYSTAL_FORTRESS,
        start: RunStart::Script,
        exclusive_group: Some("test_group".to_owned()),
        ..scheduled(at(0))
    };
    assert!(matches!(
        w.occurrences.open(&second).await,
        Err(OpenRunError::GroupBusy)
    ));
    w.occurrences
        .close(first, EndReason::Completed, COMPLETED, at(5))
        .await
        .unwrap();
    assert!(w.occurrences.open(&second).await.is_ok());
}

#[tokio::test]
async fn second_room_of_one_occurrence_opens() {
    let w = world().await;
    let occurrence = w.occurrence(BLOOD_VALLEY, Some("test_group")).await;
    let first = w.room(BLOOD_VALLEY, Some(occurrence), 1).await.unwrap();
    let second = w.room(BLOOD_VALLEY, Some(occurrence), 2).await.unwrap();
    assert_ne!(first, second);
    // Two open rooms of a zone never share a number; a closed one gives it back.
    assert!(matches!(
        w.room(BLOOD_VALLEY, Some(occurrence), 1).await,
        Err(OpenRoomRunError::NumberTaken)
    ));
    w.runs
        .end(first, EndReason::Completed, at(5))
        .await
        .unwrap();
    assert!(w.room(BLOOD_VALLEY, Some(occurrence), 1).await.is_ok());
}

#[tokio::test]
async fn ten_parties_open_ten_dungeon_runs() {
    let w = world().await;
    let mut runs = Vec::new();
    for room in 1..=10 {
        runs.push(w.room(DUNGEON, None, room).await.unwrap());
    }
    let open = w.runs.open_ones().await.unwrap();
    let mine: Vec<_> = open.iter().filter(|o| runs.contains(&o.run)).collect();
    assert_eq!(mine.len(), 10);
    assert!(
        mine.iter()
            .all(|o| o.event == DUNGEON && o.zone == ROOM_ZONE)
    );
}

#[tokio::test]
async fn two_team_events_may_overlap() {
    let w = world().await;
    let valley = w.occurrence(BLOOD_VALLEY, None).await;
    let fortress = w.occurrence(CRYSTAL_FORTRESS, None).await;
    assert!(w.room(BLOOD_VALLEY, Some(valley), 1).await.is_ok());
    assert!(w.room(CRYSTAL_FORTRESS, Some(fortress), 2).await.is_ok());
}

#[tokio::test]
async fn group_entry_is_all_or_nothing() {
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let rich = w.character("Rich", 25).await;
    let poor = w.character("Poor", 9).await;
    let refused = w.enter(run, &[(rich, COUNTED), (poor, COUNTED)]).await;
    assert!(matches!(refused, Err(EnterError::NotPaid(c)) if c == poor));
    assert_eq!((w.gold(rich).await, w.gold(poor).await), (25, 9));
    assert_eq!(w.record(rich).await, None);
    // A member that is in a room already keeps the others outside too.
    w.enter(run, &[(poor, EntryCharge::Free)]).await.unwrap();
    let other = w.room(DUNGEON, None, 2).await.unwrap();
    let refused = w
        .enter(other, &[(rich, COUNTED), (poor, EntryCharge::Free)])
        .await;
    assert!(matches!(refused, Err(EnterError::AlreadyInRoom(c)) if c == poor));
    assert_eq!(w.gold(rich).await, 25);
    assert_eq!(w.record(rich).await, None);
    let nobody = CharacterId(i64::MAX);
    assert!(matches!(
        w.enter(run, &[(nobody, EntryCharge::Free)]).await,
        Err(EnterError::NoCharacter(c)) if c == nobody
    ));
    // All can pay: all are in, from their saved zone.
    w.enter(run, &[(rich, COUNTED)]).await.unwrap();
    assert_eq!(w.gold(rich).await, 15);
    assert_eq!(w.record(rich).await, Some((run.0, OLD_ZONE, None)));
}

#[tokio::test]
async fn release_twice_returns_one_charge() {
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let hero = w.character("Hero", 10).await;
    w.enter(run, &[(hero, COUNTED)]).await.unwrap();
    assert_eq!(w.gold(hero).await, 0);
    assert_eq!(
        w.members.release(run, hero).await.unwrap(),
        Release::Released(COUNTED)
    );
    assert_eq!(
        w.members.release(run, hero).await.unwrap(),
        Release::NoRecord
    );
    assert_eq!(w.gold(hero).await, 10);
    // Released, the late arrival is refused.
    assert!(!w.members.arrived(run, hero, at(20)).await.unwrap());
}

#[tokio::test]
async fn arrival_is_written_once_and_ends_the_refund() {
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let hero = w.character("Hero", 10).await;
    w.enter(run, &[(hero, COUNTED)]).await.unwrap();
    assert!(w.members.arrived(run, hero, at(20)).await.unwrap());
    // Back after a lost connection: the first arrival stands.
    assert!(w.members.arrived(run, hero, at(500)).await.unwrap());
    let arrived = at(20).as_second();
    assert_eq!(w.record(hero).await, Some((run.0, OLD_ZONE, Some(arrived))));
    assert_eq!(
        w.members.release(run, hero).await.unwrap(),
        Release::Arrived
    );
    assert_eq!(w.gold(hero).await, 0);
    assert!(w.members.leave(run, hero).await.unwrap());
    assert!(!w.members.leave(run, hero).await.unwrap());
    assert_eq!(w.gold(hero).await, 0);
}

#[tokio::test]
async fn an_arrival_on_a_clock_that_stepped_back_is_not_refused() {
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let hero = w.character("Hero", 0).await;
    w.enter(run, &[(hero, EntryCharge::Free)]).await.unwrap();
    // The entry was at 10 s; the end below lies before the start.
    assert!(w.members.arrived(run, hero, at(-5)).await.unwrap());
    let entered = at(10).as_second();
    assert_eq!(w.record(hero).await, Some((run.0, OLD_ZONE, Some(entered))));
    let end = w
        .runs
        .end(run, EndReason::Completed, at(-60))
        .await
        .unwrap();
    assert!(matches!(end, RoomEnd::Ended(entries) if entries.len() == 1));
}

#[tokio::test]
async fn a_room_ends_once_and_pays_back_who_never_arrived() {
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let inside = w.character("Inside", 10).await;
    let on_the_way = w.character("Way", 10).await;
    w.enter(run, &[(inside, COUNTED), (on_the_way, COUNTED)])
        .await
        .unwrap();
    assert!(w.members.arrived(run, inside, at(20)).await.unwrap());
    let end = w
        .runs
        .end(run, EndReason::InstanceFailed, at(30))
        .await
        .unwrap();
    let RoomEnd::Ended(mut entries) = end else {
        panic!("this call ended it");
    };
    entries.sort_by_key(|entry| entry.character);
    let found: Vec<_> = entries.iter().map(|e| (e.character, e.arrived)).collect();
    assert_eq!(found, [(inside, true), (on_the_way, false)]);
    assert_eq!(
        w.runs.end(run, EndReason::Completed, at(31)).await.unwrap(),
        RoomEnd::AlreadyEnded
    );
    assert_eq!((w.gold(inside).await, w.gold(on_the_way).await), (0, 10));
    assert_eq!(w.record(inside).await, None);
    assert_eq!(w.record(on_the_way).await, None);
    assert_eq!(
        w.end_of(run).await,
        (Some("instance_failed".to_owned()), COMPLETED)
    );
    // Nobody enters it any more, and nothing is taken.
    assert!(matches!(
        w.enter(run, &[(on_the_way, COUNTED)]).await,
        Err(EnterError::RoomEnded)
    ));
    assert_eq!(w.gold(on_the_way).await, 10);
}

#[tokio::test]
async fn offline_member_can_enter_again_after_the_run() {
    // A record that outlived its room (a paid end keeps the ones of players in their 60 seconds, Task 5).
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let hero = w.character("Hero", 0).await;
    let other = w.character("Other", 0).await;
    w.enter(
        run,
        &[(hero, EntryCharge::Free), (other, EntryCharge::Free)],
    )
    .await
    .unwrap();
    // runtime: test support (K81)
    sqlx::query(
        "UPDATE game.event_room_run SET ended_at = started_at, end_reason = 'completed' \
         WHERE event_room_run_id = $1",
    )
    .bind(run.0)
    .execute(w.db.pool())
    .await
    .unwrap();
    let next = w.room(DUNGEON, None, 2).await.unwrap();
    w.enter(next, &[(hero, EntryCharge::Free)]).await.unwrap();
    assert_eq!(w.record(hero).await, Some((next.0, OLD_ZONE, None)));
    // The boot takes the others away and leaves the record of the open room.
    assert_eq!(w.members.clear_ended().await.unwrap(), 1);
    assert_eq!(w.record(other).await, None);
    assert!(w.record(hero).await.is_some());
}

#[tokio::test]
async fn without_a_charge_book_nothing_that_costs_is_entered() {
    let w = world().await;
    let run = w.room(DUNGEON, None, 1).await.unwrap();
    let hero = w.character("Hero", 10).await;
    let free_only = EventRoomRepo::new(w.db.pool().clone(), NoCharges);
    for charge in [
        COUNTED,
        EntryCharge::Item {
            item: ItemId(900_000_000),
            count: 1,
        },
    ] {
        // The item has no content row here: the refusal of the price comes with the record rolled back.
        if matches!(charge, EntryCharge::Item { .. }) {
            seed_item(&w).await;
        }
        assert!(matches!(
            free_only.enter(&batch(run, &[(hero, charge)])).await,
            Err(EnterError::NotPaid(c)) if c == hero
        ));
        assert_eq!(w.record(hero).await, None);
    }
    free_only
        .enter(&batch(run, &[(hero, EntryCharge::Free)]))
        .await
        .unwrap();
}

/// The Coin item as a content row with every other NOT NULL column at its zero value.
async fn seed_item(w: &World) {
    sqlx::raw_sql(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'item_id' THEN '900000000' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = 'item' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
         END $$",
    )
    .execute(w.db.pool())
    .await
    .unwrap();
}

/// A run a game master started in one channel is found there after a restart, with the rate typed at its
/// start; the next start in the same place overwrites the rate, another place has its own.
#[tokio::test]
async fn a_bonus_event_keeps_its_place_and_its_rate() {
    let w = world().await;
    let run = w
        .occurrences
        .open(&NewEventRun {
            start: RunStart::Admin {
                user: "test".to_owned(),
            },
            zone: Some(ROOM_ZONE),
            channel: Some(2),
            ..scheduled(at(0))
        })
        .await
        .unwrap();
    let open = w.occurrences.open_ones().await.unwrap();
    let mine = open.iter().find(|o| o.run == run).unwrap();
    assert_eq!((mine.zone, mine.channel), (Some(ROOM_ZONE), Some(2)));

    let rates = BonusRateRepo::new(w.db.pool().clone());
    let here = BonusPlace {
        event: BLOOD_VALLEY,
        zone: Some(ROOM_ZONE),
        channel: Some(2),
    };
    let everywhere = BonusPlace {
        zone: None,
        channel: None,
        ..here
    };
    assert_eq!(rates.percent(here).await.unwrap(), None);
    rates.store(here, 150, at(0)).await.unwrap();
    rates.store(everywhere, 20, at(0)).await.unwrap();
    assert_eq!(rates.percent(here).await.unwrap(), Some(150));
    rates.store(here, 1000, at(5)).await.unwrap();
    assert_eq!(rates.percent(here).await.unwrap(), Some(1000));
    assert_eq!(rates.percent(everywhere).await.unwrap(), Some(20));
    // K289: the whole server's row has no zone (NULL), not a zone 0 that no table holds; a second store replaces it.
    rates.store(everywhere, 30, at(6)).await.unwrap();
    assert_eq!(rates.percent(everywhere).await.unwrap(), Some(30));
    let whole: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM game.event_state WHERE event_id = $1 AND zone_id IS NULL",
    )
    .bind(BLOOD_VALLEY.0)
    .fetch_one(w.db.pool())
    .await
    .unwrap();
    assert_eq!(whole, 1);
}

/// K413 (3): a full GM bars a character from the next events; every occurrence that ends counts it down,
/// joined or not, a cancelled one does not, and the row goes with the last event. A player is no GM.
#[tokio::test]
async fn a_gm_ban_counted_in_events_ends_after_its_events() {
    let w = world().await;
    let (ali, gm_hero) = (w.character("Ali", 0).await, w.character("Gm", 0).await);
    let account_of = |character: CharacterId| {
        let pool = w.db.pool().clone();
        async move {
            let account: i64 =
                sqlx::query_scalar("SELECT account_id FROM game.character WHERE character_id = $1")
                    .bind(character.0)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            ro_util::AccountId(account)
        }
    };
    let gm = account_of(gm_hero).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let two = std::num::NonZeroU8::new(2).unwrap();
    assert_eq!(
        repo.ban_by_count(gm, ali, two, "sabotage", at(5))
            .await
            .unwrap(),
        Err(ro_db::moderation::PunishmentRefusal::NotAGm),
        "a player is no GM"
    );
    assert_eq!(repo.banned_by_count(&[ali]).await.unwrap(), []);
    sqlx::query("UPDATE game.account SET authority = 0 WHERE account_id = $1")
        .bind(gm.0)
        .execute(w.db.pool())
        .await
        .unwrap();
    repo.ban_by_count(gm, ali, two, "sabotage", at(5))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        repo.banned_by_count(&[ali, gm_hero]).await.unwrap(),
        [(ali, 2)]
    );
    // The closure takes the world by reference, so it can run once per event. Each occurrence begins after
    // the ban (the next events).
    let w = &w;
    let close = |event: EventId, reason: EndReason| async move {
        let run = w.occurrence_started(event, None, at(10)).await;
        assert!(
            w.occurrences
                .close(run, reason, COMPLETED, at(20))
                .await
                .unwrap()
        );
        // Closed again, it counts nothing.
        assert!(
            !w.occurrences
                .close(run, reason, COMPLETED, at(21))
                .await
                .unwrap()
        );
    };
    close(BLOOD_VALLEY, EndReason::Cancelled).await;
    assert_eq!(
        repo.banned_by_count(&[ali]).await.unwrap(),
        [(ali, 2)],
        "cancelled"
    );
    close(CRYSTAL_FORTRESS, EndReason::Completed).await;
    assert_eq!(repo.banned_by_count(&[ali]).await.unwrap(), [(ali, 1)]);
    close(BLOOD_VALLEY, EndReason::Empty).await;
    assert_eq!(
        repo.banned_by_count(&[ali]).await.unwrap(),
        [],
        "its last event"
    );
}

/// Review auth-web-3: a ban answers the events left as stored. A smaller second order leaves the larger ban, and the
/// answer names it (5, not the 3 typed); a larger one replaces it.
#[tokio::test]
async fn a_gm_ban_answers_the_events_left_as_stored() {
    let w = world().await;
    let (ali, gm_hero) = (w.character("Ali", 0).await, w.character("Gm", 0).await);
    let gm = full_gm(&w, gm_hero).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let events = |count: u8| std::num::NonZeroU8::new(count).unwrap();
    let mut answers = Vec::new();
    for (count, second) in [(5, 5), (3, 6), (7, 7)] {
        let answer = repo
            .ban_by_count(gm, ali, events(count), "sabotage", at(second))
            .await
            .unwrap();
        answers.push(answer);
    }
    assert_eq!(answers, [Ok(5), Ok(5), Ok(7)]);
    assert_eq!(repo.banned_by_count(&[ali]).await.unwrap(), [(ali, 7)]);
}

/// The account of `character`, made a full GM (authority 0).
async fn full_gm(w: &World, character: CharacterId) -> ro_util::AccountId {
    // runtime: test support (K81)
    let account: i64 = sqlx::query_scalar(
        "UPDATE game.account SET authority = 0
         WHERE account_id = (SELECT account_id FROM game.character WHERE character_id = $1)
         RETURNING account_id",
    )
    .bind(character.0)
    .fetch_one(w.db.pool())
    .await
    .unwrap();
    ro_util::AccountId(account)
}

/// K413 (3) with F 19955's "the next events" (review db-3): an occurrence that was already running when a GM gave
/// the ban never kept the character out (its registration had closed at its start), so its end does not count the
/// ban down; the next occurrence, which begins after the ban, does.
#[tokio::test]
async fn a_gm_ban_counts_only_the_events_that_begin_after_it() {
    let w = world().await;
    let (ali, gm_hero) = (w.character("Ali", 0).await, w.character("Gm", 0).await);
    let gm = full_gm(&w, gm_hero).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let three = std::num::NonZeroU8::new(3).unwrap();
    // It began at 0; the GM bans at 50, while it runs.
    let running = w.occurrence_started(BLOOD_VALLEY, None, at(0)).await;
    repo.ban_by_count(gm, ali, three, "misconduct", at(50))
        .await
        .unwrap()
        .unwrap();
    assert!(
        w.occurrences
            .close(running, EndReason::Completed, COMPLETED, at(60))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.banned_by_count(&[ali]).await.unwrap(),
        [(ali, 3)],
        "the occurrence under way is none of the next three"
    );
    let next = w.occurrence_started(CRYSTAL_FORTRESS, None, at(70)).await;
    assert!(
        w.occurrences
            .close(next, EndReason::Completed, COMPLETED, at(80))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.banned_by_count(&[ali]).await.unwrap(),
        [(ali, 2)],
        "the first of the next three"
    );
}

/// K423 (3): a GM's ban "for the next N events" counts down only on occurrences of events that take a
/// registration (an instance run of a team war, mount race, deathmatch or castle war: the events the ban can bar).
/// A lucky draw, a time boss, a bonus event, the hunt, or a team war run attached to a zone counts nothing.
#[tokio::test]
async fn a_gm_ban_counts_down_only_on_events_that_take_a_registration() {
    let w = world().await;
    let (ali, gm_hero) = (w.character("Ali", 0).await, w.character("Gm", 0).await);
    let gm = full_gm(&w, gm_hero).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let three = std::num::NonZeroU8::new(3).unwrap();
    repo.ban_by_count(gm, ali, three, "misconduct", at(5))
        .await
        .unwrap()
        .unwrap();
    let unbarred = [
        (EventId(-9101), "lucky_draw", "attach"),
        (EventId(-9102), "boss_time", "attach"),
        (EventId(-9103), "bonus", "attach"),
        (EventId(-9104), "hunting_race", "attach"),
        (EventId(-9105), "boss_hour_window", "attach"),
        (EventId(-9106), "team_war", "attach"),
    ];
    for (event, module, run_mode) in unbarred {
        // runtime: test support (K81)
        sqlx::query(
            "INSERT INTO content.event_definition (event_id, code, name, module, run_mode, priority, \
             rule_override, configuration, configuration_version, row_status, row_basis) \
             VALUES ($1, 'test_' || $1::text, 'Test', $2, $3, 0, '{}', '{}', 1, 'guessed', 'test')",
        )
        .bind(event.0)
        .bind(module)
        .bind(run_mode)
        .execute(w.db.pool())
        .await
        .unwrap();
        let run = w.occurrence_started(event, None, at(10)).await;
        assert!(
            w.occurrences
                .close(run, EndReason::Completed, COMPLETED, at(20))
                .await
                .unwrap(),
            "{module}"
        );
        assert_eq!(
            repo.banned_by_count(&[ali]).await.unwrap(),
            [(ali, 3)],
            "{module} {run_mode} bars nobody, so it counts nothing"
        );
    }
    // Vacuum guard: an event that takes a registration counts.
    let barring = w.occurrence_started(BLOOD_VALLEY, None, at(30)).await;
    assert!(
        w.occurrences
            .close(barring, EndReason::Completed, COMPLETED, at(40))
            .await
            .unwrap()
    );
    assert_eq!(repo.banned_by_count(&[ali]).await.unwrap(), [(ali, 2)]);
}

/// `game.event_run.started_at` is nullable, and `EventRunRepo::close` counts a ban down only when it was given by
/// the start (review db-3). An occurrence without a recorded start shows no start the ban predates, so it counts
/// no ban down, as a cancelled one that never began (guessed). `EventRunRepo::open` always writes the start, so
/// only a row written outside it can lack one; the second occurrence, opened the normal way, proves the close
/// path counts at all.
#[tokio::test]
async fn an_occurrence_without_a_start_counts_no_gm_ban_down() {
    let w = world().await;
    let (ali, gm_hero) = (w.character("Ali", 0).await, w.character("Gm", 0).await);
    let gm = full_gm(&w, gm_hero).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let three = std::num::NonZeroU8::new(3).unwrap();
    repo.ban_by_count(gm, ali, three, "misconduct", at(50))
        .await
        .unwrap()
        .unwrap();
    let startless = w.occurrence_started(BLOOD_VALLEY, None, at(100)).await;
    // runtime: test support (K81)
    let cleared =
        sqlx::query("UPDATE game.event_run SET started_at = NULL WHERE event_run_id = $1")
            .bind(startless.0)
            .execute(w.db.pool())
            .await
            .unwrap();
    assert_eq!(cleared.rows_affected(), 1, "the start was taken away");
    assert!(
        w.occurrences
            .close(startless, EndReason::Completed, COMPLETED, at(120))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.banned_by_count(&[ali]).await.unwrap(),
        [(ali, 3)],
        "no recorded start, no count"
    );
    let next = w.occurrence_started(CRYSTAL_FORTRESS, None, at(130)).await;
    assert!(
        w.occurrences
            .close(next, EndReason::Completed, COMPLETED, at(140))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.banned_by_count(&[ali]).await.unwrap(),
        [(ali, 2)],
        "an occurrence with its start counts the ban down"
    );
}

/// A second ban given while an occurrence runs (review db-3): the larger ban stands with its own time, so an older
/// larger ban is still counted down by the occurrence it predates, and a newer ban at least as large is not. Deniz
/// had 3 left from before the start and is banned for 2 during it: after it 2 are left (3 - 1). Ayse had 3 and is
/// banned for 3 during it: 3 are left (the new order's next three).
#[tokio::test]
async fn a_second_gm_ban_keeps_the_time_of_the_ban_that_stands() {
    let w = world().await;
    let (deniz, ayse, gm_hero) = (
        w.character("Deniz", 0).await,
        w.character("Ayse", 0).await,
        w.character("Gm", 0).await,
    );
    let gm = full_gm(&w, gm_hero).await;
    let repo = EventBanRepo::new(w.db.pool().clone());
    let events = |count: u8| std::num::NonZeroU8::new(count).unwrap();
    for who in [deniz, ayse] {
        assert_eq!(
            repo.ban_by_count(gm, who, events(3), "first order", at(100))
                .await
                .unwrap(),
            Ok(3)
        );
    }
    let running = w.occurrence_started(BLOOD_VALLEY, None, at(110)).await;
    // Review auth-web-3: the answer is the number stored, the larger ban's.
    assert_eq!(
        repo.ban_by_count(gm, deniz, events(2), "second order", at(115))
            .await
            .unwrap(),
        Ok(3),
        "the standing larger ban is what the GM is told"
    );
    assert_eq!(
        repo.ban_by_count(gm, ayse, events(3), "second order", at(115))
            .await
            .unwrap(),
        Ok(3)
    );
    assert!(
        w.occurrences
            .close(running, EndReason::Completed, COMPLETED, at(120))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.banned_by_count(&[deniz, ayse]).await.unwrap(),
        [(deniz, 2), (ayse, 3)]
    );
    // The row is the ban that stands: Deniz's first order, Ayse's second.
    // runtime: test support (K81)
    let reasons: Vec<String> = sqlx::query_scalar(
        "SELECT reason FROM game.character_event_ban_by_count
         WHERE character_id = ANY($1) ORDER BY character_id",
    )
    .bind(vec![deniz.0, ayse.0])
    .fetch_all(w.db.pool())
    .await
    .unwrap();
    assert_eq!(reasons, ["first order", "second order"]);
}
