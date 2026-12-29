//! The state of a Collection Race Plus in the database (K391 (1), K393 (6)): the run row and an acceptance, a
//! completion as one transaction with its reward, the last place to one player only, and the counters written and
//! read back.

use ro_db::{
    CollectionRaceRepo, CounterRow, RaceCompletion, RaceCounter, RaceRunRow, RewardContent,
    RewardLineRow,
};

use super::*;

/// The seeded first scenario (migration content 0910).
const SCENARIO: i32 = 1;
const SERIAL: i32 = 7;

fn run_row(run: EventRunId, maximum: i32) -> RaceRunRow {
    RaceRunRow {
        serial: SERIAL,
        run,
        scenario: SCENARIO,
        title: "Dorion Hunt".to_owned(),
        maximum_completions: maximum,
        per_user_limit: 1,
        count_per_completion: 1,
    }
}

fn completion(character: CharacterId, gold: i64) -> RaceCompletion {
    RaceCompletion {
        serial: SERIAL,
        character,
        number: 1,
        count: 1,
        lines: vec![RewardLineRow {
            number: 1,
            content: RewardContent::Gold(gold),
        }],
    }
}

async fn waiting_rewards(w: &World, character: CharacterId) -> i64 {
    // runtime: test support (K81)
    sqlx::query_scalar(
        "SELECT count(*) FROM game.pending_reward WHERE character_id = $1 AND source_kind = 'collection_race'",
    )
    .bind(character.0)
    .fetch_one(w.db.pool())
    .await
    .unwrap()
}

#[tokio::test]
async fn an_acceptance_and_a_completion_are_written_and_the_last_place_goes_to_one() {
    let w = world().await;
    let run = w.occurrence(EventId(-104), None).await;
    let repo = CollectionRaceRepo::new(w.db.pool().clone());
    let hero = w.character("Race1", 0).await;
    let other = w.character("Race2", 0).await;
    // One completion in all: the second player finds none left.
    let stored = repo.open(&run_row(run, 1)).await.unwrap();
    assert_eq!((stored.completed_total, stored.racers.len()), (0, 0));
    for who in [hero, other] {
        repo.accept(SERIAL, who, 1_800_000_000).await.unwrap();
    }
    assert!(repo.complete(&completion(hero, 3), at(10)).await.unwrap());
    assert!(!repo.complete(&completion(other, 3), at(11)).await.unwrap());
    assert_eq!(waiting_rewards(&w, hero).await, 1);
    assert_eq!(
        waiting_rewards(&w, other).await,
        0,
        "nothing of a refused completion"
    );
    // Opening again (a restart) reads the state back.
    let stored = repo.open(&run_row(run, 1)).await.unwrap();
    assert_eq!(stored.completed_total, 1);
    let racers: Vec<_> = stored
        .racers
        .iter()
        .map(|r| (r.character, r.accepted_at, r.completed))
        .collect();
    let mut expected = vec![(hero, None, 1), (other, Some(1_800_000_000), 0)];
    expected.sort_by_key(|row| row.0);
    assert_eq!(racers, expected);
}

#[tokio::test]
async fn the_counters_are_written_together_and_read_back() {
    let w = world().await;
    let run = w.occurrence(EventId(-104), None).await;
    let repo = CollectionRaceRepo::new(w.db.pool().clone());
    let hero = w.character("Ctr", 0).await;
    repo.open(&run_row(run, 500)).await.unwrap();
    repo.accept(SERIAL, hero, 1_800_000_000).await.unwrap();
    let row = |counter| CounterRow {
        character: hero,
        class: 0,
        counter,
    };
    let first = [
        row(RaceCounter::Kill {
            rule: 1,
            npc: 50_001,
            counts: [3, 1, 0, 0, 0, 0, 0, 0],
        }),
        row(RaceCounter::Gather {
            rule: 2,
            object: 4,
            count: 2,
        }),
        row(RaceCounter::Fish {
            rule: 3,
            catches: 1,
            escapes: 1,
        }),
        row(RaceCounter::Consume {
            rule: 4,
            item: 389_020_000,
            count: 5,
        }),
    ];
    repo.write_counters(SERIAL, &first).await.unwrap();
    // A later write replaces what it names.
    let later = [row(RaceCounter::Kill {
        rule: 1,
        npc: 50_001,
        counts: [4, 1, 0, 0, 0, 0, 0, 0],
    })];
    repo.write_counters(SERIAL, &later).await.unwrap();
    repo.write_counters(SERIAL, &[]).await.unwrap();
    let stored = repo.open(&run_row(run, 500)).await.unwrap();
    assert_eq!(stored.counters.len(), 4, "{:?}", stored.counters);
    assert_eq!(stored.counters[0], later[0]);
    assert_eq!(&stored.counters[1..], &first[1..]);
    // A counter of a player that never accepted is refused, and nothing of the write stays.
    let stranger = w.character("Stray", 0).await;
    let refused = [CounterRow {
        character: stranger,
        class: 0,
        counter: RaceCounter::Fish {
            rule: 3,
            catches: 9,
            escapes: 0,
        },
    }];
    assert!(repo.write_counters(SERIAL, &refused).await.is_err());
}
