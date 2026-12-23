//! The 64 `PawnAtack` rows (K205): a `PawnAtack` trigger takes only a player who attacks the monster
//! itself, or a member of its `idle_group_type` group, within the trigger's distance. A player who
//! walks by, or a fight nearby, does not pull it (the pile-up the user saw).

use super::*;

/// The NPCs of the spawn point whose slot is `slot`.
fn at(w: &World, slot: &str) -> Vec<NpcKey> {
    w.keys()
        .into_iter()
        .filter(|k| w.npc(*k).spawn.point.slot_object_name == slot)
        .collect()
}

/// Asserts for `duration` that none of `npcs` holds a target.
fn stays_idle(w: &mut World, npcs: &[NpcKey], duration: Duration, why: &str) {
    let end = w.elapsed() + duration;
    while w.elapsed() < end {
        w.step();
        for npc in npcs {
            assert_eq!(w.target(*npc), None, "{why}: {:?}", w.npc(*npc).ai);
        }
    }
}

/// A Stationary body that neither aggroes nor reacts to a hit (a struck bystander).
fn inert() -> AiProfile {
    AiProfile {
        on_damage: DamageReaction::None,
        ..passive()
    }
}

#[test]
fn a_player_beside_a_pawn_attack_monster_is_not_taken() {
    let (mut w, npc, home) = one(cyclops());
    let p = w.add_player(1, east(home, 300.0));
    assert!(
        horizontal(home, east(home, 300.0)) < 10_000.0,
        "inside the trigger"
    );
    stays_idle(&mut w, &[npc], secs(3), "a passer-by is no attacker");
    // Vacuum guard: the same monster answers the same player's strike.
    w.strike(npc, p, 25);
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
}

#[test]
fn a_fight_beside_a_pawn_attack_monster_does_not_pull_it() {
    // The pile-up: a player fights a Beast 2000 cm from a Cyclops, inside its 10000 cm trigger.
    let mut w = World::spawned(content(
        vec![
            point(0, MONSTER, 1, 0.0),
            point_at(5, east(position(0), 2000.0), OTHER, 1, 0.0),
        ],
        vec![(MONSTER, cyclops()), (OTHER, passive())],
    ));
    let cyclops = at(&w, "Slot0")[0];
    let beast = at(&w, "Slot5")[0];
    let p = w.add_player(1, east(position(0), 1500.0));
    let end = w.elapsed() + secs(3);
    while w.elapsed() < end {
        w.strike(beast, p, 10);
        w.step();
        assert_eq!(w.target(cyclops), None, "{:?}", w.npc(cyclops).ai);
    }
    // Vacuum guard: the fight is on.
    assert!(engaged_with(&w.npc(beast).ai, p), "{:?}", w.npc(beast).ai);
}

#[test]
fn a_pawn_attack_monster_answers_a_strike_within_its_trigger_distance_only() {
    let (mut w, npc, home) = one(cyclops());
    // From 10500 cm, beyond the 10000 cm trigger: no answer.
    let far = w.add_player(1, east(home, 10_500.0));
    w.run(secs(1));
    for _ in 0..4 {
        w.strike(npc, far, 25);
        stays_idle(&mut w, &[npc], SCAN, "a striker beyond the trigger");
    }
    // From 9000 cm, beyond the consideration radius (3500) and the give-up (5000) but inside the
    // trigger: taken (the give-up then ends the chase on a later think).
    let near = w.add_player(2, east(home, -9000.0));
    w.strike(npc, near, 25);
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, near)));
}

#[test]
fn a_pawn_attack_monster_of_no_group_answers_for_itself_alone() {
    // Two Cyclops of one family on one point: NOGroup is the monster alone.
    let builder = content(vec![point(0, MONSTER, 2, 0.0)], vec![(MONSTER, cyclops())]);
    let mut w = World::spawned(with_family(builder, MONSTER, 24));
    let pair = at(&w, "Slot0");
    assert_eq!(pair.len(), 2);
    let p = w.add_player(1, east(position(0), 3000.0));
    w.run(secs(1));
    w.strike(pair[0], p, 25);
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(pair[0]).ai, p)));
    stays_idle(
        &mut w,
        &pair[1..],
        secs(2),
        "NOGroup: its neighbour is not its group",
    );
    assert!(
        engaged_with(&w.npc(pair[0]).ai, p),
        "vacuum: the fight is on"
    );
}

/// A Family group of radius 2000 around a struck bystander of family `kin` at point 0: a Cyclops of
/// family `kin` 1000 cm east (in the group), one of family 24 1000 cm west (another family), one of
/// family `kin` 2500 cm east (outside the group radius). The bystander, then the three.
fn family_world_of(kin: i32) -> (World, NpcKey, [NpcKey; 3]) {
    let family = AiProfile {
        group: GroupSetting {
            kind: TagTrigerGroup::Family,
            radius_cm: 2000.0,
        },
        ..cyclops()
    };
    let origin = position(0);
    let builder = content(
        vec![
            point(0, OTHER, 1, 0.0),
            point_at(5, east(origin, 1000.0), MONSTER, 1, 0.0),
            point_at(6, east(origin, -1000.0), THIRD, 1, 0.0),
            point_at(7, east(origin, 2500.0), MONSTER, 1, 0.0),
        ],
        vec![(OTHER, inert()), (MONSTER, family.clone()), (THIRD, family)],
    );
    let builder = with_family(with_family(builder, OTHER, kin), MONSTER, kin);
    let w = World::spawned(with_family(builder, THIRD, 24));
    let struck = at(&w, "Slot0")[0];
    let three = [at(&w, "Slot5")[0], at(&w, "Slot6")[0], at(&w, "Slot7")[0]];
    (w, struck, three)
}

/// [`family_world_of`] family 23 (Oracle's).
fn family_world() -> (World, NpcKey, [NpcKey; 3]) {
    family_world_of(23)
}

#[test]
fn a_pawn_attack_monster_of_a_family_group_answers_a_strike_on_its_family() {
    let (mut w, struck, [kin, stranger, distant]) = family_world();
    let p = w.add_player(1, position(0) + Vec3::new(0.0, 3000.0, 0.0));
    w.run(secs(1));
    w.strike(struck, p, 25);
    assert!(
        w.run_until(SCAN + TICK * 2, |w| engaged_with(&w.npc(kin).ai, p)),
        "{:?}",
        w.npc(kin).ai
    );
    stays_idle(
        &mut w,
        &[struck, stranger, distant],
        secs(2),
        "only the struck monster's family inside the group radius answers",
    );
    assert!(engaged_with(&w.npc(kin).ai, p), "vacuum: the kin fights");
}

#[test]
fn a_family_group_does_not_answer_an_attacker_beyond_its_trigger_distance() {
    let (mut w, struck, [kin, stranger, distant]) = family_world();
    // 10800 cm north of the struck monster: 10846 cm from the kin, beyond its 10000 cm trigger.
    let p = w.add_player(1, position(0) + Vec3::new(0.0, 10_800.0, 0.0));
    assert!(
        horizontal(
            w.npc(kin).unit.position,
            position(0) + Vec3::new(0.0, 10_800.0, 0.0)
        ) > 10_000.0
    );
    w.run(secs(1));
    w.strike(struck, p, 25);
    stays_idle(
        &mut w,
        &[struck, kin, stranger, distant],
        secs(2),
        "beyond the trigger",
    );
    // Vacuum guard: the same strike from inside the trigger pulls the kin.
    w.move_player(p, position(0) + Vec3::new(0.0, 3000.0, 0.0));
    w.strike(struck, p, 25);
    assert!(w.run_until(SCAN + TICK * 2, |w| engaged_with(&w.npc(kin).ai, p)));
}

#[test]
fn a_family_180_monster_answers_no_attack() {
    // `isHostileTo` step 5: family 180 is hostile to a player only under the zone's flag, sent false.
    const { assert!(!ro_protocol::facts::TCP_ZONE_INFO_NPC_FAMILY180_HOSTILE) };
    // Struck itself.
    let builder = content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, cyclops())]);
    let mut w = World::spawned(with_family(builder, MONSTER, 180));
    let npc = w.the_npc();
    let p = w.add_player(1, east(position(0), 3000.0));
    w.run(secs(1));
    w.strike(npc, p, 25);
    stays_idle(&mut w, &[npc], secs(2), "a struck family-180 monster");
    // A member of its family struck.
    let (mut w, struck, [kin, ..]) = family_world_of(180);
    let p = w.add_player(1, position(0) + Vec3::new(0.0, 3000.0, 0.0));
    w.run(secs(1));
    w.strike(struck, p, 25);
    stays_idle(&mut w, &[kin], secs(2), "a family-180 group");
    // Vacuum guard: the same group of family 23 answers (the test above).
    let (mut w, struck, [kin, ..]) = family_world_of(23);
    let p = w.add_player(1, position(0) + Vec3::new(0.0, 3000.0, 0.0));
    w.run(secs(1));
    w.strike(struck, p, 25);
    assert!(w.run_until(SCAN + TICK * 2, |w| engaged_with(&w.npc(kin).ai, p)));
}

/// A Cyclops fights player A while player B's earlier hit sits in its ledger, B `b_cm` west of it;
/// then A turns invisible. Whether the Cyclops takes B without a new strike (the ledger re-take of
/// a monster that fights back, `targets_consideration_radius` 3500).
fn retakes_a_ledger_attacker_at(b_cm: f32) -> bool {
    let (mut w, npc, home) = one(cyclops());
    let a = w.add_player(1, east(home, 300.0));
    let b = w.add_player(2, east(home, -b_cm));
    w.run(secs(1));
    w.strike(npc, a, 25);
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, a)));
    // B hit it before (in the ledger, no pending strike): no keep-or-switch roll is involved.
    let now = w.clock.now();
    w.npc_mut(npc).ledger.record(UnitRef::Player(b), 10, now);
    assert_eq!(w.npc(npc).memory.strike, None);
    w.instance.player_mut(a).unwrap().display.invisibility_type = 1;
    w.run_until(SCAN * 2, |w| engaged_with(&w.npc(npc).ai, b))
}

#[test]
fn a_pawn_attack_monster_that_lost_its_target_takes_another_attacker_again() {
    assert!(
        retakes_a_ledger_attacker_at(2000.0),
        "B inside the consideration radius is taken again"
    );
    // Vacuum guard: B outside the consideration radius (yet inside the 10000 cm trigger) is not.
    assert!(
        !retakes_a_ledger_attacker_at(4000.0),
        "B outside the consideration radius stays untaken"
    );
}
