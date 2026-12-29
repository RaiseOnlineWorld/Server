//! Aggression (Rise: the Idle configuration's within-distance trigger) and the one hostility test.

use super::*;
use ro_content::{AgreeTringerInfo, AgreeTurn, AiAgreeModeAtack};
use ro_game::ai::{UnitFacts, is_target};
use ro_game::player::Authority;
use ro_game::unit::Life;
use ro_protocol::enums::EGmModeType;

#[test]
fn aggressive_monster_takes_a_player_inside_its_idle_trigger_distance() {
    let (mut w, npc, home) = one(beast());
    // Just outside the 500 cm trigger: never taken.
    let p = w.add_player(1, east(home, 600.0));
    w.run(secs(2));
    assert!(
        matches!(w.npc(npc).ai, AiState::Idle { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    // Inside it: taken within one think interval and the tick that applies it.
    w.move_player(p, east(home, 400.0));
    let taken = w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p));
    assert!(taken, "{:?}", w.npc(npc).ai);
    // Within the melee distance (500): an attack, no chase.
    assert!(
        matches!(w.npc(npc).ai, AiState::Attack { .. }),
        "{:?}",
        w.npc(npc).ai
    );
}

#[test]
fn monster_with_only_agree_mode_rows_is_not_aggressive() {
    // A boss-like row: scripted turns (npc_agree_mode) but no Idle within-distance trigger. The
    // turns are not the aggression switch (study S9, K140 U-1) and stay inert.
    let profile = AiProfile {
        aggro: None,
        turns: vec![AgreeTurn {
            turn_index: 0,
            mode_index: 0,
            trigger: AgreeTringerInfo::TimeTringer,
            mode: AiAgreeModeAtack::TargetRegionSkill,
            magic: None,
            maximum_trigger_count: 1,
            spawns: Vec::new(),
            animation: None,
            mark: ro_content::GroundMark::default(),
            numbers: ro_content::AgreeNumbers::default(),
        }],
        ..beast()
    };
    assert!(!profile.turns.is_empty());
    let (mut w, npc, home) = one(profile);
    let _p = w.add_player(1, east(home, 100.0));
    for _ in 0..40 {
        w.step();
        assert!(
            matches!(w.npc(npc).ai, AiState::Idle { .. }),
            "{:?}",
            w.npc(npc).ai
        );
    }
}

#[test]
fn blinking_player_is_never_targeted() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 100.0));
    w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Blinking;
    for _ in 0..40 {
        w.step();
        assert_eq!(w.target(npc), None, "K111: a blinking player is no target");
    }
    // Its strike does not make the monster take it either.
    w.strike(npc, p, 10);
    w.run(SCAN);
    assert_eq!(w.target(npc), None);
    // The protection ends: taken on the next think.
    w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Normal;
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
}

#[test]
fn keeping_and_acquiring_share_one_hostility_test() {
    let facts = UnitFacts {
        unit: UnitRef::Player(PlayerId::default()),
        position: Vec3::ZERO,
        alive: true,
        invisible: false,
        gm: false,
        blinking: false,
        attackable: true,
        defence: 0,
    };
    assert!(is_target(&facts));
    for flip in [
        UnitFacts {
            alive: false,
            ..facts
        },
        UnitFacts {
            invisible: true,
            ..facts
        },
        UnitFacts { gm: true, ..facts },
        UnitFacts {
            blinking: true,
            ..facts
        },
        UnitFacts {
            attackable: false,
            ..facts
        },
    ] {
        assert!(!is_target(&flip), "{flip:?}");
    }

    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    // Taken, then kept on every later pass: no loss one pass after the take (HDKO's trap).
    for _ in 0..60 {
        w.step();
        assert!(engaged_with(&w.npc(npc).ai, p), "{:?}", w.npc(npc).ai);
    }
    // Invisible: dropped on the next think, and the scan does not take it again.
    w.instance.player_mut(p).unwrap().display.invisibility_type = 1;
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
    for _ in 0..20 {
        w.step();
        assert_eq!(w.target(npc), None);
    }
    // Visible again: taken; a GM in GM mode: dropped and not taken again.
    w.instance.player_mut(p).unwrap().display.invisibility_type = 0;
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    {
        let player = w.instance.player_mut(p).unwrap();
        player.authority = Authority::AuthorityGameMaster;
        player.gm_mode = EGmModeType::GmMode;
    }
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
    for _ in 0..20 {
        w.step();
        assert_eq!(w.target(npc), None);
    }
}

#[test]
fn dead_target_ends_the_chase() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    let now = w.clock.now();
    w.instance.player_mut(p).unwrap().unit.life = Life::Dead { since: now };
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
    // At home already: at rest.
    assert!(
        matches!(w.npc(npc).ai, AiState::Idle { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    for _ in 0..20 {
        w.step();
        assert_eq!(w.target(npc), None, "a dead player is never taken again");
    }
}
