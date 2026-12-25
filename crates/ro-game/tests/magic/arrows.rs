//! The projectile leg of an arrow skill (plan Phase 3 Task 25b; G-P3-81; `blk3` R3-06 "projectile
//! leg"; `official-session-mining.md` §13): c2s 0x19 phase 1 opens the cast, c2s 0x21 releases it
//! (paid once, judged at apply), and the arrows land in the next tick, one `GetDamage` each, bounded
//! by the ledger.

use std::time::Duration;

use ro_content::MagicId;
use ro_game::combat::CombatSettings;
use ro_game::combat::attack::fields_of;
use ro_game::combat::stats::player_fields;
use ro_game::effect::Effect;
use ro_game::item::Inventory;
use ro_game::magic::type1::{hit, skill_rows};
use ro_game::magic::type2::{ARROW_RECORD_LIFE, Volley, volley};
use ro_game::magic::{ArrowRelease, OverTimeKind};
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ReplicationType, SkillFailedType};
use ro_protocol::tcp::{
    ServerPlayerMagicAttackArrowNoTarget, ServerPlayerMagicAttackArrowTargeted,
};

use crate::harness::{CASTER, CASTING, Cast, EFFECTING, has_violation, result_of, targeted};
use crate::rows::{self, ARROW_ITEM};
use crate::world::TICK;

/// The cast time of [`rows::paladin_arrow`] (`CastTime` 13 read as tenths of a second).
pub(crate) const CAST_TIME: Duration = Duration::from_millis(1300);

/// c2s 0x21/0x01 of `skill` at the monster actor `target`, or 0x21/0x02 without one.
pub(crate) fn release_msg(skill: i32, target: Option<u64>) -> TcpMessage {
    match target {
        Some(actor) => {
            TcpMessage::ServerPlayerMagicAttackArrowTargeted(ServerPlayerMagicAttackArrowTargeted {
                skill_id: skill,
                target_actor_id: actor,
                target_realm: ReplicationType::AiRep,
            })
        }
        None => {
            TcpMessage::ServerPlayerMagicAttackArrowNoTarget(ServerPlayerMagicAttackArrowNoTarget {
                skill_id: skill,
            })
        }
    }
}

/// Sends the release and runs its tick.
pub(crate) fn release(c: &mut Cast, skill: i32, target: Option<u64>) {
    c.w.send(CASTER, release_msg(skill, target));
    c.w.step();
}

/// Opens the cast of `skill` at the monster, waits its cast time and releases it at `target`.
pub(crate) fn open_and_release(c: &mut Cast, skill: i32, target: Option<u64>) {
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, skill, monster));
    assert!(c.unit().combat.open_cast.is_some(), "the cast opened");
    c.wait(CAST_TIME);
    release(c, skill, target);
}

/// The world of the arrow skill `id` with `need` arrows of `hit_rate`, 35 MP and a 5 s cooldown, ten
/// arrows in the bag and a monster of `hp`.
pub(crate) fn archer(id: i32, need: i32, hit_rate: i32, hp: i32) -> Cast {
    let mut c = Cast::new(vec![rows::paladin_arrow(id, need, hit_rate, 35, 5.0)], hp);
    c.give(0, ARROW_ITEM, 10, 9_000_002);
    c
}

/// The port's damage of `n` arrows of `skill` from the caster on the monster as they are now, drawn
/// one after the other from the caster's streams at the next tick's time.
pub(crate) fn port_volley(c: &Cast, skill: i32, n: usize) -> i32 {
    let view = c.w.instance.view();
    let content = view.content();
    let def = content.magic.get(MagicId(skill)).unwrap();
    let rows = skill_rows(def, &content.magic);
    let settings = CombatSettings::from_mechanics(&content.mechanics);
    let player = &c.w.instance.player(c.p).unwrap().player;
    let mut caster = player_fields(player, &content.items);
    caster.rune_critical_ready_at = player.unit.combat.rune_critical_ready_at;
    let target = fields_of(&view, UnitRef::Npc(c.w.npc)).unwrap();
    let now = c.w.clock_now() + TICK;
    let mut streams = player.unit.streams;
    (0..n)
        .map(|_| {
            hit(&caster, &target, &rows, &mut streams, &settings, now)
                .unwrap()
                .damage
        })
        .sum()
}

/// The arrow hits among `effects`.
fn arrow_hits(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| matches!(e, Effect::SkillHit { arrow: true, .. }))
        .count()
}

/// An arrow skill (`Type1` 2) opens on its c2s 0x19 phase 1 like any cast-bar skill, with nothing
/// charged: gate 0 no longer refuses it (G-P3-81).
#[test]
fn an_arrow_skill_opens_on_its_phase_1_and_charges_nothing() {
    let id = 30_900_021;
    let mut c = archer(id, 3, 100, 20_000);
    let request = targeted(CASTING, id, c.w.monster_actor());
    let effects = c.judge(&request);
    assert!(
        effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })),
        "{effects:?}"
    );
    assert_eq!(result_of(&effects), None, "no s2c 0x20 at the open");
    c.send(request);
    assert!(c.unit().combat.open_cast.is_some());
    assert_eq!(c.unit().mana, 3336);
    assert_eq!(c.count(ARROW_ITEM), 10);
    assert!(c.unit().combat.cooldowns.is_empty());
}

/// The release (c2s 0x21/0x01) pays the MP, all the arrows and the cooldown once (`FlySkillConsume`,
/// `fsd` §10), closes the cast and puts one record per arrow in flight; the arrows land in the next
/// tick, each one `GetDamage` (the port's three consecutive hits, exactly), each consuming its record.
// covers: tcp:0x21:server_player_magic_attack_arrow_targeted
// covers-skill: arrow-hit
#[test]
fn the_release_pays_once_and_its_arrows_land_in_the_next_tick() {
    const HP: i32 = 1_000_000;
    let id = 30_900_022;
    let mut c = archer(id, 3, 100, HP);
    let monster = c.w.monster_actor();
    open_and_release(&mut c, id, Some(monster));
    let now = c.w.clock_now();
    assert_eq!(c.unit().mana, 3336 - 35, "Msp, once");
    assert_eq!(c.count(ARROW_ITEM), 7, "NeedArrow 3, once");
    assert!(
        c.unit().combat.cooldowns.until(MagicId(id), now).is_some(),
        "the cooldown is stamped at the release"
    );
    assert!(c.unit().combat.open_cast.is_none(), "the release closes it");
    assert_eq!(
        c.unit().combat.arrows.len(),
        3,
        "three paid arrows in flight"
    );
    assert_eq!(c.monster_hp(), HP, "nothing lands in the release's tick");
    let expected = port_volley(&c, id, 3);
    assert!(expected > 0, "vacuum guard: the arrows deal damage");
    c.w.step();
    assert_eq!(
        HP - c.monster_hp(),
        expected,
        "three arrows, one GetDamage each"
    );
    assert!(
        c.unit().combat.arrows.is_empty(),
        "each landing consumed its record"
    );
    c.w.step();
    assert_eq!(HP - c.monster_hp(), expected, "a volley lands once");
}

/// A volley lands no more arrows than the caster's ledger still holds for the skill: a record
/// consumed by another landing, an expired record or a volley asking for more than it paid lands
/// nothing more (`guessed (HDKO)`, `Upc:10199-10222`).
#[test]
fn a_volley_lands_no_more_arrows_than_its_ledger_holds() {
    let id = 30_900_023;
    let mut c = archer(id, 3, 100, 1_000_000);
    let monster = c.w.monster_actor();
    open_and_release(&mut c, id, Some(monster));
    let now = c.w.clock_now();
    let caster = UnitRef::Player(c.p);
    let target = UnitRef::Npc(c.w.npc);
    let three = Volley {
        caster,
        magic: MagicId(id),
        target,
        count: 3,
    };
    let landed = |c: &Cast, v: &Volley, at| arrow_hits(&volley(&c.w.instance.view(), v, at));
    assert_eq!(landed(&c, &three, now), 3, "vacuum guard: the paid volley");
    // Another landing of the skill takes one record.
    c.w.apply(vec![Effect::SkillHit {
        attacker: caster,
        target,
        magic: MagicId(id),
        outcome: ro_game::combat::DamageOutcome {
            damage: 0,
            band: Some(ro_game::combat::HitBand::Normal),
            refusal: None,
            drains: Default::default(),
            side: Default::default(),
            mage_magic: false,
        },
        arrow: true,
    }]);
    assert_eq!(landed(&c, &three, now), 2);
    assert_eq!(
        landed(&c, &Volley { count: 5, ..three }, now),
        2,
        "never more"
    );
    assert_eq!(landed(&c, &three, now + ARROW_RECORD_LIFE), 0, "expired");
}

/// A release without an open cast (no c2s 0x19 phase 1) is refused with s2c 0x20 and a violation, and
/// charges nothing.
#[test]
fn a_release_without_an_open_cast_is_refused_and_charges_nothing() {
    let id = 30_900_024;
    let mut c = archer(id, 3, 100, 20_000);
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
    assert!(has_violation(&effects));
    release(&mut c, id, Some(monster));
    c.w.step();
    assert_eq!(c.unit().mana, 3336);
    assert_eq!(c.count(ARROW_ITEM), 10);
    assert!(c.unit().combat.arrows.is_empty());
    assert_eq!(c.monster_hp(), 20_000);
}

/// An arrow skill needs all its arrows (`NeedArrow` pieces of `UseItem`) at its open and at its
/// release: with two of three it does not open, and a release whose arrows went is refused with its
/// MP untouched.
#[test]
fn an_arrow_skill_needs_all_its_arrows_at_the_open_and_the_release() {
    let id = 30_900_025;
    let mut c = Cast::new(vec![rows::paladin_arrow(id, 3, 100, 35, 5.0)], 20_000);
    c.give(0, ARROW_ITEM, 2, 9_000_002);
    let monster = c.w.monster_actor();
    let effects = c.judge(&targeted(CASTING, id, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed)),
        "two arrows of three"
    );
    c.give(1, ARROW_ITEM, 1, 9_000_003);
    c.send(targeted(CASTING, id, monster));
    assert!(c.unit().combat.open_cast.is_some(), "three arrows open it");
    c.wait(CAST_TIME);
    c.player_mut().inventory = Inventory::new();
    c.give(0, ARROW_ITEM, 2, 9_000_004);
    release(&mut c, id, Some(monster));
    c.w.step();
    assert_eq!(c.unit().mana, 3336, "no MP");
    assert_eq!(c.count(ARROW_ITEM), 2, "no arrow");
    assert_eq!(c.monster_hp(), 20_000);
}

/// A release without a target (c2s 0x21/0x02) pays like one with a target and lands nothing
/// (registered guess: the server has no collision to find what an unaimed arrow meets).
// covers: tcp:0x21:server_player_magic_attack_arrow_no_target
#[test]
fn a_release_without_a_target_pays_and_lands_nothing() {
    let id = 30_900_026;
    let mut c = archer(id, 3, 100, 20_000);
    open_and_release(&mut c, id, None);
    assert_eq!(c.unit().mana, 3336 - 35, "Msp");
    assert_eq!(c.count(ARROW_ITEM), 7, "NeedArrow");
    assert!(c.unit().combat.open_cast.is_none());
    c.w.run(Duration::from_millis(500));
    assert_eq!(c.monster_hp(), 20_000, "nothing lands");
}

/// A c2s 0x19 landing of an arrow skill (phase 3 at the end of its cast bar) lands nothing, charges
/// nothing and is answered by nothing: the cast stays open for its release (R3-06 P7 is open).
#[test]
fn a_0x19_landing_of_an_arrow_skill_lands_nothing_and_keeps_the_cast_open() {
    let id = 30_900_027;
    let mut c = archer(id, 3, 100, 20_000);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, id, monster));
    c.wait(CAST_TIME);
    let landing = targeted(EFFECTING, id, monster);
    assert!(c.judge(&landing).is_empty(), "no effect, no reply");
    c.send(landing);
    assert!(c.unit().combat.open_cast.is_some(), "still open");
    c.w.step();
    assert_eq!(c.unit().mana, 3336);
    assert_eq!(c.count(ARROW_ITEM), 10);
    assert_eq!(c.monster_hp(), 20_000);
}

/// The second effect of an arrow skill (`Toxic Touch`: a type-3 poison over time, `TimeDamage` −700
/// over 10 s) lands with its arrow's hit, on the arrow's target.
#[test]
fn the_second_effect_of_an_arrow_lands_with_its_hit() {
    let id = rows::TOXIC_TOUCH;
    let (mut base, mut effects) = rows::paladin_arrow(id, 1, 100, 10, 7.0);
    base.second_effect_type = 3;
    effects.push(rows::vital(id, 1, 0, -700, 0, 10, 6));
    let mut c = Cast::new(vec![(base, effects)], 1_000_000);
    c.give(0, ARROW_ITEM, 10, 9_000_002);
    let monster = c.w.monster_actor();
    open_and_release(&mut c, id, Some(monster));
    assert!(c.w.monster().unit.combat.over_time.is_empty(), "not yet");
    c.w.step();
    assert!(c.monster_hp() < 1_000_000, "the arrow hit");
    let slots = &c.w.monster().unit.combat.over_time;
    assert_eq!(slots.len(), 1, "{slots:?}");
    assert_eq!(slots[0].magic, MagicId(id));
    assert_eq!(slots[0].kind, OverTimeKind::Damage);
    assert_eq!(slots[0].owner, UnitRef::Player(c.p));
}

/// A queued cast of an arrow skill (a monster's `NpcCast`, an item's magic) has no release: it is
/// refused before any landing (registered: an arrow lands only on its c2s 0x21 release).
#[test]
fn a_queued_cast_of_an_arrow_skill_is_refused() {
    let id = 30_900_028;
    let c = archer(id, 1, 100, 20_000);
    let view = c.w.instance.view();
    let pending = ro_game::magic::PendingCast {
        caster: UnitRef::Npc(c.w.npc),
        magic: MagicId(id),
        target: ro_game::magic::CastTarget::Unit(UnitRef::Player(c.p)),
        item_slot: None,
    };
    let effects = ro_game::magic::on_pending(&view, &pending, c.w.clock_now());
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::CastLanding(_) | Effect::AnnounceCast { .. })),
        "{effects:?}"
    );
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
}
