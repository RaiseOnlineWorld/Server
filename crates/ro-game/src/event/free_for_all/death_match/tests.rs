#![allow(clippy::unwrap_used)]
use super::*;

const ALI: CharacterId = CharacterId(1);
const BORA: CharacterId = CharacterId(2);
const CEM: CharacterId = CharacterId(3);
const DENIZ: CharacterId = CharacterId(4);
const WARRIOR: CharacterClass = CharacterClass::Warrior;
const ROGUE: CharacterClass = CharacterClass::Rogue;

fn rules() -> MatchRules {
    MatchRules {
        preparation: Duration::from_secs(60),
        duration: Duration::from_secs(900),
        winning_points: Some(1000),
        points_per_kill: 1,
        expelled_after_leaves: NonZeroU8::new(3),
        class: None,
    }
}

/// A match of `rules` with everybody inside and with a character, and the moment its fight begins.
fn fight(rules: MatchRules) -> (Match, Instant) {
    let start = Instant::now();
    let mut game = Match::new(rules, start);
    for character in [ALI, BORA, CEM, DENIZ] {
        game.enter(character, start).unwrap();
        game.chose(character, WARRIOR);
    }
    (game, start + rules.preparation)
}

fn after(at: Instant, seconds: u64) -> Instant {
    at + Duration::from_secs(seconds)
}

fn places(game: &Match) -> Vec<CharacterId> {
    game.board().iter().map(|line| line.character).collect()
}

#[test]
fn the_clock_has_a_preparation_and_an_end() {
    let start = Instant::now();
    let game = Match::new(rules(), start);
    for (seconds, phase) in [
        (0, MatchPhase::Preparation),
        (59, MatchPhase::Preparation),
        (60, MatchPhase::Fight),
        (959, MatchPhase::Fight),
        (960, MatchPhase::Over),
    ] {
        assert_eq!(game.phase(after(start, seconds)), phase, "{seconds} s");
    }
}

#[test]
fn placement_order_is_total() {
    let (mut game, now) = fight(rules());
    // Nobody fought: the lower id is first.
    assert_eq!(places(&game), [ALI, BORA, CEM, DENIZ]);
    // Cem and Deniz: two kills and one death each; Cem's last kill is the earlier one.
    game.died(ALI, Some(DENIZ), after(now, 1));
    game.died(BORA, Some(CEM), after(now, 2));
    game.died(DENIZ, Some(CEM), after(now, 3));
    game.died(CEM, Some(DENIZ), after(now, 4));
    assert_eq!(places(&game), [CEM, DENIZ, ALI, BORA]);
    // A second death puts Ali behind Bora, though its id is lower.
    game.died(ALI, None, after(now, 5));
    assert_eq!(places(&game), [CEM, DENIZ, BORA, ALI]);
    // Fewer deaths win between equal kills, whenever they were made.
    game.died(CEM, None, after(now, 6));
    assert_eq!(places(&game), [DENIZ, CEM, BORA, ALI]);
    let first = game.board()[0];
    assert_eq!(
        first,
        BoardLine {
            place: 1,
            character: DENIZ,
            points: 2,
            kills: 2,
            deaths: 1,
        }
    );
    assert_eq!(
        game.board().iter().map(|l| l.place).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
}

#[test]
fn only_the_fight_counts() {
    let (mut game, now) = fight(rules());
    let before = now - Duration::from_secs(1);
    assert!(!game.may_attack(ALI, BORA, before));
    game.died(BORA, Some(ALI), before);
    assert!(game.may_attack(ALI, BORA, now));
    assert!(!game.may_attack(ALI, ALI, now));
    assert!(!game.may_attack(ALI, CharacterId(99), now));
    game.died(BORA, Some(ALI), now);
    // By its own hand: a death and no kill.
    game.died(CEM, Some(CEM), now);
    game.died(DENIZ, Some(ALI), after(now, 900));
    let scores: Vec<(u32, u32)> = game.board().iter().map(|l| (l.kills, l.deaths)).collect();
    assert_eq!(places(&game), [ALI, DENIZ, BORA, CEM]);
    assert_eq!(scores, [(1, 0), (0, 0), (0, 1), (0, 1)]);
}

#[test]
fn the_points_end_the_match() {
    let (mut game, now) = fight(MatchRules {
        winning_points: Some(20),
        points_per_kill: 10,
        ..rules()
    });
    assert!(!game.died(BORA, Some(ALI), now));
    assert_eq!(game.phase(now), MatchPhase::Fight);
    assert!(game.died(CEM, Some(ALI), after(now, 1)));
    assert_eq!(game.phase(after(now, 1)), MatchPhase::Over);
    // The score stands.
    assert!(!game.died(ALI, Some(BORA), after(now, 1)));
    assert_eq!((game.board()[0].points, game.board()[0].deaths), (20, 0));
}

#[test]
fn a_leaver_has_no_place_and_keeps_its_score() {
    let (mut game, now) = fight(rules());
    game.died(BORA, Some(ALI), now);
    game.leave(ALI, true);
    assert_eq!(places(&game), [CEM, DENIZ, BORA]);
    assert!(!game.may_attack(BORA, ALI, now));
    game.enter(ALI, after(now, 5)).unwrap();
    assert_eq!(places(&game)[0], ALI);
    // It comes back as itself: nobody fights it, and it fights nobody, before it chose again.
    assert!(!game.may_attack(BORA, ALI, after(now, 5)));
    // A new stay chooses freely, the class of before too.
    assert_eq!(game.may_choose(ALI, WARRIOR, false, after(now, 5)), Ok(()));
    game.chose(ALI, WARRIOR);
    assert!(game.may_attack(BORA, ALI, after(now, 5)));
}

#[test]
fn who_leaves_three_times_stays_out() {
    let (mut game, now) = fight(rules());
    for _ in 0..2 {
        game.leave(ALI, true);
        // Told twice, counted once.
        game.leave(ALI, true);
        assert_eq!(game.enter(ALI, now), Ok(()));
    }
    // Sent out by the room: no leave.
    game.leave(ALI, false);
    assert_eq!(game.enter(ALI, now), Ok(()));
    game.leave(ALI, true);
    assert_eq!(game.enter(ALI, now), Err(EntryRefusal::Expelled));
    assert_eq!(game.enter(BORA, after(now, 900)), Err(EntryRefusal::Over));
}

#[test]
fn a_living_fighter_keeps_its_character() {
    let (game, now) = fight(rules());
    let before = now - Duration::from_secs(1);
    assert_eq!(game.may_choose(ALI, WARRIOR, false, before), Ok(()));
    assert_eq!(
        game.may_choose(ALI, ROGUE, false, now),
        Err(ChoiceRefusal::Fighting)
    );
    assert_eq!(game.may_choose(ALI, ROGUE, true, now), Ok(()));
    assert_eq!(
        game.may_choose(ALI, ROGUE, true, after(now, 900)),
        Err(ChoiceRefusal::Over)
    );
    assert_eq!(
        game.may_choose(CharacterId(99), ROGUE, true, now),
        Err(ChoiceRefusal::NotInside)
    );
}

/// PN 11.0.0: a room of one class takes only characters of it, before the fight and after every death; another
/// job of the same family is the player's own choice. The old rule of PN 10.0.0 (another class after a death) is no
/// longer held: a room without a class takes any class after a death, the one died with too.
#[test]
fn every_character_of_a_room_is_of_its_class() {
    let (mut game, now) = fight(MatchRules {
        class: Some(WARRIOR),
        ..rules()
    });
    assert_eq!(game.class(), Some(WARRIOR));
    let before = now - Duration::from_secs(1);
    assert_eq!(game.may_choose(ALI, WARRIOR, false, before), Ok(()));
    assert_eq!(
        game.may_choose(ALI, ROGUE, false, before),
        Err(ChoiceRefusal::OtherClass(WARRIOR))
    );
    game.died(ALI, Some(BORA), now);
    assert_eq!(
        game.may_choose(ALI, WARRIOR, true, now),
        Ok(()),
        "the same class again"
    );
    assert_eq!(
        game.may_choose(ALI, ROGUE, true, now),
        Err(ChoiceRefusal::OtherClass(WARRIOR))
    );

    let (mut free, now) = fight(rules());
    assert_eq!(free.class(), None);
    free.died(ALI, Some(BORA), now);
    assert_eq!(
        free.may_choose(ALI, WARRIOR, true, now),
        Ok(()),
        "PN 10.0.0 is older"
    );
    assert_eq!(free.may_choose(ALI, ROGUE, true, now), Ok(()));
}

#[test]
fn board_is_throttled() {
    let (mut game, now) = fight(rules());
    let ms = |ms| now + Duration::from_millis(ms);
    assert!(game.board_due(ms(0)).is_some(), "the entries");
    assert!(game.board_due(ms(5000)).is_none(), "nothing changed");
    game.died(BORA, Some(ALI), ms(5000));
    assert!(game.board_due(ms(5000)).is_some());
    game.died(CEM, Some(ALI), ms(5100));
    assert!(game.board_due(ms(5999)).is_none(), "within the second");
    let board = game.board_due(ms(6000)).unwrap();
    assert_eq!(board[0].kills, 2);
    // The end goes out at once, and once.
    game.died(DENIZ, Some(ALI), ms(899_900));
    assert!(game.board_due(ms(899_900)).is_some());
    let last = game.board_due(ms(900_000)).unwrap();
    assert_eq!(last[0].kills, 3);
    assert!(game.board_due(ms(901_000)).is_none());
}

/// K252 (3): the same victim counts every time; the pair is only named.
#[test]
fn many_kills_of_one_victim_count_and_are_named() {
    let (mut game, now) = fight(rules());
    for second in 0..9 {
        game.died(BORA, Some(ALI), after(now, second));
        game.died(BORA, Some(CEM), after(now, second));
        game.died(DENIZ, Some(CEM), after(now, second));
        game.died(ALI, Some(CEM), after(now, second));
    }
    assert_eq!(game.suspicious_pairs(), [], "nine are not enough");
    game.died(BORA, Some(ALI), after(now, 10));
    game.died(BORA, Some(CEM), after(now, 10));
    // Ten of 28 kills are not half of them.
    assert_eq!(game.suspicious_pairs(), [(ALI, BORA, 10)]);
    let kills = |who| {
        let board = game.board();
        board
            .iter()
            .find(|line| line.character == who)
            .unwrap()
            .kills
    };
    assert_eq!((kills(ALI), kills(CEM)), (10, 28));
}

/// A player that plays no prepared character yet (who enters Death Valley's mode lies dead until it chose one, F
/// 20151) dies without a count: no death for it, no kill for anybody.
#[test]
fn a_death_before_the_choice_counts_nothing() {
    let (mut game, now) = fight(rules());
    let eren = CharacterId(5);
    game.enter(eren, now).unwrap();
    assert!(!game.died(eren, Some(ALI), now));
    let line = |game: &Match, who| {
        game.board()
            .into_iter()
            .find(|l| l.character == who)
            .unwrap()
    };
    assert_eq!((line(&game, eren).deaths, line(&game, ALI).kills), (0, 0));
    game.chose(eren, WARRIOR);
    game.died(eren, Some(ALI), now);
    assert_eq!(
        (line(&game, eren).deaths, line(&game, ALI).kills),
        (1, 1),
        "vacuum guard: it counts now"
    );
}
