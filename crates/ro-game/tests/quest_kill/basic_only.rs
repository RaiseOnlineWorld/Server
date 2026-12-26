//! A monster that only a basic attack hurts while its event runs: the Snowmen of New Year (Phase 7 Task 6;
//! official, forum topic 31191).

use std::sync::Arc;

use ro_content::ValueStatus;
use ro_content::event::EventRows;
use ro_content::event::definition::EventDefinitionRow;
use ro_db::{EventRunId, RunMemory};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::event::message::{Attach, EventInput, EventReporter};
use ro_game::event::run::{RunKey, RunSetup};
use ro_game::instance::InstanceInput;
use ro_game::unit::UnitRef;
use ro_util::EventId;

use crate::{Hunt, common, hunt};

const SEASON: EventId = EventId(-24);
const RUN: EventRunId = EventRunId(3);

fn season(monster: i32, more: &str) -> RunSetup {
    let event = EventDefinitionRow {
        event: SEASON,
        code: "season".to_owned(),
        name: "Season".to_owned(),
        module: "seasonal".to_owned(),
        room_type: None,
        zone: Some(common::dorion().zone_id),
        run_mode: "attach".to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: None,
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: format!(r#"{{"basic_attack_only": [{monster}]{more}}}"#),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    };
    let content = common::content_builder(common::dorion())
        .events(EventRows {
            definitions: vec![event],
            ..EventRows::default()
        })
        .build()
        .unwrap();
    RunSetup::attached(&content, SEASON, RUN, None, RunMemory::default()).unwrap()
}

/// What `kind` takes from the wolf's health.
fn taken(s: &mut Hunt, kind: DamageKind) -> i32 {
    let health = |s: &Hunt| s.h.instance.npc(s.wolf).unwrap().unit.health;
    let before = health(s);
    let hit = Effect::Damage {
        from: UnitRef::Player(s.viewer()),
        to: UnitRef::Npc(s.wolf),
        amount: 10,
        kind,
        magic: None,
    };
    s.h.instance.apply(&mut vec![hit]);
    before - health(s)
}

#[tokio::test]
async fn only_a_basic_attack_hurts_a_monster_of_the_season() {
    let mut s = hunt().await;
    let monster = s.h.instance.npc(s.wolf).unwrap().template.0;
    assert_eq!(taken(&mut s, DamageKind::Skill), 10, "vacuum guard");
    let (reports, _heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Attach(Box::new(Attach {
        setup: Arc::new(season(monster, "")),
        reports,
    }))));
    s.h.ack();
    assert_eq!(taken(&mut s, DamageKind::Skill), 0);
    assert_eq!(taken(&mut s, DamageKind::OverTime), 0);
    assert_eq!(taken(&mut s, DamageKind::Basic), 10);
    // The rule is the event's: it goes with it.
    s.h.input(InstanceInput::Event(EventInput::Detach {
        run: RunKey::Occurrence(RUN),
    }));
    s.h.ack();
    assert_eq!(taken(&mut s, DamageKind::Skill), 10);
}

/// Recorded: a Snowman loses 20 with every basic hit, whoever strikes.
#[tokio::test]
async fn every_basic_hit_takes_what_the_season_says() {
    let mut s = hunt().await;
    let monster = s.h.instance.npc(s.wolf).unwrap().template.0;
    let (reports, _heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Attach(Box::new(Attach {
        setup: Arc::new(season(monster, r#", "basic_attack_damage": 7"#)),
        reports,
    }))));
    s.h.ack();
    assert_eq!(taken(&mut s, DamageKind::Basic), 7);
    assert_eq!(taken(&mut s, DamageKind::Skill), 0);
}
