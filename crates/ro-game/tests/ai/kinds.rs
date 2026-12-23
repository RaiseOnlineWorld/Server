//! The kinds of aggression the rows hold (K205), beside the `PawnAtack` rows (`pawn_attack.rs`):
//! on sight at the row's own distance (Player/Dusman 500 and 3000 cm, Player/Tag 200 cm), only when
//! hit (`aggro.rs`, `reaction.rs`), the Family assist by `family_type`, and the hostility of
//! `isHostileTo` as far as the data sets its inputs (the family-180 rule).

use super::*;

/// Moves `p` from just outside `distance_cm` to just inside it: never taken outside, taken inside.
fn taken_at_its_distance(profile: AiProfile, distance_cm: f32) {
    let (mut w, npc, home) = one(profile);
    let p = w.add_player(1, east(home, distance_cm + 100.0));
    for _ in 0..40 {
        w.step();
        assert_eq!(
            w.target(npc),
            None,
            "outside {distance_cm}: {:?}",
            w.npc(npc).ai
        );
    }
    w.move_player(p, east(home, distance_cm - 100.0));
    assert!(
        w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)),
        "inside {distance_cm}: {:?}",
        w.npc(npc).ai
    );
}

#[test]
fn an_on_sight_monster_of_30_m_takes_a_player_at_30_m() {
    // Goblin Ranger 95601, Recruiter 95101: Player/Dusman at 3000 cm.
    let profile = AiProfile {
        aggro: Some(AggroTrigger {
            distance_cm: 3000.0,
            ..beast().aggro.unwrap()
        }),
        give_up: Some(GiveUp {
            distance_cm: 5000.0,
            to: EnumBehaviorType::Idle,
        }),
        ..beast()
    };
    taken_at_its_distance(profile, 3000.0);
}

#[test]
fn an_on_sight_monster_of_the_tag_scan_takes_a_player_at_2_m() {
    // Kaleb 95301: Player/Tag at 200 cm.
    let profile = AiProfile {
        aggro: Some(AggroTrigger {
            distance_cm: 200.0,
            scan_type: EnumScanType::Tag,
            ..beast().aggro.unwrap()
        }),
        ..beast()
    };
    taken_at_its_distance(profile, 200.0);
}

#[test]
fn an_on_sight_monster_of_5_m_takes_a_player_at_5_m() {
    taken_at_its_distance(beast(), 500.0);
}

#[test]
fn a_family_180_monster_takes_no_player_while_the_zone_flag_is_off() {
    // `isHostileTo` step 5: a family-180 NPC is hostile to a player only under the zone's
    // `npc_family180_hostile`, which the server sends false in every zone.
    const { assert!(!ro_protocol::facts::TCP_ZONE_INFO_NPC_FAMILY180_HOSTILE) };
    let builder = content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, beast())]);
    let mut w = World::spawned(with_family(builder, MONSTER, 180));
    let npc = w.the_npc();
    let _p = w.add_player(1, east(position(0), 100.0));
    for _ in 0..40 {
        w.step();
        assert_eq!(w.target(npc), None, "{:?}", w.npc(npc).ai);
    }
    // Vacuum guard: the same row of another family takes the same player.
    let builder = content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, beast())]);
    let mut w = World::spawned(with_family(builder, MONSTER, 23));
    let npc = w.the_npc();
    let p = w.add_player(1, east(position(0), 100.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
}

#[test]
fn family_monster_hands_its_target_to_an_idle_member_of_its_family() {
    // Oracle's reading: a Family group of radius 2000, passive (only a strike starts a fight). The
    // group is the members of the shouter's `family_type` (`isHostileTo`'s +0xf14, the evidence of
    // `docs/phase-4/re-monster-aggro.md` §6): Oracle 40047 and Soothsayer 40059 are family 23, the
    // castle's Family rows family 252.
    let family = AiProfile {
        group: GroupSetting {
            kind: TagTrigerGroup::Family,
            radius_cm: 2000.0,
        },
        ..passive()
    };
    let builder = content(
        vec![
            point(0, MONSTER, 3, 0.0),
            // A monster of no group 1000 cm away, a Family monster of another family 1000 cm
            // away, and a Family monster of the family 1 km away.
            point_at(5, east(position(0), 1000.0), OTHER, 1, 0.0),
            point_at(6, east(position(0), -1000.0), THIRD, 1, 0.0),
            point(1, MONSTER, 1, 0.0),
        ],
        vec![
            (MONSTER, family.clone()),
            (OTHER, passive()),
            (THIRD, family),
        ],
    );
    let builder = with_family(with_family(builder, MONSTER, 23), OTHER, 23);
    let mut w = World::spawned(with_family(builder, THIRD, 252));
    let at = |w: &World, slot: &str| {
        w.keys()
            .into_iter()
            .filter(|k| w.npc(*k).spawn.point.slot_object_name == slot)
            .collect::<Vec<_>>()
    };
    let pack = at(&w, "Slot0");
    let loner = at(&w, "Slot5");
    let stranger = at(&w, "Slot6");
    let far = at(&w, "Slot1");
    assert_eq!(
        (pack.len(), loner.len(), stranger.len(), far.len()),
        (3, 1, 1, 1)
    );
    let p = w.add_player(1, east(position(0), 300.0));
    w.run(secs(1));
    w.strike(pack[0], p, 25);
    w.step();
    assert!(engaged_with(&w.npc(pack[0]).ai, p));
    // The members take the target on the next tick.
    w.step();
    for member in &pack[1..] {
        assert!(
            engaged_with(&w.npc(*member).ai, p),
            "{:?}",
            w.npc(*member).ai
        );
    }
    w.run(secs(1));
    // The loner thinks (it has its own profile), it just is not of the group.
    assert!(w.npc(loner[0]).memory.next_think_at.is_some());
    assert_eq!(w.target(loner[0]), None, "no group: no assist");
    assert_eq!(w.target(stranger[0]), None, "another family: no assist");
    assert_eq!(
        w.target(far[0]),
        None,
        "outside idle_group_radius: no assist"
    );
}
