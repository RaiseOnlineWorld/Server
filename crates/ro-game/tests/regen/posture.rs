//! The posture (R3-10): the request and its refusals, the one writer of the stance, the speed model
//! (K96, K98: sitting is 0), and what stands a sitting player up, through Task 24's hand-ticked
//! world (`../combat/world.rs`).

use std::time::Duration;

use glam::Vec3;
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::movement::ON_FOOT;
use ro_game::posture::{self, Posture, PostureRefusal};
use ro_game::teleport::TeleportKind;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EWalkType, PlayerResHpType};
use ro_protocol::tcp::{
    ActorStateFlag00, ActorStateFlag01, PositionSmoothsyncState,
    PositionSmoothsyncStateSmoothSyncState, SitDownRequest, StandUpRequest,
};

use crate::world::{MAX_HEALTH, UNARMED, World, content};

/// The character id of the test player.
const ME: i64 = 1;
/// The run base, cm/s (the pawn's `MaxWalkSpeed`, observed).
const RUN: f32 = 450.0;

/// The world and the player 3 m from the standing monster.
fn world() -> (World, PlayerId) {
    let mut w = World::new(content(MAX_HEALTH), 7);
    let p = w.add_player(ME, 300.0);
    (w, p)
}

fn stance(w: &World, p: PlayerId) -> PlayerResHpType {
    w.instance.player(p).unwrap().player.activity.posture
}

/// c2s 0x18/0x02 and one tick.
fn sit(w: &mut World) {
    w.send(ME, TcpMessage::SitDownRequest(SitDownRequest {}));
    w.step();
}

/// c2s 0x18/0x02 and one tick; the player sits after it.
fn sat(w: &mut World, p: PlayerId) {
    sit(w);
    assert_eq!(stance(w, p), PlayerResHpType::PlayerUserSitdown, "sitting");
    assert_eq!(w.unit(UnitRef::Player(p)).posture, Posture::Sitting);
}

/// A c2s 0x02 state at `position` with owner timestamp `ts`.
pub fn state(position: Vec3, ts: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01 | 0x02,
            owner_timestamp: ts,
            world_time_seconds: ts,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(0),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

// covers: tcp:0x18:sit_down_request
#[test]
fn sit_request_sits_the_player_and_echoes_flag_2() {
    let (w, p) = world();
    let player = &w.instance.player(p).unwrap().player;
    let effects = posture::request(player, p, Posture::Sitting).unwrap();
    // The change alone: its apply echoes the sit that takes place (review m-1; the echo is
    // `wire::only_a_sit_that_takes_place_is_echoed` and `wire::observers_see_the_posture`).
    assert_eq!(
        effects,
        [Effect::SetPosture {
            player: p,
            posture: Posture::Sitting,
        }]
    );
    let (mut w, p) = world();
    sit(&mut w);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.activity.posture, PlayerResHpType::PlayerUserSitdown);
    assert_eq!(player.unit.posture, Posture::Sitting);
}

#[test]
fn only_standing_and_sitting_are_client_settable() {
    // The two values a request can carry.
    assert_eq!(
        Posture::Standing.res_hp_type(),
        PlayerResHpType::PlayerUserStanding
    );
    assert_eq!(
        Posture::Sitting.res_hp_type(),
        PlayerResHpType::PlayerUserSitdown
    );
    // A gathering stance is the server's: the request is refused and the stance stays.
    let (mut w, p) = world();
    posture::write(
        w.instance.player_mut(p).unwrap(),
        PlayerResHpType::PlayerUserIsMining,
    );
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(
        posture::request(player, p, Posture::Sitting),
        Err(PostureRefusal::Gathering)
    );
    sit(&mut w);
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserIsMining);
    // The other state flags of c2s 0x18 are echoed and change no posture (their meaning is open).
    let (mut w, p) = world();
    for msg in [
        TcpMessage::ActorStateFlag00(ActorStateFlag00 {}),
        TcpMessage::ActorStateFlag01(ActorStateFlag01 {}),
        TcpMessage::StandUpRequest(StandUpRequest {}),
    ] {
        w.send(ME, msg);
        w.step();
        assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserStanding);
    }
}

#[test]
fn dead_player_cannot_sit() {
    let (mut w, p) = world();
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(p),
        killer: None,
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.activity.posture, PlayerResHpType::PlayerUserDead);
    assert_eq!(
        posture::request(player, p, Posture::Sitting),
        Err(PostureRefusal::Dead)
    );
    sit(&mut w);
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserDead);
    // A sit judged in compute that meets a death in apply is dropped there.
    let (mut w, p) = world();
    w.apply(vec![
        Effect::Kill {
            unit: UnitRef::Player(p),
            killer: None,
        },
        Effect::SetPosture {
            player: p,
            posture: Posture::Sitting,
        },
    ]);
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserDead);
}

#[test]
fn sitting_speed_is_zero_for_the_check() {
    let (mut w, p) = world();
    assert_eq!(w.unit(UnitRef::Player(p)).effective_speed().cm_per_s, RUN);
    sat(&mut w, p);
    let unit = w.unit(UnitRef::Player(p));
    assert_eq!(unit.speed.walk_type, EWalkType::SitDown);
    assert_eq!(unit.effective_speed().cm_per_s, 0.0);
    // The same speed model: the stand-up's modifiers give the run back.
    assert_eq!(posture::standing(unit.speed).effective().cm_per_s, RUN);
    assert_eq!(posture::standing(unit.speed).walk_type, ON_FOOT);
}

#[test]
fn moving_while_sitting_stands_up_first() {
    let (mut w, p) = world();
    sat(&mut w, p);
    w.run(Duration::from_secs(1));
    // One metre at the run speed: judged at the standing speed, accepted.
    let from = w.unit(UnitRef::Player(p)).position;
    let to = from + Vec3::X * 100.0;
    w.send(ME, state(to, 1.0));
    w.step();
    let unit = w.unit(UnitRef::Player(p));
    assert_eq!(unit.position, to, "the move is accepted");
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserStanding);
    assert_eq!(unit.posture, Posture::Standing);
    assert_eq!(unit.speed.walk_type, ON_FOOT);
}

#[test]
fn a_state_without_a_move_keeps_the_player_sitting() {
    let (mut w, p) = world();
    sat(&mut w, p);
    let at = w.unit(UnitRef::Player(p)).position;
    w.send(ME, state(at, 1.0));
    w.step();
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserSitdown);
}

#[test]
fn sitting_player_cannot_swing() {
    let (mut w, p) = world();
    sat(&mut w, p);
    for _ in 0..3 {
        w.attack(ME);
        w.step();
        w.run(UNARMED);
    }
    assert_eq!(w.monster().unit.health, MAX_HEALTH);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.unit.combat.last_basic_hit_at, None);
    assert_eq!(player.activity.posture, PlayerResHpType::PlayerUserSitdown);
}

#[test]
fn damage_ends_sitting() {
    let (mut w, p) = world();
    sat(&mut w, p);
    let me = UnitRef::Player(p);
    w.apply(vec![Effect::Damage {
        from: UnitRef::Npc(w.npc),
        to: me,
        amount: 5,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.activity.posture, PlayerResHpType::PlayerUserStanding);
    assert_eq!(player.unit.posture, Posture::Standing);
    assert_eq!(player.unit.speed.walk_type, ON_FOOT);
}

#[test]
fn a_teleport_ends_sitting() {
    let (mut w, p) = world();
    sat(&mut w, p);
    w.apply(vec![Effect::Teleported {
        unit: UnitRef::Player(p),
        kind: TeleportKind::Town,
    }]);
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserStanding);
    assert_eq!(w.unit(UnitRef::Player(p)).speed.walk_type, ON_FOOT);
}

#[test]
fn death_takes_the_stance_from_sitting() {
    let (mut w, p) = world();
    sat(&mut w, p);
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(p),
        killer: None,
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.activity.posture, PlayerResHpType::PlayerUserDead);
    assert_eq!(player.unit.posture, Posture::Standing);
    assert_eq!(player.unit.speed.walk_type, ON_FOOT);
}

#[test]
fn a_second_sit_keeps_the_player_sitting() {
    let (mut w, p) = world();
    sat(&mut w, p);
    let clock = w.unit(UnitRef::Player(p)).next_regen_at;
    w.run(Duration::from_secs(2));
    sit(&mut w);
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserSitdown);
    // A sit that changes nothing does not restart the regeneration clock (review m-5).
    assert_eq!(w.unit(UnitRef::Player(p)).next_regen_at, clock);
}

/// Review m-2: a sit and a move of the same tick end standing at the moved position (the move judges
/// the stance as the tick's sit leaves it).
#[test]
fn a_sit_and_a_move_of_one_tick_end_standing() {
    let (mut w, p) = world();
    w.run(Duration::from_secs(1));
    let to = w.unit(UnitRef::Player(p)).position + Vec3::X * 100.0;
    w.send(ME, TcpMessage::SitDownRequest(SitDownRequest {}));
    w.send(ME, state(to, 1.0));
    w.step();
    assert_eq!(
        w.unit(UnitRef::Player(p)).position,
        to,
        "the move is accepted"
    );
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserStanding);
    assert_eq!(w.unit(UnitRef::Player(p)).speed.walk_type, ON_FOOT);
    // A move, then a sit: the player sits where it moved to.
    w.run(Duration::from_secs(1));
    let further = to + Vec3::X * 100.0;
    w.send(ME, state(further, 2.0));
    w.send(ME, TcpMessage::SitDownRequest(SitDownRequest {}));
    w.step();
    assert_eq!(w.unit(UnitRef::Player(p)).position, further);
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserSitdown);
}

/// Review I-1 (registered guess): an accepted skill cast of a sitting player stands it up first, as a
/// move does; a refused one leaves it sitting.
#[test]
fn casting_while_sitting_stands_up_first() {
    use crate::harness::{CASTER, CASTING, Cast, every_skill, on_self};
    use crate::rows::SPRINT_112;
    let mut c = Cast::new(every_skill(), 20_000);
    let me = UnitRef::Player(c.p);
    c.w.send(CASTER, TcpMessage::SitDownRequest(SitDownRequest {}));
    c.w.step();
    assert_eq!(c.unit().posture, Posture::Sitting);
    // `Sprint`, an instant self buff: accepted, so the caster stands up.
    c.send(on_self(CASTING, SPRINT_112));
    assert!(
        c.unit().buffs.get(ro_game::buff::BuffType::SPEED).is_some(),
        "it landed"
    );
    assert_eq!(c.unit().posture, Posture::Standing);
    assert_eq!(
        c.w.instance.player(c.p).unwrap().player.activity.posture,
        PlayerResHpType::PlayerUserStanding
    );
    assert_eq!(c.w.unit(me).speed.walk_type, ON_FOOT);
    // Sitting again, the same skill is refused (its cooldown, its running buff): still sitting.
    c.w.send(CASTER, TcpMessage::SitDownRequest(SitDownRequest {}));
    c.w.step();
    c.send(on_self(CASTING, SPRINT_112));
    assert_eq!(c.unit().posture, Posture::Sitting);
    // A sit and an accepted cast of one tick end standing too.
    let mut c = Cast::new(every_skill(), 20_000);
    c.w.send(CASTER, TcpMessage::SitDownRequest(SitDownRequest {}));
    c.w.send(CASTER, TcpMessage::SkillCast(on_self(CASTING, SPRINT_112)));
    c.w.step();
    assert!(
        c.unit().buffs.get(ro_game::buff::BuffType::SPEED).is_some(),
        "it landed"
    );
    assert_eq!(c.unit().posture, Posture::Standing);
}

/// Fix round 2, I-A: every state that changes the position is judged at the standing speed, also
/// the second and later moves of the stand-up's tick, and the zero-speed points a sitter's
/// same-position states leave in the move history (the official client sent three after its sit)
/// do not refuse them.
#[test]
fn two_moves_of_the_stand_up_tick_are_judged_standing() {
    let (mut w, p) = world();
    let me = UnitRef::Player(p);
    w.run(Duration::from_secs(1));
    sat(&mut w, p);
    let at = w.unit(me).position;
    // A same-position state while sitting: accepted, its history point carries the cap 0.
    w.send(ME, state(at, 1.0));
    w.step();
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserSitdown);
    w.run(Duration::from_secs(1));
    let first = at + Vec3::X * 100.0;
    let second = at + Vec3::X * 200.0;
    w.send(ME, state(first, 2.0));
    w.send(ME, state(second, 2.1));
    w.step();
    assert_eq!(
        w.unit(me).position,
        second,
        "both moves accepted, none corrected"
    );
    assert_eq!(stance(&w, p), PlayerResHpType::PlayerUserStanding);
}

/// Fix round 2, I-A: a move in the tick of an accepted cast's stand-up is judged standing.
#[test]
fn a_cast_and_a_move_of_one_tick_are_judged_standing() {
    use crate::harness::{CASTER, CASTING, Cast, every_skill, on_self};
    use crate::rows::SPRINT_112;
    let mut c = Cast::new(every_skill(), 20_000);
    let me = UnitRef::Player(c.p);
    c.w.run(Duration::from_secs(1));
    c.w.send(CASTER, TcpMessage::SitDownRequest(SitDownRequest {}));
    c.w.step();
    assert_eq!(c.unit().posture, Posture::Sitting);
    // A same-position state while sitting leaves a zero-speed point in the move history.
    let at = c.w.unit(me).position;
    c.w.send(CASTER, state(at, 1.0));
    c.w.step();
    c.w.run(Duration::from_secs(1));
    let to = at + Vec3::X * 100.0;
    c.w.send(CASTER, TcpMessage::SkillCast(on_self(CASTING, SPRINT_112)));
    c.w.send(CASTER, state(to, 2.0));
    c.w.step();
    assert!(
        c.unit().buffs.get(ro_game::buff::BuffType::SPEED).is_some(),
        "the cast landed"
    );
    assert_eq!(c.w.unit(me).position, to, "the move is accepted");
    assert_eq!(c.unit().posture, Posture::Standing);
}

/// Review m-A: the cast-bar arm of the cast stand-up: a phase-1 request that opens a cast bar stands
/// the sitter up.
#[test]
fn opening_a_cast_bar_while_sitting_stands_up() {
    use crate::harness::{CASTER, CASTING, Cast, every_skill, on_self};
    use crate::rows::HEALING_SPRING;
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.w.send(CASTER, TcpMessage::SitDownRequest(SitDownRequest {}));
    c.w.step();
    assert_eq!(c.unit().posture, Posture::Sitting);
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_some(), "the cast bar opened");
    assert_eq!(c.unit().posture, Posture::Standing);
}

/// Review m-A (registered rule): an item used from the bag casts its magic through the item path,
/// which is no c2s 0x19 cast: the sitter keeps sitting while the potion heals.
#[test]
fn an_item_used_from_the_bag_keeps_the_sitter_sitting() {
    use crate::harness::{CASTER, Cast, every_skill};
    use crate::rows::{GREAT_HEALTH_POTION, HEALTH_POTION_ITEM};
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(0, HEALTH_POTION_ITEM, 10, 9_000_001);
    c.player_mut().unit.health = 1000;
    c.w.send(CASTER, TcpMessage::SitDownRequest(SitDownRequest {}));
    c.w.step();
    assert_eq!(c.unit().posture, Posture::Sitting);
    let caster = UnitRef::Player(c.p);
    c.w.apply(vec![Effect::CastItemMagic {
        caster,
        magic: ro_content::MagicId(GREAT_HEALTH_POTION),
        at: ro_game::item::SlotRef::new(ro_game::item::Container::Inventory, 0).unwrap(),
    }]);
    c.w.step();
    assert_eq!(c.unit().health, 1800, "the potion landed");
    assert_eq!(c.unit().posture, Posture::Sitting);
}
