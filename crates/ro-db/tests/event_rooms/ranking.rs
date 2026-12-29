//! The season of the battle points (Phase 7 Task 25): it opens once, ends once, and no save from before its end
//! brings the points back.

use jiff::Timestamp;
use ro_db::{
    CharacterRepo, PgCharacterRepo, RankingRepo, RewardContent, RewardLineRow, SeasonPlace,
    SeasonPrize,
};
use ro_util::CharacterId;

use crate::rewards::{character_row, save};
use crate::{KARUS, World, at, world};

fn repo(w: &World) -> RankingRepo {
    RankingRepo::new(w.db.pool().clone())
}

/// A save that brings `earned` battle points, as the instance of the season `season` writes it.
async fn save_points(w: &World, who: CharacterId, earned: i64, season: Option<i64>) {
    let row = character_row(w, who).await;
    let mut snapshot = save(&row, 0, earned, &[]);
    if let Some(points) = &mut snapshot.points {
        points.season = season;
    }
    PgCharacterRepo::new(w.db.pool().clone())
        .save_snapshot(&snapshot)
        .await
        .unwrap();
}

async fn season_of(w: &World, who: CharacterId) -> (i64, Option<i64>) {
    let row = character_row(w, who).await;
    (row.loyalty_monthly, row.loyalty_period)
}

#[tokio::test]
async fn the_first_season_opens_once_and_takes_the_points_that_are_there() {
    let w = world().await;
    let hero = w.character("Hero", 0).await;
    save_points(&w, hero, 40, None).await;
    assert_eq!(season_of(&w, hero).await, (40, None));
    let first = repo(&w).open_season(at(0), None).await.unwrap();
    assert_eq!(first.ends_at, None);
    assert_eq!(season_of(&w, hero).await, (40, Some(first.id)));
    // A later boot finds it; one that knows an end gives it, and a changed setting does not move it.
    let again = repo(&w).open_season(at(5), Some(at(100))).await.unwrap();
    assert_eq!((again.id, again.ends_at), (first.id, Some(at(100))));
    let moved = repo(&w).open_season(at(6), Some(at(200))).await.unwrap();
    assert_eq!(moved, again);
}

#[tokio::test]
async fn the_board_starts_with_everybody_who_has_points() {
    let w = world().await;
    let open = repo(&w).open_season(at(0), None).await.unwrap().id;
    let hero = w.character("Hero", 0).await;
    w.character("Nobody", 0).await;
    save_points(&w, hero, 40, Some(open)).await;
    let scores = repo(&w).scores(open).await.unwrap();
    let [score] = scores.as_slice() else {
        panic!("{scores:?}")
    };
    assert_eq!(
        (score.character, score.nation, score.overall, score.season),
        (hero, KARUS, 40, 40)
    );
}

#[tokio::test]
async fn a_season_ends_once_and_a_late_save_does_not_bring_its_points_back() {
    let w = world().await;
    let seasons = repo(&w);
    let open = seasons.open_season(at(0), None).await.unwrap().id;
    let hero = w.character("Hero", 0).await;
    save_points(&w, hero, 40, Some(open)).await;
    let places = [SeasonPlace {
        nation: KARUS,
        place: 1,
        character: hero,
        points: 40,
    }];
    let end: Option<Timestamp> = Some(at(1_000));
    let next = seasons
        .close_season(open, &places, &[], at(500), end)
        .await
        .unwrap()
        .unwrap();
    assert!(next.id > open);
    assert_eq!(next.ends_at, end);
    assert_eq!(season_of(&w, hero).await, (0, Some(next.id)));
    // A second end of the same season changes nothing.
    assert_eq!(
        seasons
            .close_season(open, &places, &[], at(501), end)
            .await
            .unwrap(),
        None
    );
    // The save the old season queued: all points stay, those of the month do not come back.
    save_points(&w, hero, 5, Some(open)).await;
    assert_eq!(season_of(&w, hero).await, (0, Some(next.id)));
    assert_eq!(character_row(&w, hero).await.loyalty, 45);
    save_points(&w, hero, 5, Some(next.id)).await;
    assert_eq!(season_of(&w, hero).await, (5, Some(next.id)));
    // An instance that was not told its season: they count for the one that runs.
    save_points(&w, hero, 1, None).await;
    assert_eq!(season_of(&w, hero).await, (6, Some(next.id)));
    // runtime: test support (K81)
    let result: Vec<(i32, i32, i64, i64)> = sqlx::query_as(
        "SELECT nation, placement, character_id, battle_points FROM game.ranking_result
         WHERE ranking_period_id = $1",
    )
    .bind(open)
    .fetch_all(w.db.pool())
    .await
    .unwrap();
    assert_eq!(result, [(KARUS, 1, hero.0, 40)]);
}

/// A player without a point of the season when it ended: its row keeps the old season, so a save that comes late
/// writes its points under it. They must not go on into the new one.
#[tokio::test]
async fn points_of_a_late_save_do_not_go_on_into_the_next_season() {
    let w = world().await;
    let seasons = repo(&w);
    let open = seasons.open_season(at(0), None).await.unwrap().id;
    let hero = w.character("Hero", 0).await;
    let next = seasons
        .close_season(open, &[], &[], at(500), None)
        .await
        .unwrap()
        .unwrap()
        .id;
    save_points(&w, hero, 50, Some(open)).await;
    assert_eq!(season_of(&w, hero).await, (50, Some(open)), "vacuum guard");
    save_points(&w, hero, 10, Some(next)).await;
    assert_eq!(season_of(&w, hero).await, (10, Some(next)));
    assert_eq!(character_row(&w, hero).await.loyalty, 60);
    let scores = seasons.scores(next).await.unwrap();
    assert_eq!((scores[0].overall, scores[0].season), (60, 10));
}

// Row P9-480.
/// The rank rewards of a season are parked with its end, once: a second end of the same season pays nothing.
#[tokio::test]
async fn rank_reward_is_paid_once() {
    let w = world().await;
    let seasons = repo(&w);
    let open = seasons.open_season(at(0), None).await.unwrap().id;
    let hero = w.character("Hero", 0).await;
    let places = [SeasonPlace {
        nation: KARUS,
        place: 1,
        character: hero,
        points: 40,
    }];
    let prizes = [SeasonPrize {
        character: hero,
        lines: vec![
            RewardLineRow {
                number: 1,
                content: RewardContent::Gold(500),
            },
            RewardLineRow {
                number: 2,
                content: RewardContent::ActionPoints(3),
            },
        ],
    }];
    let parked = |w: &World| {
        let pool = w.db.pool().clone();
        async move {
            // runtime: test support (K81)
            let rows: Vec<(i64, i16, Option<i64>, Option<i64>)> = sqlx::query_as(
                "SELECT source_id, line_number, gold, action_points FROM game.pending_reward
                 WHERE character_id = $1 AND source_kind = 'ranking' ORDER BY line_number",
            )
            .bind(hero.0)
            .fetch_all(&pool)
            .await
            .unwrap();
            rows
        }
    };
    assert!(
        parked(&w).await.is_empty(),
        "vacuum guard: nothing waits before the end"
    );
    seasons
        .close_season(open, &places, &prizes, at(500), None)
        .await
        .unwrap()
        .unwrap();
    let once = [(open, 1, Some(500), None), (open, 2, None, Some(3))];
    assert_eq!(parked(&w).await, once);
    assert_eq!(
        seasons
            .close_season(open, &places, &prizes, at(501), None)
            .await
            .unwrap(),
        None
    );
    assert_eq!(parked(&w).await, once, "the second end pays nothing");
}
