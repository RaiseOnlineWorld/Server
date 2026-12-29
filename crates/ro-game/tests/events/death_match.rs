//! The death match room in the instance (Phase 7 Task 17): the character choice through the controller
//! (`sendDeathMatchReset`), its multicast (`sendPlayerDeathMatchInitPacket`), and the board on the PlayerState
//! (`Update_DM_LeaderBoard`).

use metrics_exporter_prometheus::PrometheusBuilder;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;

use super::wire::violations;
use super::*;

const DEATH_MATCH: EventId = EventId(-10);
const SWORD: i32 = 110_010_041;
const POTION: i32 = 389_020_000;
/// The male of the records (catalog `sendDeathMatchReset.gender`, `guessed`).
const MALE: i32 = 0;

/// The events of [`content`] and a death match of level 85 characters: a minute to choose, 15 minutes to fight.
fn death_match_content() -> Content {
    // The room's level must be a level of the zone (`content.zone_map`): the test zone has Dorion's alone.
    room_content(
        &format!(
            r#"{{"level_path": "{}", "character_level": 85}}"#,
            common::DORION_LEVEL
        ),
        vec![set_one_warrior()],
        Vec::new(),
    )
}

/// The warrior of set 1 at level 85, with potions.
fn set_one_warrior() -> ro_content::deathmatch::DeathmatchRow {
    prepared::warrior(SWORD, &[(POTION, 0, 500)], &[])
}

/// The prepared characters of the Snowball War (`DMCharacterData` preset 3, RE P9-129).
const SNOWBALL_SET: i32 = 3;
/// The prepared characters of the 17:00 round at level 65.
const LEVEL_65_SET: i32 = 2;

/// The events of [`content`] and a room event of `configuration` with the prepared characters `rows` and the
/// schedules `schedules`.
fn room_content(
    configuration: &str,
    rows: Vec<ro_content::deathmatch::DeathmatchRow>,
    schedules: Vec<i16>,
) -> Content {
    let mut death_match = definition(DEATH_MATCH, "death_match", "deathmatch", "instance");
    death_match.configuration = configuration.to_owned();
    death_match.preparation_minutes = Some(1);
    death_match.duration_minutes = Some(15);
    death_match.winning_score = Some(1000);
    let builder = common::content_builder(common::dorion())
        .item(item_rows::plain_item(SWORD))
        .item(ro_content::Item {
            countable: 1,
            ..item_rows::plain_item(POTION)
        });
    let builder = rows
        .into_iter()
        .fold(builder, |builder, row| builder.deathmatch_character(row));
    builder
        .events(EventRows {
            definitions: vec![
                definition(WAR, "war", "team_war", "instance"),
                definition(FESTIVAL, "festival", "seasonal", "attach"),
                death_match,
            ],
            schedules: schedules.into_iter().map(daily).collect(),
            ..EventRows::default()
        })
        .build()
        .unwrap()
}

/// A daily schedule `number` of the death match at 17:00.
fn daily(number: i16) -> ro_content::event::schedule::EventScheduleRow {
    ro_content::event::schedule::EventScheduleRow {
        event: DEATH_MATCH,
        schedule_number: number,
        kind: "daily".to_owned(),
        weekday_mask: None,
        start_minute_of_day: Some(1020),
        end_minute_of_day: None,
        start_at_seconds: None,
        interval_minutes: None,
        interval_maximum_minutes: None,
        random_delay_maximum_minutes: None,
        duration_minutes: None,
        valid_from_seconds: None,
        valid_until_seconds: None,
        registration_lead_minutes: None,
        announcement_minutes_before_start: None,
        zone: None,
        channel_scope: "all".to_owned(),
        channel_number: None,
        missed_start: "skip".to_owned(),
        missed_grace_minutes: None,
        is_enabled: true,
        calendar_event_key: None,
        row_status: ValueStatus::Guessed,
    }
}

/// The room of the death match event of `content`, opened for a round of `schedule`.
fn room_setup(content: &Content, schedule: Option<i16>) -> RunSetup {
    let facts = RoomFacts {
        expected: 2,
        schedule,
        ..RoomFacts::default()
    };
    let setup = RunSetup::room(content, DEATH_MATCH, EventRoomRunId(7), facts).unwrap();
    assert!(
        matches!(setup.config, EventConfig::Deathmatch(_)),
        "vacuum guard: {:?}",
        setup.config
    );
    setup
}

/// Both players of the room, the viewer's stay detached, in the minute of the choice; the violations counted.
async fn room() -> (Scene, metrics_exporter_prometheus::PrometheusHandle) {
    room_of(death_match_content(), None).await
}

/// [`room`] with the death match event of `content`, opened for a round of `schedule`.
async fn room_of(
    content: Content,
    schedule: Option<i16>,
) -> (Scene, metrics_exporter_prometheus::PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let setup = room_setup(&content, schedule);
    let stage = Stage {
        content: Some(content),
        recorder: Some(&recorder),
        serials: true,
    };
    let mut s = scene_with(Script::default(), true, setup, stage).await;
    let viewer = s.h.viewer;
    s.h.instance.player_mut(viewer).unwrap().detach();
    (s, metrics)
}

impl Scene {
    fn choose(&mut self, job: i32, gender: i32) {
        let call = ue_client::call(
            &pc::SendDeathMatchResetParams {
                job_id: Some(job),
                gender: Some(gender),
            },
            &udp::MMO_PLAYER_CONTROLLER_C,
        );
        let channel = self.h.pc_channel();
        let bunch = self.h.client.actor_calls(channel, true, &[call]);
        self.h.send(&[bunch]);
        self.h.ack();
    }
}

/// A job of the room's set makes the viewer play its prepared character, and the pawn's multicast names the
/// choice; a job the room does not offer is a violation and changes nothing, and a gender that names no sex is
/// a malformed request.
// covers: rpc:MMOPlayerController_C.sendDeathMatchReset rpc:ModularPlayerCharacter_C.sendPlayerDeathMatchInitPacket
#[tokio::test]
async fn a_player_of_a_death_match_plays_the_character_it_picks() {
    let (mut s, metrics) = room().await;
    let viewer = s.h.viewer;
    let own_level = s.h.instance.player(viewer).unwrap().player.level;
    assert_ne!(
        own_level, 85,
        "vacuum guard: the own character is no level 85"
    );
    let pawn_channel = s.h.pawn_channel();
    let mark = s.h.client.delivered.len();
    let told = |s: &Scene| {
        s.h.calls_since::<pawn::SendPlayerDeathMatchInitPacketParams>(mark, pawn_channel)
            .into_iter()
            // The engine leaves out a parameter equal to its default: the male's 0 arrives as none.
            .map(|init| (init.job_id, init.gender.unwrap_or(0)))
            .collect::<Vec<_>>()
    };

    s.choose(9_999, MALE);
    assert_eq!(violations(&metrics, "unexpected_message"), 1.0);
    assert_eq!(told(&s), []);
    s.on_gender(5);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
    assert_eq!(s.h.instance.player(viewer).unwrap().player.level, own_level);

    s.choose(prepared::WARRIOR, MALE);
    assert_eq!(told(&s), [(Some(prepared::WARRIOR), MALE)]);
    assert_eq!(s.h.instance.player(viewer).unwrap().player.level, 85);
    assert_eq!(violations(&metrics, "unexpected_message"), 1.0);
}

/// C8 sweep: a Snowball War room offers the snowball set (3), not the death match's set 1: with only the set 3
/// warrior in the content it is played; with only the set 1 warrior the job is one the room does not offer.
#[tokio::test]
async fn a_snowball_war_room_offers_the_snowball_set() {
    let snow_war = || {
        format!(
            r#"{{"level_path": "{}", "snow_war": true}}"#,
            common::DORION_LEVEL
        )
    };
    let snowball = ro_content::deathmatch::DeathmatchRow {
        set: SNOWBALL_SET,
        ..prepared::warrior(SWORD, &[], &[])
    };
    let (mut s, metrics) =
        room_of(room_content(&snow_war(), vec![snowball], Vec::new()), None).await;
    let viewer = s.h.viewer;
    s.choose(prepared::WARRIOR, MALE);
    assert_eq!(violations(&metrics, "unexpected_message"), 0.0);
    assert_eq!(s.h.instance.player(viewer).unwrap().player.level, 85);

    let content = room_content(&snow_war(), vec![set_one_warrior()], Vec::new());
    let (mut s, metrics) = room_of(content, None).await;
    let viewer = s.h.viewer;
    let own_level = s.h.instance.player(viewer).unwrap().player.level;
    s.choose(prepared::WARRIOR, MALE);
    assert_eq!(violations(&metrics, "unexpected_message"), 1.0);
    assert_eq!(s.h.instance.player(viewer).unwrap().player.level, own_level);
}

/// C8 sweep: the 17:00 round of the death match (its schedule named in `schedule_levels`) offers the level 65 set;
/// a round of another schedule offers the room's level 85.
#[tokio::test]
async fn the_round_of_a_named_schedule_offers_its_level() {
    let content = || {
        // The points of level 65 (`progression::repair`): 290 + 212 stats, 2 * 65 - 18 = 112 skill points.
        let low = ro_content::deathmatch::DeathmatchRow {
            set: LEVEL_65_SET,
            level: 65,
            strength: 155,
            skill_points: [0, 0, 0, 0, 0, 65, 30, 0, 17, 0, 0],
            ..prepared::warrior(SWORD, &[], &[])
        };
        room_content(
            &format!(
                r#"{{"level_path": "{}", "character_level": 85,
                    "schedule_levels": [{{"schedule_number": 2, "character_level": 65}}]}}"#,
                common::DORION_LEVEL
            ),
            vec![set_one_warrior(), low],
            vec![1, 2],
        )
    };
    for (schedule, level) in [(Some(2), 65), (Some(1), 85), (None, 85)] {
        let (mut s, metrics) = room_of(content(), schedule).await;
        let viewer = s.h.viewer;
        s.choose(prepared::WARRIOR, MALE);
        assert_eq!(
            violations(&metrics, "unexpected_message"),
            0.0,
            "{schedule:?}"
        );
        assert_eq!(
            s.h.instance.player(viewer).unwrap().player.level,
            level,
            "{schedule:?}"
        );
    }
}

impl Scene {
    /// `sendDeathMatchReset` with a gender of `gender` for the warrior.
    fn on_gender(&mut self, gender: i32) {
        self.choose(prepared::WARRIOR, gender);
    }
}

/// A choice outside a death match is a violation: the war offers no prepared character.
#[tokio::test]
async fn a_character_choice_outside_a_death_match_is_refused() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let stage = Stage {
        recorder: Some(&recorder),
        ..Stage::default()
    };
    let mut s = scene_with(Script::default(), true, war(), stage).await;
    let pawn_channel = s.h.pawn_channel();
    let mark = s.h.client.delivered.len();
    s.choose(prepared::WARRIOR, MALE);
    assert_eq!(violations(&metrics, "unexpected_message"), 1.0);
    let told =
        s.h.calls_since::<pawn::SendPlayerDeathMatchInitPacketParams>(mark, pawn_channel);
    assert!(told.is_empty(), "{told:?}");
}

/// The board goes to the members when the score changed, the first one at the entry; the last one, at the
/// end of the match, says that it is over.
// covers: rpc:MMOPlayerState_C.Update_DM_LeaderBoard
#[tokio::test]
async fn the_members_see_the_board_and_its_last_one() {
    let (mut s, _metrics) = room().await;
    s.later(Duration::from_secs(1));
    let boards = |s: &Scene| s.h.state_calls_since::<ps::UpdateDmLeaderBoardParams>(0);
    let first = boards(&s);
    assert!(!first.is_empty(), "the entry changed the board");
    assert!(!first[0].is_event_finished);
    let viewer = s.h.viewer;
    let name = s.h.instance.player(viewer).unwrap().player.name.clone();
    let lines = first[0].leader_board.clone().unwrap_or_default();
    assert_eq!(lines.len(), 2, "both players inside: {lines:?}");
    assert!(
        lines
            .iter()
            .any(|line| line.real_player_name.to_text().unwrap() == name),
        "{lines:?}"
    );
    assert!(lines.iter().all(|line| line.kills == 0 && line.deaths == 0));
    // The minute of the choice and the 15 minutes of the fight.
    s.later(MINUTE * 17);
    let all = boards(&s);
    let last = all.last().unwrap();
    assert!(last.is_event_finished, "{all:?}");
    assert_eq!(
        all.iter().filter(|board| board.is_event_finished).count(),
        1,
        "the last board once"
    );
}
