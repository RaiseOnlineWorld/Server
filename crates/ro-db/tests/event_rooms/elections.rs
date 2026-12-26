//! The elections of the kings in the database (Phase 7 Task 36): one candidate per clan, one vote per account, and an
//! end that crowns once.

use ro_db::{KingElectionRepo, KingTitleRepo, StoredCandidate, StoredElectionTimes, StoredVote};
use ro_util::AccountId;

use crate::rewards::character_row;
use crate::{KARUS, at, world};

const HOUR: i64 = 3_600;

fn times(start: i64) -> StoredElectionTimes {
    StoredElectionTimes {
        nomination_starts_at: at(start),
        voting_starts_at: at(start + HOUR),
        counting_starts_at: at(start + 2 * HOUR),
        reign_starts_at: at(start + 3 * HOUR),
        reign_ends_at: at(start + 24 * HOUR),
    }
}

#[tokio::test]
async fn an_election_takes_one_candidate_a_clan_and_one_vote_an_account_and_ends_once() {
    let w = world().await;
    let repo = KingElectionRepo::new(w.db.pool().clone());
    let hero = w.character("Hero", 0).await;
    let rival = w.character("Rival", 0).await;
    let id = repo.start(KARUS, &times(0)).await.unwrap().unwrap();
    assert_eq!(repo.start(KARUS, &times(5)).await.unwrap(), None);
    let candidate = |character, clan, second| StoredCandidate {
        character,
        clan,
        nominated_by: hero,
        at: at(second),
        note: None,
    };
    assert!(repo.nominate(id, &candidate(hero, 12, 10)).await.unwrap());
    // The clan again, the character again, and after the nominations.
    for (character, clan, second) in [(rival, 12, 11), (hero, 13, 11), (rival, 13, HOUR)] {
        let late = candidate(character, clan, second);
        assert!(!repo.nominate(id, &late).await.unwrap(), "{late:?}");
    }
    let vote = |voter, account, second| StoredVote {
        account,
        voter,
        candidate: hero,
        at: at(second),
    };
    let account: AccountId = character_row(&w, rival).await.account;
    let own: AccountId = character_row(&w, hero).await.account;
    assert!(repo.vote(id, &vote(rival, account, HOUR)).await.unwrap());
    assert!(!repo.vote(id, &vote(rival, account, HOUR)).await.unwrap());
    assert!(
        !repo.vote(id, &vote(hero, own, 2 * HOUR)).await.unwrap(),
        "too late"
    );
    let open = repo.open().await.unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].id, open[0].times), (id, times(0)));
    assert_eq!(open[0].candidates, [candidate(hero, 12, 10)]);
    assert_eq!(open[0].votes, [(account, hero)]);

    let next = times(100 * HOUR);
    let end = at(3 * HOUR);
    assert!(repo.close(id, Some(hero), Some(&next), end).await.unwrap());
    assert!(!repo.close(id, Some(rival), Some(&next), end).await.unwrap());
    assert!(
        !repo.vote(id, &vote(hero, own, HOUR)).await.unwrap(),
        "closed"
    );
    let holders = KingTitleRepo::new(w.db.pool().clone())
        .holders()
        .await
        .unwrap();
    assert_eq!(holders.len(), 1);
    assert_eq!((holders[0].title, holders[0].character), (1, hero));
    let open = repo.open().await.unwrap();
    assert_eq!((open.len(), open[0].times), (1, next));
    let past = repo.past(10).await.unwrap();
    // The world names its characters "Rooms<name>Hero".
    assert_eq!((past.len(), past[0].name.as_str()), (1, "RoomsHeroHero"));
    assert_eq!(
        repo.living_character("roomsHEROhero").await.unwrap(),
        Some(hero)
    );
}

/// K258 (1): the note of a candidate is kept with its row, changed until the count, and no longer than 255 characters.
#[tokio::test]
async fn a_candidates_note_is_kept_changed_until_the_count_and_limited() {
    let w = world().await;
    let repo = KingElectionRepo::new(w.db.pool().clone());
    let hero = w.character("Hero", 0).await;
    let rival = w.character("Rival", 0).await;
    let id = repo.start(KARUS, &times(0)).await.unwrap().unwrap();
    let named = StoredCandidate {
        character: hero,
        clan: 12,
        nominated_by: hero,
        at: at(10),
        note: Some("For the nation".to_owned()),
    };
    assert!(repo.nominate(id, &named).await.unwrap());
    assert_eq!(
        repo.open().await.unwrap()[0].candidates,
        std::slice::from_ref(&named)
    );

    let note = |text: &str| Some(text.to_owned());
    assert!(
        repo.set_note(id, hero, note("Vote for me").as_deref(), at(HOUR))
            .await
            .unwrap()
    );
    let candidates = &repo.open().await.unwrap()[0].candidates;
    assert_eq!(candidates[0].note.as_deref(), Some("Vote for me"));
    assert!(
        !repo
            .set_note(id, rival, note("x").as_deref(), at(HOUR))
            .await
            .unwrap(),
        "no candidate"
    );
    assert!(
        !repo.set_note(id, hero, None, at(2 * HOUR)).await.unwrap(),
        "the count has begun"
    );
    assert!(repo.set_note(id, hero, None, at(HOUR)).await.unwrap());
    assert_eq!(repo.open().await.unwrap()[0].candidates[0].note, None);

    // The check of the table refuses a longer one; characters count, not bytes.
    let longest = "ş".repeat(255);
    assert!(
        repo.set_note(id, hero, Some(&longest), at(HOUR))
            .await
            .unwrap()
    );
    let longer = "ş".repeat(256);
    assert!(
        repo.set_note(id, hero, Some(&longer), at(HOUR))
            .await
            .is_err()
    );
    let empty = repo.set_note(id, hero, Some(""), at(HOUR)).await;
    assert!(empty.is_err(), "an empty note is NULL, never ''");
}
