//! Death Valley's Deathmatch mode in the instance (official guide F 20151, K410 (16)): an attached death match of the
//! open zone. Whoever is here when it begins does not take part; whoever enters plays a prepared character: its stay
//! is detached at the entry, it lies dead to choose one, casts nothing and is nobody's target until it did, and its
//! prepared character has no premium. The end takes the run away.

use ro_game::event::free_for_all::character_swap::{CharacterChoice, Sex};
use ro_game::event::side::EventSide;
use ro_game::premium::Premiums;

use super::*;

const DEATH_VALLEY: EventId = EventId(-110);
const SWORD: i32 = 110_010_041;
const POTION: i32 = 389_020_000;

/// The mode as an attached death match of the test zone, with the level 85 warrior of set 1.
fn valley_content() -> Content {
    let mut mode = definition(
        DEATH_VALLEY,
        "death_valley_deathmatch",
        "deathmatch",
        "attach",
    );
    mode.configuration = format!(
        r#"{{"level_path": "{}", "character_level": 85, "open_zone": true}}"#,
        common::DORION_LEVEL
    );
    mode.duration_minutes = None;
    mode.winning_score = None;
    common::content_builder(common::dorion())
        .item(item_rows::plain_item(SWORD))
        .item(ro_content::Item {
            countable: 1,
            ..item_rows::plain_item(POTION)
        })
        .deathmatch_character(prepared::warrior(SWORD, &[(POTION, 0, 500)], &[]))
        .events(EventRows {
            definitions: vec![mode],
            ..EventRows::default()
        })
        .build()
        .unwrap()
}

async fn valley() -> Scene {
    let content = valley_content();
    let setup = RunSetup::attached(
        &content,
        DEATH_VALLEY,
        EventRunId(3),
        None,
        RunMemory::default(),
    )
    .unwrap();
    assert!(
        matches!(&setup.config, EventConfig::Deathmatch(config) if config.open_zone),
        "vacuum guard: {:?}",
        setup.config
    );
    let stage = Stage {
        content: Some(content),
        recorder: None,
        serials: true,
    };
    let mut s = scene_with(Script::default(), false, setup, stage).await;
    s.h.ack();
    s
}

#[tokio::test]
async fn who_enters_death_valley_mode_plays_a_prepared_character() {
    let mut s = valley().await;
    // Here before the start: no part of the mode (it is sent out where the zone has a town), and nothing detached.
    let viewer = s.h.viewer;
    let before = s.h.instance.player(viewer).unwrap().player.character;
    let run = s.h.instance.event_run(HERE).expect("the mode runs here");
    assert!(run.member(before).is_none());
    assert!(!s.h.instance.player(viewer).unwrap().player.is_detached());

    // Who enters now: detached at once, lying dead, out of every fight until it chose.
    let (other, _) = s.h.subject(remote::VIEWER + Vec3::X * 300.0);
    s.h.ack();
    let placed = s.h.instance.player(other).unwrap();
    assert!(placed.player.is_detached());
    assert!(placed.player.is_dead(), "the first spawn lies dead");
    assert_eq!(placed.player.unit.combat.event_side, Some(EventSide::Out));
    let character = placed.player.character;
    assert!(
        s.h.instance
            .event_run(HERE)
            .unwrap()
            .member(character)
            .is_some()
    );

    // The Deathmatch menu: any class of the set; the prepared character lives, fights by the zone's rules and has no
    // premium.
    s.h.instance.event_rpc(
        other,
        EventRpc::Character(CharacterChoice {
            job: prepared::WARRIOR,
            sex: Sex::Male,
        }),
    );
    s.h.ack();
    let placed = s.h.instance.player(other).unwrap();
    assert!(!placed.player.is_dead());
    assert_eq!(placed.player.level, 85);
    assert_eq!(placed.player.premiums, Premiums::default());
    assert_eq!(
        placed.player.unit.combat.event_side, None,
        "the zone's rules"
    );

    // The end takes the run away.
    s.h.input(InstanceInput::Event(EventInput::Detach { run: HERE }));
    s.h.ack();
    assert!(s.h.instance.event_run(HERE).is_none());
}
