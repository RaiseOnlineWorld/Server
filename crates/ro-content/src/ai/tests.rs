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
