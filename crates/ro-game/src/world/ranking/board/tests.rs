#![allow(clippy::unwrap_used)]

use super::*;

const FIRST: RankingPeriodId = RankingPeriodId(1);
const SECOND: RankingPeriodId = RankingPeriodId(2);

fn score(id: i64, nation: Nation, overall: i64, season: i64) -> CharacterScore {
    CharacterScore {
        character: CharacterId(id),
        nation,
        overall,
        season,
        period: FIRST,
    }
}

fn board(scores: &[CharacterScore]) -> RankingBoard {
    let mut board = RankingBoard::new(FIRST);
    for score in scores {
        board.update(score);
    }
    board
}

fn order(board: &RankingBoard, kind: RankingKind, nation: Nation) -> Vec<i64> {
    board
        .top(kind, nation, usize::MAX)
        .iter()
        .map(|line| line.key.0)
        .collect()
}

#[test]
fn season_and_overall_stand_side_by_side_per_nation() {
    let board = board(&[
        score(1, Nation::Karus, 900, 10),
        score(2, Nation::Karus, 100, 50),
        score(3, Nation::Elmorad, 500, 30),
    ]);
    assert_eq!(order(&board, RankingKind::Overall, Nation::Karus), [1, 2]);
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus), [2, 1]);
    assert_eq!(order(&board, RankingKind::Season, Nation::Elmorad), [3]);
    assert_eq!(order(&board, RankingKind::Season, Nation::None).len(), 0);
    assert_eq!(board.position(RankingKind::Season, CharacterId(1)), Some(2));
    assert_eq!(board.position(RankingKind::Season, CharacterId(3)), Some(1));
    assert_eq!(board.position(RankingKind::Season, CharacterId(9)), None);
    assert_eq!(
        board.top(RankingKind::Season, Nation::Karus, 1),
        [Ranked {
            place: 1,
            key: CharacterId(2),
            points: 50
        }]
    );
}

#[test]
fn equal_points_have_a_stable_order() {
    let mut board = board(&[
        score(7, Nation::Karus, 100, 100),
        score(3, Nation::Karus, 100, 100),
        score(5, Nation::Karus, 100, 100),
    ]);
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus), [3, 5, 7]);
    // Away and back again: the same place.
    board.update(&score(3, Nation::Karus, 100, 90));
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus), [5, 7, 3]);
    board.update(&score(3, Nation::Karus, 100, 100));
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus), [3, 5, 7]);
    // Each has a place of its own.
    let places: Vec<Option<usize>> = [3, 5, 7]
        .map(|id| board.position(RankingKind::Season, CharacterId(id)))
        .to_vec();
    assert_eq!(places, [Some(1), Some(2), Some(3)]);
}

#[test]
fn without_points_there_is_no_place() {
    let board = board(&[score(1, Nation::Karus, 5, 0)]);
    assert_eq!(board.position(RankingKind::Season, CharacterId(1)), None);
    assert_eq!(
        board.position(RankingKind::Overall, CharacterId(1)),
        Some(1)
    );
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus).len(), 0);
}

#[test]
fn deleted_character_leaves_the_board() {
    let mut board = board(&[score(1, Nation::Karus, 9, 9), score(2, Nation::Karus, 8, 8)]);
    board.remove(CharacterId(1));
    for kind in [RankingKind::Season, RankingKind::Overall] {
        assert_eq!(order(&board, kind, Nation::Karus), [2]);
        assert_eq!(board.position(kind, CharacterId(2)), Some(1));
    }
}

#[test]
fn a_change_of_nation_moves_the_character() {
    let mut board = board(&[score(1, Nation::Karus, 9, 9)]);
    board.update(&score(1, Nation::Elmorad, 9, 9));
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus).len(), 0);
    assert_eq!(order(&board, RankingKind::Overall, Nation::Elmorad), [1]);
}

#[test]
fn the_season_closes_once_with_the_results_of_the_board() {
    let mut board = board(&[
        score(1, Nation::Karus, 900, 10),
        score(2, Nation::Karus, 100, 50),
        score(3, Nation::Elmorad, 500, 30),
        score(4, Nation::Elmorad, 500, 0),
    ]);
    let end = board.close_season(SECOND, 1).unwrap();
    assert_eq!(end.period, FIRST);
    assert_eq!(
        end.results,
        [
            (
                Nation::Karus,
                vec![Ranked {
                    place: 1,
                    key: CharacterId(2),
                    points: 50
                }]
            ),
            (
                Nation::Elmorad,
                vec![Ranked {
                    place: 1,
                    key: CharacterId(3),
                    points: 30
                }]
            ),
        ]
    );
    // Everybody's points are carried, not only those of the first places.
    assert_eq!(
        end.held,
        [
            (CharacterId(2), 50),
            (CharacterId(1), 10),
            (CharacterId(3), 30)
        ]
    );
    assert_eq!(board.period(), SECOND);
    assert_eq!(order(&board, RankingKind::Season, Nation::Karus).len(), 0);
    assert_eq!(order(&board, RankingKind::Overall, Nation::Karus), [1, 2]);
    assert_eq!(board.close_season(SECOND, 1), None);
    assert_eq!(board.close_season(FIRST, 1), None);
}

#[test]
fn points_between_reset_and_message_count_for_the_new_season() {
    let mut board = board(&[score(1, Nation::Karus, 100, 100)]);
    let end = board.close_season(SECOND, 50).unwrap();
    // The instance had 120 already; its message comes after the reset and is of the old season.
    board.update(&score(1, Nation::Karus, 120, 120));
    assert_eq!(board.position(RankingKind::Season, CharacterId(1)), None);
    assert_eq!(
        board.top(RankingKind::Overall, Nation::Karus, 1)[0].points,
        120
    );
    let rest = after_reset(120, end.held[0].1);
    assert_eq!(rest, 20);
    board.update(&CharacterScore {
        period: SECOND,
        ..score(1, Nation::Karus, 120, rest)
    });
    assert_eq!(board.position(RankingKind::Season, CharacterId(1)), Some(1));
}

#[test]
fn points_spent_before_the_reset_message_do_not_go_below_zero() {
    assert_eq!(after_reset(80, 100), 0);
    assert_eq!(after_reset(i64::MIN, 1), 0);
}

#[test]
fn place_fifty_is_rookie_and_fifty_one_nothing() {
    let titles: Vec<Option<RankTitle>> = [0, 1, 2, 3, 4, 10, 11, 20, 21, 50, 51]
        .map(RankTitle::of_place)
        .to_vec();
    assert_eq!(
        titles,
        [
            None,
            Some(RankTitle::Legend),
            Some(RankTitle::Champion),
            Some(RankTitle::Champion),
            Some(RankTitle::Epic),
            Some(RankTitle::Epic),
            Some(RankTitle::Master),
            Some(RankTitle::Master),
            Some(RankTitle::Rookie),
            Some(RankTitle::Rookie),
            None,
        ]
    );
}
