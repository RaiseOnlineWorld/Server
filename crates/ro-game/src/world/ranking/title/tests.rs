#![allow(clippy::unwrap_used, reason = "test code")]

use ro_content::king_title::KingTitleRow;

use super::super::RankingPeriodId;
use super::super::board::CharacterScore;
use super::*;
use EPlayerRankingGroups as Ranking;

const QUEEN: KingTitleId = KingTitleId::new(2).unwrap();
const WARLORD: KingTitleId = KingTitleId::new(5).unwrap();
const SCHOLAR: KingTitleId = KingTitleId::new(15).unwrap();
const KING: CharacterId = CharacterId(1);
const GIVER: TitleGiver = TitleGiver::Character(KING);

/// Titles 1, 2 (one gender), 5 (one class) and 15; the others have no row. The conditions are this test's own.
fn titles() -> KingTitleTable {
    let row = |title, required_class, required_gender| KingTitleRow {
        title,
        name: format!("title {title}"),
        required_class,
        required_gender,
    };
    KingTitleTable::new(
        [
            row(1, None, None),
            row(2, None, Some(2)),
            row(5, Some(1), None),
            row(15, None, None),
        ],
        [],
        [],
    )
    .unwrap()
}

fn candidate(character: i64) -> TitleCandidate {
    TitleCandidate {
        character: CharacterId(character),
        nation: Nation::Karus,
        class: Some(ClassType::ClassWarrior),
        gender: Some(ECharacterGender::Female),
    }
}

/// Karus has the king 1.
fn book() -> KingTitles {
    KingTitles::new([(Nation::Karus, KingTitleId::KING, KING)])
}

#[test]
fn places_give_the_grade_of_their_rank() {
    let grades: Vec<(usize, Option<i32>)> = [1, 2, 3, 4, 10, 11, 20, 21, 50, 51]
        .map(|place| {
            let held = held_ranks(Some(place), None, None);
            (place, held.ranks.first().map(|(_, grade)| *grade))
        })
        .to_vec();
    assert_eq!(
        grades,
        [
            (1, Some(1)),
            (2, Some(2)),
            (3, Some(2)),
            (4, Some(3)),
            (10, Some(3)),
            (11, Some(4)),
            (20, Some(4)),
            (21, Some(5)),
            (50, Some(5)),
            (51, None)
        ]
    );
}

#[test]
fn one_battle_point_rank_and_the_clans_beside_it() {
    let both = held_ranks(Some(4), Some(1), Some(5));
    assert_eq!(
        both.ranks,
        [(Ranking::PrimaryBpRanking, 3), (Ranking::ClanRanking, 5)],
        "the secondary ranking counts only without a title in the primary one"
    );
    assert_eq!((both.personal_place, both.clan_place), (Some(4), Some(5)));
    let season = held_ranks(Some(51), Some(2), Some(6));
    assert_eq!(season.ranks, [(Ranking::SecondaryBpRanking, 2)]);
    assert_eq!(
        (season.personal_place, season.clan_place),
        (Some(2), Some(6))
    );
    let none = held_ranks(Some(300), Some(80), None);
    assert_eq!((none.ranks.len(), none.personal_place), (0, Some(300)));
    assert_eq!(held_ranks(None, None, None), HeldTitles::default());
}

#[test]
fn only_the_king_or_a_gm_assigns() {
    let (book, titles) = (book(), titles());
    let check = |by, nation| {
        let to = TitleCandidate {
            nation,
            ..candidate(2)
        };
        book.check_assign(by, SCHOLAR, &to, &titles)
    };
    assert_eq!(check(GIVER, Nation::Karus), Ok(()));
    assert_eq!(check(TitleGiver::GameMaster, Nation::Karus), Ok(()));
    assert_eq!(check(TitleGiver::GameMaster, Nation::Elmorad), Ok(()));
    let other = TitleGiver::Character(CharacterId(2));
    assert_eq!(check(other, Nation::Karus), Err(TitleRefusal::NotKing));
    // The king of one nation has no say in the other, whose throne is empty.
    assert_eq!(check(GIVER, Nation::Elmorad), Err(TitleRefusal::NotKing));
    for nation in [Nation::None, Nation::All] {
        assert_eq!(
            check(TitleGiver::GameMaster, nation),
            Err(TitleRefusal::NoNation)
        );
    }
    assert_eq!(
        book.check_take(other, Nation::Karus, KingTitleId::KING),
        Err(TitleRefusal::NotKing)
    );
}

#[test]
fn a_class_title_needs_its_class() {
    let (book, titles) = (book(), titles());
    let check = |title, to: TitleCandidate| book.check_assign(GIVER, title, &to, &titles);
    assert_eq!(check(WARLORD, candidate(2)), Ok(()));
    for class in [Some(ClassType::ClassMage), None] {
        let to = TitleCandidate {
            class,
            ..candidate(2)
        };
        assert_eq!(check(WARLORD, to), Err(TitleRefusal::Class));
    }
    assert_eq!(check(QUEEN, candidate(2)), Ok(()));
    for gender in [Some(ECharacterGender::Male), None] {
        let to = TitleCandidate {
            gender,
            ..candidate(2)
        };
        assert_eq!(check(QUEEN, to), Err(TitleRefusal::Gender));
    }
    assert_eq!(
        check(KingTitleId::FOOLISH, candidate(2)),
        Err(TitleRefusal::UnknownTitle)
    );
}

#[test]
fn one_title_has_one_holder() {
    let (mut book, titles) = (book(), titles());
    book.assigned(Nation::Karus, SCHOLAR, CharacterId(2));
    let check = |title, to| book.check_assign(GIVER, title, &candidate(to), &titles);
    assert_eq!(check(SCHOLAR, 3), Err(TitleRefusal::Taken(CharacterId(2))));
    assert_eq!(check(QUEEN, 2), Err(TitleRefusal::HoldsAnother(SCHOLAR)));
    assert_eq!(
        check(QUEEN, 1),
        Err(TitleRefusal::HoldsAnother(KingTitleId::KING)),
        "the king has a title already"
    );
    assert_eq!(check(KingTitleId::KING, 3), Err(TitleRefusal::KingsOwn));
    assert_eq!(
        book.check_take(GIVER, Nation::Karus, KingTitleId::KING),
        Err(TitleRefusal::KingsOwn)
    );
    assert_eq!(
        book.check_take(GIVER, Nation::Karus, SCHOLAR),
        Ok(CharacterId(2))
    );
    assert_eq!(book.removed(CharacterId(2)), Some(SCHOLAR));
    assert_eq!(book.removed(CharacterId(2)), None);
    assert_eq!(
        book.check_take(GIVER, Nation::Karus, SCHOLAR),
        Err(TitleRefusal::NotHeld)
    );
    let list = book.list(Nation::Karus);
    assert_eq!(list.len(), KingTitleId::COUNT);
    assert_eq!(list.iter().flatten().collect::<Vec<_>>(), [&KING]);
}

/// K299 (4): a change of class, nation or gender takes the title whose condition the holder no longer meets.
#[test]
fn a_holder_that_changed_gives_its_title_up() {
    let (mut book, titles) = (book(), titles());
    book.assigned(Nation::Karus, WARLORD, CharacterId(2));
    let now = candidate(2);
    assert_eq!(book.no_longer_fits(&now, &titles), None);
    let mage = TitleCandidate {
        class: Some(ClassType::ClassMage),
        ..now
    };
    let moved = TitleCandidate {
        nation: Nation::Elmorad,
        ..now
    };
    for changed in [mage, moved] {
        assert_eq!(
            book.no_longer_fits(&changed, &titles),
            Some((Nation::Karus, WARLORD))
        );
    }
    assert_eq!(book.no_longer_fits(&candidate(9), &titles), None);
    // The queen's title asks for a woman: a change of gender takes it, a change of class does not.
    book.assigned(Nation::Karus, QUEEN, CharacterId(3));
    let queen = candidate(3);
    assert_eq!(book.no_longer_fits(&queen, &titles), None);
    let man = TitleCandidate {
        gender: Some(ECharacterGender::Male),
        ..queen
    };
    assert_eq!(
        book.no_longer_fits(&man, &titles),
        Some((Nation::Karus, QUEEN))
    );
    let mage = TitleCandidate {
        class: Some(ClassType::ClassMage),
        ..queen
    };
    assert_eq!(book.no_longer_fits(&mage, &titles), None);
}

/// WP-2.3 (official, F 19669 notes, 2025-10-14): a king who changes the nation loses the throne. The book names the
/// king's own title, which `check_titles` takes as a game master at the next entry; a change of class or gender keeps
/// it (the King has no condition).
#[test]
fn a_king_who_changes_the_nation_loses_the_throne() {
    let (book, titles) = (book(), titles());
    let king = candidate(KING.0);
    assert_eq!(book.no_longer_fits(&king, &titles), None);
    let moved = TitleCandidate {
        nation: Nation::Elmorad,
        ..king
    };
    assert_eq!(
        book.no_longer_fits(&moved, &titles),
        Some((Nation::Karus, KingTitleId::KING))
    );
    assert_eq!(
        book.check_take(TitleGiver::GameMaster, Nation::Karus, KingTitleId::KING),
        Ok(KING)
    );
    let other = TitleCandidate {
        class: Some(ClassType::ClassMage),
        gender: Some(ECharacterGender::Male),
        ..king
    };
    assert_eq!(book.no_longer_fits(&other, &titles), None);
}

#[test]
fn a_new_king_ends_the_titles_of_his_nation_only() {
    let mut book = book();
    book.assigned(Nation::Karus, SCHOLAR, CharacterId(2));
    book.assigned(Nation::Elmorad, SCHOLAR, CharacterId(3));
    book.crowned(Nation::Karus, Some(CharacterId(2)));
    assert_eq!(book.title_of(CharacterId(2)), Some(KingTitleId::KING));
    assert_eq!(book.title_of(KING), None);
    assert_eq!(book.holder(Nation::Karus, SCHOLAR), None);
    assert_eq!(book.title_of(CharacterId(3)), Some(SCHOLAR));
    book.crowned(Nation::Karus, None);
    assert_eq!(book.list(Nation::Karus), vec![None; KingTitleId::COUNT]);
}

#[test]
fn only_changes_are_told_and_a_new_instance_hears_everything() {
    let period = RankingPeriodId(1);
    let mut board = RankingBoard::new(period);
    let score = |board: &mut RankingBoard, id, overall| {
        board.update(&CharacterScore {
            character: CharacterId(id),
            nation: Nation::Karus,
            overall,
            season: 0,
            period,
        });
    };
    score(&mut board, 1, 100);
    score(&mut board, 2, 50);
    let online = [
        (CharacterId(1), None),
        (CharacterId(2), None),
        (CharacterId(3), None),
    ];
    let mut feed = TitleFeed::default();
    let mut kings = KingTitles::default();
    let grades = |updates: Vec<TitleUpdate>| -> Vec<(i64, Option<i32>)> {
        updates
            .into_iter()
            .map(|u| {
                (
                    u.character.0,
                    u.titles.ranks.first().map(|(_, grade)| *grade),
                )
            })
            .collect()
    };
    assert_eq!(
        grades(feed.changes(online, &board, &kings)),
        [(1, Some(1)), (2, Some(2))],
        "the third has nothing to hear"
    );
    assert_eq!(feed.changes(online, &board, &kings), []);
    // The second overtakes the first; a deleted one leaves the board and loses its rank.
    score(&mut board, 2, 200);
    assert_eq!(
        grades(feed.changes(online, &board, &kings)),
        [(1, Some(2)), (2, Some(1))]
    );
    board.remove(CharacterId(2));
    assert_eq!(
        grades(feed.changes(online, &board, &kings)),
        [(1, Some(1)), (2, None)]
    );
    kings.assigned(Nation::Karus, SCHOLAR, CharacterId(3));
    let told = feed.changes(online, &board, &kings);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].titles.king, Some(SCHOLAR));
    feed.forget(CharacterId(1));
    assert_eq!(grades(feed.changes(online, &board, &kings)), [(1, Some(1))]);
}
