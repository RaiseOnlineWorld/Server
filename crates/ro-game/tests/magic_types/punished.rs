//! The punishments of Phase 8 Task 19 that stop a fight and a teleport (G-P8-56, G-P8-70): kind 5
//! (`AttackAndSkillPunishment`, written by `/DisableAttack`) refuses the basic attack and the casts, kind 9
//! (`TeleportPunishment`, the jail's) the skills and scrolls that move the caster and a member's summon. The
//! instance asks the rows World handed over (`InstanceInput::Punished`), in memory (K171); a lift is World
//! handing over the rows without it. Each test does the same thing after the lift, so it fails when the
//! check is taken out.

use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::combat::validate::AttackRefusal;
use ro_game::effect::Effect;
use ro_game::instance::InstanceInput;
use ro_game::moderation::punishment::Punishments;
use ro_game::punished_action::PunishedAction;
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::world::AdmissionId;
use ro_protocol::enums::{EPunishmentTypes as Kind, ReplicationType, SkillFailedType, SkillMoral};
use ro_protocol::tcp::BasicAttackRequest;

use crate::class_buffs::{STRIKE, arm, cast_at, strike};
use crate::common::{KARUS_TOWN, KARUS_TOWN_RADIUS};
use crate::harness::{CASTER, CASTING, Types, on_self, result_of, targeted};
use crate::party::far_reaching;
use crate::rows::{self, Skill};

/// The refusal of a cast: s2c 0x20 with `failed_type` 0, as every gate but the range.
const REFUSED: Option<Option<SkillFailedType>> = Some(Some(SkillFailedType::UnknowFailed));
/// A cast that passes every gate.
const PASSES: Option<Option<SkillFailedType>> = Some(None);

/// `Teleport` (warp 12: a member comes to the caster) and `Recall` (warp 1: the members go to the caster's
/// point), test rows on the Paladin's free page.
const TELEPORT: i32 = 30_900_506;
const RECALL: i32 = 30_900_509;
/// 10 m and 40 m east of the caster (the harness's Paladin stands 3 m east of the monster).
const NEAR: f32 = 300.0 + 1000.0;
const FAR: f32 = 300.0 + 4000.0;

/// World hands over the rows of `who` (version `version`, its admission's): `kind` from the start of the
/// clock on without an end, as `/DisableAttack` and the jail write it (K293 (1)), or none once it is
/// lifted. The instance takes them at the end of the tick that follows.
fn rows_of(t: &mut Types, who: PlayerId, version: u64, kind: Option<Kind>) {
    let character = t.player(who).character;
    let rows: Vec<PunishmentRow> = kind
        .into_iter()
        .map(|kind| PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(character),
            kind: i16::from(u8::from(kind)),
            starts_at: Timestamp::UNIX_EPOCH,
            ends_at: None,
        })
        .collect();
    let admission = AdmissionId::new(u64::try_from(character.0).unwrap());
    t.w.inbound
        .try_send(InstanceInput::Punished {
            character,
            admission,
            version,
            punishments: Arc::new(Punishments::from_rows(&rows)),
        })
        .unwrap();
    t.w.step();
}

/// The caster's c2s 0x06 at the monster, judged now: its refusal and effects.
fn swing(t: &Types) -> (Option<AttackRefusal>, Vec<Effect>) {
    let request = BasicAttackRequest {
        request_flag: 1,
        target_registry: ReplicationType::AiRep,
        target_actor_id: t.w.monster_actor(),
    };
    let placed = t.w.instance.player(t.p).unwrap();
    let outcome = ro_game::combat::on_request(&t.w.instance.view(), t.p, placed, &request, t.now());
    (outcome.refusal, outcome.effects)
}

/// The notice of the punishment that refused `player`'s `action`.
fn told(player: PlayerId, action: PunishedAction) -> Effect {
    Effect::PunishedNotice { player, action }
}

fn position(t: &Types, id: PlayerId) -> Vec3 {
    t.unit(UnitRef::Player(id)).position
}

/// Kind 5 refuses the basic attack before the interval (no slot) and the cast at the monster with s2c 0x20,
/// each with the client's line of the punishment; nothing lands. After `/UnDisableAttack` both land.
#[test]
fn an_attack_and_a_cast_are_refused_under_kind_5_and_go_after_the_lift() {
    let mut t = Types::new(vec![strike(STRIKE, 300, 0)], None);
    arm(&mut t);
    let p = t.p;
    let monster = t.monster();
    let at_monster = targeted(CASTING, STRIKE, t.w.monster_actor(), ReplicationType::AiRep);
    let notice = told(p, PunishedAction::AttackOrSkill);
    assert_eq!(swing(&t).0, None, "vacuum guard: it swings");
    rows_of(&mut t, p, 1, Some(Kind::AttackAndSkillPunishment));
    assert_eq!(
        swing(&t),
        (Some(AttackRefusal::Punished), vec![notice.clone()])
    );
    assert!(
        !AttackRefusal::Punished.uses_slot(),
        "no interval slot used"
    );
    let effects = t.judge(&at_monster);
    assert_eq!(result_of(&effects), REFUSED);
    assert!(effects.contains(&notice), "{effects:?}");
    let health = t.unit(monster).health;
    t.w.attack(CASTER);
    t.w.step();
    t.send(at_monster.clone());
    assert_eq!(t.unit(monster).health, health, "nothing lands");
    assert_eq!(t.me().combat.last_basic_hit_at, None, "no swing stamped");
    // `/UnDisableAttack`: World hands over the rows without it.
    rows_of(&mut t, p, 2, None);
    assert_eq!(swing(&t).0, None);
    let effects = t.judge(&at_monster);
    assert_eq!(result_of(&effects), PASSES);
    assert!(!effects.contains(&notice));
    t.send(at_monster);
    assert!(t.unit(monster).health < health, "the strike lands");
}

/// Which kinds refuse the basic attack: 5 and 24 (everything but the login) do, 9 does not.
#[test]
fn only_kinds_5_and_24_refuse_the_basic_attack() {
    for (kind, refused) in [
        (Kind::AttackAndSkillPunishment, true),
        (Kind::PunishmentAll, true),
        (Kind::TeleportPunishment, false),
    ] {
        let mut t = Types::new(Vec::new(), None);
        let p = t.p;
        rows_of(&mut t, p, 1, Some(kind));
        let expected = refused.then_some(AttackRefusal::Punished);
        assert_eq!(swing(&t).0, expected, "{kind:?}");
    }
}

/// Kind 5 refuses skills, not the use of an item that is no attack (the dispel), as a rider's (K329, K364
/// (1)). The use of an item that is an attack (the sleeping potion at the monster, `MoralEnemy`) is refused
/// with the client's line of the punishment; it passes before the punishment.
#[test]
fn a_harmless_item_goes_under_kind_5_and_an_offensive_one_does_not() {
    let mut t = Types::new(
        vec![
            rows::dispel_item(),
            rows::sleeping_potion(),
            strike(STRIKE, 300, 0),
        ],
        None,
    );
    t.give(0, rows::DISPEL_ITEM_USE, 1);
    t.give(1, rows::SLEEPING_POTION_USE, 1);
    let p = t.p;
    let potion = targeted(
        CASTING,
        rows::SLEEPING_POTION,
        t.w.monster_actor(),
        ReplicationType::AiRep,
    );
    assert_eq!(
        result_of(&t.judge(&potion)),
        PASSES,
        "vacuum guard: unpunished, the potion goes"
    );
    rows_of(&mut t, p, 1, Some(Kind::AttackAndSkillPunishment));
    let at_monster = targeted(CASTING, STRIKE, t.w.monster_actor(), ReplicationType::AiRep);
    assert_eq!(result_of(&t.judge(&at_monster)), REFUSED, "vacuum guard");
    let effects = t.judge(&potion);
    assert_eq!(result_of(&effects), REFUSED);
    assert!(
        effects.contains(&told(p, PunishedAction::AttackOrSkill)),
        "{effects:?}"
    );
    assert_eq!(
        result_of(&t.judge(&on_self(CASTING, rows::DISPEL_ITEM))),
        PASSES
    );
}

/// Kind 9 refuses a warp of the caster (the blink) and a teleport scroll (`Friend Teleport Scroll`) with
/// s2c 0x20 and the client's line of the punishment: the caster stays and keeps its scroll. After the lift
/// both go.
#[test]
fn warps_and_teleport_scrolls_are_refused_under_kind_9_and_go_after_the_lift() {
    let mut t = Types::new(vec![rows::blink_mount(), rows::friend_teleport()], None);
    t.give(0, rows::FRIEND_TELEPORT_USE, 1);
    let p = t.p;
    let friend = t.friend(8, FAR);
    let actor = t.player(friend).actor_id.get();
    let to_friend = targeted(
        CASTING,
        rows::FRIEND_TELEPORT,
        actor,
        ReplicationType::PlayerRep,
    );
    let blink = on_self(CASTING, rows::BLINK_MOUNT);
    let notice = told(p, PunishedAction::Teleport);
    rows_of(&mut t, p, 1, Some(Kind::TeleportPunishment));
    let from = t.me().position;
    for cast in [&blink, &to_friend] {
        let effects = t.judge(cast);
        assert_eq!(result_of(&effects), REFUSED, "{}", cast.skill_id);
        assert!(effects.contains(&notice), "{}: {effects:?}", cast.skill_id);
        t.send(cast.clone());
    }
    assert_eq!(t.me().position, from, "no move");
    assert_eq!(t.count(rows::FRIEND_TELEPORT_USE), 1, "the scroll is kept");
    // Vacuum guard: lifted, both go.
    rows_of(&mut t, p, 2, None);
    t.cast_self(rows::BLINK_MOUNT);
    assert!(t.me().position.distance(from) > 1000.0, "the blink goes");
    t.w.run(Duration::from_secs(2));
    t.send(to_friend);
    assert_eq!(t.me().position, t.player(friend).unit.position);
    assert_eq!(t.count(rows::FRIEND_TELEPORT_USE), 0, "the scroll is used");
}

/// A member under kind 9 is not summoned (`Teleport`: refused before any charge, and the caster hears
/// nothing of another's punishment) and stays when the party is recalled, while the other member goes to
/// the town. After the lift the summon brings it.
#[test]
fn a_teleport_punished_member_is_neither_summoned_nor_recalled() {
    let teleport: Skill = (
        far_reaching(TELEPORT, 5, SkillMoral::MoralParty, (8, 0)),
        vec![rows::warp(TELEPORT, 12, 50_008)],
    );
    let recall: Skill = (
        far_reaching(RECALL, 400, SkillMoral::MoralPartyAll, (8, 0)),
        vec![rows::warp(RECALL, 1, 50_008)],
    );
    let mut t = Types::new(vec![teleport, recall], None);
    let me = t.p;
    let held = t.friend(8, FAR);
    let free = t.friend(9, NEAR);
    t.party(&[me, held, free]);
    rows_of(&mut t, held, 1, Some(Kind::TeleportPunishment));
    let mana = t.me().mana;
    let held_at = position(&t, held);
    let actor = t.player(held).actor_id.get();
    let effects = t.judge(&targeted(
        CASTING,
        TELEPORT,
        actor,
        ReplicationType::PlayerRep,
    ));
    assert_eq!(result_of(&effects), REFUSED);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::PunishedNotice { .. })),
        "{effects:?}"
    );
    cast_at(&mut t, TELEPORT, held);
    assert_eq!(position(&t, held), held_at, "not summoned");
    assert_eq!(t.me().mana, mana, "nothing charged");
    t.send(on_self(CASTING, RECALL));
    let away = (position(&t, free) - KARUS_TOWN).truncate().length();
    assert!(away <= KARUS_TOWN_RADIUS, "the other member goes: {away}");
    assert_eq!(position(&t, held), held_at, "not recalled");
    assert_eq!(t.me().mana, mana - 400);
    // Vacuum guard: lifted, the summon brings it.
    rows_of(&mut t, held, 2, None);
    cast_at(&mut t, TELEPORT, held);
    assert_eq!(position(&t, held), t.me().position);
}
