//! Type 8: teleport skills (`magst` §3.8): the server computes the destination, lands the caster
//! through the Phase 2 teleport path (the speed anchor re-seeded), bounds a client's point, warps no
//! dead target, and refuses the party warps that find no member (the party warps themselves: `party.rs`).

use std::time::Duration;

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_protocol::enums::ReplicationType;

use crate::harness::{CASTING, Types, at_point, capture_logs, on_self, result_of, targeted};
use crate::rows;

// covers-skill: warp-20 warp-26
#[test]
fn teleport_skill_uses_the_teleport_path_and_reseeds_the_anchor() {
    let mut t = Types::new(vec![rows::blink_mount()], None);
    t.player_mut(t.p).unit.yaw_deg = 0.0;
    let from = t.me().position;
    let epoch = t.w.instance.player(t.p).unwrap().placement_epoch();
    t.cast_self(rows::BLINK_MOUNT);
    let to = from + Vec3::X * 2000.0;
    assert!(
        (t.me().position - to).length() < 1e-2,
        "20 m forward along the facing: {:?}",
        t.me().position
    );
    let placed = t.w.instance.player(t.p).unwrap();
    assert!(placed.placement_epoch() > epoch, "a server-side placement");
    assert_eq!(
        placed.speed_anchor().position,
        t.me().position,
        "the anchor re-seeded there"
    );
    assert_eq!(placed.speed_anchor().at, t.now());

    // The swap of the item skill: each to the other's place, the monster through its own hook.
    let mut t = Types::new(vec![rows::swap_item()], None);
    t.give(0, rows::SWAP_ITEM_USE, 1);
    let me = t.me().position;
    let monster = t.w.monster().unit.position;
    t.cast_monster(rows::SWAP_ITEM);
    // Each stands on the surface the other stood on: a location is its own unit's capsule centre
    // (Phase 4 Task 4b, fix round 1), the monster's 90 cm and a player's 95 cm above it.
    assert_eq!(
        t.me().position,
        monster + Vec3::Z * (95.0 - 90.0),
        "the caster stands where the monster stood"
    );
    assert_eq!(
        t.w.monster().unit.position,
        me + Vec3::Z * (90.0 - 95.0),
        "the monster stands where the caster stood"
    );
}

#[test]
fn client_point_of_a_forward_jump_is_bounded() {
    let mut t = Types::new(vec![rows::blink_mount()], None);
    t.player_mut(t.p).unit.yaw_deg = 0.0;
    let from = t.me().position;
    // The request names a point 1 km north: the jump goes toward it, 20 m and no farther.
    let far = from + Vec3::Y * 100_000.0 + Vec3::Z * 5000.0;
    t.send(at_point(CASTING, rows::BLINK_MOUNT, far));
    let to = from + Vec3::Y * 2000.0;
    assert!(
        (t.me().position - to).length() < 1e-2,
        "bounded at the row's distance, at the caster's height: {:?}",
        t.me().position
    );
}

// covers-skill: warp-25
#[test]
fn dead_target_is_not_warped() {
    let mut t = Types::new(vec![rows::friend_teleport(), rows::swap_item()], None);
    let friend = t.friend(8, 5000.0);
    t.give(0, rows::FRIEND_TELEPORT_USE, 2);
    t.give(1, rows::SWAP_ITEM_USE, 1);
    let monster = t.monster();
    t.w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(friend),
        killer: Some(monster),
    }]);
    let from = t.me().position;
    let actor = t.player(friend).actor_id.get();
    let cast = targeted(
        CASTING,
        rows::FRIEND_TELEPORT,
        actor,
        ReplicationType::PlayerRep,
    );
    assert!(
        matches!(result_of(&t.judge(&cast)), Some(Some(_))),
        "refused"
    );
    t.send(cast.clone());
    assert_eq!(t.me().position, from, "no jump to a dead friend");
    assert_eq!(t.count(rows::FRIEND_TELEPORT_USE), 2, "nothing charged");

    // The friend lives again: the scroll takes the caster to it.
    t.w.apply(vec![Effect::SkillRevive {
        by: UnitRef::Player(t.p),
        player: friend,
        magic: ro_content::MagicId(rows::FRIEND_TELEPORT),
        experience_recovery_percent: 0,
    }]);
    t.w.run(Duration::from_millis(100));
    t.send(cast);
    assert_eq!(
        t.me().position,
        t.player(friend).unit.position,
        "to the living friend"
    );

    // A dead monster is not swapped with.
    let corpse_at = t.w.monster().unit.position;
    t.w.apply(vec![Effect::Kill {
        unit: monster,
        killer: Some(UnitRef::Player(t.p)),
    }]);
    let here = t.me().position;
    t.cast_monster(rows::SWAP_ITEM);
    assert_eq!(t.me().position, here);
    assert_eq!(t.w.monster().unit.position, corpse_at);
}

/// Phase 5 Task 5c: a level whose `isTeleportSkill` is off (Narun Tower) refuses the jump to a friend, who
/// may stand on a floor above the caster's level; a blink stays allowed.
#[test]
fn a_level_without_teleport_skills_refuses_the_jump_to_a_friend_and_allows_a_blink() {
    for off in [false, true] {
        let mut t = Types::with_content(
            vec![rows::friend_teleport(), rows::blink_mount()],
            None,
            |builder| {
                if off {
                    builder.level_without_teleport_skills("L_Dorion")
                } else {
                    builder
                }
            },
        );
        let friend = t.friend(8, 5000.0);
        t.give(0, rows::FRIEND_TELEPORT_USE, 1);
        let from = t.me().position;
        let actor = t.player(friend).actor_id.get();
        t.send(targeted(
            CASTING,
            rows::FRIEND_TELEPORT,
            actor,
            ReplicationType::PlayerRep,
        ));
        if off {
            assert_eq!(t.me().position, from, "no jump");
            assert_eq!(t.count(rows::FRIEND_TELEPORT_USE), 1, "nothing charged");
            t.w.run(Duration::from_secs(2));
            t.cast_self(rows::BLINK_MOUNT);
            assert_ne!(t.me().position, from, "a blink stays in sight");
        } else {
            assert_eq!(
                t.me().position,
                t.player(friend).unit.position,
                "vacuum guard: elsewhere it goes"
            );
        }
    }
}

/// The Phase 5 close audit B-13: the ban reads the level the instance serves (its zone net's, K306), not
/// the zone's default level. Here the zone's default level is L_Dorion, which allows teleport skills, and
/// the instance serves another level of the zone that forbids them (as zone 18000 will serve `L_SnowBall`,
/// Phase 7 Task 17).
#[test]
fn the_ban_reads_the_level_the_instance_serves_not_the_zones_default() {
    const SERVED: &str = "/Game/Maps/Deathmatch/MAP/L_SnowBall";
    for (served, refused) in [(SERVED, true), (crate::common::DORION_LEVEL, false)] {
        let mut t = Types::with_content(vec![rows::friend_teleport()], None, |builder| {
            builder.level_without_teleport_skills("L_SnowBall")
        });
        let friend = t.friend(8, 5000.0);
        t.w.instance.set_zone(served_setup(served)).unwrap();
        t.give(0, rows::FRIEND_TELEPORT_USE, 1);
        let from = t.me().position;
        let actor = t.player(friend).actor_id.get();
        t.send(targeted(
            CASTING,
            rows::FRIEND_TELEPORT,
            actor,
            ReplicationType::PlayerRep,
        ));
        if refused {
            assert_eq!(t.me().position, from, "no jump in {served}");
            assert_eq!(t.count(rows::FRIEND_TELEPORT_USE), 1, "nothing charged");
        } else {
            assert_eq!(
                t.me().position,
                t.player(friend).unit.position,
                "vacuum guard: the default level allows it"
            );
        }
    }
}

/// K350 (the user's official play): Friend Teleport works on every ordinary PvP and PvE map and is refused only
/// in a special event zone (the zone's event flag, `is_event_zone`, guessed as the switch), before any charge.
#[test]
fn friend_teleport_is_refused_only_in_an_event_zone() {
    for event_zone in [true, false] {
        let mut t = Types::with_content(vec![rows::friend_teleport()], None, |builder| builder);
        let friend = t.friend(8, 5000.0);
        let mut setup = served_setup(crate::common::DORION_LEVEL);
        setup.is_event_zone = event_zone;
        t.w.instance.set_zone(setup).unwrap();
        t.give(0, rows::FRIEND_TELEPORT_USE, 1);
        let from = t.me().position;
        let actor = t.player(friend).actor_id.get();
        t.send(targeted(
            CASTING,
            rows::FRIEND_TELEPORT,
            actor,
            ReplicationType::PlayerRep,
        ));
        if event_zone {
            assert_eq!(t.me().position, from, "no jump in an event zone");
            assert_eq!(t.count(rows::FRIEND_TELEPORT_USE), 1, "nothing charged");
        } else {
            assert_eq!(
                t.me().position,
                t.player(friend).unit.position,
                "vacuum guard: an ordinary zone allows it"
            );
        }
    }
}

/// A zone net of Dorion's zone that serves the level `level_path`.
fn served_setup(level_path: &str) -> ro_game::zone::world_actors::ZoneSetup {
    ro_game::zone::world_actors::ZoneSetup {
        zone: ro_util::ZoneId(crate::common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: level_path.to_owned(),
        world_settings: None,
        level_actors: Vec::new(),
        npc_actor_ids: ro_game::instance::ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: ro_protocol::udp::SocialGameStateCRep::default(),
        game_state_fields: ro_protocol::rep::FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: ro_net_ue::NetGuidCache::new(),
    }
}

/// The party warps (Phase 6 Task 7b) without another member of the party: `Recall` has nobody to send,
/// `Teleport` at the caster itself nobody to bring. Both are refused before any charge, the cast bar does
/// not open, and the refusal names its reason. (With a party: `party.rs`.)
#[test]
fn party_warps_without_a_member_are_refused_before_any_charge() {
    // `Recall` and `Teleport` with their cast bars on the caster's own free page (the class and the
    // points are not the point here).
    const RECALL: i32 = 30_900_420;
    const TELEPORT: i32 = 30_900_421;
    let on_page = |id, mana, moral| {
        rows::base(
            id,
            rows::PALADIN_PAGE,
            0,
            mana,
            0,
            15.0,
            0.0,
            10_000.0,
            moral,
            (8, 0),
            100,
        )
    };
    let recall = (
        on_page(RECALL, 400, ro_protocol::enums::SkillMoral::MoralPartyAll),
        vec![rows::warp(RECALL, 1, 50_008)],
    );
    let teleport = (
        on_page(TELEPORT, 5, ro_protocol::enums::SkillMoral::MoralParty),
        vec![rows::warp(TELEPORT, 12, 50_008)],
    );
    let mut t = Types::new(vec![recall, teleport], None);
    let mana = t.me().mana;
    let casts = [on_self(CASTING, RECALL), on_self(CASTING, TELEPORT)];
    for cast in &casts {
        let effects = t.judge(cast);
        assert!(matches!(result_of(&effects), Some(Some(_))), "refused");
        assert!(
            !effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })),
            "no cast opens"
        );
    }
    let (logs, _guard) = capture_logs();
    for cast in casts {
        t.send(cast);
    }
    assert_eq!(
        logs.text().matches("no_party_member").count(),
        2,
        "each refusal names its reason"
    );
    assert_eq!(t.me().mana, mana, "nothing charged");
    assert!(t.me().combat.open_cast.is_none());
}

/// `TP Block` (`BuffType` 218): "Blocks players in the selected area from teleporting": no warp skill while
/// it runs.
#[test]
fn a_teleport_block_refuses_a_warp_skill() {
    let mut t = Types::new(vec![rows::blink_mount()], None);
    let from = t.me().position;
    let block = ro_game::buff::Buff {
        magic: ro_content::MagicId(1),
        kind: ro_game::buff::BuffType(218),
        ends_at: t.now() + Duration::from_secs(5),
        caster: t.monster(),
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    };
    t.w.apply(vec![Effect::ApplyBuff {
        to: UnitRef::Player(t.p),
        buff: block,
    }]);
    t.cast_self(rows::BLINK_MOUNT);
    assert_eq!(t.me().position, from);
    t.w.run(Duration::from_secs(5));
    t.cast_self(rows::BLINK_MOUNT);
    assert!(t.me().position.distance(from) > 1000.0, "vacuum guard");
}
