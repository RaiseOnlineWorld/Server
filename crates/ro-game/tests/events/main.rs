//! A running event in an instance (Phase 7 Task 6): the hooks of its script, what its requests may do, and
//! its result. The script is a table of answers in Rust, the director a channel; the Luau side is tested in
//! `ro-script::events`, the run and the modules alone beside their code.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/prepared.rs"]
mod prepared;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod arena;
mod death_match;
mod death_valley;
mod shares;
mod wire;
mod world_seats;

use std::collections::BTreeMap;
use std::num::NonZeroU8;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::event::EventRows;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinitionRow;
use ro_content::event::reward::ResultKey;
use ro_content::{Content, ValueStatus};
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_db::{EventRoomRunId, EventRunId, RunMemory};
use ro_game::event::message::{
    Attach, EventInput, EventReport, EventReporter, NewScripts, NoticeKind,
};
use ro_game::event::registration::{RegistrationEnd, RegistrationNotice, RegistrationRpc};
use ro_game::event::run::{RoomFacts, RunKey, RunSetup};
use ro_game::event::script::{
    EventHook, EventRequest, EventScriptError, EventScripts, EventView, Subject, Winner,
};
use ro_game::event::vote::inactivity::InactivityRules;
use ro_game::instance::{EventRpc, InstanceInput, LeaveReason, VoteRpc};
use ro_game::moderation::punishment::Punishments;
use ro_game::world::{AdmissionId, HomePlace, RoomKey, RoomPlace, RoomSeat};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::tcp::EventRegister;
use ro_protocol::text::Utf8String;
use ro_util::{CharacterId, EventId, ZoneId};
use tokio::sync::{mpsc, oneshot};

use crate::remote::{Harness, empty_setup, tuning};

const WAR: EventId = EventId(-6);
const FESTIVAL: EventId = EventId(-24);
const ROOM: RunKey = RunKey::Room(EventRoomRunId(7));
const HERE: RunKey = RunKey::Occurrence(EventRunId(3));
const MINUTE: Duration = Duration::from_secs(60);

type Answer = Result<Vec<EventRequest>, EventScriptError>;

/// A script: the answers of each hook in turn (the last one again and again), and the calls it got.
#[derive(Clone, Default)]
struct Script {
    answers: Arc<Mutex<BTreeMap<EventHook, Vec<Answer>>>>,
    calls: Arc<Mutex<Vec<(EventHook, EventView)>>>,
}

impl Script {
    fn with(self, hook: EventHook, answers: impl Into<Vec<Answer>>) -> Self {
        self.answers.lock().unwrap().insert(hook, answers.into());
        self
    }

    fn called(&self) -> Vec<EventHook> {
        let calls = self.calls.lock().unwrap();
        calls.iter().map(|(hook, _)| *hook).collect()
    }
}

impl EventScripts for Script {
    fn begin_tick(&mut self) {}

    fn handles(&self, _code: &str, hook: EventHook) -> bool {
        self.answers.lock().unwrap().contains_key(&hook)
    }

    fn call(&mut self, _code: &str, hook: EventHook, view: &EventView) -> Answer {
        self.calls.lock().unwrap().push((hook, view.clone()));
        let mut answers = self.answers.lock().unwrap();
        let of_hook = answers.get_mut(&hook).unwrap();
        if of_hook.len() > 1 {
            of_hook.remove(0)
        } else {
            of_hook[0].clone()
        }
    }
}

fn definition(event: EventId, code: &str, module: &str, run_mode: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        event,
        code: code.to_owned(),
        name: code.to_owned(),
        module: module.to_owned(),
        room_type: None,
        zone: Some(common::dorion().zone_id),
        run_mode: run_mode.to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: Some(10),
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: Some(100),
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: "{}".to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

fn content() -> Content {
    common::content_builder(common::dorion())
        .events(EventRows {
            definitions: vec![
                definition(WAR, "war", "team_war", "instance"),
                definition(FESTIVAL, "festival", "seasonal", "attach"),
            ],
            ..EventRows::default()
        })
        .build()
        .unwrap()
}

struct Scene {
    h: Harness,
    script: Script,
    reports: mpsc::UnboundedReceiver<EventReport>,
}

/// An instance with one player and `script`, in which `setup` starts.
async fn scene(script: Script, in_room: bool, setup: RunSetup) -> Scene {
    scene_with(script, in_room, setup, Stage::default()).await
}

/// What a scene stands on besides its run.
#[derive(Default)]
struct Stage<'r> {
    /// The content; [`content`] when `None`.
    content: Option<Content>,
    /// Where the instance counts its violations.
    recorder: Option<&'r metrics_exporter_prometheus::PrometheusRecorder>,
    /// The instance draws serials (the items of prepared characters).
    serials: bool,
}

/// [`scene`] on `stage`. The seats of a room are seats of `setup`'s event.
async fn scene_with(script: Script, in_room: bool, setup: RunSetup, stage: Stage<'_>) -> Scene {
    let content = stage.content.unwrap_or_else(content);
    let serials = stage.serials;
    let mut h = Harness::new_using(
        empty_setup(),
        &tuning(128, 0),
        stage.recorder,
        move |deps| {
            deps.session.content = Arc::new(content);
            if serials {
                deps.items.serials =
                    Some(Box::new(ro_game::item::CountingSerials::starting_at(5_000)));
            }
        },
    )
    .await;
    let event = setup.event;
    if in_room {
        let place = RoomPlace {
            position: Vec3::ZERO,
            rotation_yaw: 0.0,
        };
        // One player of each team: a team that does not come ends the fight.
        let seat = |team| RoomSeat {
            run: EventRoomRunId(7),
            key: RoomKey {
                zone: ZoneId(17_000),
                room: 1,
            },
            event,
            room_type: ro_protocol::enums::RoomType::Event,
            team: NonZeroU8::new(team),
            home: HomePlace {
                zone: ZoneId(7000),
                channel: None,
                place,
            },
        };
        let (opponent, _) = h.subject(remote::VIEWER + Vec3::X * 300.0);
        let mut seated = vec![(h.viewer, 1), (opponent, 2)];
        if setup.expected > 2 {
            seated.push((h.subject(remote::VIEWER + Vec3::X * 600.0).0, 1));
        }
        for (player, team) in seated {
            h.instance.player_mut(player).unwrap().room = Some(seat(team));
        }
    }
    let (reporter, reports) = EventReporter::channel();
    for input in [
        EventInput::Scripts(NewScripts(Box::new(script.clone()))),
        EventInput::Attach(Box::new(Attach {
            setup: Arc::new(setup),
            reports: reporter,
        })),
    ] {
        h.input(InstanceInput::Event(input));
    }
    h.ack();
    Scene { h, script, reports }
}

fn war() -> RunSetup {
    let facts = RoomFacts {
        expected: 2,
        ..RoomFacts::default()
    };
    RunSetup::room(&content(), WAR, EventRoomRunId(7), facts).unwrap()
}

fn festival(seconds_left: Option<u64>, memory: RunMemory) -> RunSetup {
    RunSetup::attached(&content(), FESTIVAL, EventRunId(3), seconds_left, memory).unwrap()
}

impl Scene {
    fn later(&mut self, time: Duration) {
        self.h.clock.advance(time);
        self.h.ack();
        self.h.ack();
    }

    /// The results the room has reported.
    fn results(&mut self) -> Vec<Winner> {
        let mut winners = Vec::new();
        while let Ok(report) = self.reports.try_recv() {
            if let EventReport::Finished(result) = report {
                winners.push(result.winner);
            }
        }
        winners
    }

    fn scores(&self) -> [u32; 2] {
        self.h.instance.event_run(ROOM).unwrap().scores()
    }
}

#[tokio::test]
async fn script_error_keeps_the_run_alive() {
    let script = Script::default()
        .with(EventHook::PlayerEntered, [Err(EventScriptError::Failed)])
        .with(
            EventHook::Started,
            [Ok(vec![
                EventRequest::AddScore { team: 1, points: 5 },
                EventRequest::Timer {
                    name: "next".to_owned(),
                    seconds: 30,
                },
            ])],
        )
        .with(EventHook::Timer, [Err(EventScriptError::Failed)]);
    let mut s = scene(script, true, war()).await;
    s.later(MINUTE);
    let called = s.script.called();
    // Both players of the scene enter: the first entry's error does not keep the second one out.
    for (hook, times) in [
        (EventHook::PlayerEntered, 2),
        (EventHook::Started, 1),
        (EventHook::Timer, 1),
    ] {
        assert_eq!(
            called.iter().filter(|h| **h == hook).count(),
            times,
            "{hook:?}"
        );
    }
    assert_eq!(s.scores(), [5, 0]);
    assert!(s.results().is_empty(), "the fight goes on");
}

#[tokio::test]
async fn a_hook_without_script_time_is_asked_again() {
    let script = Script::default().with(
        EventHook::Started,
        [
            Err(EventScriptError::OverBudget),
            Ok(vec![EventRequest::AddScore { team: 2, points: 3 }]),
        ],
    );
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    assert_eq!(s.scores(), [0, 3], "carried out once, a tick later");
}

#[tokio::test]
async fn failed_decide_uses_the_data_rule() {
    let script = Script::default()
        .with(
            EventHook::Started,
            [Ok(vec![EventRequest::AddScore { team: 1, points: 5 }])],
        )
        .with(EventHook::Decide, [Err(EventScriptError::Failed)]);
    let mut s = scene(script, true, war()).await;
    s.later(MINUTE * 11);
    assert_eq!(s.results(), [Winner::Team(1)]);
}

#[tokio::test]
async fn first_winner_counts() {
    let script = Script::default().with(
        EventHook::Started,
        [Ok(vec![
            EventRequest::Finish(Winner::Team(2)),
            EventRequest::Finish(Winner::Team(1)),
            EventRequest::AddScore { team: 1, points: 9 },
        ])],
    );
    let mut s = scene(script, true, war()).await;
    s.later(MINUTE * 11);
    assert_eq!(s.results(), [Winner::Team(2)], "one report, the first word");
    assert_eq!(s.scores(), [0, 0]);
}

#[tokio::test]
async fn script_cannot_spawn_a_foreign_group() {
    let script = Script::default().with(
        EventHook::Started,
        [Ok(vec![
            EventRequest::Spawn("another_events_group".to_owned()),
            EventRequest::AddScore { team: 1, points: 2 },
        ])],
    );
    let s = scene(script, true, war()).await;
    assert_eq!(s.scores(), [2, 0], "the rest of the call is carried out");
}

#[tokio::test]
async fn the_players_see_the_end_only_once_it_is_paid() {
    let script = Script::default()
        .with(
            EventHook::Started,
            [Ok(vec![EventRequest::Finish(Winner::Team(1))])],
        )
        .with(EventHook::Ended, [Ok(Vec::new())]);
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    assert_eq!(s.results(), [Winner::Team(1)]);
    assert!(!s.script.called().contains(&EventHook::Ended));
    s.h.input(InstanceInput::Event(EventInput::Paid { run: ROOM }));
    s.h.ack();
    let calls = s.script.calls.lock().unwrap();
    let (hook, view) = calls.last().unwrap();
    assert_eq!(*hook, EventHook::Ended);
    assert_eq!(view.subject, Subject::Result(Winner::Team(1)));
}

/// A member of a room is told the room's state once (`ClientEventStartNotify` on its PlayerState: the room's
/// category, its own team), and the end once it is paid (`ClientGameEnded` on its controller, a winner here).
// covers: rpc:MMOPlayerState_C.ClientEventStartNotify rpc:MMOPlayerController_C.ClientGameEnded
#[tokio::test]
async fn a_member_is_told_the_start_once_and_the_end_once_it_is_paid() {
    let script = Script::default()
        .with(
            EventHook::Started,
            [Ok(vec![EventRequest::Finish(Winner::Team(1))])],
        )
        .with(EventHook::Ended, [Ok(Vec::new())]);
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    let starts = s
        .h
        .state_calls_since::<ro_protocol::rpcs::mmo_player_state_c::ClientEventStartNotifyParams>(
            0,
        );
    assert_eq!(starts.len(), 1, "told once: {starts:?}");
    let mark = s.h.client.delivered.len();
    assert_eq!(
        s.h.controller_calls_since::<pc::ClientGameEndedParams>(0),
        [],
        "not before it is paid"
    );
    s.h.input(InstanceInput::Event(EventInput::Paid { run: ROOM }));
    s.h.ack();
    let ended =
        s.h.controller_calls_since::<pc::ClientGameEndedParams>(mark);
    assert_eq!(ended.len(), 1);
    assert!(ended[0].b_is_winner, "team 1 won");
}

/// A member's client wipes its party-tournament registrations when the round begins (with the start notice)
/// and when it ends (with the paid result): `removeAllPartyTournement` on its PlayerState (RE p9-051).
// covers: rpc:MMOPlayerState_C.removeAllPartyTournement
#[tokio::test]
async fn the_registrations_are_cleared_at_the_start_and_at_the_end() {
    use ro_protocol::rpcs::mmo_player_state_c::RemoveAllPartyTournementParams as Cleared;
    let script = Script::default()
        .with(
            EventHook::Started,
            [Ok(vec![EventRequest::Finish(Winner::Team(1))])],
        )
        .with(EventHook::Ended, [Ok(Vec::new())]);
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    assert_eq!(
        s.h.state_calls_since::<Cleared>(0),
        [Cleared {}],
        "with the start notice"
    );
    let mark = s.h.client.delivered.len();
    s.h.input(InstanceInput::Event(EventInput::Paid { run: ROOM }));
    s.h.ack();
    assert_eq!(
        s.h.state_calls_since::<Cleared>(mark),
        [Cleared {}],
        "with the result"
    );
}

/// The gift window of the result (`GiftWidget` on the PlayerState): once the result is paid, a member paid items
/// sees them with the winning team's name and the event's name; a character that is no member sees nothing.
// covers: rpc:MMOPlayerState_C.GiftWidget
#[tokio::test]
async fn a_member_paid_items_sees_its_gift_window() {
    use ro_db::RewardItem;
    use ro_protocol::rpcs::mmo_player_state_c::GiftWidgetParams;
    let script = Script::default()
        .with(
            EventHook::Started,
            [Ok(vec![EventRequest::Finish(Winner::Team(1))])],
        )
        .with(EventHook::Ended, [Ok(Vec::new())]);
    // Named teams: an empty text is a zero parameter, which the engine's send rules leave out.
    let mut room = war();
    room.team_names = ["Red".to_owned(), "Blue".to_owned()];
    let mut s = scene(script, true, room).await;
    s.later(Duration::from_secs(1));
    s.h.input(InstanceInput::Event(EventInput::Paid { run: ROOM }));
    s.h.ack();
    let mark = s.h.client.delivered.len();
    let chest = RewardItem {
        item: ro_util::ItemId(385_166_000),
        count: 2,
        duration: 1,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: 0,
    };
    let stranger = ro_util::CharacterId(s.h.character.0 + 1_000);
    s.h.input(InstanceInput::Event(EventInput::Gifts {
        run: ROOM,
        gifts: vec![(s.h.character, vec![chest]), (stranger, vec![chest])],
    }));
    s.h.ack();
    let shown = s.h.state_calls_since::<GiftWidgetParams>(mark);
    assert_eq!(shown.len(), 1, "one window, to the member: {shown:?}");
    let gifts = shown[0].gift.as_ref().unwrap();
    assert_eq!(gifts.len(), 1);
    assert_eq!((gifts[0].item_id, gifts[0].count), (385_166_000, 2));
    assert_eq!(
        shown[0].winner_text,
        Some(ro_protocol::FString::new("Red")),
        "team 1 won"
    );
}

/// P9-556: the winners of the room's pool go to the members with `Client_GiveResultEventCompeteMatchReward` on the
/// pawn, each named with the line it won; a winner that is no member is left out, and a list of strangers only is
/// not sent.
// covers: rpc:ModularPlayerCharacter_C.Client_GiveResultEventCompeteMatchReward
#[tokio::test]
async fn the_members_hear_the_winners_of_the_pool() {
    use ro_content::event::reward::{PoolLine, RewardLine};
    use ro_protocol::enums::ItemFlag;
    use ro_protocol::rpcs::modular_player_character_c::ClientGiveResultEventCompeteMatchRewardParams as Winners;
    let script = Script::default()
        .with(
            EventHook::Started,
            [Ok(vec![EventRequest::Finish(Winner::Team(1))])],
        )
        .with(EventHook::Ended, [Ok(Vec::new())]);
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    s.h.input(InstanceInput::Event(EventInput::Paid { run: ROOM }));
    s.h.ack();
    let line = PoolLine {
        line: RewardLine {
            number: 6,
            item: ro_util::ItemId(385_166_000),
            amount: 1,
            duration: 1,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: ItemFlag::ItemFlagNone,
            row_status: ValueStatus::Verified,
        },
        drop_rate: 2_000,
    };
    let stranger = ro_util::CharacterId(s.h.character.0 + 1_000);
    let mark = s.h.client.delivered.len();
    s.h.input(InstanceInput::Event(EventInput::PoolWinners {
        run: ROOM,
        winners: vec![(stranger, line)],
    }));
    s.h.ack();
    assert_eq!(
        s.h.calls_since::<Winners>(mark, s.h.pawn_channel()),
        [],
        "no member won"
    );
    let mark = s.h.client.delivered.len();
    s.h.input(InstanceInput::Event(EventInput::PoolWinners {
        run: ROOM,
        winners: vec![(s.h.character, line), (stranger, line)],
    }));
    s.h.ack();
    let heard = s.h.calls_since::<Winners>(mark, s.h.pawn_channel());
    assert_eq!(heard.len(), 1, "one record to the member: {heard:?}");
    let list = heard[0].reward_list.as_ref().unwrap();
    assert_eq!(list.len(), 1, "the stranger is left out");
    assert!(!list[0].player_name.source.is_empty(), "the winner's name");
    assert_eq!(
        (
            list[0].reward_list[0].item_num,
            list[0].reward_list[0].droprate
        ),
        (385_166_000, 2_000)
    );
}

/// A member of a mount race room gets the race's own start notice with the race's seconds left: the seconds its
/// general start notice carries (RE g1-mr: the race grants no mount). A room of another kind does not get it.
// covers: rpc:MMOPlayerState_C.ClientEventStartNotifyMount
#[tokio::test]
async fn a_mount_race_starts_the_event_mount_for_the_seconds_left() {
    use ro_protocol::rpcs::mmo_player_state_c::{
        ClientEventStartNotifyMountParams as Mount, ClientEventStartNotifyParams as Start,
    };
    let mut race = war();
    race.room_type = Some(ro_protocol::enums::EevtRoomType::MountRace);
    let mut s = scene(Script::default(), true, race).await;
    s.later(Duration::from_secs(1));
    let starts = s.h.state_calls_since::<Start>(0);
    let mounts = s.h.state_calls_since::<Mount>(0);
    assert_eq!((starts.len(), mounts.len()), (1, 1), "{mounts:?}");
    assert_eq!(mounts[0].event_duration_sec, starts[0].event_duration_sec);
    let mut s = scene(Script::default(), true, war()).await;
    s.later(Duration::from_secs(1));
    assert_eq!(
        s.h.state_calls_since::<Mount>(0),
        [],
        "a war has no mount race notice"
    );
}

/// K390 (3): in a mount race the riders' order goes out as `ClientUpdateRaceRank`, each named by its character id.
// covers: rpc:MMOPlayerState_C.ClientUpdateRaceRank
#[tokio::test]
async fn a_mount_race_sends_the_order_of_its_riders() {
    use ro_content::event::config::{MountRaceConfig, RaceBox};
    use ro_protocol::rpcs::mmo_player_state_c::ClientUpdateRaceRankParams as Rank;
    let half = std::num::NonZeroU16::new(32).unwrap();
    let mut race = war();
    race.module = ro_content::event::definition::EventModuleKind::MountRace;
    race.room_type = Some(ro_protocol::enums::EevtRoomType::MountRace);
    race.config = ro_content::event::config::EventConfig::MountRace(MountRaceConfig {
        finish: Some(RaceBox {
            center_cm: [90_000, 0, 0],
            half_extent_cm: [half; 3],
        }),
        ..MountRaceConfig::default()
    });
    let mut s = scene(Script::default(), true, race).await;
    s.later(Duration::from_secs(1));
    let viewer = s.h.instance.player(s.h.viewer).unwrap();
    let own = i32::try_from(viewer.player.character.0).unwrap();
    let ranks = s.h.state_calls_since::<Rank>(0);
    let last = ranks.last().expect("the riders' order");
    let riders = last.players_rank_tablosu.clone().unwrap_or_default();
    assert_eq!(riders.len(), 2, "{riders:?}");
    assert!(riders.contains(&own), "{riders:?}");
}

/// A change of the score reaches every member as `OnClientScoreUpdate` on its PlayerState, with the scores as
/// they are and the score that wins.
// covers: rpc:MMOPlayerState_C.OnClientScoreUpdate tcp:0x37:event_score_update
#[tokio::test]
async fn a_score_change_reaches_the_members() {
    let script = Script::default().with(
        EventHook::Started,
        [Ok(vec![EventRequest::AddScore { team: 1, points: 3 }])],
    );
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    assert_eq!(s.scores(), [3, 0], "vacuum guard: the score changed");
    let updates = s
        .h
        .state_calls_since::<ro_protocol::rpcs::mmo_player_state_c::OnClientScoreUpdateParams>(0);
    let last = updates.last().expect("a score update");
    assert_eq!(
        (
            last.team_a_score.map(i64::from),
            // The engine does not send a zero parameter.
            last.team_b_score.map_or(0, i64::from)
        ),
        (Some(3), 0)
    );
    // The same scores on the other transport, with the event's number.
    let records = s.h.tcp.drain().await;
    let last = records
        .iter()
        .rev()
        .find_map(|m| match m {
            TcpMessage::EventScoreUpdate(update) => Some(update.clone()),
            _ => None,
        })
        .expect("s2c 0x37 event_score_update");
    assert_eq!(
        (last.event_id, last.team_a_score, last.team_b_score),
        (6, 3, 0)
    );
}

/// A notice before an event reaches every player of the instance once, with the event's number on the wire, the
/// seconds until its start and its name (s2c 0x37 `event_notify`); an event whose number cannot go out is not told.
// covers: tcp:0x37:event_notify
#[tokio::test]
async fn a_notice_before_an_event_reaches_the_players() {
    use ro_game::event::message::Announcement;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let _ = s.h.tcp.drain().await;
    for event in [EventId(-6), EventId(i32::MIN)] {
        s.h.input(InstanceInput::Event(EventInput::Announce(Announcement {
            event,
            name: "Blood Valley".to_owned(),
            seconds: 600,
            kind: NoticeKind::JoinWindow,
            to: None,
        })));
    }
    s.h.ack();
    let notices: Vec<_> =
        s.h.tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|m| match m {
                TcpMessage::EventNotify(notice) => Some(notice),
                _ => None,
            })
            .collect();
    assert_eq!(notices.len(), 1, "{notices:?}");
    // The client counts the second field down as seconds, whatever its name (user 2026-12-31).
    assert_eq!((notices[0].event_id, notices[0].finish_minutes), (6, 600));
    assert_eq!(notices[0].event_name, Utf8String::from("Blood Valley"));
}

/// The event of the report of 2026-12-31: the Inferno Temple from level 84 (`content/0950`).
const TEMPLE: EventId = EventId(-9);

/// The notices of `scene` that reached the viewer since the last look.
async fn notices_of(s: &mut Scene) -> Vec<ro_protocol::tcp::EventNotify> {
    s.h.tcp
        .drain()
        .await
        .into_iter()
        .filter_map(|m| match m {
            TcpMessage::EventNotify(notice) => Some(notice),
            _ => None,
        })
        .collect()
}

/// A scene whose content holds the Inferno Temple from level 84, its notices drained.
async fn temple_scene() -> Scene {
    let content = common::content_builder(common::dorion())
        .events(EventRows {
            definitions: vec![
                definition(WAR, "war", "team_war", "instance"),
                definition(FESTIVAL, "festival", "seasonal", "attach"),
                EventDefinitionRow {
                    minimum_level: Some(84),
                    ..definition(TEMPLE, "inferno_temple", "team_war", "instance")
                },
            ],
            ..EventRows::default()
        })
        .build()
        .unwrap();
    let stage = Stage {
        content: Some(content),
        ..Stage::default()
    };
    let mut s = scene_with(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
        stage,
    )
    .await;
    let _ = s.h.tcp.drain().await;
    s
}

/// User 2026-12-31: a level-80 character got the notice of the Inferno Temple (from level 84), could not register,
/// and its client asked again and again. A notice reaches only a player that may enter the event, also the one
/// that names a player who came while the registration is open.
// covers: tcp:0x37:event_notify
#[tokio::test]
async fn a_notice_reaches_only_who_may_enter_the_event() {
    use ro_game::event::message::Announcement;
    let mut s = temple_scene().await;
    let viewer = s.h.viewer;
    let character = s.h.character;
    let notice = |to| Announcement {
        event: TEMPLE,
        name: "Inferno Temple".to_owned(),
        seconds: 240,
        kind: NoticeKind::JoinWindow,
        to,
    };
    for level in [80, 85] {
        s.h.instance.player_mut(viewer).unwrap().level = level;
        for to in [None, Some(character)] {
            s.h.input(InstanceInput::Event(EventInput::Announce(notice(to))));
            s.h.ack();
        }
        let told: Vec<(i32, i32)> = notices_of(&mut s)
            .await
            .iter()
            .map(|n| (n.event_id, n.finish_minutes))
            .collect();
        if level == 80 {
            assert_eq!(told, [], "level 80 may not enter the temple");
        } else {
            assert_eq!(
                told,
                [(9, 240), (9, 240)],
                "vacuum guard: level 85 hears both"
            );
        }
    }
    // A notice for another player reaches nobody here.
    s.h.input(InstanceInput::Event(EventInput::Announce(notice(Some(
        CharacterId(character.0 + 1),
    )))));
    s.h.ack();
    assert_eq!(notices_of(&mut s).await.len(), 0);
}

/// User 2026-12-31: a level-80 character raised to the Deathmatch's level during its registration heard nothing of
/// it until the next notice, a minute before the start. A level up tells the notices that came and that the player
/// may enter now, with the seconds left until the start, once.
// covers: tcp:0x37:event_notify
#[tokio::test]
async fn a_level_up_tells_the_notice_of_an_event_the_player_may_enter_now() {
    use ro_game::event::message::Announcement;
    use ro_game::gm::GmReply;
    let mut s = temple_scene().await;
    let viewer = s.h.viewer;
    s.h.instance.player_mut(viewer).unwrap().level = 80;
    s.h.input(InstanceInput::Event(EventInput::Announce(Announcement {
        event: TEMPLE,
        name: "Inferno Temple".to_owned(),
        seconds: 240,
        kind: NoticeKind::JoinWindow,
        to: None,
    })));
    s.h.ack();
    assert_eq!(notices_of(&mut s).await.len(), 0, "level 80 may not enter");
    s.h.clock.advance(Duration::from_secs(60));
    let mut answer = gm_level(&mut s, 84);
    assert_eq!(
        answer.try_recv(),
        Ok(GmReply::Done),
        "vacuum guard: the level is 84"
    );
    let told: Vec<(i32, i32)> = notices_of(&mut s)
        .await
        .iter()
        .map(|n| (n.event_id, n.finish_minutes))
        .collect();
    assert_eq!(told, [(9, 180)], "the seconds left until the start");
    let mut answer = gm_level(&mut s, 85);
    assert_eq!(answer.try_recv(), Ok(GmReply::Done));
    assert_eq!(notices_of(&mut s).await.len(), 0, "told once");
}

/// The join windows and the system lines of notices that reached the viewer since the last look: the windows as
/// (event, seconds), the lines as their text.
async fn windows_and_lines(s: &mut Scene) -> (Vec<(i32, i32)>, Vec<String>) {
    let mut windows = Vec::new();
    let mut lines = Vec::new();
    for message in s.h.tcp.drain().await {
        match message {
            TcpMessage::EventNotify(notice) => {
                windows.push((notice.event_id, notice.finish_minutes))
            }
            TcpMessage::WriteLogFromServer(line) => {
                lines.push(line.log_text.to_str().unwrap().to_owned());
            }
            _ => {}
        }
    }
    (windows, lines)
}

/// Sends a GM's level for the viewer of `s` and returns the answer.
fn gm_level(s: &mut Scene, level: i32) -> oneshot::Receiver<ro_game::gm::GmReply> {
    use ro_game::gm::{CharacterChange, GmAction, GmOrder};
    let (reply, answer) = oneshot::channel();
    let action = GmAction::Change {
        character: s.h.character,
        change: CharacterChange::Level(level),
    };
    s.h.input(InstanceInput::Gm(Box::new(GmOrder { action, reply })));
    s.h.ack();
    answer
}

/// K419 (user 2026-12-31): the notices before the registration opens are a system line, not the join window, and
/// only for who may enter the event; a level up does not bring a line back.
// covers: tcp:0x37:event_notify
#[tokio::test]
async fn a_notice_before_the_registration_is_a_line_for_who_may_enter() {
    use ro_game::event::message::Announcement;
    use ro_game::gm::GmReply;
    let mut s = temple_scene().await;
    let viewer = s.h.viewer;
    let line = Announcement {
        event: TEMPLE,
        name: "Inferno Temple".to_owned(),
        seconds: 600,
        kind: NoticeKind::Line,
        to: None,
    };
    s.h.instance.player_mut(viewer).unwrap().level = 80;
    s.h.input(InstanceInput::Event(EventInput::Announce(line.clone())));
    s.h.ack();
    assert_eq!(
        windows_and_lines(&mut s).await,
        (vec![], vec![]),
        "level 80 may not enter"
    );
    let mut answer = gm_level(&mut s, 84);
    assert_eq!(answer.try_recv(), Ok(GmReply::Done));
    let (windows, _) = windows_and_lines(&mut s).await;
    assert_eq!(windows, [], "a line opens no window, also after a level up");
    s.h.input(InstanceInput::Event(EventInput::Announce(line)));
    s.h.ack();
    let (windows, lines) = windows_and_lines(&mut s).await;
    assert_eq!(windows, []);
    assert_eq!(
        lines,
        ["Inferno Temple starts in 10 minutes."],
        "vacuum guard: the line"
    );
}

/// K419 (user 2026-12-31): when the registration closes or the event is called off, the join windows close
/// (`event_notify` with -1), but those of the registered on their way into a room; a level up after it opens none.
// covers: tcp:0x37:event_notify
#[tokio::test]
async fn a_closed_registration_closes_the_join_windows() {
    use ro_game::event::message::Announcement;
    use ro_game::gm::GmReply;
    let mut s = temple_scene().await;
    let viewer = s.h.viewer;
    let character = s.h.character;
    s.h.instance.player_mut(viewer).unwrap().level = 80;
    s.h.input(InstanceInput::Event(EventInput::Announce(Announcement {
        event: TEMPLE,
        name: "Inferno Temple".to_owned(),
        seconds: 240,
        kind: NoticeKind::JoinWindow,
        to: None,
    })));
    s.h.ack();
    let close = |spare| {
        InstanceInput::Event(EventInput::CloseWindows {
            event: TEMPLE,
            name: "Inferno Temple".to_owned(),
            spare,
        })
    };
    s.h.input(close(vec![character]));
    s.h.ack();
    assert_eq!(
        windows_and_lines(&mut s).await.0,
        [],
        "a registered player keeps its window"
    );
    s.h.input(close(Vec::new()));
    s.h.ack();
    assert_eq!(
        windows_and_lines(&mut s).await.0,
        [(9, -1)],
        "vacuum guard: the window closes"
    );
    let mut answer = gm_level(&mut s, 84);
    assert_eq!(answer.try_recv(), Ok(GmReply::Done));
    assert_eq!(
        windows_and_lines(&mut s).await.0,
        [],
        "the registration is closed"
    );
}

/// User 2026-12-31: a refused registration was asked for 8 times in 3 seconds, each answer bringing the next request.
/// A refusal is answered once; a repeat too soon, or the same request again within the hold, is dropped without an
/// answer, and only after the hold is it looked at again. Another request is looked at at once.
// covers: rpc:MMOPlayerState_C.EventJoinButtonCallback
#[tokio::test]
async fn a_refused_registration_is_answered_once() {
    use ro_protocol::rpcs::mmo_player_state_c as ps;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    s.h.ack();
    let viewer = s.h.viewer;
    let character = s.h.character;
    let register = |event: i32| {
        EventRpc::Registration(RegistrationRpc::Register {
            event,
            accept_unbalanced: false,
        })
    };
    let mut asked = |s: &mut Scene, rpc| {
        s.h.instance.event_rpc(viewer, rpc);
        let mut requests = 0;
        while let Ok(report) = heard.try_recv() {
            if matches!(report, EventReport::Registration { by, .. } if by == character) {
                requests += 1;
            }
        }
        requests
    };
    let mark = s.h.client.delivered.len();
    assert_eq!(
        asked(&mut s, register(9)),
        1,
        "vacuum guard: the first request goes on"
    );
    s.h.input(InstanceInput::Event(EventInput::Registration {
        character,
        notice: RegistrationNotice::Refused(
            ro_game::event::registration::RegistrationLine::Member {
                character,
                why: ro_game::world::event::registration::MemberRefusal::Level,
            },
        ),
    }));
    s.h.ack();
    // At once, as the client did, and again after the shortest interval: held.
    assert_eq!(asked(&mut s, register(9)), 0, "too soon");
    s.later(Duration::from_millis(600));
    assert_eq!(asked(&mut s, register(9)), 0, "the refusal holds");
    let answers =
        s.h.state_calls_since::<ps::EventJoinButtonCallbackParams>(mark);
    assert_eq!(
        answers.iter().map(|a| a.is_success).collect::<Vec<_>>(),
        [false],
        "the refusal is answered once"
    );
    // Another event is another request.
    s.later(Duration::from_millis(600));
    assert_eq!(asked(&mut s, register(6)), 1);
    // After the hold the first one is looked at again.
    s.later(Duration::from_secs(5));
    assert_eq!(asked(&mut s, register(9)), 1);
}

/// A member presses the pause (`Player_PauseScore`): every member is told the pause with its name
/// (`ClinetEventPause`); a second press starts the countdown (`ClinetEventResumeWaitStatus`, the seconds left), and
/// its end is told as the end of the pause.
// covers: rpc:MMOPlayerState_C.Player_PauseScore rpc:MMOPlayerState_C.ClinetEventPause
// covers: rpc:MMOPlayerState_C.ClinetEventResumeWaitStatus
#[tokio::test]
async fn a_pause_and_its_countdown_are_told_to_the_members() {
    use ro_protocol::rpcs::mmo_player_state_c as ps;
    let mut setup = war();
    setup.pause_limit = Some(Duration::from_secs(120));
    let mut s = scene(Script::default(), true, setup).await;
    s.later(Duration::from_secs(1));
    let viewer = s.h.viewer;
    let name = s.h.instance.player(viewer).unwrap().player.name.clone();
    let mark = s.h.client.delivered.len();
    s.h.instance.event_rpc(viewer, EventRpc::Pause);
    s.h.ack();
    let paused = s.h.state_calls_since::<ps::ClinetEventPauseParams>(mark);
    assert_eq!(paused.len(), 1, "{paused:?}");
    assert!(paused[0].new_pause_event);
    assert_eq!(
        paused[0].player_name.as_ref().map(|n| n.to_text().unwrap()),
        Some(name)
    );
    // The second press: the countdown, then the end of the pause.
    s.h.instance.event_rpc(viewer, EventRpc::Pause);
    s.h.ack();
    for _ in 0..30 {
        s.later(Duration::from_secs(1));
    }
    let waits =
        s.h.state_calls_since::<ps::ClinetEventResumeWaitStatusParams>(mark);
    assert!(!waits.is_empty(), "the countdown is told");
    let after = s.h.state_calls_since::<ps::ClinetEventPauseParams>(mark);
    assert_eq!(
        after.last().map(|p| p.new_pause_event),
        Some(false),
        "the pause is over"
    );
}

/// A script's text for one team reaches that team's members as `TeamNotifierWithWidget` with the team's
/// number; the other team does not get it.
// covers: rpc:MMOPlayerState_C.TeamNotifierWithWidget
#[tokio::test]
async fn a_team_text_reaches_its_team() {
    use ro_protocol::rpcs::mmo_player_state_c as ps;
    let text = |team| EventRequest::Notice {
        team: Some(team),
        text: ro_game::event::script::EventText {
            english: Arc::from(format!("Team {team}, hold the gate")),
            others: Arc::new(BTreeMap::new()),
            numbers: Vec::new(),
        },
    };
    let script = Script::default().with(EventHook::Started, [Ok(vec![text(1), text(2)])]);
    let mut s = scene(script, true, war()).await;
    s.later(Duration::from_secs(1));
    let told = s.h.state_calls_since::<ps::TeamNotifierWithWidgetParams>(0);
    let shown: Vec<_> = told
        .iter()
        .map(|t| {
            (
                t.team_number,
                t.message.as_ref().map(|m| m.to_text().unwrap()),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [(Some(1), Some("Team 1, hold the gate".to_owned()))],
        "the viewer plays for team 1"
    );
}

#[tokio::test]
async fn an_operator_who_stops_a_room_gets_no_result() {
    let mut s = scene(Script::default(), true, war()).await;
    s.h.input(InstanceInput::Event(EventInput::Stop { run: ROOM }));
    s.later(MINUTE * 11);
    assert!(s.results().is_empty());
}

#[tokio::test]
async fn run_values_survive_a_restart_of_an_attached_event() {
    let set = EventRequest::SetValue {
        name: "wave".to_owned(),
        value: 4,
    };
    let script = Script::default().with(EventHook::Started, [Ok(vec![set])]);
    let mut s = scene(script, false, festival(Some(600), RunMemory::default())).await;
    s.h.ack();
    let kept = loop {
        match s.reports.try_recv().unwrap() {
            EventReport::Memory { run: HERE, memory } if !memory.values.is_empty() => break memory,
            _ => {}
        }
    };
    assert_eq!(kept.values["wave"], 4);

    // The next server gives the run back with what it kept.
    let script = Script::default().with(EventHook::Started, [Ok(Vec::new())]);
    let s = scene(script, false, festival(Some(300), kept)).await;
    let calls = s.script.calls.lock().unwrap();
    let (_, view) = &calls[0];
    assert_eq!(view.values["wave"], 4);
    assert_eq!(view.seconds_left, Some(300));
}

#[tokio::test]
async fn a_reload_changes_the_script_of_a_running_event() {
    let mut s = scene(Script::default(), true, war()).await;
    let next = Script::default().with(
        EventHook::Decide,
        [Ok(vec![EventRequest::Finish(Winner::Draw)])],
    );
    s.h.input(InstanceInput::Event(EventInput::Scripts(NewScripts(
        Box::new(next),
    ))));
    s.later(MINUTE * 11);
    assert_eq!(s.results(), [Winner::Draw]);
}

// covers: tcp:0x37:event_register
#[tokio::test]
async fn a_request_goes_to_the_service_and_a_question_is_answered() {
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let request = TcpMessage::EventRegister(EventRegister {
        event_id: 6,
        event_name: Utf8String::from("whatever the client says"),
        accept_unbalanced_party: true,
    });
    s.h.send_tcp(request.clone());
    // The second one comes at once and is not passed on.
    s.h.send_tcp(request);
    let mut asked = Vec::new();
    while let Ok(report) = heard.try_recv() {
        asked.push(report);
    }
    assert_eq!(
        asked,
        [EventReport::Registration {
            by: s.h.character,
            request: RegistrationRpc::Register {
                event: 6,
                accept_unbalanced: true,
            },
        }]
    );

    let (reply, mut answer) = oneshot::channel();
    s.h.input(InstanceInput::Event(EventInput::Ask {
        character: s.h.character,
        reply,
    }));
    let facts = answer.try_recv().unwrap();
    assert!(facts.is_alive && facts.occupied.is_none() && !facts.is_in_pool);
    let (reply, mut answer) = oneshot::channel();
    s.h.input(InstanceInput::Event(EventInput::Ask {
        character: CharacterId(-1),
        reply,
    }));
    assert!(answer.try_recv().is_err(), "nobody answers for a stranger");
}

/// The service is busy with the start: its answer to the withdrawal is late, the instance knows it at once.
#[tokio::test]
async fn a_withdrawal_is_known_before_the_service_answers() {
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let (service, _heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let (viewer, character) = (s.h.viewer, s.h.character);
    let has_given_up = |s: &mut Scene| {
        let (reply, mut answer) = oneshot::channel();
        s.h.input(InstanceInput::Event(EventInput::Ask { character, reply }));
        answer.try_recv().unwrap().has_given_up
    };
    let leave = |s: &mut Scene| {
        s.h.instance
            .event_rpc(viewer, EventRpc::Registration(RegistrationRpc::Unregister));
        s.later(Duration::from_secs(1));
    };
    leave(&mut s);
    assert!(!has_given_up(&mut s), "it had no registration");
    let registered = RegistrationNotice::Registered {
        event: "war".to_owned(),
        starts_in: 60,
        is_squad: false,
        locks_market: false,
    };
    let over = RegistrationNotice::Over(RegistrationEnd::Own);
    for (notice, expected) in [
        (registered.clone(), true),
        (over, false),
        (registered, true),
    ] {
        s.h.input(InstanceInput::Event(EventInput::Registration {
            character,
            notice,
        }));
        assert!(!has_given_up(&mut s), "a word of the service ends it");
        leave(&mut s);
        assert_eq!(has_given_up(&mut s), expected);
    }
}

/// The service's word on a registration reaches the client: taken or refused as `EventJoinButtonCallback`
/// (`isSuccess`), and the way into the ready room as the window "Preparing" (`PvpWaitingUI`).
/// The TCP requests of a registration reach the service: the withdrawal (s2c 0x37/0x03) and the squad's search
/// and its end (0x41); a squad registration is told with s2c 0x41 `squad_game_signal`.
// covers: tcp:0x37:event_unregister tcp:0x41:squad_game_find_match tcp:0x41:squad_game_cancel_find_match
// covers: tcp:0x41:squad_game_signal
#[tokio::test]
async fn the_tcp_requests_of_a_registration_reach_the_service() {
    use ro_game::event::registration::Squad;
    use ro_protocol::enums::ESquadPlayerRole;
    use ro_protocol::tcp::{
        EventUnregister, SquadGameCancelFindMatch, SquadGameFindMatch, SquadGameFindMatchPlayers,
    };
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let character = s.h.character;
    let player_id = i32::try_from(character.0).unwrap();
    let find = TcpMessage::SquadGameFindMatch(SquadGameFindMatch {
        players: vec![SquadGameFindMatchPlayers {
            player_id,
            player_name: Utf8String::from("whatever the client says"),
            player_role: ESquadPlayerRole::Attacker,
        }],
    });
    for request in [
        TcpMessage::EventUnregister(EventUnregister { event_id: 6 }),
        find,
        TcpMessage::SquadGameCancelFindMatch(SquadGameCancelFindMatch {}),
    ] {
        s.h.send_tcp(request);
        // Past the shortest time between two requests.
        s.later(Duration::from_secs(5));
    }
    let mut asked = Vec::new();
    while let Ok(report) = heard.try_recv() {
        if let EventReport::Registration { request, .. } = report {
            asked.push(request);
        }
    }
    assert_eq!(
        asked,
        [
            RegistrationRpc::Unregister,
            RegistrationRpc::Squad(Squad::of([(player_id, ESquadPlayerRole::Attacker)])),
            RegistrationRpc::Unregister,
        ]
    );
    s.h.tcp.drain().await;
    s.h.input(InstanceInput::Event(EventInput::Registration {
        character,
        notice: RegistrationNotice::Registered {
            event: "war".to_owned(),
            starts_in: 60,
            is_squad: true,
            locks_market: false,
        },
    }));
    s.h.ack();
    let records = s.h.tcp.drain().await;
    assert!(
        records
            .iter()
            .any(|m| matches!(m, TcpMessage::SquadGameSignal(_))),
        "{records:?}"
    );
}

/// The client's `ServerForceResetAndRefundPVP` on its PlayerState (the window's "leave the queue") reaches the
/// service as a withdrawal, through the UDP session.
// covers: rpc:MMOPlayerState_C.ServerForceResetAndRefundPVP
#[tokio::test]
async fn the_queue_window_withdraws_the_registration() {
    use ro_protocol::rpcs::mmo_player_state_c as ps;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let channel = s.h.channel_of(s.h.session().actor_ids().unwrap().state);
    let bunch = s.h.client.actor_calls(
        channel,
        true,
        &[ue_client::call(
            &ps::ServerForceResetAndRefundPvpParams {},
            &ro_protocol::udp::MMO_PLAYER_STATE_C,
        )],
    );
    s.h.send(&[bunch]);
    s.later(Duration::from_secs(1));
    let mut asked = Vec::new();
    while let Ok(report) = heard.try_recv() {
        if let EventReport::Registration { by, request } = report {
            asked.push((by, request));
        }
    }
    assert_eq!(asked, [(s.h.character, RegistrationRpc::Unregister)]);
}

/// The lucky draw: a ticket request (`Server_RegisterLuckyDrawEvent`) goes to the event service; its success reaches
/// the client as the acknowledgement of the participation, `Client_LuckyDrawInterplayResult` (matrix-86 row 66, RE
/// 110952233), and `Client_UpdateClientTicketCount` with the tickets now held; a second request within the pace is
/// answered at once with the cooldown code, which the Interplay handler has no case for, as `Client_LuckyDrawResult`.
// covers: rpc:SocialSystemComponent_C.Client_LuckyDrawResult
// covers: rpc:SocialSystemComponent_C.Client_LuckyDrawInterplayResult
// covers: rpc:SocialSystemComponent_C.Client_UpdateClientTicketCount
#[tokio::test]
async fn a_lucky_draw_ticket_is_asked_for_and_answered() {
    use ro_game::event::message::LuckyInput;
    use ro_protocol::enums::LuckyDrawResultType;
    use ro_protocol::rpcs::social_system_component_c as social;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    // The answers go on the controller's social component, which the server writes once the client entered.
    s.h.authorize_enter_game();
    let viewer = s.h.viewer;
    let character = s.h.character;
    let mark = s.h.client.delivered.len();
    s.h.instance.event_rpc(viewer, EventRpc::LuckyTicket);
    s.h.ack();
    let mut asked = Vec::new();
    while let Ok(report) = heard.try_recv() {
        if let EventReport::LuckyJoin { by, .. } = report {
            asked.push(by);
        }
    }
    assert_eq!(asked, [character]);
    s.h.input(InstanceInput::Event(EventInput::Lucky(
        LuckyInput::Result {
            character,
            code: Some(LuckyDrawResultType::Success),
            tickets: Some(2),
        },
    )));
    s.h.ack();
    let acknowledged: Vec<_> =
        s.h.social_calls_since::<social::ClientLuckyDrawInterplayResultParams>(mark)
            .iter()
            .map(|r| r.interplay_result)
            .collect();
    assert_eq!(acknowledged, [Some(LuckyDrawResultType::Success)]);
    assert!(
        s.h.social_calls_since::<social::ClientLuckyDrawResultParams>(mark)
            .is_empty(),
        "the success is no outcome of the draw"
    );
    let counts: Vec<_> =
        s.h.social_calls_since::<social::ClientUpdateClientTicketCountParams>(mark)
            .iter()
            .map(|c| c.new_ticket_count)
            .collect();
    assert_eq!(counts, [Some(2)]);
    // Within the pace: the cooldown code at once, and the service is not asked.
    s.h.instance.event_rpc(viewer, EventRpc::LuckyTicket);
    s.h.ack();
    let codes: Vec<_> =
        s.h.social_calls_since::<social::ClientLuckyDrawResultParams>(mark)
            .iter()
            .map(|r| r.result_type)
            .collect();
    assert_eq!(codes, [Some(LuckyDrawResultType::InvalidRegisterCooldown)]);
    assert_eq!(
        s.h.social_calls_since::<social::ClientLuckyDrawInterplayResultParams>(mark)
            .len(),
        1,
        "no second acknowledgement"
    );
    assert!(heard.try_recv().is_err());
}

/// K403 (1), matrix-86 #67: the event service tells every ticket holder of a drawn round, and the client gets
/// `Client_LuckyDrawRollingResult` with the status Success and both lists empty (the winners stay on the server).
// covers: rpc:SocialSystemComponent_C.Client_LuckyDrawRollingResult
#[tokio::test]
async fn a_drawn_round_is_told_to_its_players() {
    use ro_game::event::message::LuckyInput;
    use ro_protocol::enums::LuckyDrawResultType;
    use ro_protocol::rpcs::social_system_component_c as social;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    s.h.authorize_enter_game();
    let character = s.h.character;
    let mark = s.h.client.delivered.len();
    s.h.input(InstanceInput::Event(EventInput::Lucky(LuckyInput::Rolled(
        character,
    ))));
    s.h.ack();
    let told =
        s.h.social_calls_since::<social::ClientLuckyDrawRollingResultParams>(mark);
    assert_eq!(told.len(), 1);
    let result = told[0].rolling_result.as_ref().unwrap();
    assert_eq!(
        result.status,
        i32::from(u8::from(LuckyDrawResultType::Success))
    );
    assert!(result.winner_list.is_empty() && result.reward_list.is_empty());
}

/// K363: the details window of the lucky draw (`GetLuckyDrawDetails`) asks the event service with its `IsRefresh`;
/// the service's answer reaches the client as `Client_SetLuckyDrawDetails` with the same `IsRefresh`. Without a
/// service the empty settings answer at once.
// covers: rpc:SocialSystemComponent_C.GetLuckyDrawDetails rpc:SocialSystemComponent_C.Client_SetLuckyDrawDetails
#[tokio::test]
async fn the_lucky_draw_details_are_asked_for_and_answered() {
    use ro_game::event::message::LuckyInput;
    use ro_protocol::rpcs::social_system_component_c as social;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    s.h.authorize_enter_game();
    let viewer = s.h.viewer;
    let character = s.h.character;
    let mark = s.h.client.delivered.len();
    // No service yet: the empty settings.
    s.h.instance
        .event_rpc(viewer, EventRpc::LuckyDetails { is_refresh: false });
    s.h.ack();
    let shown =
        s.h.social_calls_since::<social::ClientSetLuckyDrawDetailsParams>(mark);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].ld_settings.as_ref().unwrap().max_participants, 0);
    assert!(!shown[0].is_refresh);
    let (service, mut heard) = EventReporter::channel();
    // Past the pace of the first request: the tick of the connection takes the new time.
    s.h.clock.advance(std::time::Duration::from_secs(1));
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    s.h.instance
        .event_rpc(viewer, EventRpc::LuckyDetails { is_refresh: true });
    s.h.ack();
    let mut asked = Vec::new();
    while let Ok(report) = heard.try_recv() {
        if let EventReport::LuckyDetails { by, is_refresh } = report {
            asked.push((by, is_refresh));
        }
    }
    assert_eq!(asked, [(character, true)]);
    let details = ro_game::world::event::lucky_draw::details::LuckyDetails::write(None, true);
    assert!(details.ld_settings.is_some());
    s.h.input(InstanceInput::Event(EventInput::Lucky(
        LuckyInput::Details {
            character,
            details: None,
            is_refresh: true,
        },
    )));
    s.h.ack();
    let shown =
        s.h.social_calls_since::<social::ClientSetLuckyDrawDetailsParams>(mark);
    assert_eq!(shown.len(), 2);
    assert!(shown[1].is_refresh);
}

/// The GameRAP self page asks for the wheels of the spin board (`Server_GetSpinboardGroups`): the answer comes from
/// the content at once, as `Client_GetSpinboardGroups` with one entry per offered wheel; a second request within
/// the pace is not answered.
// covers: rpc:SocialSystemComponent_C.Server_GetSpinboardGroups rpc:SocialSystemComponent_C.Client_GetSpinboardGroups
#[tokio::test]
async fn the_spin_board_groups_are_asked_for_and_answered() {
    use ro_protocol::rpcs::social_system_component_c as social;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    s.h.authorize_enter_game();
    let viewer = s.h.viewer;
    let mark = s.h.client.delivered.len();
    s.h.instance.event_rpc(viewer, EventRpc::SpinGroups);
    s.h.ack();
    s.h.instance.event_rpc(viewer, EventRpc::SpinGroups);
    s.h.ack();
    let shown =
        s.h.social_calls_since::<social::ClientGetSpinboardGroupsParams>(mark);
    assert_eq!(shown.len(), 1, "the second request is within the pace");
    let offered = s.h.instance.content().spin_board.offered().count();
    assert_eq!(shown[0].group_details.as_ref().map_or(0, Vec::len), offered);
}

// covers: rpc:MMOPlayerState_C.EventJoinButtonCallback rpc:ModularPlayerCharacter_C.PvpWaitingUI
#[tokio::test]
async fn the_answers_to_a_registration_reach_the_client() {
    use ro_protocol::rpcs::mmo_player_state_c as ps;
    use ro_protocol::rpcs::modular_player_character_c as pawn;
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let character = s.h.character;
    let mark = s.h.client.delivered.len();
    for notice in [
        RegistrationNotice::Registered {
            event: "war".to_owned(),
            starts_in: 60,
            is_squad: false,
            locks_market: false,
        },
        RegistrationNotice::Refused(ro_game::event::registration::RegistrationLine::Closed),
        RegistrationNotice::Entering,
    ] {
        s.h.input(InstanceInput::Event(EventInput::Registration {
            character,
            notice,
        }));
        s.h.ack();
    }
    let answers: Vec<bool> =
        s.h.state_calls_since::<ps::EventJoinButtonCallbackParams>(mark)
            .iter()
            .map(|a| a.is_success)
            .collect();
    assert_eq!(answers, [true, false]);
    let pawn_channel = s.h.pawn_channel();
    let waiting =
        s.h.calls_since::<pawn::PvpWaitingUiParams>(mark, pawn_channel);
    assert_eq!(waiting.len(), 1, "{waiting:?}");
}

// covers: rpc:ModularPlayerCharacter_C.Server_PvpEscape
#[tokio::test]
async fn the_way_out_of_a_fight_counts_and_after_the_end_it_does_not() {
    let mut s = scene(Script::default(), true, war()).await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let viewer = s.h.viewer;
    for counts in [true, false] {
        s.h.instance
            .event_rpc(viewer, EventRpc::Registration(RegistrationRpc::Escape));
        assert_eq!(
            heard.try_recv(),
            Ok(EventReport::Left {
                room: EventRoomRunId(7),
                character: s.h.character,
                is_inside: true,
                counts,
            })
        );
        s.h.input(InstanceInput::Event(EventInput::Stop { run: ROOM }));
        s.later(Duration::from_secs(1));
    }
}

/// The war in which a team may give up.
fn war_with_surrender() -> RunSetup {
    let mut setup = war();
    let EventConfig::TeamWar(config) = &mut setup.config else {
        panic!("a team war: {:?}", setup.config);
    };
    config.is_surrender_allowed = true;
    setup
}

impl Scene {
    fn vote(&mut self, request: VoteRpc) {
        let viewer = self.h.viewer;
        self.h.instance.event_rpc(viewer, EventRpc::Vote(request));
        self.h.ack();
        self.h.ack();
    }
}

// covers: rpc:MMOPlayerController_C.Client_StartSurrenderVote
// covers: rpc:MMOPlayerController_C.Client_ChangeStateSurrenderVoteEnable
// covers: rpc:MMOPlayerController_C.Client_SurrenderVoteComplete
#[tokio::test]
async fn a_team_that_gives_up_loses() {
    let mut s = scene(Script::default(), true, war_with_surrender()).await;
    s.later(Duration::from_secs(299));
    let mark = s.h.client.delivered.len();
    s.vote(VoteRpc::StartSurrender);
    let starts = |s: &Scene| {
        s.h.controller_calls_since::<pc::ClientStartSurrenderVoteParams>(mark)
            .into_iter()
            .map(|p| (p.b_is_start, p.yes_choice_count, p.complete_choice_count))
            .collect::<Vec<_>>()
    };
    assert_eq!(starts(&s), [], "the fight is too young");
    s.later(Duration::from_secs(1));
    s.vote(VoteRpc::StartSurrender);
    // The request is the starter's Yes (PN 14.0.0): alone in its team, it decides the vote.
    assert_eq!(starts(&s), [(true, Some(1), Some(1))]);
    let choices =
        s.h.controller_calls_since::<pc::ClientChangeStateSurrenderVoteEnableParams>(mark);
    assert_eq!(choices[0].selected_choice, Some(1));
    s.vote(VoteRpc::Surrender { is_yes: true });
    let ended =
        s.h.controller_calls_since::<pc::ClientSurrenderVoteCompleteParams>(mark);
    assert_eq!(ended.len(), 1);
    assert!(ended[0].b_is_surrendered);
    assert_eq!(ended[0].surrendered_team_id, Some(1));
    assert_eq!(s.results(), [Winner::Team(2)]);
}

#[tokio::test]
async fn a_war_without_surrender_takes_no_vote() {
    let mut s = scene(Script::default(), true, war()).await;
    s.later(MINUTE * 6);
    s.vote(VoteRpc::StartSurrender);
    s.vote(VoteRpc::Surrender { is_yes: true });
    assert_eq!(s.results(), []);
}

/// The voices alone do not remove anybody: the player has to do nothing until the end of the vote. The request
/// from the wire is `wire.rs`.
#[tokio::test]
async fn a_silent_player_is_voted_out_and_one_that_moves_is_not() {
    let rules = InactivityRules::default();
    for moves in [false, true] {
        let mut setup = war();
        setup.expected = 3;
        let mut s = scene(Script::default(), true, setup).await;
        let mate = CharacterId(s.h.character.0 + 1002);
        let viewer = s.h.viewer;
        let step = |s: &mut Scene, time| {
            // The viewer is awake.
            s.h.instance.player_mut(viewer).unwrap().unit.position.x += 1.0;
            s.later(time);
        };
        step(&mut s, Duration::from_secs(1));
        step(&mut s, rules.silent_for);
        s.vote(VoteRpc::Inactive {
            target: i32::try_from(mate.0).unwrap(),
            is_yes: true,
        });
        if moves {
            let mate = s.h.instance.player_id(mate).unwrap();
            let mate = s.h.instance.player_mut(mate).unwrap();
            mate.unit.position.x += 1.0;
        }
        step(&mut s, rules.lasts);
        let removed: Vec<_> = std::iter::from_fn(|| s.reports.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::Left {
                    character,
                    is_inside,
                    counts,
                    ..
                } => Some((character, is_inside, counts)),
                _ => None,
            })
            .collect();
        let expected = if moves {
            vec![]
        } else {
            vec![(mate, true, false)]
        };
        assert_eq!(removed, expected, "{moves}");
    }
}

/// A vote about a silent teammate (`Receive_Team_AFK_Vote`) asks the team's voters with `Team_AFK_Vote`: the
/// silent player's number and name.
// covers: rpc:MMOPlayerState_C.Team_AFK_Vote
#[tokio::test]
async fn a_vote_about_a_silent_player_asks_the_voters() {
    use ro_protocol::rpcs::mmo_player_state_c as ps;
    let rules = InactivityRules::default();
    let mut setup = war();
    setup.expected = 3;
    let mut s = scene(Script::default(), true, setup).await;
    let mate = CharacterId(s.h.character.0 + 1002);
    let viewer = s.h.viewer;
    let step = |s: &mut Scene, time| {
        s.h.instance.player_mut(viewer).unwrap().unit.position.x += 1.0;
        s.later(time);
    };
    step(&mut s, Duration::from_secs(1));
    // The server asks in the tick in which the mate has been silent long enough.
    let mark = s.h.client.delivered.len();
    step(&mut s, rules.silent_for);
    s.vote(VoteRpc::Inactive {
        target: i32::try_from(mate.0).unwrap(),
        is_yes: true,
    });
    let asked = s.h.state_calls_since::<ps::TeamAfkVoteParams>(mark);
    let mate_name = {
        let id = s.h.instance.player_id(mate).unwrap();
        s.h.instance.player(id).unwrap().player.name.clone()
    };
    assert_eq!(
        asked
            .iter()
            .map(|a| (
                a.target_player_id,
                a.target_player_name.as_ref().map(|n| n.to_text().unwrap())
            ))
            .collect::<Vec<_>>(),
        [(Some(i32::try_from(mate.0).unwrap()), Some(mate_name))]
    );
}

/// K253 (2): what the players wear at the end changes no reward; what they wore at the arrival decides.
#[tokio::test]
async fn gear_changed_inside_pays_the_bracket_of_the_arrival() {
    let mut s = scene(Script::default(), true, war()).await;
    let viewer = s.h.viewer;
    let gear = |s: &Scene| {
        let player = &s.h.instance.player(viewer).unwrap().player;
        u32::try_from(player.derived.gear.gear_score).unwrap()
    };
    let arrived = gear(&s);
    let player = s.h.instance.player_mut(viewer).unwrap();
    player.derived.gear.gear_score += 5_000;
    player.level += 1;
    s.later(MINUTE * 11);
    assert_eq!(gear(&s), arrived + 5_000, "vacuum guard: it still wears it");
    let result = std::iter::from_fn(|| s.reports.try_recv().ok())
        .find_map(|report| match report {
            EventReport::Finished(result) => Some(result),
            _ => None,
        })
        .unwrap();
    let own = result
        .participants
        .iter()
        .find(|who| who.character == s.h.character)
        .unwrap();
    let ResultKey::Match { gear_score, .. } = own.reached else {
        panic!("{own:?}")
    };
    assert_eq!(gear_score, arrived);
}

/// A player under a punishment for gifts is not among the paid, also when it left before the end; the others are.
#[tokio::test]
async fn a_player_whose_gifts_are_forbidden_is_not_paid() {
    for (is_punished, leaves) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut s = scene(Script::default(), true, war()).await;
        s.later(Duration::from_secs(1));
        let own = s.h.character;
        let opponent = CharacterId(own.0 + 1001);
        // The one that may leave has no connection of its own in this test.
        let id = s.h.instance.player_id(opponent).unwrap();
        if is_punished {
            let row = PunishmentRow {
                affect_ip: false,
                affect_hardware: false,
                id: 1,
                owner: PunishmentOwner::Character(opponent),
                kind: i16::from(u8::from(Kind::EarnEventGiftPunishment)),
                starts_at: Timestamp::UNIX_EPOCH,
                ends_at: None,
            };
            let punishments = Punishments::from_rows(&[row]);
            s.h.instance.player_mut(id).unwrap().punishments = Arc::new(punishments);
        }
        s.later(Duration::from_secs(1));
        // The last seconds: a lost connection keeps its place in the fight.
        s.later(MINUTE * 10 - Duration::from_secs(5));
        if leaves {
            s.h.input(InstanceInput::PlayerLeave {
                character: opponent,
                admission: AdmissionId::new(10_001),
                reason: LeaveReason::Disconnected,
            });
            s.h.ack();
            assert!(s.h.instance.player_id(opponent).is_none(), "vacuum guard");
        }
        s.later(Duration::from_secs(10));
        let result = std::iter::from_fn(|| s.reports.try_recv().ok())
            .find_map(|report| match report {
                EventReport::Finished(result) => Some(result),
                _ => None,
            })
            .unwrap();
        let mut paid: Vec<_> = result
            .participants
            .iter()
            .map(|who| who.character)
            .collect();
        paid.sort();
        let expected = if is_punished {
            vec![own]
        } else {
            vec![own, opponent]
        };
        assert_eq!(paid, expected, "punished {is_punished}, left {leaves}");
    }
}
