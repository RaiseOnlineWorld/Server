//! Same-pass races of the apply phase (final review A): an effect computed against the state of the
//! tick meets a state an earlier effect of the same pass changed. The official server handles the
//! requests one after the other, so the later one is judged against the changed state.

use glam::Vec3;
use ro_game::combat::{DamageOutcome, HitBand, SwingHit};
use ro_game::effect::Effect;
use ro_game::teleport::town::TownPoint;
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_game::world::{ChannelKey, ChannelNo};
use ro_util::{Clock, Gold, ZoneId};

use super::world::*;

/// A landed basic swing of `attacker` at `target` dealing `damage` (the outcome compute would have
/// planned), on the attacker's current streams.
fn swing(w: &World, attacker: PlayerId, target: PlayerId, damage: i32) -> Effect {
    let outcome = DamageOutcome {
        damage,
        band: Some(HitBand::Success),
        refusal: None,
        drains: ro_game::combat::elemental::Drains::default(),
        side: ro_game::combat::damage::SideEffects::default(),
        mage_magic: false,
    };
    let streams = w.unit(UnitRef::Player(attacker)).streams;
    Effect::BasicSwing {
        attacker,
        target: Some(UnitRef::Player(target)),
        at: w.clock.now(),
        interval: UNARMED,
        hit: Some(SwingHit {
            outcome,
            streams,
            before: streams,
        }),
    }
}

/// Two players 1 m apart, each with `health` HP.
fn two(health: i32) -> (World, PlayerId, PlayerId) {
    let mut w = World::new(content(MAX_HEALTH), 7);
    let p = w.add_player(1, 300.0);
    let q = w.add_player(2, 400.0);
    for id in [p, q] {
        w.instance.player_mut(id).unwrap().unit.health = health;
    }
    (w, p, q)
}

fn is_dead(w: &World, id: PlayerId) -> bool {
    matches!(w.unit(UnitRef::Player(id)).life, Life::Dead { .. })
}

/// Final review A I-1: two lethal swings of two players at each other queued in one tick. The first
/// kills its target; the dead player's own swing, computed while it lived, lands nothing (no trade
/// kill) and uses no slot.
#[test]
fn a_player_killed_earlier_in_the_pass_lands_no_swing() {
    // Vacuum guard: alone, the second swing kills the first attacker.
    let (mut w, p, q) = two(100);
    let second = swing(&w, q, p, 500);
    w.apply(vec![second]);
    assert!(
        is_dead(&w, p),
        "vacuum guard: the swing is lethal on its own"
    );

    let (mut w, p, q) = two(100);
    let first = swing(&w, p, q, 500);
    let second = swing(&w, q, p, 500);
    w.apply(vec![first, second]);
    assert!(is_dead(&w, q), "the first swing killed its target");
    assert!(!is_dead(&w, p), "the dead player's swing landed nothing");
    assert_eq!(w.unit(UnitRef::Player(p)).health, 100);
    assert_eq!(
        w.unit(UnitRef::Player(q)).combat.last_basic_hit_at,
        None,
        "a corpse's swing uses no slot"
    );
}

/// The four server-side moves of a player that compute judges on a living player (final review
/// A M-1): a same-zone gate, a zone transfer, a channel change and a type-8 warp, each toward a
/// point 50 m east.
fn move_request(w: &World, p: PlayerId, case: usize) -> Effect {
    let at = w.clock.now();
    let far = w.unit(UnitRef::Player(p)).position + Vec3::X * 5000.0;
    let points = vec![TownPoint {
        center: far,
        radius_cm: 0.0,
    }];
    let channel = |n| ChannelKey::new(ZoneId(crate::common::DORION), ChannelNo::new(n).unwrap());
    match case {
        0 => Effect::GateTeleport {
            unit: UnitRef::Player(p),
            points,
            at,
            cost: Gold(100),
        },
        1 => Effect::StartTransfer {
            unit: UnitRef::Player(p),
            zone: ZoneId(crate::common::DORION + 1),
            points,
            at,
            cost: Gold(0),
            is_gm_order: false,
        },
        2 => Effect::RequestChannelChange {
            player: p,
            from: channel(1),
            to: channel(2),
            gm_arrival: None,
            is_gm_order: false,
        },
        _ => Effect::PlacePlayer { player: p, at: far },
    }
}

/// What a move changed: the position, the gold, a transfer under way.
fn moved(w: &World, p: PlayerId) -> (Vec3, i64, bool) {
    let placed = w.instance.player(p).unwrap();
    (
        placed.player.unit.position,
        placed.player.gold.0,
        placed.transfer_pending(),
    )
}

/// Final review A M-1: a server-side move judged on a living player who dies earlier in the same
/// apply pass is dropped, as the town return's is (G-Q-71): a corpse is not teleported, charged,
/// transferred or warped.
#[test]
fn a_player_killed_earlier_in_the_pass_is_not_moved() {
    for case in 0..4 {
        // Vacuum guard: alone, the request moves the living player (or starts its transfer).
        let (mut w, p, _) = two(100);
        w.instance.player_mut(p).unwrap().gold = Gold(1000);
        let before = moved(&w, p);
        let request = move_request(&w, p, case);
        w.apply(vec![request]);
        assert_ne!(moved(&w, p), before, "vacuum guard: case {case} moves");

        let (mut w, p, q) = two(100);
        w.instance.player_mut(p).unwrap().gold = Gold(1000);
        let before = moved(&w, p);
        let lethal = Effect::Damage {
            from: UnitRef::Player(q),
            to: UnitRef::Player(p),
            amount: 500,
            kind: ro_game::combat::DamageKind::Basic,
            magic: None,
        };
        let request = move_request(&w, p, case);
        w.apply(vec![lethal, request]);
        assert!(is_dead(&w, p), "case {case}: killed first");
        assert_eq!(moved(&w, p), before, "case {case}: the corpse stays");
    }
}

/// K177 (residue review, same-pass GM placement race): a GM placement ([`Effect::GmPlace`], here
/// the panel's call, which has no answer) judged on a living player is not carried out on a player
/// that died earlier in the same apply pass: killed by a lethal hit, or left without HP by a lethal
/// change whose death has not applied yet.
#[test]
fn a_gm_placement_of_a_player_killed_earlier_in_the_pass_is_refused() {
    let place = |w: &World, p: PlayerId| Effect::GmPlace {
        input: None,
        player: p,
        position: w.unit(UnitRef::Player(p)).position + Vec3::X * 5000.0,
        at: w.clock.now(),
    };
    // Vacuum guard: alone, the placement moves the living player.
    let (mut w, p, _) = two(100);
    let before = moved(&w, p);
    let request = place(&w, p);
    w.apply(vec![request]);
    assert_ne!(moved(&w, p), before, "vacuum guard: placed");

    let (mut w, p, q) = two(100);
    let before = moved(&w, p);
    let lethal = Effect::Damage {
        from: UnitRef::Player(q),
        to: UnitRef::Player(p),
        amount: 500,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    };
    let request = place(&w, p);
    w.apply(vec![lethal, request]);
    assert!(is_dead(&w, p), "killed first");
    assert_eq!(moved(&w, p), before, "the corpse stays");

    // A lethal change whose death has not applied yet.
    let (mut w, p, _) = two(100);
    w.instance.player_mut(p).unwrap().unit.health = 0;
    assert!(!is_dead(&w, p), "vacuum guard: the death has not applied");
    let before = moved(&w, p);
    let request = place(&w, p);
    w.apply(vec![request]);
    assert_eq!(moved(&w, p), before, "a player without HP is not placed");
}

/// Final re-review N-1: the apply guard of A M-1 is the same-pass race's only. A death before the
/// pass is compute's to judge, with the request's own answer (the dead player's dispatch drops its
/// own gate and channel requests, a GM's channel change, channel move or zone transfer is refused:
/// `channel_change.rs`, `gate.rs`), so the guard does not take a move planned in a later pass than
/// the death for one of its own: it never drops a move unanswered.
#[test]
fn the_guard_drops_only_the_moves_of_a_death_of_this_pass() {
    for case in 0..4 {
        let (mut w, p, q) = two(100);
        w.instance.player_mut(p).unwrap().gold = Gold(1000);
        w.apply(vec![Effect::Damage {
            from: UnitRef::Player(q),
            to: UnitRef::Player(p),
            amount: 500,
            kind: ro_game::combat::DamageKind::Basic,
            magic: None,
        }]);
        assert!(is_dead(&w, p), "case {case}: killed");
        // The next pass, the fight long over (a recent hit alone holds a gate back, `gate.rs`).
        w.step();
        let combat = &mut w.instance.player_mut(p).unwrap().unit.combat;
        combat.last_damage_taken_at = None;
        let before = moved(&w, p);
        let request = move_request(&w, p, case);
        w.apply(vec![request]);
        assert_ne!(
            moved(&w, p),
            before,
            "case {case}: a death of an earlier pass is not the guard's"
        );
    }
}
