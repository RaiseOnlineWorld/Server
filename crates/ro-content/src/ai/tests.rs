//! Unit tests of the AI profiles: the flattened rows and the counts.

use super::*;

fn trigger(configuration: &str, list: &str, to: EnumBehaviorType, distance: f32) -> AiTriggerRow {
    AiTriggerRow {
        configuration: configuration.to_owned(),
        list: list.to_owned(),
        actor_tag: Some("Player".to_owned()),
        to,
        distance_cm: Some(distance),
        line_of_sight: Some(false),
        scan_type: Some(EnumScanType::Dusman),
        message: None,
    }
}

fn parts(triggers: Vec<AiTriggerRow>) -> AiRowParts {
    AiRowParts {
        setting: AiSettingRow {
            row_name: "40021".to_owned(),
            npc_id: NpcId(40021),
            initial_behavior: EnumBehaviorType::Idle,
            melee_distance_cm: 500.0,
            ranged_distance_cm: 1000.0,
            flee_distance_cm: 1000.0,
            leash_cm: Some(7000),
            wander: Wander {
                kind: EnumIdleType::RandomLocation,
                radius_cm: 1500.0,
                delay: RawAiDelay(5.0),
            },
            group: GroupSetting {
                kind: TagTrigerGroup::NoGroup,
                radius_cm: 2000.0,
            },
            consideration_radius_cm: 3500.0,
            attack_requires_line_of_sight: false,
        },
        speeds: vec![(config::IDLE.to_owned(), RawAiSpeed(300.0))],
        triggers,
        skill_wait: None,
        turns: Vec::new(),
        melee_attack_montage_count: 2,
    }
}

#[test]
fn an_empty_idle_trigger_back_to_idle_is_not_aggro() {
    let p = flatten(parts(vec![trigger(
        config::IDLE,
        list::WITHIN,
        EnumBehaviorType::Idle,
        0.0,
    )]));
    assert_eq!(p.aggro, None);
}

#[test]
fn the_nearest_melee_beyond_trigger_is_the_give_up() {
    let p = flatten(parts(vec![
        trigger(
            config::ATTACK_MELEE,
            list::BEYOND,
            EnumBehaviorType::Idle,
            8000.0,
        ),
        trigger(
            config::ATTACK_MELEE,
            list::BEYOND,
            EnumBehaviorType::AttackRanged,
            900.0,
        ),
        trigger(
            config::ATTACK_RANGED,
            list::BEYOND,
            EnumBehaviorType::Idle,
            8000.0,
        ),
    ]));
    assert_eq!(
        p.give_up,
        Some(GiveUp {
            distance_cm: 900.0,
            to: EnumBehaviorType::AttackRanged
        })
    );
    assert!(p.switches_to_ranged());
    assert_eq!(p.ranged_give_up.map(|g| g.distance_cm), Some(8000.0));
}

#[test]
fn aggro_beyond_the_give_up_distance_is_flagged() {
    let p = flatten(parts(vec![
        trigger(
            config::IDLE,
            list::WITHIN,
            EnumBehaviorType::AttackMelee,
            10_000.0,
        ),
        trigger(
            config::ATTACK_MELEE,
            list::BEYOND,
            EnumBehaviorType::Idle,
            5000.0,
        ),
    ]));
    assert!(p.aggro_exceeds_give_up());
    assert_eq!(p.speeds.idle, Some(RawAiSpeed(300.0)));
    assert_eq!(p.speeds.attack_melee, None);
}

#[test]
fn an_empty_beyond_slot_is_no_give_up() {
    // Cunning Harpie 11026: its AttackMelee beyond-distance list holds one all-default element
    // (actor tag `None`, distance 0, to Idle), the same empty slot as the 9 Idle within-lists.
    let empty = |configuration: &str, list: &str| AiTriggerRow {
        actor_tag: Some(EMPTY_ACTOR_TAG.to_owned()),
        scan_type: Some(EnumScanType::Tag),
        ..trigger(configuration, list, EnumBehaviorType::Idle, 0.0)
    };
    let mut aggro = trigger(
        config::IDLE,
        list::WITHIN,
        EnumBehaviorType::AttackMelee,
        10_000.0,
    );
    aggro.actor_tag = Some("PawnAtack".to_owned());
    let p = flatten(parts(vec![
        empty(config::IDLE, list::WITHIN),
        aggro,
        empty(config::ATTACK_MELEE, list::BEYOND),
        trigger(
            config::ATTACK_RANGED,
            list::BEYOND,
            EnumBehaviorType::Idle,
            4800.0,
        ),
    ]));
    assert_eq!(p.aggro.as_ref().map(|a| a.distance_cm), Some(10_000.0));
    assert_eq!(p.give_up, None, "an empty slot is no trigger");
    assert!(!p.aggro_exceeds_give_up());
    assert_eq!(p.ranged_give_up.map(|g| g.distance_cm), Some(4800.0));
    assert_eq!(p.leash_cm, Some(7000));
}

/// A profile of row `row` whose group is `kind`.
fn grouped(row: &str, kind: TagTrigerGroup) -> AiProfile {
    let mut p = parts(Vec::new());
    p.setting.row_name = row.to_owned();
    p.setting.group.kind = kind;
    flatten(p)
}

/// G-P4-81: no row of builds 2026-12-04 and 2026-12-17 is `AisID` or `OtherFamily`; a row of a later
/// build that is one is named, variants included, and `Family` and `NOGroup` rows are not.
#[test]
fn the_group_scopes_no_build_uses_are_named() {
    let table = AiProfileTable::new([
        (NpcId(40021), grouped("40021", TagTrigerGroup::NoGroup)),
        (NpcId(40022), grouped("40022", TagTrigerGroup::Family)),
        (NpcId(40023), grouped("40023", TagTrigerGroup::OtherFamily)),
        (NpcId(40024), grouped("40024", TagTrigerGroup::AisId)),
        (NpcId(40021), grouped("40021_0", TagTrigerGroup::AisId)),
    ]);
    assert_eq!(
        table.len(),
        5,
        "vacuum guard: four templates and one variant"
    );
    assert_eq!(table.unproven_group_scopes(), ["40021_0", "40023", "40024"]);
    let plain = AiProfileTable::new([
        (NpcId(40021), grouped("40021", TagTrigerGroup::NoGroup)),
        (NpcId(40022), grouped("40022", TagTrigerGroup::Family)),
    ]);
    assert!(plain.unproven_group_scopes().is_empty());
}

/// G-P4-81: the boot warns of such a row through `Content::gaps` (`ro-server` boot,
/// `warn_of_content_gaps`), and content without one has no such gap.
#[test]
fn a_group_scope_no_build_uses_is_a_content_gap_the_boot_warns_of() {
    use crate::test_support::ContentBuilder;
    let build = || ContentBuilder::new(ro_util::ClientBuild::new("2026-12-17").unwrap());
    let gap = |content: &crate::Content| {
        content
            .gaps()
            .into_iter()
            .find(|gap| gap.table == "npc_ai_setting")
    };
    let content = build()
        .ai_profile(NpcId(40024), grouped("40024", TagTrigerGroup::AisId))
        .ai_profile(NpcId(40022), grouped("40022", TagTrigerGroup::Family))
        .build()
        .unwrap();
    assert_eq!(
        gap(&content).map(|g| g.rows),
        Some(vec!["40024".to_owned()])
    );
    let content = build()
        .ai_profile(NpcId(40022), grouped("40022", TagTrigerGroup::Family))
        .build()
        .unwrap();
    assert_eq!(gap(&content), None);
}
