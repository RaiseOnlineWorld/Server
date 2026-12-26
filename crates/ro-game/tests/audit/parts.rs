//! The parts the audit names for a loaded skill, and the refusals it takes from the cast's gate 0.

use ro_content::{Content, MagicBase, MagicEffect, MagicId, MagicTrigger, MagicTriggerId};
use ro_game::audit::{Caster, PartKind, SkillAudit, Support, Unit, audit, facts};
use ro_protocol::enums::{
    EMagicTriggerBaseType, EMagicTriggerChargeType, EMagicTriggerExecutionTypes, SkillMoral,
};

use crate::rows;

type Skill = (MagicBase, Vec<MagicEffect>);

/// A classless instant skill `id` of `moral` with the effect types `types`.
pub fn base(id: i32, page: i32, points: i32, moral: SkillMoral, types: (u8, u8)) -> MagicBase {
    rows::base(id, page, points, 0, 0, 0.0, 0.0, 25.0, moral, types, 30, 9)
}

pub fn content(skill: Skill) -> Content {
    crate::world::content(1_000)
        .magic_def(skill.0, skill.1)
        .build()
        .unwrap()
}

fn audited(skill: Skill, caster: Caster) -> SkillAudit {
    let id = skill.0.magic_id;
    let content = content(skill);
    audit(&content, content.magic.get(id).unwrap(), caster)
}

fn kinds(audit: &SkillAudit) -> Vec<(PartKind, Support)> {
    audit.parts.iter().map(|p| (p.kind, p.support)).collect()
}

const ID: i32 = 30_900_100;

#[test]
fn a_potion_heals_and_a_dropped_over_time_part_is_named() {
    let potion = audited(rows::great_health_potion(), Caster::Player);
    assert_eq!(kinds(&potion), [(PartKind::Heal, Support::Built)]);
    assert!(potion.is_whole());
    // An HP potion's direct type takes only the amount at once: what the row gives over time is lost.
    let both = (
        base(ID, 0, 0, SkillMoral::MoralSelf, (3, 0)),
        vec![rows::vital(ID, 111, 100, 500, 0, 10, 0)],
    );
    assert_eq!(
        kinds(&audited(both, Caster::Player)),
        [
            (PartKind::Heal, Support::Built),
            (PartKind::HealOverTime, Support::Inert)
        ]
    );
}

#[test]
fn a_direct_type_without_a_model_is_refused_as_the_cast_refuses_it() {
    // `Repair Hammer`: direct type 35.
    let hammer = audited(
        (
            base(ID, 0, 0, SkillMoral::MoralSelf, (3, 0)),
            vec![rows::vital(ID, 35, 0, 0, 0, 0, 0)],
        ),
        Caster::Player,
    );
    assert_eq!(hammer.refusal, Some("leg_not_built"));
    assert_eq!(
        kinds(&hammer),
        [(PartKind::DirectType(35), Support::Refused)]
    );
}

#[test]
fn the_buffs_of_a_kills_gains_are_built() {
    // The experience boosts (11), the gold foods (16) and the battle points (55) add to a kill beside the
    // recalc (`ro_game::buff::gains`, Phase 4 Task 37, K222).
    for kind in [11, 16, 55] {
        // A row with a value in the columns a gain reads.
        let mut row = rows::buff(ID, kind, 100, 3600);
        if let MagicEffect::Buff(buff) = &mut row {
            buff.experience_percent = 100;
            buff.special_amount = 10;
        }
        let audit = audited(
            (base(ID, 0, 0, SkillMoral::MoralSelf, (4, 0)), vec![row]),
            Caster::Player,
        );
        assert!(audit.is_cast(), "BuffType {kind} is accepted");
        assert_eq!(
            kinds(&audit),
            [(PartKind::Buff(kind), Support::Built)],
            "BuffType {kind}"
        );
    }
}

#[test]
fn a_slow_is_built_on_a_player_and_on_a_monster() {
    let slow = || {
        (
            base(ID, 0, 0, SkillMoral::MoralEnemy, (4, 0)),
            vec![rows::buff(ID, 40, 50, 5)],
        )
    };
    assert_eq!(
        kinds(&audited(slow(), Caster::Player)),
        [
            // The same on a monster: no part of its own (`BuffOnMonster` names a difference).
            (PartKind::Buff(40), Support::Built),
        ]
    );
    // From a monster it lands on players only.
    assert_eq!(
        kinds(&audited(slow(), Caster::Monster)),
        [(PartKind::Buff(40), Support::Built)]
    );
}

#[test]
fn the_unnamed_stun_row_counts_and_another_unnamed_row_does_not() {
    let with_row = |kind| {
        audited(
            (
                base(ID, 0, 0, SkillMoral::MoralEnemy, (3, 0)),
                vec![
                    rows::vital(ID, 1, -50, 0, 0, 0, 0),
                    rows::buff(ID, kind, 100, 3),
                ],
            ),
            Caster::Player,
        )
    };
    assert_eq!(
        kinds(&with_row(47)),
        [
            (PartKind::Damage, Support::Built),
            (PartKind::HiddenStun, Support::Built)
        ]
    );
    assert_eq!(
        kinds(&with_row(5)),
        [
            (PartKind::Damage, Support::Built),
            (PartKind::UnnamedBuff(5), Support::Inert)
        ]
    );
}

/// Phase 6 Task 7b: a party skill lands on the members of the caster's party, so its party part is built.
#[test]
fn a_party_skill_reaches_the_members_of_the_party() {
    let audit = audited(
        (
            base(ID, 0, 0, SkillMoral::MoralPartyAll, (3, 0)),
            vec![rows::vital(ID, 1, 500, 0, 0, 0, 0)],
        ),
        Caster::Player,
    );
    assert_eq!(
        kinds(&audit),
        [
            (PartKind::Heal, Support::Built),
            (PartKind::PartyMembers, Support::Built)
        ]
    );
    assert!(audit.is_whole());
}

#[test]
fn a_monster_never_lands_an_arrow_and_a_set_proc_casts_nothing() {
    assert_eq!(
        audited(rows::rapid_arrow(), Caster::Monster).refusal,
        Some("arrow_skill_of_a_monster")
    );
    let proc = audited(rows::great_health_potion(), Caster::SetProc);
    assert_eq!(proc.refusal, Some("set_proc_not_built"));
    assert_eq!(kinds(&proc), [(PartKind::Heal, Support::Built)]);
    assert!(!proc.is_whole(), "built, and never cast");
}

#[test]
fn a_missing_row_and_a_trigger_are_named() {
    let missing = audited(
        (
            base(ID, 0, 0, SkillMoral::MoralEnemy, (3, 25)),
            vec![rows::vital(ID, 1, -50, 0, 0, 0, 0)],
        ),
        Caster::Player,
    );
    assert_eq!(
        kinds(&missing),
        [
            (PartKind::Damage, Support::Built),
            (PartKind::MissingRow(25), Support::Inert)
        ]
    );
    let skill = rows::superior_impact();
    let id = skill.0.magic_id;
    let content = crate::world::content(1_000)
        .magic_def(skill.0, skill.1)
        .magic_trigger(MagicTrigger {
            base_id: MagicTriggerId(id.0),
            base_type: EMagicTriggerBaseType::try_from(2).unwrap(),
            required_charge_count: 3,
            charge_cooldown: std::time::Duration::from_secs(2),
            resets_on_death: true,
            charge_type: EMagicTriggerChargeType::try_from(2).unwrap(),
            trigger_success_rate: 10_000,
            execution_type: EMagicTriggerExecutionTypes::try_from(4).unwrap(),
            executed_magic: None,
            charge_lifetime: std::time::Duration::from_secs(15),
        })
        .build()
        .unwrap();
    let def = content.magic.get(id).unwrap();
    let audit = audit(&content, def, Caster::Player);
    assert_eq!(
        audit.parts.last().map(|p| (p.kind, p.support)),
        Some((PartKind::ChargeTrigger, Support::Inert))
    );
    assert!(
        facts(&content, def)
            .iter()
            .any(|f| f.unit == Unit::Count && f.value == 3.0)
    );
}

#[test]
fn the_ids_of_the_kinds_are_stable() {
    for (kind, id) in [
        (PartKind::Heal, "heal"),
        (PartKind::Buff(40), "buff-40"),
        (PartKind::BuffOnMonster(40), "buff-40-monster"),
        (PartKind::HiddenStun, "hidden-stun"),
        (PartKind::Warp(20), "warp-20"),
    ] {
        assert_eq!(kind.to_string(), id);
    }
    assert_eq!(MagicId(ID).0, ID);
}

/// The sold items no magic uses up but a service of their own spends (Phase 5 close audit D-7; the shop
/// test's `WITHOUT_A_MAGIC`): the item uses name that service, so the shop page counts only the items
/// that truly have no use.
#[test]
fn the_items_a_service_spends_have_that_use() {
    use ro_game::audit::{ItemUse, SkillsOfItems, item_uses};
    use ro_util::ItemId;
    let items = [
        (389_046_000, ItemUse::SkillTransfer),
        (508_150_105, ItemUse::RuneStone),
        (379_258_000, ItemUse::UpgradeBooster),
        (810_411_200, ItemUse::UpgradeBooster),
    ];
    // Slot code 17: the consumables and the bags, never worn.
    let bag_item = |id: i32| crate::item_rows::def(id, |d| d.item.slot = 17);
    let content = items
        .iter()
        .fold(crate::world::content(1_000), |b, (id, _)| {
            b.item_def(bag_item(*id))
        })
        .build()
        .unwrap();
    let skills = SkillsOfItems::new(&content);
    for (id, expected) in items {
        let def = content.items.get(ItemId(id)).unwrap();
        assert_eq!(item_uses(&content, &skills, def), [expected], "{id}");
    }
    // Vacuum guard: a plain item of no service has no use.
    let plain = bag_item(900_000_001);
    assert_eq!(item_uses(&content, &skills, &plain), []);
}
