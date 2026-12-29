//! The records of a cast on their codecs (R-PROTO-8): each writer's message encodes and decodes
//! back to itself, and a frame one byte short is refused; the c2s requests decode and reach their
//! handlers.

use ro_content::MagicId;
use ro_game::magic::records;
use ro_game::unit::ActorId;
use ro_protocol::enums::{MagicOpcodeBluePrint, ReplicationType, SkillFailedType};
use ro_protocol::tcp::SendRemoveSkillLock;
use ro_protocol::{Dir, TcpMessage, decode_tcp};

use crate::harness::{CASTING, Cast, EFFECTING, every_skill, on_self, result_of, targeted};
use crate::rows::{HEALING_SPRING, SUPERIOR_IMPACT};

/// Encodes `msg` and checks the round trip and the refusal of a short frame.
fn round_trip(dir: Dir, msg: &TcpMessage) {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    assert_eq!(&decode_tcp(dir, &bytes).unwrap(), msg);
    assert!(
        decode_tcp(dir, &bytes[..bytes.len() - 1]).is_err(),
        "short frame"
    );
}

// covers: tcp:0x19:skill_cast_phase_broadcast tcp:0x20:magic_attack_result
// covers: tcp:0x25:magic_type3_time_damage_self tcp:0x81:magic_trigger_update_charge
// covers: tcp:0x25:magic_type3_stun_actor tcp:0x25:magic_type3_stun_time_damage_actor
// covers: tcp:0x81:magic_trigger_update_base
#[test]
fn cast_records_round_trip_and_refuse_short_frames() {
    let caster = (ActorId::new(9007).unwrap(), ReplicationType::PlayerRep);
    let target = (ActorId::new(1024).unwrap(), ReplicationType::AiRep);
    let targeted = records::cast_phase(
        caster,
        MagicOpcodeBluePrint::MagicCasting,
        MagicId(SUPERIOR_IMPACT),
        glam::Vec3::ZERO,
        Some(target),
    );
    let TcpMessage::SkillCastPhaseBroadcast(b) = &targeted else {
        panic!()
    };
    assert_eq!(
        b.has_secondary_target, 1,
        "a targeted cast names its target"
    );
    assert_eq!(b.secondary_target_actor_id, Some(1024));
    round_trip(Dir::S2C, &targeted);
    let own = records::cast_phase(
        caster,
        MagicOpcodeBluePrint::MagicEffecting,
        MagicId(HEALING_SPRING),
        glam::Vec3::new(100.0, -200.0, 50.0),
        None,
    );
    let TcpMessage::SkillCastPhaseBroadcast(b) = &own else {
        panic!()
    };
    assert_eq!(b.has_secondary_target, 2, "a self cast: 2, as captured");
    round_trip(Dir::S2C, &own);
    for refusal in [
        None,
        Some(SkillFailedType::UnknowFailed),
        Some(SkillFailedType::RangeFailed),
    ] {
        round_trip(
            Dir::S2C,
            &records::cast_result(MagicId(SUPERIOR_IMPACT), refusal),
        );
    }
    round_trip(Dir::S2C, &records::over_time_self(MagicId(HEALING_SPRING)));
    let stunned = records::stunned(caster, MagicId(SUPERIOR_IMPACT));
    let TcpMessage::MagicType3StunActor(s) = &stunned else {
        panic!()
    };
    assert_eq!(
        (s.actor_id, s.actor_realm, s.skill_id),
        (9007, ReplicationType::PlayerRep, SUPERIOR_IMPACT)
    );
    round_trip(Dir::S2C, &stunned);
    round_trip(Dir::S2C, &records::trigger_charge(30_154_864, 3));
    let both = records::stunned_over_time(caster, MagicId(SUPERIOR_IMPACT));
    let TcpMessage::MagicType3StunTimeDamageActor(s) = &both else {
        panic!()
    };
    assert_eq!(
        (s.actor_id, s.actor_realm, s.skill_id),
        (9007, ReplicationType::PlayerRep, SUPERIOR_IMPACT)
    );
    round_trip(Dir::S2C, &both);
    let reset = records::trigger_reset(30_154_864);
    let TcpMessage::MagicTriggerUpdateBase(r) = &reset else {
        panic!()
    };
    assert_eq!(r.trigger_base_num, 30_154_864);
    round_trip(Dir::S2C, &reset);
    for msg in [&stunned, &both, &reset] {
        assert!(
            ro_game::player::tcp_out::framing(msg).is_some(),
            "{msg:?}: a catalog frame kind, else it is never sent"
        );
    }
}

// covers: tcp:0x19:skill_cast
#[test]
fn skill_cast_requests_decode_and_reach_the_engine() {
    let c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    for cast in [
        targeted(CASTING, SUPERIOR_IMPACT, monster),
        on_self(CASTING, HEALING_SPRING),
    ] {
        let msg = TcpMessage::SkillCast(cast);
        let mut bytes = Vec::new();
        msg.encode(&mut bytes).unwrap();
        let TcpMessage::SkillCast(decoded) = decode_tcp(Dir::C2S, &bytes).unwrap() else {
            panic!()
        };
        assert!(!c.judge(&decoded).is_empty());
    }
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(result_of(&effects), Some(None));
}

// covers: tcp:0x16:send_remove_skill_lock
#[test]
fn skill_lock_release_leaves_the_open_cast() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_some());
    let release = |skill: i32| {
        TcpMessage::SendRemoveSkillLock(SendRemoveSkillLock {
            skill_id: u32::try_from(skill).unwrap(),
        })
    };
    let mut bytes = Vec::new();
    release(HEALING_SPRING).encode(&mut bytes).unwrap();
    assert_eq!(
        decode_tcp(Dir::C2S, &bytes).unwrap(),
        release(HEALING_SPRING)
    );
    // Another skill's release changes nothing.
    c.w.send(crate::harness::CASTER, release(SUPERIOR_IMPACT));
    c.w.step();
    let given_up = |c: &Cast| {
        c.unit()
            .combat
            .open_cast
            .map(|cast| cast.released_at.is_some())
    };
    assert_eq!(given_up(&c), Some(false));
    c.w.send(crate::harness::CASTER, release(HEALING_SPRING));
    c.w.step();
    assert_eq!(given_up(&c), Some(true));
    // A landing that was on its way lands (official frames 197567 and 197570; tests `rest`), a later
    // one does not.
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(result_of(&effects), Some(None));
    c.wait(std::time::Duration::from_millis(1400));
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
}
