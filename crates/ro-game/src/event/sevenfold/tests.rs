use std::num::NonZeroU16;

use super::*;

const OPEN: Duration = Duration::from_secs(120 * 60);
const LIONS: Option<ClanId> = Some(ClanId(7));
const WOLVES: Option<ClanId> = Some(ClanId(8));

fn at(minute: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + minute * 60).unwrap()
}

fn config() -> SevenfoldConfig {
    let minutes = |minutes| NonZeroU16::new(minutes).unwrap();
    SevenfoldConfig {
        monument_minutes: minutes(30),
        owner_clan_minutes: minutes(5),
        owner_nation_minutes: minutes(5),
        nation_excess_percent: 20,
    }
}

fn lions() -> Owner {
    Owner {
        clan: LIONS,
        nation: Nation::Karus,
    }
}

/// The monument fell to the Lions in minute 10.
fn fallen() -> Sevenfold {
    let mut event = Sevenfold::begin(config(), OPEN, at(0));
    assert!(event.monument_fell(lions(), at(10)));
    event
}

fn state(event: &Sevenfold) -> ESevenFoldState {
    event.status().state
}

#[test]
fn only_the_owner_clan_enters_first() {
    let mut event = Sevenfold::begin(config(), OPEN, at(0));
    assert_eq!(state(&event), ESevenFoldState::WaitingDestroy);
    let closed = Err(EntryRefusal::Closed);
    assert_eq!(event.may_enter(LIONS, Nation::Karus, 0, 0, false), closed);
    assert!(event.monument_fell(lions(), at(10)));
    assert_eq!(event.may_enter(LIONS, Nation::Karus, 0, 0, false), Ok(()));
    let clan_only = Err(EntryRefusal::OwnerClanOnly);
    assert_eq!(
        event.may_enter(WOLVES, Nation::Karus, 0, 0, false),
        clan_only
    );
    assert_eq!(event.may_enter(None, Nation::Karus, 0, 0, false), clan_only);
}

#[test]
fn enemy_nation_enters_from_minute_ten() {
    let mut event = fallen();
    assert!(!event.advance(at(14)));
    assert!(event.advance(at(15)));
    assert_eq!(state(&event), ESevenFoldState::JoinableOnlyOwnerNation);
    assert_eq!(event.may_enter(None, Nation::Karus, 5, 0, false), Ok(()));
    let refused = event.may_enter(WOLVES, Nation::Elmorad, 0, 5, false);
    assert_eq!(refused, Err(EntryRefusal::OwnerNationOnly));
    assert!(event.advance(at(20)));
    assert_eq!(
        event.may_enter(WOLVES, Nation::Elmorad, 0, 5, false),
        Ok(())
    );
}

#[test]
fn the_zone_closes_120_minutes_after_the_fall() {
    let mut event = fallen();
    event.advance(at(129));
    assert_eq!(state(&event), ESevenFoldState::JoinableAllPlayers);
    assert_eq!(event.status().next_change, Some(at(130)));
    assert!(event.advance(at(130)));
    assert_eq!(state(&event), ESevenFoldState::Completed);
    assert!(event.is_over());
    assert_eq!(
        event.may_enter(LIONS, Nation::Karus, 0, 0, false),
        Err(EntryRefusal::Closed)
    );
}

#[test]
fn larger_nation_is_held_at_twenty_percent() {
    let mut event = fallen();
    event.advance(at(20));
    let enters = |own, other| event.may_enter(LIONS, Nation::Karus, own, other, false);
    let larger = Err(EntryRefusal::NationIsLarger);
    assert_eq!(enters(11, 10), Ok(()), "twelve against ten");
    assert_eq!(enters(12, 10), larger);
    // Nobody inside: the first one enters, the second waits for the other nation.
    assert_eq!(enters(0, 0), Ok(()));
    assert_eq!(enters(1, 0), larger);
    assert_eq!(enters(1, 1), Ok(()));
}

#[test]
fn kill_in_two_channels_has_one_owner() {
    let mut event = fallen();
    let wolves = Owner {
        clan: WOLVES,
        nation: Nation::Elmorad,
    };
    assert!(!event.monument_fell(wolves, at(10)));
    assert_eq!(event.status().owner, Some(lions()));
}

#[test]
fn a_monument_that_stands_too_long_cancels_the_event() {
    let mut event = Sevenfold::begin(config(), OPEN, at(0));
    // Its time was over, even if nobody has looked at the clock yet.
    assert!(!event.monument_fell(lions(), at(30)));
    assert!(event.advance(at(30)));
    assert_eq!(state(&event), ESevenFoldState::Cancelled);
    assert!(event.is_over());
}

#[test]
fn state_survives_a_restart() {
    let mut before = fallen();
    before.advance(at(17));
    let mut resumed = Sevenfold::resume(config(), OPEN, lions(), at(10));
    resumed.advance(at(17));
    assert_eq!(resumed, before);
}

#[test]
fn an_owner_without_a_clan_opens_the_zone_for_its_nation() {
    let owner = Owner {
        clan: None,
        nation: Nation::Karus,
    };
    let mut event = Sevenfold::begin(config(), OPEN, at(0));
    assert!(event.monument_fell(owner, at(10)));
    let refused = event.may_enter(None, Nation::Karus, 0, 0, false);
    assert_eq!(refused, Err(EntryRefusal::OwnerClanOnly));
    event.advance(at(15));
    assert_eq!(event.may_enter(None, Nation::Karus, 0, 0, false), Ok(()));
}

#[test]
fn an_operator_stops_it() {
    let mut event = Sevenfold::begin(config(), OPEN, at(0));
    event.stop();
    assert_eq!(state(&event), ESevenFoldState::Cancelled);
    let mut event = fallen();
    event.stop();
    assert_eq!(state(&event), ESevenFoldState::Completed);
}

#[test]
fn a_punished_player_stays_outside() {
    let event = fallen();
    let refused = Err(EntryRefusal::Punished);
    assert_eq!(event.may_enter(LIONS, Nation::Karus, 0, 0, true), refused);
    assert_eq!(event.may_enter(LIONS, Nation::Karus, 0, 0, false), Ok(()));
}

/// RE 9ec40555f: the gate window shows the holder's clan, its nation's name with a colour tag and the three doors as
/// texts; without a holder the names and the tag are empty, the doors are always shown.
#[test]
fn the_gate_window_shows_the_holder_and_the_doors() {
    let held = SevenfoldView {
        status: fallen().status(),
        owner_clan_name: "Lions".to_owned(),
        level_path: None,
    };
    let info = gate_info(Some(&held), &config(), Some(120));
    assert_eq!(
        info,
        GateInfo {
            clan_name: "Lions".to_owned(),
            faction_name: "Lunaskar".to_owned(),
            faction_color_tag: "<Red>".to_owned(),
            intervals: [
                "0-5 min".to_owned(),
                "5-10 min".to_owned(),
                "10-120 min".to_owned()
            ],
        }
    );
    let waiting = SevenfoldView {
        status: Sevenfold::begin(config(), OPEN, at(0)).status(),
        owner_clan_name: String::new(),
        level_path: None,
    };
    for view in [Some(&waiting), None] {
        let info = gate_info(view, &config(), Some(120));
        assert_eq!(
            (info.clan_name, info.faction_name, info.faction_color_tag),
            (String::new(), String::new(), String::new())
        );
        assert_eq!(info.intervals[2], "10-120 min");
    }
    // A short occurrence cuts the doors; one without an end leaves the last open.
    assert_eq!(
        gate_info(None, &config(), Some(7)).intervals,
        ["0-5 min", "5-7 min", "7-7 min"].map(str::to_owned)
    );
    assert_eq!(gate_info(None, &config(), None).intervals[2], "10 min-");
}
