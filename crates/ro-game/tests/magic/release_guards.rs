//! The guards of a landing against a repeated or stretched request (plan Phase 3 Task 25b, fix round
//! 1; review I-1, I-2, I-3): one landing per open cast, judged and consumed at apply; the archery
//! release floor; the open cast an arrow skill always needs; the flat arrow reach at the release.

use std::time::Duration;

use ro_content::{Nation, RawCastTime};
use ro_game::magic::ArrowRelease;
use ro_game::magic::type2::ARCHERY_RELEASE_FLOOR;
use ro_game::unit::{Faction, PlayerId};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ReplicationType, SkillFailedType};

use crate::arrows::{CAST_TIME, open_and_release, port_volley, release, release_msg};
use crate::harness::{
    CASTER, CASTING, Cast, EFFECTING, has_violation, on_self, result_of, targeted,
};
use crate::rows::{self, ARROW_ITEM, HEALING_SPRING};

/// The world of a cooldown-free arrow skill `id` with `need` arrows that never miss, 35 MP, ten
/// arrows in the bag and a monster of `hp` (the 50 arrow rows with `ReCastTime` 0, `Penta Shot`
/// among them).
fn free_archer(id: i32, need: i32, hp: i32) -> Cast {
    let mut c = Cast::new(vec![rows::paladin_arrow(id, need, 100, 35, 0.0)], hp);
    c.give(0, ARROW_ITEM, 10, 9_000_002);
    c
}

/// Adds an enemy player `east_cm` east of the monster.
pub(crate) fn enemy(c: &mut Cast, character: i64, east_cm: f32) -> PlayerId {
    let id = c.w.add_player(character, east_cm);
    let p = c.w.instance.player_mut(id).unwrap();
    p.nation = Nation::Elmorad;
    p.unit.faction = Faction(Nation::Elmorad);
    id
}

/// The release of `skill` at the player `target` judged now (compute, read-only).
pub(crate) fn judge_release_at(
    c: &Cast,
    skill: i32,
    target: PlayerId,
) -> Vec<ro_game::effect::Effect> {
    let actor = c.w.instance.player(target).unwrap().player.actor_id.get();
    let view = c.w.instance.view();
    let placed = c.w.instance.player(c.p).unwrap();
    ro_game::magic::on_release(
        &view,
        c.p,
        placed,
        ArrowRelease {
            skill_id: skill,
            target: Some((actor, ReplicationType::PlayerRep)),
        },
        c.w.clock_now(),
    )
}

/// Two releases of one open cast in one tick (a cooldown-free 5-arrow skill) pay once and land one
/// volley of five: the open cast is judged and taken at apply with the costs (review I-1).
#[test]
fn two_releases_of_one_cast_in_one_tick_pay_and_land_once() {
    const HP: i32 = 1_000_000;
    let id = 30_900_041;
    let mut c = free_archer(id, 5, HP);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, id, monster));
    c.wait(CAST_TIME);
    c.w.send(CASTER, release_msg(id, Some(monster)));
    c.w.send(CASTER, release_msg(id, Some(monster)));
    c.w.step();
    assert_eq!(c.unit().mana, 3336 - 35, "Msp, once");
    assert_eq!(c.count(ARROW_ITEM), 5, "NeedArrow 5, once");
    assert_eq!(c.unit().combat.arrows.len(), 5, "one volley in flight");
    let expected = port_volley(&c, id, 5);
    assert!(expected > 0, "vacuum guard");
    c.w.step();
    assert_eq!(HP - c.monster_hp(), expected, "one volley of five");
}

/// Two cast-bar landings (c2s 0x19 phase 3) of one open cast in one tick, for a skill without a
/// cooldown (`Healing Spring`, +1000), heal and pay once (review I-1: the same judge).
#[test]
fn two_cast_bar_landings_of_one_cast_in_one_tick_land_once() {
    let mut c = Cast::new(vec![rows::healing_spring()], 20_000);
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_some(), "vacuum guard: opened");
    c.wait(Duration::from_millis(1500));
    c.w.send(
        CASTER,
        TcpMessage::SkillCast(on_self(EFFECTING, HEALING_SPRING)),
    );
    c.w.send(
        CASTER,
        TcpMessage::SkillCast(on_self(EFFECTING, HEALING_SPRING)),
    );
    c.w.step();
    assert_eq!(c.unit().health, 2000, "one heal of 1000");
    assert_eq!(c.unit().mana, 3336 - 90, "Msp, once");
    assert!(c.unit().combat.open_cast.is_none(), "taken by the landing");
}

/// A release within the archery release floor of the last one (`ARCHERY_RELEASE_FLOOR`, 250 ms,
/// `guessed (HDKO)`) is refused with nothing charged, even after a new open; once the floor has
/// passed the next release pays (review I-1).
#[test]
fn a_release_within_the_floor_of_the_last_one_is_refused() {
    let id = 30_900_042;
    let mut c = free_archer(id, 1, 1_000_000);
    let monster = c.w.monster_actor();
    open_and_release(&mut c, id, Some(monster));
    assert_eq!(
        c.count(ARROW_ITEM),
        9,
        "vacuum guard: the first release paid"
    );
    // A new open in the next tick and its release in the tick after: 100 ms after the release.
    c.send(targeted(CASTING, id, monster));
    assert!(c.unit().combat.open_cast.is_some(), "opened again");
    let refused = {
        let view = c.w.instance.view();
        let placed = c.w.instance.player(c.p).unwrap();
        ro_game::magic::on_release(
            &view,
            c.p,
            placed,
            ArrowRelease {
                skill_id: id,
                target: Some((monster, ReplicationType::AiRep)),
            },
            c.w.clock_now() + Duration::from_millis(50),
        )
    };
    assert_eq!(
        result_of(&refused),
        Some(Some(SkillFailedType::UnknowFailed)),
        "within the floor"
    );
    release(&mut c, id, Some(monster));
    assert_eq!(c.unit().mana, 3336 - 35, "no second MP");
    assert_eq!(c.count(ARROW_ITEM), 9, "no second arrow");
    // After the floor.
    c.wait(ARCHERY_RELEASE_FLOOR);
    c.send(targeted(CASTING, id, monster));
    release(&mut c, id, Some(monster));
    assert_eq!(c.count(ARROW_ITEM), 8, "the floor has passed");
}

/// An arrow skill needs its open cast whatever its cast time (review I-2): an instant arrow row
/// (`CastTime` 0, below `CastBarFromCastTime`) released without its c2s 0x19 phase 1 is refused
/// with a violation and nothing charged.
#[test]
fn an_instant_arrow_skill_released_without_its_open_is_refused() {
    let id = 30_900_043;
    let (mut base, effects) = rows::paladin_arrow(id, 1, 100, 35, 0.0);
    base.cast_time = RawCastTime(0.0);
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    c.give(0, ARROW_ITEM, 10, 9_000_002);
    let monster = c.w.monster_actor();
    let effects = {
        let view = c.w.instance.view();
        let placed = c.w.instance.player(c.p).unwrap();
        ro_game::magic::on_release(
            &view,
            c.p,
            placed,
            ArrowRelease {
                skill_id: id,
                target: Some((monster, ReplicationType::AiRep)),
            },
            c.w.clock_now(),
        )
    };
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects), "a release the client never sends");
    release(&mut c, id, Some(monster));
    c.w.step();
    assert_eq!(c.unit().mana, 3336);
    assert_eq!(c.count(ARROW_ITEM), 10);
    assert_eq!(c.monster_hp(), 20_000);
}

/// The release reaches `ArrowReachCm` (55 m) flat, never widened by the cast-bar landing factor, at
/// whatever target it names (review I-3): opened at the monster, a release at an enemy 54.99 m away
/// pays, one at 55.01 m is refused with `failed_type` 1 and charges nothing.
#[test]
fn the_release_reaches_55_m_and_no_farther() {
    for (east, lands) in [(5499.0_f32, true), (5501.0_f32, false)] {
        let id = 30_900_044;
        let mut c = free_archer(id, 1, 20_000);
        // The caster stands 300 cm east of the monster; the enemy `east` cm beyond the caster.
        let target = enemy(&mut c, 8, 300.0 + east);
        let monster = c.w.monster_actor();
        c.send(targeted(CASTING, id, monster));
        c.wait(CAST_TIME);
        let expected = if lands {
            None
        } else {
            Some(SkillFailedType::RangeFailed)
        };
        assert_eq!(
            result_of(&judge_release_at(&c, id, target)),
            Some(expected),
            "{east} cm"
        );
        let actor = c.w.instance.player(target).unwrap().player.actor_id.get();
        c.w.send(
            CASTER,
            TcpMessage::ServerPlayerMagicAttackArrowTargeted(
                ro_protocol::tcp::ServerPlayerMagicAttackArrowTargeted {
                    skill_id: id,
                    target_actor_id: actor,
                    target_realm: ReplicationType::PlayerRep,
                },
            ),
        );
        c.w.step();
        let paid = c.count(ARROW_ITEM) == 9;
        assert_eq!(paid, lands, "{east} cm: paid");
        assert_eq!(c.unit().mana == 3336 - 35, lands, "{east} cm: MP");
    }
}

/// On the wire, a second release of one cast in the same tick is answered by an s2c 0x20 refusal
/// alone: one s2c 0x21, one success, one refusal (review I-1).
// covers: tcp:0x21:server_player_magic_attack_arrow_targeted
#[tokio::test]
async fn a_second_release_in_one_tick_is_answered_by_one_refusal() {
    let id = 30_900_045;
    let skills = vec![rows::paladin_arrow(id, 5, 100, 35, 0.0)];
    let (mut h, npc, _jobs) = crate::wire::caster_and_monster(1_000_000, skills).await;
    crate::wire::give(&mut h, 0, ARROW_ITEM, 10, 9_000_002);
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    h.send_tcp(TcpMessage::SkillCast(targeted(CASTING, id, actor)));
    let _ = h.tcp.drain().await;
    h.clock.advance(CAST_TIME);
    for _ in 0..2 {
        h.inbound
            .try_send(ro_game::instance::InstanceInput::Tcp {
                character: h.character,
                admission: h.admission,
                msg: release_msg(id, Some(actor)),
            })
            .unwrap();
    }
    h.tick();
    let msgs = h.tcp.drain().await;
    let applies = msgs
        .iter()
        .filter(|m| matches!(m, TcpMessage::MagicAttackArrowApply(_)))
        .count();
    let results: Vec<bool> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::MagicAttackResult(r) => Some(r.is_success),
            _ => None,
        })
        .collect();
    assert_eq!(applies, 1, "{msgs:?}");
    assert_eq!(results, [true, false], "{msgs:?}");
}

/// A player that sits down between the open and the release stands up at the release: an accepted
/// release is the landing of the opened cast (Task 29's `stand_up_for_cast`, a registered guess;
/// Task 25b rebase onto Task 29).
#[test]
fn a_release_stands_a_sitting_archer_up_first() {
    use ro_game::posture::Posture;
    let id = 30_900_046;
    let mut c = free_archer(id, 1, 1_000_000);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, id, monster));
    c.wait(CAST_TIME);
    c.w.send(
        CASTER,
        TcpMessage::SitDownRequest(ro_protocol::tcp::SitDownRequest {}),
    );
    c.w.step();
    assert_eq!(c.unit().posture, Posture::Sitting, "vacuum guard: it sits");
    assert!(
        c.unit().combat.open_cast.is_some(),
        "the cast is still open"
    );
    release(&mut c, id, Some(monster));
    assert_eq!(c.count(ARROW_ITEM), 9, "the release was accepted");
    assert_eq!(c.unit().posture, Posture::Standing, "stood up first");
}
