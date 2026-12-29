//! The Collection Race Plus in the event service (K391 (1)): the instances learn what it counts, an acceptance and a
//! completion are written, the completion with its rewards, and the end lets the instances go.

use super::*;

use ro_content::collection_race::{
    CERTAIN_BASIS_POINTS, Gate, KillTarget, RewardKind, RewardLine, ScenarioHeader, ScenarioRows,
};
use ro_db::{CounterRow, RaceCompletion, RaceCounter, RaceRunRow, RacerRow, StoredRace};
use ro_game::event::collection_race::plus::CollectionRaceRpc;
use ro_game::event::collection_race::progress::RaceEvent;
use ro_game::event::collection_race::race::{RaceWatch, RacerFacts};
use ro_game::event::message::{RaceDeed, RaceReport};
use ro_game::world::event::race_ledger::RaceLedger;
use ro_util::NpcId;

const RACE: EventId = EventId(-104);
const WORM: NpcId = NpcId(50_001);

/// What the race wrote, with the rules of the tables.
#[derive(Default)]
pub(super) struct Races {
    maximum: Mutex<i32>,
    total: Mutex<i32>,
    pub(super) accepts: Mutex<Vec<(i32, CharacterId)>>,
    pub(super) completions: Mutex<Vec<RaceCompletion>>,
    /// The players and counters a restart reads back; the writes land here too.
    pub(super) racers: Mutex<Vec<RacerRow>>,
    pub(super) counters: Mutex<Vec<CounterRow>>,
    pub(super) counter_writes: Mutex<u32>,
}

impl RaceLedger for Races {
    fn open<'a>(&'a self, run: &'a RaceRunRow) -> RunFuture<'a, Result<StoredRace, DbError>> {
        *self.maximum.lock().unwrap() = run.maximum_completions;
        super::ready(Ok(StoredRace {
            completed_total: *self.total.lock().unwrap(),
            racers: self.racers.lock().unwrap().clone(),
            counters: self.counters.lock().unwrap().clone(),
        }))
    }

    fn accept(
        &self,
        serial: i32,
        character: CharacterId,
        _at: i64,
    ) -> RunFuture<'_, Result<(), DbError>> {
        self.accepts.lock().unwrap().push((serial, character));
        super::ready(Ok(()))
    }

    fn complete<'a>(
        &'a self,
        done: &'a RaceCompletion,
        _at: Timestamp,
    ) -> RunFuture<'a, Result<bool, DbError>> {
        let mut total = self.total.lock().unwrap();
        if *total + done.count > *self.maximum.lock().unwrap() {
            return super::ready(Ok(false));
        }
        *total += done.count;
        self.completions.lock().unwrap().push(done.clone());
        super::ready(Ok(true))
    }

    fn write_counters<'a>(
        &'a self,
        _serial: i32,
        rows: &'a [CounterRow],
    ) -> RunFuture<'a, Result<(), DbError>> {
        *self.counter_writes.lock().unwrap() += 1;
        let mut stored = self.counters.lock().unwrap();
        for row in rows {
            let same = |held: &CounterRow| {
                held.character == row.character
                    && held.class == row.class
                    && std::mem::discriminant(&held.counter) == std::mem::discriminant(&row.counter)
            };
            stored.retain(|held| !same(held));
            stored.push(*row);
        }
        super::ready(Ok(()))
    }
}

/// A race of an hour: one worm alone, a certain prize of 5 coins, 500 completions in all.
fn race_content() -> Arc<Content> {
    let every = Gate {
        minimum: 0,
        maximum: i32::MAX,
    };
    let scenario = ScenarioRows {
        headers: vec![ScenarioHeader {
            id: 1,
            title: "Dorion Hunt".to_owned(),
            duration_seconds: 3_600,
            maximum_completions: 500,
            per_user_limit: 1,
            is_completion_notice: true,
            count_per_completion: 1,
            level: Gate {
                minimum: 60,
                maximum: 85,
            },
            awake_level: every,
            game_master_level: every,
            gear_score: every,
            created_by: 0,
            created_at: 0,
            updated_at: 0,
        }],
        kills: vec![(
            1,
            KillTarget {
                rule: 1,
                number: 1,
                npc: WORM,
                is_bowl_only: false,
                needed: [1, 2, 3, 4, 5, 6, 7, 8],
            },
        )],
        rewards: vec![(
            1,
            RewardLine {
                rule: 1,
                line: 1,
                kind: RewardKind::Item,
                rate_basis_points: CERTAIN_BASIS_POINTS,
                item: hunting::coins().item_id,
                count: 5,
                duration_hours: 0,
                flag: 0,
            },
        )],
        ..ScenarioRows::default()
    };
    let race = EventDefinitionRow {
        zone: None,
        duration_minutes: Some(60),
        configuration: r#"{"scenario_id": 1}"#.to_owned(),
        ..definition(RACE, "race", "collection_race")
    };
    Arc::new(
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .zone_level(ZoneLevel {
                zone_id: DORION,
                level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Verified,
            })
            .item(hunting::coins())
            .collection_races(scenario)
            .events(EventRows {
                definitions: vec![race],
                ..EventRows::default()
            })
            .build()
            .unwrap(),
    )
}

fn watch_told(queue: &mut mpsc::Receiver<InstanceInput>) -> Vec<Option<Arc<RaceWatch>>> {
    std::iter::from_fn(|| queue.try_recv().ok())
        .filter_map(|input| match input {
            InstanceInput::Event(EventInput::Race(watch)) => Some(watch),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_race_is_accepted_counted_completed_and_paid_once() {
    let s = scene_of(fixture(), Arc::default(), Arc::default(), race_content()).await;
    let mut dorion = s.dorion().await;
    pass().await;
    s.events.start("race", "tester").await.unwrap();
    pass().await;
    let told = watch_told(&mut dorion);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].as_ref().unwrap().npcs.contains(&WORM));
    let ali = CharacterId(1);
    let ask = |request| {
        s.hall.says(EventReport::Race(RaceReport::Request {
            character: ali,
            request,
            facts: RacerFacts {
                level: 70,
                ..RacerFacts::default()
            },
        }));
    };
    // Completing before the acceptance writes nothing.
    ask(CollectionRaceRpc::Complete);
    ask(CollectionRaceRpc::Accept);
    pass().await;
    assert_eq!(s.races.accepts.lock().unwrap().len(), 1);
    assert!(s.races.completions.lock().unwrap().is_empty());
    s.hall
        .says(EventReport::Race(RaceReport::Did(vec![RaceDeed {
            character: ali,
            event: RaceEvent::Kill(WORM),
            party_size: 1,
        }])));
    ask(CollectionRaceRpc::Complete);
    ask(CollectionRaceRpc::Complete);
    pass().await;
    let completions = s.races.completions.lock().unwrap().clone();
    assert_eq!(completions.len(), 1, "once: {completions:?}");
    assert_eq!((completions[0].character, completions[0].number), (ali, 1));
    assert!(
        !completions[0].lines.is_empty(),
        "the prize waits as a pending reward"
    );
    s.events.stop("1").await.unwrap();
    pass().await;
    assert_eq!(watch_told(&mut dorion), [None]);
}

/// The counters that changed are written together once a minute, never per kill (K393 (6)).
#[tokio::test(start_paused = true)]
async fn the_counters_are_written_once_a_minute() {
    let s = scene_of(fixture(), Arc::default(), Arc::default(), race_content()).await;
    let _dorion = s.dorion().await;
    pass().await;
    s.events.start("race", "tester").await.unwrap();
    pass().await;
    let ali = CharacterId(1);
    s.hall.says(EventReport::Race(RaceReport::Request {
        character: ali,
        request: CollectionRaceRpc::Accept,
        facts: RacerFacts {
            level: 70,
            class: 2,
            ..RacerFacts::default()
        },
    }));
    s.hall
        .says(EventReport::Race(RaceReport::Did(vec![RaceDeed {
            character: ali,
            event: RaceEvent::Kill(WORM),
            party_size: 2,
        }])));
    pass().await;
    assert_eq!(*s.races.counter_writes.lock().unwrap(), 0, "never per kill");
    s.f.clock.advance(Duration::from_secs(60));
    pass().await;
    assert_eq!(*s.races.counter_writes.lock().unwrap(), 1);
    let counters = s.races.counters.lock().unwrap().clone();
    assert_eq!(
        counters,
        [CounterRow {
            character: ali,
            class: 2,
            counter: RaceCounter::Kill {
                rule: 1,
                npc: WORM.0,
                counts: [0, 1, 0, 0, 0, 0, 0, 0],
            },
        }]
    );
}

/// A race that goes on after a restart reads its counters back: a kill counted before is not lost.
#[tokio::test(start_paused = true)]
async fn a_restart_reads_the_counters_back() {
    let s = scene_of(fixture(), Arc::default(), Arc::default(), race_content()).await;
    let ali = CharacterId(1);
    *s.races.racers.lock().unwrap() = vec![RacerRow {
        character: ali,
        accepted_at: Some(1_800_000_000),
        completed: 0,
    }];
    *s.races.counters.lock().unwrap() = vec![CounterRow {
        character: ali,
        class: 0,
        counter: RaceCounter::Kill {
            rule: 1,
            npc: WORM.0,
            counts: [1, 0, 0, 0, 0, 0, 0, 0],
        },
    }];
    let _dorion = s.dorion().await;
    pass().await;
    s.events.start("race", "tester").await.unwrap();
    pass().await;
    s.hall.says(EventReport::Race(RaceReport::Request {
        character: ali,
        request: CollectionRaceRpc::Complete,
        facts: RacerFacts::default(),
    }));
    pass().await;
    assert_eq!(
        s.races.completions.lock().unwrap().len(),
        1,
        "the stored kill finishes the race"
    );
}
