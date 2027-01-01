//! The party board (Phase 6 Task 8, `ro_game::social::finder`): the rules on the pure board, then the task
//! with the test standing where World's route is.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_game::party::{
    PartyCause, PartyEnd, PartyId, PartyMember, PartyUpdate, PartyView, PartyVitals,
};
use ro_game::social::finder::{
    Board, Draft, Filter, FinderRefusal, FinderRules, SeekState, Word, spawn,
};
use ro_game::social::roster::{Card, LINGER, Place, Sighting};
use ro_game::social::{Asker, Route, SocialInput};
use ro_game::world::AdmissionId;
use ro_protocol::enums::EFindPartyType;
use ro_util::{CharacterId, ManualClock, ZoneId};
use tokio::sync::mpsc;

const DORION: i32 = 7000;
const HADDAR: i32 = 7100;
const LEADER: CharacterId = CharacterId(1);
const MEMBER: CharacterId = CharacterId(2);
const SEEKER: CharacterId = CharacterId(3);
const OTHER: CharacterId = CharacterId(4);
const KARUS: u8 = 1;
const ELMORAD: u8 = 2;
const WARRIOR: u8 = 101;
const MAGE: u8 = 110;

fn card(character: CharacterId, class: u8, level: i32) -> Card {
    Card {
        character,
        name: format!("Player{}", character.0),
        nation: KARUS,
        class,
        level,
        awake_level: 0,
        clan_name: String::new(),
    }
}

fn place(zone: i32) -> Place {
    Place {
        zone: ZoneId(zone),
        wire_zone: ZoneId(zone + 1),
    }
}

fn member(character: CharacterId) -> PartyMember {
    PartyMember {
        character,
        player_id: i32::try_from(character.0).unwrap(),
        name: format!("Player{}", character.0),
        class: WARRIOR,
        level: 60,
        awake_level: 0,
        channel: None,
        vitals: PartyVitals::default(),
    }
}

fn view(leader: CharacterId, members: &[CharacterId]) -> PartyView {
    PartyView {
        id: PartyId(9),
        leader,
        members: members.iter().copied().map(member).collect(),
        version: 1,
    }
}

fn changed(
    leader: CharacterId,
    members: &[CharacterId],
    cause: PartyCause,
    who: CharacterId,
) -> PartyUpdate {
    PartyUpdate::Changed {
        view: view(leader, members),
        cause,
        who,
    }
}

fn draft(title: &str) -> Draft {
    Draft {
        title: title.to_owned(),
        ..Draft::default()
    }
}

/// A board with four players of level 60 in one zone, and a party of the first two.
fn board(now: Instant) -> Board {
    let zones = [(DORION, "Dorion"), (HADDAR, "Haddar")];
    let zones = zones.map(|(zone, name)| (ZoneId(zone), name.to_owned()));
    let mut board = Board::new(FinderRules::default(), HashMap::from(zones));
    for character in [LEADER, MEMBER, SEEKER, OTHER] {
        board.sight(Sighting::Online(character, place(DORION)), now);
        board.take_card(card(character, WARRIOR, 60));
    }
    board.party(&changed(
        LEADER,
        &[LEADER, MEMBER],
        PartyCause::Joined,
        MEMBER,
    ));
    board
}

/// Who is on the page `by` gets.
fn shown(board: &Board, by: CharacterId, filter: &Filter) -> Vec<i64> {
    let page = board.search(by, filter).unwrap();
    page.entries.iter().map(|e| e.card.character.0).collect()
}

fn all(board: &Board, by: CharacterId) -> Vec<i64> {
    shown(board, by, &Filter::default())
}

#[test]
fn an_entry_shows_what_the_server_knows() {
    let now = Instant::now();
    let mut board = board(now);
    let wanted = Draft {
        title: "  [Leader] Farm\n in Dorion ".to_owned(),
        purpose: 5,
        class: 4,
        min_level: 50,
        max_level: 70,
    };
    board.publish(LEADER, wanted).unwrap();
    board.publish(SEEKER, draft("[Member] any")).unwrap();
    // The own entry first, then the newest.
    assert_eq!(all(&board, SEEKER), [3, 1]);
    assert_eq!(all(&board, OTHER), [3, 1]);
    let page = board.search(OTHER, &Filter::default()).unwrap();
    assert_eq!(page.pages, 1);
    let of_leader = &page.entries[1];
    assert_eq!(of_leader.title, "[Leader] Farm in Dorion");
    assert_eq!(of_leader.purpose, EFindPartyType::PartyTypeFarm);
    assert_eq!((of_leader.class, of_leader.is_leader), (4, true));
    assert_eq!((of_leader.min_level, of_leader.max_level), (50, 70));
    assert_eq!((of_leader.members, of_leader.places), (2, 8));
    assert_eq!(of_leader.zone, ZoneId(DORION + 1));
    assert_eq!(of_leader.zone_name, "Dorion");
    let of_seeker = &page.entries[0];
    assert_eq!((of_seeker.members, of_seeker.is_leader), (1, false));
    assert_eq!(
        [LEADER, SEEKER, OTHER].map(|who| board.state(who)),
        [SeekState::ForMembers, SeekState::ForParty, SeekState::None]
    );
    // Each entry carries the state of its player, which the window reads as `seek_open` of every entry.
    assert_eq!(
        [of_leader.state(), of_seeker.state()],
        [board.state(LEADER), board.state(SEEKER)]
    );
}

#[test]
fn who_may_not_enter_is_refused_and_keeps_the_old_entry() {
    let now = Instant::now();
    let mut board = board(now);
    assert_eq!(
        board.publish(MEMBER, draft("x")),
        Err(FinderRefusal::InParty)
    );
    let nobody = CharacterId(99);
    assert_eq!(
        board.publish(nobody, draft("x")),
        Err(FinderRefusal::NotPlaying)
    );
    board.publish(SEEKER, draft("first")).unwrap();
    let bad = [
        (draft(" \t"), FinderRefusal::BadTitle),
        (draft(&"x".repeat(61)), FinderRefusal::BadTitle),
        (
            Draft {
                purpose: 6,
                ..draft("x")
            },
            FinderRefusal::Invalid,
        ),
        (
            Draft {
                purpose: -1,
                ..draft("x")
            },
            FinderRefusal::Invalid,
        ),
        (
            Draft {
                class: 5,
                ..draft("x")
            },
            FinderRefusal::Invalid,
        ),
    ];
    for (draft, reason) in bad {
        assert_eq!(
            board.publish(SEEKER, draft.clone()),
            Err(reason),
            "{draft:?}"
        );
    }
    let page = board.search(SEEKER, &Filter::default()).unwrap();
    assert_eq!(page.entries[0].title, "first");
    board.publish(SEEKER, draft(&"x".repeat(60))).unwrap();
    assert_eq!(all(&board, OTHER), [3], "one entry per player");
}

#[test]
fn filter_by_level_class_zone() {
    let now = Instant::now();
    let mut board = board(now);
    board.take_card(card(SEEKER, WARRIOR, 40));
    board.sight(Sighting::Online(SEEKER, place(HADDAR)), now);
    board.publish(LEADER, draft("dragon tonight")).unwrap();
    board.publish(SEEKER, draft("quest")).unwrap();
    let by = |filter: Filter| shown(&board, OTHER, &filter);
    let zone = |zone: &str| Filter {
        zone: zone.to_owned(),
        ..Filter::default()
    };
    assert_eq!(by(zone("All")), [3, 1]);
    assert_eq!(by(zone("haddar")), [3]);
    assert_eq!(by(zone("Nowhere")), [0_i64; 0]);
    let levels = |min_level, max_level| Filter {
        min_level,
        max_level,
        ..Filter::default()
    };
    assert_eq!(by(levels(37, 55)), [3]);
    assert_eq!(by(levels(60, 60)), [1]);
    assert_eq!(by(levels(41, 0)), [1], "80+ has no upper end");
    let text = |text: &str| Filter {
        text: text.to_owned(),
        ..Filter::default()
    };
    assert_eq!(by(text("DRAGON")), [1]);
    assert_eq!(by(text("player3")), [3]);
}

#[test]
fn forged_filter_values_are_clamped() {
    let now = Instant::now();
    let mut board = board(now);
    board
        .publish(
            SEEKER,
            Draft {
                min_level: i64::MIN,
                max_level: i64::MAX,
                ..draft("x")
            },
        )
        .unwrap();
    let page = board.search(OTHER, &Filter::default()).unwrap();
    let entry = &page.entries[0];
    assert_eq!((entry.min_level, entry.max_level), (0, 255));
    for page in [i64::MIN, -1, 0, 2, i64::MAX] {
        let filter = Filter {
            page,
            min_level: 70,
            max_level: 50,
            ..Filter::default()
        };
        assert_eq!(shown(&board, OTHER, &filter), [3], "page {page}");
    }
}

#[test]
fn a_page_holds_ten_entries_and_the_own_one() {
    let now = Instant::now();
    let mut board = board(now);
    for number in 100..121 {
        let character = CharacterId(number);
        board.sight(Sighting::Online(character, place(DORION)), now);
        board.take_card(card(character, WARRIOR, 60));
        board.publish(character, draft("x")).unwrap();
    }
    board.publish(SEEKER, draft("mine")).unwrap();
    let page = |page| {
        let filter = Filter {
            page,
            ..Filter::default()
        };
        shown(&board, SEEKER, &filter)
    };
    let newest: Vec<i64> = [3].into_iter().chain((111..121).rev()).collect();
    assert_eq!(page(1), newest);
    assert_eq!(page(3), [3, 100]);
    let pages = board.search(SEEKER, &Filter::default()).unwrap().pages;
    assert_eq!(pages, 3);
}

#[test]
fn the_other_nation_sees_nothing_and_asks_nobody() {
    let now = Instant::now();
    let mut board = board(now);
    board.take_card(Card {
        nation: ELMORAD,
        ..card(OTHER, WARRIOR, 60)
    });
    board.publish(LEADER, draft("x")).unwrap();
    assert!(all(&board, OTHER).is_empty());
    assert_eq!(
        board.ask_leader(OTHER, LEADER, now),
        Err(FinderRefusal::NoEntry)
    );
}

/// Every way an entry stops being true.
#[test]
fn an_entry_ends_with_what_it_promised() {
    let now = Instant::now();
    let eight: Vec<CharacterId> = [LEADER, MEMBER]
        .into_iter()
        .chain((10..16).map(CharacterId))
        .collect();
    let ends = [
        (
            "the lead went on",
            changed(MEMBER, &[LEADER, MEMBER], PartyCause::Promoted, MEMBER),
        ),
        (
            "the leader left",
            changed(MEMBER, &[MEMBER, OTHER], PartyCause::Left, LEADER),
        ),
        (
            "the party is full",
            changed(LEADER, &eight, PartyCause::Joined, eight[7]),
        ),
        (
            "the party ended",
            PartyUpdate::Ended {
                id: PartyId(9),
                members: vec![LEADER, MEMBER],
                end: PartyEnd::Disbanded,
            },
        ),
    ];
    for (why, update) in ends {
        let mut board = board(now);
        board.publish(LEADER, draft("x")).unwrap();
        board.take_words();
        board.party(&update);
        assert_eq!(board.state(LEADER), SeekState::None, "{why}");
        assert_eq!(
            board.ask_leader(SEEKER, LEADER, now),
            Err(FinderRefusal::NoEntry),
            "{why}"
        );
        let told = [(LEADER, Word::State(SeekState::None))];
        assert_eq!(board.take_words(), told, "{why}");
    }

    let mut board = board(now);
    board.publish(LEADER, draft("x")).unwrap();
    board.publish(SEEKER, draft("x")).unwrap();
    let three = [LEADER, MEMBER, SEEKER];
    board.party(&changed(LEADER, &three, PartyCause::Joined, SEEKER));
    assert_eq!(all(&board, OTHER), [1], "who looked for a party has one");
    // A full board of changes was lost: the whole list says that the party is gone.
    board.all_parties(&[]);
    assert!(all(&board, OTHER).is_empty());
}

#[test]
fn an_entry_outlives_a_zone_change_but_not_a_logout() {
    let now = Instant::now();
    let mut board = board(now);
    board.publish(SEEKER, draft("x")).unwrap();
    board.take_words();
    board.sight(Sighting::Offline(SEEKER), now);
    assert!(all(&board, OTHER).is_empty(), "nobody can answer it now");
    board.sight(Sighting::Online(SEEKER, place(HADDAR)), now);
    board.take_card(card(SEEKER, WARRIOR, 60));
    let page = board.search(OTHER, &Filter::default()).unwrap();
    assert_eq!(page.entries[0].zone_name, "Haddar");
    // The new instance is told the state.
    let told = [(SEEKER, Word::State(SeekState::ForParty))];
    assert_eq!(board.take_words(), told);

    board.sight(Sighting::Offline(SEEKER), now);
    board.sweep(now + LINGER);
    assert_eq!(board.state(SEEKER), SeekState::None);
}

#[test]
fn a_request_never_joins_by_itself() {
    let now = Instant::now();
    let mut board = board(now);
    board.publish(LEADER, draft("x")).unwrap();
    board.take_words();
    board.ask_leader(SEEKER, LEADER, now).unwrap();
    let asks = Word::Asks(Box::new(card(SEEKER, WARRIOR, 60)));
    assert_eq!(board.take_words(), [(LEADER, asks)], "a question, no more");
    let page = board.search(OTHER, &Filter::default()).unwrap();
    assert_eq!(page.entries[0].members, 2);
    // One question until it is answered or 30 seconds are over.
    let later = now + Duration::from_secs(30);
    let nearly = later - Duration::from_millis(1);
    assert_eq!(
        board.ask_leader(SEEKER, LEADER, nearly),
        Err(FinderRefusal::StillWaiting)
    );
    assert!(board.take_words().is_empty());
    board.ask_leader(SEEKER, LEADER, later).unwrap();
}

/// Level, class and zone are compared when the player asks, not when it read the page.
#[test]
fn the_conditions_hold_when_the_player_asks() {
    let now = Instant::now();
    let mut board = board(now);
    let wanted = Draft {
        class: 1,
        min_level: 50,
        max_level: 70,
        ..draft("warrior 50 to 70")
    };
    board.publish(LEADER, wanted).unwrap();
    assert_eq!(all(&board, SEEKER), [1]);
    let refusals = [
        (card(SEEKER, WARRIOR, 71), FinderRefusal::WrongLevel),
        (card(SEEKER, WARRIOR, 49), FinderRefusal::WrongLevel),
        (card(SEEKER, MAGE, 60), FinderRefusal::WrongClass),
    ];
    for (now_is, reason) in refusals {
        board.take_card(now_is.clone());
        let asked = board.ask_leader(SEEKER, LEADER, now);
        assert_eq!(asked, Err(reason), "{now_is:?}");
    }
    // 105 is a warrior too.
    board.take_card(card(SEEKER, 105, 70));
    board.sight(Sighting::Online(SEEKER, place(HADDAR)), now);
    assert_eq!(
        board.ask_leader(SEEKER, LEADER, now),
        Err(FinderRefusal::OtherZone)
    );
    board.sight(Sighting::Online(SEEKER, place(DORION)), now);
    assert_eq!(
        board.ask_leader(MEMBER, LEADER, now),
        Err(FinderRefusal::InParty)
    );
    board.ask_leader(SEEKER, LEADER, now).unwrap();
}

/// An entry of a player without a party is no leader's: it is invited, not asked.
#[test]
fn only_a_leader_is_asked() {
    let now = Instant::now();
    let mut board = board(now);
    board.publish(SEEKER, draft("x")).unwrap();
    for target in [SEEKER, OTHER, CharacterId(-1)] {
        assert_eq!(
            board.ask_leader(OTHER, target, now),
            Err(FinderRefusal::NoEntry)
        );
    }
}

#[test]
fn a_leader_is_not_buried_in_questions() {
    let now = Instant::now();
    let mut board = board(now);
    board.publish(LEADER, draft("x")).unwrap();
    for number in 100..106 {
        let character = CharacterId(number);
        board.sight(Sighting::Online(character, place(DORION)), now);
        board.take_card(card(character, WARRIOR, 60));
        let asked = board.ask_leader(character, LEADER, now);
        let expected = if number < 105 {
            Ok(())
        } else {
            Err(FinderRefusal::TooMany)
        };
        assert_eq!(asked, expected, "{number}");
    }
}

// ---------------------------------------------------------------- the task

/// The way to the instances, which ends in the test.
#[derive(Debug)]
struct Wire(mpsc::UnboundedSender<(CharacterId, Option<AdmissionId>, SocialInput)>);

impl Route for Wire {
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput) {
        let _ = self.0.send((to, admission, input));
    }
}

#[tokio::test(start_paused = true)]
async fn a_lost_state_is_told_again_until_it_arrives() {
    let (tx, mut wire) = mpsc::unbounded_channel();
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let (finder, _task) = spawn(
        Board::new(FinderRules::default(), HashMap::new()),
        Arc::new(Wire(tx)),
        clock,
        NonZeroUsize::new(16).unwrap(),
    );
    finder
        .sighting(Sighting::Online(SEEKER, place(DORION)))
        .await;
    assert!(finder.card(card(SEEKER, WARRIOR, 60)));
    finder.publish(SEEKER, draft("x")).await.unwrap();
    for _ in 0..2 {
        // Dropped on the way, as by a full queue.
        let (to, _, input) = wire.recv().await.unwrap();
        assert_eq!(to, SEEKER);
        assert!(matches!(
            &input,
            SocialInput::Finder(Word::State(SeekState::ForParty), Some(_))
        ));
        drop(input);
    }
    let (_, _, input) = wire.recv().await.unwrap();
    // It arrived where the player is not any more: the next instance asks.
    input.absent();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(wire.try_recv().is_err(), "nothing more to say");

    // A refusal goes to the admission that asked.
    let by = Asker {
        character: SEEKER,
        admission: AdmissionId::new(7),
    };
    assert!(finder.ask_leader(by, OTHER));
    let (to, admission, input) = wire.recv().await.unwrap();
    assert_eq!((to, admission), (SEEKER, Some(by.admission)));
    assert!(matches!(
        input,
        SocialInput::Finder(Word::Refused(FinderRefusal::NoEntry), None)
    ));
    assert_eq!(finder.withdraw(SEEKER).await, Ok(true));
    assert_eq!(finder.withdraw(SEEKER).await, Ok(false));
}
