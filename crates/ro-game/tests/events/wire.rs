//! The event requests of the client through real bunches (R-PROTO-8; P9-501): each one is decoded from its
//! bits on the object the client calls it on (the controller, its PlayerState, or the controller's
//! `SocialSystemComponent`), and a malformed one is a `malformed_packet` violation that changes nothing. The
//! Collection Race Plus window (Task 31) is answered as "not running": no scenario exists.

use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle, PrometheusRecorder};
use ro_bitstream::BitWriter;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::ECollectionRacePlusResultCode;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, udp};

use super::*;

/// The violations of `kind` counted so far.
pub(super) fn violations(metrics: &PrometheusHandle, kind: &str) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\"")))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

/// A call of `R` on an object of `class` whose parameters are `bits` zero bits instead of its own.
pub(super) fn malformed<R: Rpc>(class: &ClassInfo, bits: u32) -> BitWriter {
    let bound = u32::from(class.net_field_count.unwrap()) + 1;
    let mut w = BitWriter::new();
    w.write_int_wrapped(u32::from(R::INFO.index.unwrap()), bound);
    w.write_int_packed(bits);
    for _ in 0..bits {
        w.write_bit(false);
    }
    w
}

/// A scene whose instance counts its violations.
async fn counted(in_room: bool, setup: RunSetup) -> (Scene, PrometheusHandle) {
    let recorder: PrometheusRecorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let stage = Stage {
        recorder: Some(&recorder),
        ..Stage::default()
    };
    let s = scene_with(Script::default(), in_room, setup, stage).await;
    (s, metrics)
}

impl Scene {
    /// `fields` on the viewer's controller, then two acknowledged ticks.
    fn on_controller(&mut self, fields: &[BitWriter]) {
        let channel = self.h.pc_channel();
        let bunch = self.h.client.actor_calls(channel, true, fields);
        self.h.send(&[bunch]);
        self.h.ack();
    }

    /// `fields` on the viewer's PlayerState, then two acknowledged ticks.
    fn on_state(&mut self, fields: &[BitWriter]) {
        let channel = self
            .h
            .channel_of(self.h.session().actor_ids().unwrap().state);
        let bunch = self.h.client.actor_calls(channel, true, fields);
        self.h.send(&[bunch]);
        self.h.ack();
    }

    /// `fields` on the `SocialSystemComponent` of the viewer's controller, then two acknowledged ticks.
    fn on_social(&mut self, fields: &[BitWriter]) {
        let controller = self.h.session().actor_ids().unwrap().controller;
        let target = ContentObject::ClientSubObject(ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(controller.0),
                    name: FString::new("SocialSystemComponent"),
                    network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
                }),
            })),
        });
        let channel = self.h.pc_channel();
        let bunch = self.h.client.object_calls(channel, &target, fields);
        self.h.send(&[bunch]);
        self.h.ack();
    }
}

/// The lucky draw's ticket request on the social component reaches the event service; one with three bits
/// too few is refused and asks for nothing.
// covers: rpc:SocialSystemComponent_C.Server_RegisterLuckyDrawEvent
#[tokio::test]
async fn a_ticket_request_is_decoded_from_the_social_component() {
    let (mut s, metrics) = counted(false, festival(None, RunMemory::default())).await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    s.h.authorize_enter_game();
    let component = &udp::SOCIAL_SYSTEM_COMPONENT_C;
    let request = social::ServerRegisterLuckyDrawEventParams {
        item_id: Some(1),
        itemslot: Some(2),
        item_amount: Some(3),
    };
    // Three i32: 96 bits.
    s.on_social(&[malformed::<social::ServerRegisterLuckyDrawEventParams>(
        component, 93,
    )]);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
    assert!(heard.try_recv().is_err(), "a refused request asks nothing");
    s.on_social(&[ue_client::call(&request, component)]);
    let asked: Vec<_> = std::iter::from_fn(|| heard.try_recv().ok())
        .filter_map(|report| match report {
            EventReport::LuckyJoin { by, .. } => Some(by),
            _ => None,
        })
        .collect();
    assert_eq!(asked, [s.h.character]);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
}

/// The rank window's request on the social component is answered with `ClinetGetPlayerRank`; one with a
/// payload is refused and not answered.
// covers: rpc:SocialSystemComponent_C.ServerGetPlayerRank
#[tokio::test]
async fn a_rank_request_is_decoded_from_the_social_component() {
    let (mut s, metrics) = counted(false, festival(None, RunMemory::default())).await;
    s.h.authorize_enter_game();
    let component = &udp::SOCIAL_SYSTEM_COMPONENT_C;
    let mark = s.h.client.delivered.len();
    s.on_social(&[malformed::<social::ServerGetPlayerRankParams>(component, 8)]);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
    let answers = |s: &Scene| {
        s.h.social_calls_since::<social::ClinetGetPlayerRankParams>(mark)
            .len()
    };
    assert_eq!(answers(&s), 0, "a refused request is not answered");
    s.on_social(&[ue_client::call(
        &social::ServerGetPlayerRankParams {},
        component,
    )]);
    assert_eq!(answers(&s), 1);
}

/// The surrender vote through the controller: `Server_StartSurrenderVote` opens it (the starter's Yes decides
/// it alone in its team), and `Server_ApplySurrenderVote` with 1 is a Yes. A start with a payload is refused.
// covers: rpc:MMOPlayerController_C.Server_StartSurrenderVote rpc:MMOPlayerController_C.Server_ApplySurrenderVote
#[tokio::test]
async fn the_surrender_requests_are_decoded_from_the_controller() {
    let (mut s, metrics) = counted(true, war_with_surrender()).await;
    s.later(Duration::from_secs(300));
    let controller = &udp::MMO_PLAYER_CONTROLLER_C;
    let mark = s.h.client.delivered.len();
    let starts = |s: &Scene| {
        s.h.controller_calls_since::<pc::ClientStartSurrenderVoteParams>(mark)
            .len()
    };
    s.on_controller(&[malformed::<pc::ServerStartSurrenderVoteParams>(
        controller, 8,
    )]);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
    assert_eq!(starts(&s), 0, "a refused request starts no vote");
    s.on_controller(&[ue_client::call(
        &pc::ServerStartSurrenderVoteParams {},
        controller,
    )]);
    assert_eq!(starts(&s), 1);
    s.on_controller(&[ue_client::call(
        &pc::ServerApplySurrenderVoteParams { choice: Some(1) },
        controller,
    )]);
    s.h.ack();
    let ended =
        s.h.controller_calls_since::<pc::ClientSurrenderVoteCompleteParams>(mark);
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert!(ended[0].b_is_surrendered);
    assert_eq!(s.results(), [Winner::Team(2)]);
}

/// The vote about a silent teammate through the PlayerState (`Receive_Team_AFK_Vote`): a short one is refused
/// and counts nothing; the whole one removes the silent mate at the end of the vote.
// covers: rpc:MMOPlayerState_C.Receive_Team_AFK_Vote
#[tokio::test]
async fn an_inactivity_vote_is_decoded_from_the_player_state() {
    let rules = InactivityRules::default();
    let mut setup = war();
    setup.expected = 3;
    let (mut s, metrics) = counted(true, setup).await;
    let mate = CharacterId(s.h.character.0 + 1002);
    let viewer = s.h.viewer;
    let step = |s: &mut Scene, time| {
        s.h.instance.player_mut(viewer).unwrap().unit.position.x += 1.0;
        s.later(time);
    };
    step(&mut s, Duration::from_secs(1));
    step(&mut s, rules.silent_for);
    let state = &udp::MMO_PLAYER_STATE_C;
    // Two i32 and a bool: 65 bits.
    s.on_state(&[malformed::<ps::ReceiveTeamAfkVoteParams>(state, 40)]);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
    s.on_state(&[ue_client::call(
        &ps::ReceiveTeamAfkVoteParams {
            target_player_id: Some(i32::try_from(mate.0).unwrap()),
            required_voters: Some(1),
            is_yes: true,
        },
        state,
    )]);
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
    assert_eq!(removed, [(mate, true, false)]);
}

/// The Collection Race Plus window while no race runs: an acceptance and a completion are answered on the pawn
/// with `NotRunning` for scenario 0 (the completion without a reward); the status request gets no answer; a
/// request with a payload is refused and not answered.
// covers: rpc:MMOPlayerController_C.Server_CollectionRacePlusAcceptRequest
// covers: rpc:MMOPlayerController_C.Server_CollectionRacePlusComplete
// covers: rpc:MMOPlayerController_C.Server_CollectionRacePlusGetStatusAll
// covers: rpc:ModularPlayerCharacter_C.SendClinetCollectionRacePlusAcceptResult
// covers: rpc:ModularPlayerCharacter_C.SendClinetCollectionRacePlusCompleteResult
#[tokio::test]
async fn the_race_window_is_told_that_no_race_runs() {
    let (mut s, metrics) = counted(false, festival(None, RunMemory::default())).await;
    let controller = &udp::MMO_PLAYER_CONTROLLER_C;
    let pawn_channel = s.h.pawn_channel();
    let mark = s.h.client.delivered.len();
    let accepted = |s: &Scene| {
        s.h.calls_since::<pawn::SendClinetCollectionRacePlusAcceptResultParams>(mark, pawn_channel)
    };
    let completed = |s: &Scene| {
        s.h.calls_since::<pawn::SendClinetCollectionRacePlusCompleteResultParams>(
            mark,
            pawn_channel,
        )
    };
    s.on_controller(&[malformed::<pc::ServerCollectionRacePlusAcceptRequestParams>(controller, 8)]);
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
    assert!(accepted(&s).is_empty(), "a refused request is not answered");

    s.on_controller(&[ue_client::call(
        &pc::ServerCollectionRacePlusAcceptRequestParams {},
        controller,
    )]);
    let not_running = Some(ECollectionRacePlusResultCode::NotRunning);
    let answers = accepted(&s);
    assert_eq!(answers.len(), 1, "{answers:?}");
    // The engine leaves out a parameter that equals its default: scenario 0 arrives as none.
    assert_eq!(
        (answers[0].scenario_id.unwrap_or(0), answers[0].result_code),
        (0, not_running)
    );

    s.on_controller(&[ue_client::call(
        &pc::ServerCollectionRacePlusCompleteParams {},
        controller,
    )]);
    let answers = completed(&s);
    assert_eq!(answers.len(), 1, "{answers:?}");
    // The engine leaves out a parameter that equals its default: scenario 0 arrives as none.
    assert_eq!(
        (answers[0].scenario_id.unwrap_or(0), answers[0].result_code),
        (0, not_running)
    );
    assert!(
        answers[0].rewards.as_ref().is_none_or(Vec::is_empty),
        "nothing is paid: {:?}",
        answers[0]
    );

    let before = s.h.client.delivered.len();
    s.on_controller(&[ue_client::call(
        &pc::ServerCollectionRacePlusGetStatusAllParams {},
        controller,
    )]);
    let status =
        s.h.calls_since::<pawn::SendClinetUpdateCollectionRacePlusAllParams>(before, pawn_channel);
    assert!(status.is_empty(), "{status:?}");
    assert_eq!((accepted(&s).len(), completed(&s).len()), (1, 1));
    assert_eq!(violations(&metrics, "malformed_packet"), 1.0);
}

/// With the event service there, the race window's requests go to it with what the instance knows of the player,
/// and its answers reach the player's pawn (K391 (1)).
#[tokio::test]
async fn a_running_race_is_asked_through_the_service_and_its_answers_reach_the_pawn() {
    use ro_game::event::collection_race::plus::CollectionRaceRpc;
    use ro_game::event::message::RaceReport;
    use ro_game::event::notice::EventCall;
    let (mut s, _metrics) = counted(false, festival(None, RunMemory::default())).await;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let controller = &udp::MMO_PLAYER_CONTROLLER_C;
    s.on_controller(&[ue_client::call(
        &pc::ServerCollectionRacePlusAcceptRequestParams {},
        controller,
    )]);
    let asked: Vec<_> = std::iter::from_fn(|| heard.try_recv().ok())
        .filter_map(|report| match report {
            EventReport::Race(RaceReport::Request {
                character,
                request,
                facts,
            }) => Some((character, request, facts.level)),
            _ => None,
        })
        .collect();
    let level = s.h.instance.player(s.h.viewer).unwrap().player.level;
    assert_eq!(asked, [(s.h.character, CollectionRaceRpc::Accept, level)]);
    let pawn_channel = s.h.pawn_channel();
    let mark = s.h.client.delivered.len();
    s.h.input(InstanceInput::Event(EventInput::RaceTell {
        character: s.h.character,
        call: Box::new(EventCall::race_accepted(
            1,
            ECollectionRacePlusResultCode::Success,
        )),
    }));
    s.h.ack();
    let answers =
        s.h.calls_since::<pawn::SendClinetCollectionRacePlusAcceptResultParams>(mark, pawn_channel);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!(answers[0].scenario_id, Some(1));
}
