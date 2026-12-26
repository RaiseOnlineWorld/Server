//! The checks of `Server_SwitchPremiumType`: each refusal code, their order and the cooldown's edge.

use std::time::{Duration, Instant};

use ro_game::premium::{Premiums, SwitchCheck, check_switch};
use ro_protocol::enums::ESwitchPremiumResultCode as Code;

use super::{BATTLE, CRAFT, FARM, XP, row};

/// The wait between two switches, not the length of the setting's seed.
const COOLDOWN: Duration = Duration::from_secs(7);
/// The wall clock of the checks.
const NOW_S: i64 = 1_000;

/// Farm (active), XP on another server, Battle, Craft (ends at [`NOW_S`]), in this order.
fn owned() -> Premiums {
    Premiums::from_stored(
        &[
            row(FARM, 0, 5_000, true),
            row(XP, 2, 5_000, false),
            row(BATTLE, 1, 5_000, false),
            row(CRAFT, 0, NOW_S, false),
        ],
        0,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    )
}

fn at(now: Instant) -> SwitchCheck {
    SwitchCheck {
        now_s: NOW_S,
        now,
        last_switch_at: None,
        cooldown: COOLDOWN,
        busy: false,
    }
}

#[test]
fn a_switch_names_an_entry_by_its_position() {
    let p = owned();
    let entry = check_switch(&p, 2, at(Instant::now())).unwrap();
    assert_eq!((entry.kind, entry.server), (BATTLE, 1));
}

#[test]
fn each_refusal_has_its_code() {
    let p = owned();
    let now = Instant::now();
    let refused = |index, check| check_switch(&p, index, check).unwrap_err();
    assert_eq!(refused(4, at(now)), Code::InvalidPremiumType);
    assert_eq!(refused(255, at(now)), Code::InvalidPremiumType);
    assert_eq!(refused(1, at(now)), Code::InvalidServer);
    assert_eq!(refused(3, at(now)), Code::PremiumHasExpired);
    assert_eq!(refused(0, at(now)), Code::AlreadySameSelected);
    let busy = SwitchCheck {
        busy: true,
        ..at(now)
    };
    assert_eq!(refused(2, busy), Code::CharacterIsBusy);
    let cooling = SwitchCheck {
        last_switch_at: Some(now),
        ..at(now)
    };
    assert_eq!(refused(2, cooling), Code::CooldownNotCompleted);
    // Nothing owned: every position is outside the list.
    assert_eq!(
        check_switch(&Premiums::default(), 0, at(now)),
        Err(Code::InvalidPremiumType)
    );
}

#[test]
fn the_codes_are_checked_in_their_own_order() {
    let p = owned();
    let now = Instant::now();
    let everything = SwitchCheck {
        busy: true,
        last_switch_at: Some(now),
        ..at(now)
    };
    let refused = |index| check_switch(&p, index, everything).unwrap_err();
    assert_eq!(refused(9), Code::InvalidPremiumType);
    assert_eq!(refused(1), Code::InvalidServer);
    assert_eq!(refused(3), Code::PremiumHasExpired);
    assert_eq!(refused(0), Code::CooldownNotCompleted);
    let no_cooldown = SwitchCheck {
        last_switch_at: None,
        ..everything
    };
    assert_eq!(
        check_switch(&p, 0, no_cooldown),
        Err(Code::AlreadySameSelected)
    );
}

#[test]
fn the_cooldown_ends_exactly_after_its_time() {
    let p = owned();
    let last = Instant::now();
    let after = |elapsed| SwitchCheck {
        last_switch_at: Some(last),
        ..at(last + elapsed)
    };
    assert_eq!(
        check_switch(&p, 2, after(COOLDOWN - Duration::from_millis(1))),
        Err(Code::CooldownNotCompleted)
    );
    assert!(check_switch(&p, 2, after(COOLDOWN)).is_ok());
    let no_wait = SwitchCheck {
        cooldown: Duration::ZERO,
        ..after(Duration::ZERO)
    };
    assert!(check_switch(&p, 2, no_wait).is_ok(), "0 switches it off");
}

#[test]
fn a_premium_ends_for_a_switch_at_its_last_second() {
    let p = owned();
    let mut check = at(Instant::now());
    check.now_s = NOW_S - 1;
    assert_eq!(check_switch(&p, 3, check).unwrap().kind, CRAFT);
    check.now_s = NOW_S;
    assert_eq!(check_switch(&p, 3, check), Err(Code::PremiumHasExpired));
}
