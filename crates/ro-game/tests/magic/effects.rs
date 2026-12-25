//! The effect types of a landing (`magst` §3.1–§3.3): potions, heals and over-time slots, the hidden
//! stun row, area targets, the arrow ledger, a monster's cast and the triggers.

use std::time::{Duration, Instant};

use ro_content::{MagicId, MagicTrigger, MagicTriggerId};
use ro_game::effect::Effect;
use ro_game::magic::Charges;
use ro_game::magic::trigger::ChargeOutcome;
use ro_game::magic::type2::ArrowLedger;
use ro_game::unit::UnitRef;
use ro_protocol::enums::{
    EMagicTriggerBaseType, EMagicTriggerChargeType, EMagicTriggerExecutionTypes, SkillFailedType,
    SkillMoral,
};

use crate::harness::{CASTING, Cast, every_skill, flatten, on_self, result_of, targeted};
use crate::rows::{self, GREAT_HEALTH_POTION, HEALTH_POTION_ITEM};

/// A potion's c2s 0x19 lands at once (`CastTime` 5: no cast bar, as the official potions), heals by
/// its `FirstDamage` up to the maximum and consumes one piece; an item's use
/// ([`Effect::CastItemMagic`] naming the stack) casts the magic in the next tick, whose landing
/// consumes one piece of that stack, once.
// covers-skill: heal
#[test]
fn potion_use_heals_through_its_magic() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(0, HEALTH_POTION_ITEM, 10, 9_000_001);
    c.player_mut().unit.health = 3000;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.unit().health, 3800, "+800");
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9);
    // The bag path: nothing in apply; the magic lands in the next tick and consumes its piece.
    c.wait(Duration::from_secs(3));
    c.player_mut().unit.health = 1000;
    let caster = UnitRef::Player(c.p);
    c.w.apply(vec![Effect::CastItemMagic {
        caster,
        magic: MagicId(GREAT_HEALTH_POTION),
        at: ro_game::item::SlotRef::new(ro_game::item::Container::Inventory, 0).unwrap(),
    }]);
    assert_eq!(c.unit().health, 1000, "nothing in apply");
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9, "nothing paid in apply");
    c.w.step();
    assert_eq!(c.unit().health, 1800);
    assert_eq!(c.count(HEALTH_POTION_ITEM), 8, "one piece, once");
}

/// A potion refused by the normal potion lock is answered with s2c 0x20 `is_success` 0,
/// `failed_type` 0 (official session: 4 + 3 refused potion casts, never `UseItemError`; all inside
/// the cooldown, `official-session-mining.md` "Potion refusals re-examined"), and nothing is
/// consumed.
#[test]
fn potion_inside_its_cooldown_is_refused_as_captured() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.give(0, HEALTH_POTION_ITEM, 10, 9_000_001);
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.count(HEALTH_POTION_ITEM),
        9,
        "vacuum guard: the first landed"
    );
    let effects = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(!flatten(&effects).iter().any(|e| matches!(
        e,
        Effect::SendItemRpc { .. } | Effect::ItemTxnNoticed { .. }
    )));
    let msg = ro_game::magic::records::cast_result(
        MagicId(GREAT_HEALTH_POTION),
        Some(SkillFailedType::UnknowFailed),
    );
    let ro_protocol::TcpMessage::MagicAttackResult(r) = msg else {
        panic!()
    };
    assert_eq!(
        (r.is_success, r.failed_type),
        (false, SkillFailedType::UnknowFailed)
    );
    assert_eq!(r.skill_no, GREAT_HEALTH_POTION);
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.count(HEALTH_POTION_ITEM),
        9,
        "the refused one kept its piece"
    );
}

/// A damage-over-time row: the slot steps first after 0.5 s, then every `DotStepMs` (2 s) on the server's
/// clock, with the owner's credit; the last step removes it.
// covers-skill: damage-over-time
#[test]
fn heal_and_dot_tick_on_the_server_clock() {
    // A curse of the caster: TimeDamage −1000 over 10 s (5 steps), element 0, instant, enemy.
    let id = 30_900_001;
    let base = rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![(base, vec![rows::vital(id, 1, 0, -1000, 0, 10, 0)])],
        100_000,
    );
    let monster = c.w.monster_actor();
    c.player_mut()
        .skill_bar
        .push(ro_game::player::SkillShortcut {
            column: 0,
            slot: 9,
            fill: [0, 0],
            skill: id,
        });
    // The monster's own regeneration (Task 29) is stopped: only the steps change its HP here.
    let key = c.w.npc;
    c.w.instance.npc_mut(key).unwrap().unit.next_regen_at = None;
    c.send(targeted(CASTING, id, monster));
    assert_eq!(c.monster_hp(), 100_000, "no step at once");
    let slots = c.w.monster().unit.combat.over_time.clone();
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].ticks_left, 5);
    let per = slots[0].per_tick;
    assert!(per > 0);
    c.wait(Duration::from_millis(450));
    assert_eq!(c.monster_hp(), 100_000, "0.45 s");
    c.wait(Duration::from_millis(50));
    assert_eq!(c.monster_hp(), 100_000 - per, "0.5 s: one step");
    c.wait(Duration::from_secs(8));
    assert_eq!(c.monster_hp(), 100_000 - 5 * per, "five steps");
    assert!(c.w.monster().unit.combat.over_time.is_empty());
}

/// A kill by an over-time step credits the slot's owner (D-4: the damage list takes the step).
#[test]
fn dot_kill_credits_the_slot_owner() {
    let id = 30_900_002;
    let base = rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![(base, vec![rows::vital(id, 1, 0, -20_000, 0, 20, 0)])],
        30,
    );
    let monster = c.w.monster_actor();
    c.player_mut()
        .skill_bar
        .push(ro_game::player::SkillShortcut {
            column: 0,
            slot: 9,
            fill: [0, 0],
            skill: id,
        });
    c.send(targeted(CASTING, id, monster));
    c.wait(Duration::from_millis(2050));
    assert!(!c.w.monster().is_alive(), "the first step kills");
    let attackers: Vec<UnitRef> = c.w.monster().ledger.attackers().collect();
    assert_eq!(attackers, vec![UnitRef::Player(c.p)]);
    assert_eq!(
        c.w.monster().ledger.loot_owner_mode0(),
        Some(c.p),
        "the owner of the slot owns the kill"
    );
}

/// The type-4 stun row a type-3 skill does not name is found by `magic_id`; with its chance (the
/// skill's `SuccessRate` as a percent) it puts a stun entry on the victim (Task 28) that fills its
/// freeze slot for its duration; a frozen caster cannot cast (review m-3).
// covers-skill: hidden-stun
#[test]
fn stun_row_is_found_by_magic_id_and_stops_casts_for_its_duration() {
    let id = 30_900_003;
    let base = rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![
            (
                base,
                vec![
                    rows::vital(id, 1, -10, 0, 0, 0, 3),
                    rows::buff(id, 47, 100, 3),
                ],
            ),
            rows::sprint(),
        ],
        100_000,
    );
    let monster = c.w.monster_actor();
    c.player_mut()
        .skill_bar
        .push(ro_game::player::SkillShortcut {
            column: 0,
            slot: 9,
            fill: [0, 0],
            skill: id,
        });
    c.send(targeted(CASTING, id, monster));
    let now = c.w.clock_now();
    let stun =
        c.w.monster()
            .unit
            .buffs
            .get(ro_game::buff::BuffType::STUN)
            .copied();
    assert_eq!(stun.expect("stunned").ends_at - now, Duration::from_secs(3));
    let until = c.w.monster().unit.speed.freeze.expect("frozen").until;
    assert_eq!(until - now, Duration::from_secs(3));
    // A stunned caster cannot cast: its stun entry is the action lock (review I-1).
    let me = ro_game::unit::UnitRef::Player(c.p);
    c.player_mut().unit.buffs.apply(ro_game::buff::Buff {
        magic: ro_content::MagicId(id),
        kind: ro_game::buff::BuffType::STUN,
        ends_at: now + Duration::from_secs(3),
        caster: me,
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    });
    let effects = c.judge(&on_self(CASTING, rows::SPRINT_112));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    c.wait(Duration::from_secs(3));
    let effects = c.judge(&on_self(CASTING, rows::SPRINT_112));
    assert_eq!(result_of(&effects), Some(None), "the stun ended");
}

/// A type-3 skill `id` of 10 damage at an enemy whose type-4 row `hidden` (`BuffType` `kind`, `edit`) no effect
/// type names, cast once at the monster.
fn cast_with_hidden(
    id: i32,
    kind: i32,
    seconds: u32,
    edit: fn(&mut ro_content::MagicType4),
) -> Cast {
    let base = rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (3, 0),
        100,
        9,
    );
    let ro_content::MagicEffect::Buff(mut hidden) = rows::buff(id, kind, 100, seconds) else {
        unreachable!()
    };
    edit(&mut hidden);
    let mut c = Cast::new(
        vec![(
            base,
            vec![
                rows::vital(id, 1, -10, 0, 0, 0, 3),
                ro_content::MagicEffect::Buff(hidden),
            ],
        )],
        100_000,
    );
    let monster = c.w.monster_actor();
    c.player_mut()
        .skill_bar
        .push(ro_game::player::SkillShortcut {
            column: 0,
            slot: 9,
            fill: [0, 0],
            skill: id,
        });
    c.send(targeted(CASTING, id, monster));
    assert!(c.monster_hp() < 100_000, "vacuum guard: the skill hit");
    c
}

/// RE B5/SK-5 (verified: `BuffType` 7 is a stat buff): the hidden row of `Marauder` and `Ripper` (`MaxHPPct`
/// 105 for 300 s, no stat) lands on its caster once the skill hit, +5 % of its maximum HP (guessed: "Gains
/// HP"); the monster gets nothing.
#[test]
fn the_hidden_stat_row_of_marauder_and_ripper_lands_on_the_caster() {
    use ro_game::buff::BuffType;
    let id = 30_900_004;
    let mut c = Cast::new(Vec::new(), 100_000);
    let before = c.player_mut().unit.max_health;
    assert!(before >= 1000, "vacuum guard: {before}");
    let c = cast_with_hidden(id, 7, 300, |r| r.maximum_health_percent = 105);
    let buff = c
        .unit()
        .buffs
        .get(BuffType::STATS)
        .copied()
        .expect("on the caster");
    assert_eq!(buff.ends_at - c.w.clock_now(), Duration::from_secs(300));
    assert!(!buff.debuff);
    assert_eq!(buff.applied.max_health, before * 5 / 100);
    assert!(c.w.monster().unit.buffs.get(BuffType::STATS).is_none());
}

/// RE B5/SK-5 (verified: `BuffType` 2 is a defence row): the hidden row of `ClanBoss` 29951059 (`ACPct` 90 for 90
/// s) lowers the defence of each victim (guessed from its sign); the shield passives' hidden rows above
/// neutral (`ACPct` 110, `Guard`) land nothing.
#[test]
fn a_hidden_defence_down_row_lands_on_the_victim_and_a_passive_one_nowhere() {
    use ro_game::buff::BuffType;
    let c = cast_with_hidden(30_900_005, 2, 90, |r| r.defense_percent = 90);
    let buff =
        c.w.monster()
            .unit
            .buffs
            .get(BuffType::DEFENCE)
            .copied()
            .expect("on the victim");
    assert!(buff.debuff);
    assert_eq!(buff.applied.defence_percent, -10);
    assert!(c.unit().buffs.get(BuffType::DEFENCE).is_none());
    let c = cast_with_hidden(30_900_006, 2, 20, |r| r.defense_percent = 110);
    assert!(c.w.monster().unit.buffs.get(BuffType::DEFENCE).is_none());
    assert!(c.unit().buffs.get(BuffType::DEFENCE).is_none());
}

/// An area skill hits every valid target in its radius once: the monster, not the caster's friend.
#[test]
fn area_skill_hits_every_valid_target_once() {
    let id = 30_900_004;
    // An instant area enemy spell of radius 1000 cm: −100.
    let base = rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        30.0,
        SkillMoral::MoralAreaEnemy,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![(base, vec![rows::vital(id, 1, -100, 0, 1000, 0, 0)])],
        100_000,
    );
    c.player_mut()
        .skill_bar
        .push(ro_game::player::SkillShortcut {
            column: 0,
            slot: 9,
            fill: [0, 0],
            skill: id,
        });
    let friend = c.w.add_player(8, 200.0);
    {
        let p = c.w.instance.player_mut(friend).unwrap();
        p.nation = ro_content::Nation::Karus;
        p.unit.faction = ro_game::unit::Faction(ro_content::Nation::Karus);
    }
    let center = c.w.monster().unit.position;
    let effects = flatten(&c.judge(&crate::harness::at_point(CASTING, id, center)));
    let victims: Vec<UnitRef> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { to, .. } => Some(*to),
            _ => None,
        })
        .collect();
    assert_eq!(
        victims,
        vec![UnitRef::Npc(c.w.npc)],
        "once, the monster only"
    );
}

/// An arrow that arrives at a dead target does nothing and repeats no reward (Review Focus 3).
#[test]
fn projectile_arriving_at_a_dead_target_does_nothing() {
    let mut c = Cast::new(every_skill(), 20);
    let now = c.w.clock_now();
    let caster = UnitRef::Player(c.p);
    c.w.apply(vec![Effect::ArrowsReleased {
        unit: caster,
        magic: MagicId(rows::TRIPPLE_SHOT),
        count: 3,
        expires_at: now + Duration::from_secs(2),
        target: None,
    }]);
    let hit = |damage| Effect::SkillHit {
        attacker: caster,
        target: UnitRef::Npc(c.w.npc),
        magic: MagicId(rows::TRIPPLE_SHOT),
        outcome: ro_game::combat::DamageOutcome {
            damage,
            band: Some(ro_game::combat::HitBand::Normal),
            refusal: None,
            drains: Default::default(),
            side: Default::default(),
            mage_magic: false,
        },
        arrow: true,
    };
    let (h1, h2, h3) = (hit(500), hit(500), hit(500));
    c.w.apply(vec![h1]);
    assert!(!c.w.monster().is_alive(), "the first arrow kills");
    let total = c.w.monster().ledger.total();
    assert_eq!(total, 20, "the kill took the 20 HP it had");
    c.w.apply(vec![h2, h3]);
    assert_eq!(
        c.w.monster().ledger.total(),
        total,
        "arrows 2 and 3 do nothing"
    );
    assert!(
        c.unit().combat.arrows.is_empty(),
        "each landing consumed its record"
    );
}

/// A landing without a paid arrow deals nothing; a volley never deals more than it bought.
#[test]
fn landing_without_a_paid_arrow_deals_nothing() {
    let start = Instant::now();
    let mut ledger = ArrowLedger::default();
    assert!(
        !ledger.land(MagicId(rows::TRIPPLE_SHOT), start),
        "no release"
    );
    ledger.release(
        MagicId(rows::TRIPPLE_SHOT),
        3,
        start + Duration::from_secs(2),
    );
    for _ in 0..3 {
        assert!(ledger.land(MagicId(rows::TRIPPLE_SHOT), start));
    }
    assert!(
        !ledger.land(MagicId(rows::TRIPPLE_SHOT), start),
        "a fourth landing"
    );
    ledger.release(
        MagicId(rows::TRIPPLE_SHOT),
        1,
        start + Duration::from_secs(2),
    );
    assert!(
        !ledger.land(MagicId(rows::RAPID_ARROW), start),
        "another skill's arrow"
    );
    assert!(
        !ledger.land(MagicId(rows::TRIPPLE_SHOT), start + Duration::from_secs(2)),
        "expired"
    );
}

/// A monster's cast takes the same path as a player's (`owner = None`): queued by the AI's
/// [`Effect::NpcCast`], judged and landed in the next tick.
// covers-skill: damage
#[test]
fn monster_cast_takes_the_same_path() {
    let id = 30_900_005;
    let base = rows::base(
        id,
        0,
        0,
        0,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralEnemy,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![(base, vec![rows::vital(id, 1, -50, 0, 0, 0, 0)])],
        20_000,
    );
    let player = UnitRef::Player(c.p);
    let before = c.unit().health;
    c.w.apply(vec![Effect::NpcCast {
        npc: c.w.npc,
        target: player,
        magic: MagicId(id),
    }]);
    c.w.step();
    assert!(c.unit().health < before, "the monster's spell landed");
}

/// The charges of a trigger follow its row: a hit counts after `charge_cooldown_seconds`, the
/// charges must be made within `charge_lifetime_seconds`, the required count fires and clears.
#[test]
fn trigger_charges_follow_the_magic_trigger_rows() {
    let trigger = MagicTrigger {
        base_id: MagicTriggerId(30_154_864),
        base_type: EMagicTriggerBaseType::try_from(2).unwrap(),
        required_charge_count: 3,
        charge_cooldown: Duration::from_secs(2),
        resets_on_death: true,
        charge_type: EMagicTriggerChargeType::try_from(2).unwrap(),
        trigger_success_rate: 10_000,
        execution_type: EMagicTriggerExecutionTypes::try_from(4).unwrap(),
        executed_magic: None,
        charge_lifetime: Duration::from_secs(15),
    };
    let t0 = Instant::now();
    let mut charges = Charges::default();
    assert_eq!(charges.charge(&trigger, t0), ChargeOutcome::Charged(1));
    assert_eq!(
        charges.charge(&trigger, t0 + Duration::from_secs(1)),
        ChargeOutcome::Ignored,
        "inside the 2 s interval"
    );
    assert_eq!(
        charges.charge(&trigger, t0 + Duration::from_secs(2)),
        ChargeOutcome::Charged(2)
    );
    assert_eq!(
        charges.charge(&trigger, t0 + Duration::from_secs(4)),
        ChargeOutcome::Fired
    );
    assert!(charges.is_empty(), "fired: cleared");
    // The lifetime: charges older than 15 s start over.
    assert_eq!(charges.charge(&trigger, t0), ChargeOutcome::Charged(1));
    assert_eq!(
        charges.charge(&trigger, t0 + Duration::from_secs(10)),
        ChargeOutcome::Charged(2)
    );
    assert_eq!(
        charges.charge(&trigger, t0 + Duration::from_secs(16)),
        ChargeOutcome::Charged(1),
        "16 s after the first: a new series"
    );
    charges.clear();
    assert!(charges.is_empty(), "death clears");
}
