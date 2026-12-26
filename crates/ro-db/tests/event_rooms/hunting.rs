//! The scores of the hunting race in the database (Phase 7 Task 31): a score only rises, and a race pays once.

use ro_db::{
    EventPayment, HuntScoreRow, HuntingRaceRepo, RewardBasis, RewardContent, RewardLineRow,
};

use super::*;

#[tokio::test]
async fn a_score_only_rises_and_a_race_pays_once() {
    let w = world().await;
    let race = w.occurrences.open(&scheduled(at(0))).await.unwrap();
    let repo = HuntingRaceRepo::new(w.db.pool().clone());
    let hero = w.character("Hero", 0).await;
    let other = w.character("Other", 0).await;
    let score = |character, points, second| HuntScoreRow {
        character,
        points,
        reached_at: at(second),
    };
    repo.write(race, &[]).await.unwrap();
    let first = [score(hero, 840, 5), score(other, 420, 6)];
    repo.write(race, &first).await.unwrap();
    repo.write(race, &[score(hero, 1_680, 9)]).await.unwrap();
    // A write that was late.
    repo.write(race, &[score(hero, 840, 5)]).await.unwrap();
    let mut stored = repo.scores(race).await.unwrap();
    stored.sort_by_key(|row| row.character == other);
    assert_eq!(stored, [score(hero, 1_680, 9), first[1]]);
    let prize = EventPayment {
        character: hero,
        basis: RewardBasis {
            team: None,
            placement: Some(1),
            group: None,
        },
        lines: vec![RewardLineRow {
            number: 1,
            content: RewardContent::Gold(3),
        }],
    };
    let prizes = [prize];
    assert_eq!(repo.pay(race, &prizes, at(20)).await.unwrap(), [hero]);
    assert_eq!(repo.pay(race, &prizes, at(21)).await.unwrap(), []);
}
