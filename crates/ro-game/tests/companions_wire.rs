//! The friends and the party board as an instance and the viewer's client see them (Phase 6 Tasks 8 and 14,
//! `ro_game::social::companions`): the cards the instance shows, the mark of an entry, the question to a
//! leader, the away mark, and the calls no client sends. Both services run; what the board sends goes
//! through the test, which stands where World is.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/never_sent.rs"]
mod unsent;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use metrics_exporter_prometheus::PrometheusBuilder;
use rand::SeedableRng;
use remote::{Harness, VIEWER, empty_setup, tuning};
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_db::{MemAccountRepo, MemCharacterRepo, MemFriendRepo};
use ro_game::instance::InstanceInput;
use ro_game::moderation::punishment::Punishments;
use ro_game::social::companions::Companions;
use ro_game::social::finder::{self, Board, Draft, Entry, Filter, FinderRefusal, FinderRules};
use ro_game::social::friend::{self, FriendDeps, FriendRules, FriendSocket, Invitation};
use ro_game::social::roster::{Place, Sighting};
use ro_game::social::{Asker, Route, SocialDelivery, SocialInput};
use ro_game::unit::PlayerId;
use ro_game::world::{AdmissionId, TransferPort, TransferRequest};
use ro_net_ue::replication::{ContentObject, read_content_block_header};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::rep::{ReplicatedClass, Rpc};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::PartySeekingSet;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, udp};
use ro_util::{CharacterId, ManualClock, ZoneId};
use tokio::sync::mpsc;
use ue_client::{AnyRefs, call, take};

type Sent = (CharacterId, Option<AdmissionId>, SocialInput);

#[derive(Debug)]
struct Way(mpsc::UnboundedSender<Sent>);

impl Route for Way {
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput) {
        let _ = self.0.send((to, admission, input));
    }
}

#[derive(Debug)]
struct NoSockets;

impl FriendSocket for NoSockets {
    fn invite(&self, _to: CharacterId, _invitation: &Invitation) -> bool {
        false
    }

    fn list_changed(&self, _to: CharacterId) {}
}

#[derive(Debug)]
struct Port(Companions);

impl TransferPort for Port {
    fn serves(&self, _zone: ZoneId) -> bool {
        false
    }

    fn request(&self, _request: TransferRequest) {}

    fn companions(&self) -> Option<&Companions> {
        Some(&self.0)
    }
}

struct Wire {
    h: Harness,
    companions: Companions,
    way: mpsc::UnboundedReceiver<Sent>,
}

/// Lets the tasks of the services run dry.
async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

/// The viewer in the game; `queue` is the room of both services.
async fn wire(
    queue: usize,
    recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
) -> Wire {
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts, clock.clone()));
    let queue = NonZeroUsize::new(queue).unwrap();
    let (friends, _task) = friend::spawn(FriendDeps {
        repo: Arc::new(MemFriendRepo::new(characters)),
        socket: Arc::new(NoSockets),
        clock: clock.clone(),
        rng: Box::new(rand::rngs::StdRng::seed_from_u64(8)),
        rules: FriendRules::default(),
        queue,
    });
    let (tx, way) = mpsc::unbounded_channel();
    let board = Board::new(FinderRules::default(), HashMap::new());
    let (finder, _task) = finder::spawn(board, Arc::new(Way(tx)), clock, queue);
    let companions = Companions { friends, finder };
    let port = Arc::new(Port(companions.clone()));
    let mut h = Harness::new_using(empty_setup(), &tuning(128, 0), recorder, move |deps| {
        deps.session.transfers = port;
    })
    .await;
    h.tcp.drain().await;
    Wire { h, companions, way }
}

impl Wire {
    fn beside(&mut self, name: &str) -> PlayerId {
        let (id, _) = self.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
        self.h.instance.player_mut(id).unwrap().name = name.to_owned();
        self.h.update();
        id
    }

    fn character(&self, id: PlayerId) -> CharacterId {
        self.h.instance.player(id).unwrap().player.character
    }

    fn actor(&self, id: PlayerId) -> u64 {
        self.h.instance.player(id).unwrap().player.actor_id.get()
    }

    /// World says that the player is in the zone, and the player enters the board.
    async fn publish(&self, id: PlayerId) -> Result<(), FinderRefusal> {
        let place = Place {
            zone: ZoneId(common::DORION),
            wire_zone: ZoneId(common::DORION),
        };
        let character = self.character(id);
        let here = Sighting::Online(character, place);
        self.companions.finder.sighting(here).await;
        let draft = Draft {
            title: "x".to_owned(),
            ..Draft::default()
        };
        self.companions.finder.publish(character, draft).await
    }

    /// The entry of the player as it sees it itself.
    async fn entry(&self, id: PlayerId) -> Entry {
        let filter = Filter::default();
        let page = self.companions.finder.search(self.character(id), filter);
        page.await.unwrap().entries.remove(0)
    }

    /// Carries what the board sent into the instance, as World does, to whoever plays there.
    async fn deliver(&mut self) -> usize {
        settle().await;
        let mut count = 0;
        while let Ok((character, admission, input)) = self.way.try_recv() {
            let id = self.h.instance.player_id(character).unwrap();
            let now = self.h.instance.player(id).unwrap().admission;
            assert!(admission.is_none_or(|asked| asked == now));
            let to = Asker {
                character,
                admission: now,
            };
            let delivery = SocialDelivery { to, input };
            self.h.input(InstanceInput::Social(Box::new(delivery)));
            self.h.ack();
            count += 1;
        }
        count
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The client calls `rpc` on its `SocialSystemComponent` (one tick).
    fn social_rpc<R: Rpc>(&mut self, rpc: &R) {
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
        let fields = [call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C)];
        let bunch = self.h.client.object_calls(channel, &target, &fields);
        self.h.send(&[bunch]);
    }

    /// The client enters the game: from then on the server knows its component.
    fn enter_game(&mut self) {
        let channel = self.h.pc_channel();
        let fields = [call(
            &pc::AuthorizeEnterGameParams {},
            &udp::MMO_PLAYER_CONTROLLER_C,
        )];
        let bunch = self.h.client.actor_calls(channel, true, &fields);
        self.h.send(&[bunch]);
        self.h.ack();
    }

    /// The values of `IsAway` the client got since `mark`.
    fn away(&self, mark: usize) -> Vec<bool> {
        let channel = self.h.pc_channel();
        let mut values = Vec::new();
        for bunch in &self.h.client.delivered[mark..] {
            if bunch.channel != channel || bunch.open {
                continue;
            }
            let mut r = bunch.data.reader();
            while r.remaining() > 0 {
                let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
                let payload = take(&mut r, header.payload_bits);
                if header.has_rep_layout && matches!(header.object, ContentObject::StablyNamed(_)) {
                    let mut tape = payload.reader();
                    let read = udp::SocialSystemComponentCRep::read_props(&mut tape, &mut AnyRefs)
                        .unwrap();
                    values.push(*read.values.is_away.value().unwrap());
                }
            }
        }
        values
    }

    /// The marks and log lines the viewer's client got since the last look.
    async fn records(&mut self) -> Vec<TcpMessage> {
        let mut records = self.h.tcp.drain().await;
        records.retain(|msg| {
            matches!(
                msg,
                TcpMessage::PartySeekingSet(_) | TcpMessage::WriteLogFromServer(_)
            )
        });
        records
    }
}

fn mark_of(actor_id: u64, is_party_seeking: u8) -> TcpMessage {
    TcpMessage::PartySeekingSet(PartySeekingSet {
        actor_id,
        is_party_seeking,
    })
}

/// Both services have room for one message: the cards of three players come through all the same, and a
/// changed one again.
#[tokio::test]
async fn a_card_is_shown_until_it_is_taken_and_when_it_changes() {
    let mut w = wire(1, None).await;
    let bea = w.beside("Bea");
    let cem = w.beside("Cem");
    for _ in 0..5 {
        settle().await;
        w.h.ack();
    }
    settle().await;
    for (id, name) in [(bea, "Bea"), (cem, "Cem")] {
        w.publish(id).await.unwrap();
        assert_eq!(w.entry(id).await.card.name, name);
    }
    let viewer = w.h.viewer;
    w.publish(viewer).await.unwrap();

    let level = w.entry(bea).await.card.level;
    w.h.instance.player_mut(bea).unwrap().level = level + 1;
    w.h.ack();
    settle().await;
    assert_eq!(w.entry(bea).await.card.level, level + 1);
}

// covers: tcp:0x27:party_seeking_set rpc:MMOPlayerState_C.ServerChangeSeekParty
#[tokio::test]
async fn an_entry_marks_the_player_for_everyone_who_sees_it() {
    let mut w = wire(16, None).await;
    let bea = w.beside("Bea");
    settle().await;
    let viewer = w.h.viewer;
    w.publish(bea).await.unwrap();
    w.publish(viewer).await.unwrap();
    assert_eq!(w.deliver().await, 2);
    let (of_bea, own) = (w.actor(bea), w.actor(viewer));
    assert_eq!(w.records().await, [mark_of(of_bea, 2), mark_of(own, 2)]);
    let player = &w.h.instance.player(bea).unwrap().player;
    assert_eq!(player.remote_spawn_entry().unwrap().is_party_seeking, 2);

    // The client's word that it seeks changes nothing, its word that it does not ends the entry.
    for state in [1, 0] {
        let channel = w.h.channel_of(w.h.session().actor_ids().unwrap().state);
        let rpc = ps::ServerChangeSeekPartyParams {
            seek_party_state: (state != 0).then_some(state),
        };
        let fields = [call(&rpc, &udp::MMO_PLAYER_STATE_C)];
        let bunch = w.h.client.actor_calls(channel, true, &fields);
        w.h.send(&[bunch]);
        let expected = if state == 0 {
            vec![mark_of(own, 0)]
        } else {
            Vec::new()
        };
        assert_eq!(w.deliver().await, expected.len());
        assert_eq!(w.records().await, expected, "state {state}");
    }
}

// covers: rpc:SocialSystemComponent_C.Client_SeekPartyCanYouAddMeRequest
#[tokio::test]
async fn a_leader_gets_the_question_with_who_asks() {
    let mut w = wire(16, None).await;
    w.enter_game();
    let bea = w.beside("Bea");
    settle().await;
    let card = {
        let player = &w.h.instance.player(bea).unwrap().player;
        ro_game::social::roster::Card {
            clan_name: "Wolves".to_owned(),
            ..ro_game::social::roster::Card::of(player, None)
        }
    };
    let mark = w.mark();
    let to = Asker {
        character: w.h.character,
        admission: w.h.admission,
    };
    let input = SocialInput::Finder(finder::Word::Asks(Box::new(card.clone())), None);
    let delivery = SocialDelivery { to, input };
    w.h.input(InstanceInput::Social(Box::new(delivery)));
    w.h.ack();
    let channel = w.h.pc_channel();
    let asked: Vec<social::ClientSeekPartyCanYouAddMeRequestParams> = w.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::component_calls(d, &udp::SOCIAL_SYSTEM_COMPONENT_C))
        .map(|(_, rpc)| rpc)
        .collect();
    assert_eq!(asked.len(), 1);
    let text = |text: &Option<FString>| text.as_ref().unwrap().to_text().unwrap();
    assert_eq!(asked[0].player_id.map(i64::from), Some(card.character.0));
    assert_eq!(text(&asked[0].player_name), "Bea");
    assert_eq!(text(&asked[0].player_clan_name), "Wolves");
    assert_eq!(asked[0].player_level, Some(card.level));
    assert_eq!(asked[0].player_class.map(u8::from), Some(card.class));
    assert_eq!(asked[0].player_nation.map(u8::from), Some(card.nation));
}

// covers: rpc:SocialSystemComponent_C.Server_SeekPartyCanYouAddMeRequest
#[tokio::test]
async fn a_refused_question_is_a_line_and_a_fast_one_is_nothing() {
    let mut w = wire(16, None).await;
    let bea = w.beside("Bea");
    settle().await;
    let ask = social::ServerSeekPartyCanYouAddMeRequestParams {
        party_leader_id: Some(i32::try_from(w.character(bea).0).unwrap()),
    };
    for (advance, lines) in [
        (Duration::ZERO, 1),
        (Duration::from_millis(999), 0),
        (Duration::from_millis(1), 1),
    ] {
        w.h.clock.advance(advance);
        w.social_rpc(&ask);
        assert_eq!(w.deliver().await, lines, "{advance:?}");
        let records = w.records().await;
        assert_eq!(records.len(), lines, "{advance:?}");
        for record in records {
            let TcpMessage::WriteLogFromServer(line) = record else {
                panic!("not a line: {record:?}");
            };
            let expected = FinderRefusal::NoEntry.text();
            assert_eq!(line.log_text.to_str().unwrap(), expected);
        }
    }
}

/// Phase 6 Task 19: a player under a party ban asks no leader; the board hears nothing of it.
#[tokio::test]
async fn a_player_under_a_party_ban_asks_no_leader() {
    let mut w = wire(16, None).await;
    let bea = w.beside("Bea");
    settle().await;
    let ask = social::ServerSeekPartyCanYouAddMeRequestParams {
        party_leader_id: Some(i32::try_from(w.character(bea).0).unwrap()),
    };
    let ban = PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(w.h.character),
        kind: i16::from(u8::from(Kind::JoinOrCreatePartyPunishment)),
        starts_at: jiff::Timestamp::UNIX_EPOCH,
        ends_at: None,
    };
    let viewer = w.h.viewer;
    w.h.instance.player_mut(viewer).unwrap().punishments = Arc::new(Punishments::from_rows(&[ban]));
    let mark = w.mark();
    w.social_rpc(&ask);
    assert_eq!(w.deliver().await, 0);
    w.h.ack();
    let pawn_channel = w.h.pawn_channel();
    let told: Vec<pawn::ClientUpdatePunishmentParams> = w.h.calls_since(mark, pawn_channel);
    let kinds: Vec<_> = told.iter().map(|call| call.punishment_type).collect();
    assert_eq!(kinds, [Some(Kind::JoinOrCreatePartyPunishment)]);
    // Without the ban the board answers (Bea has no entry), at once: the refused one took no turn.
    w.h.instance.player_mut(viewer).unwrap().punishments = Arc::default();
    w.social_rpc(&ask);
    assert_eq!(w.deliver().await, 1);
}

/// The window of a whisper opens for a player that plays, with the name the server knows and not the one
/// that was sent; for another the client gets the id it shows as "not online".
// covers: rpc:SocialSystemComponent_C.Server_isOnline rpc:SocialSystemComponent_C.Client_CommandPm
#[tokio::test]
async fn a_whisper_opens_for_who_plays() {
    let mut w = wire(16, None).await;
    w.enter_game();
    let bea = w.beside("Bea");
    settle().await;
    let bea = i32::try_from(w.character(bea).0).unwrap();
    let text = |text: &Option<FString>| text.as_ref().unwrap().to_text().unwrap();
    for (id, expected) in [(bea, (bea, "Bea")), (999_999, (-1, "Ann"))] {
        w.h.clock.advance(Duration::from_millis(500));
        let mark = w.mark();
        let ask = social::ServerIsOnlineParams {
            name: Some(FString::new("Ann")),
            message: Some(FString::new("hi")),
            player_id: Some(id),
        };
        w.social_rpc(&ask);
        assert_eq!(w.deliver().await, 1);
        // Too fast for a second one.
        w.social_rpc(&ask);
        assert_eq!(w.deliver().await, 0);
        w.h.ack();
        let channel = w.h.pc_channel();
        let opened: Vec<social::ClientCommandPmParams> = w.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::component_calls(d, &udp::SOCIAL_SYSTEM_COMPONENT_C))
            .map(|(_, rpc)| rpc)
            .collect();
        assert_eq!(opened.len(), 1);
        let seen = (opened[0].id.unwrap_or(0), text(&opened[0].player_name));
        assert_eq!(seen, (expected.0, expected.1.to_owned()));
        assert_eq!(text(&opened[0].message), "hi");
        assert!(!opened[0].is_nation);
    }
}

// covers: rpc:SocialSystemComponent_C.Server_SetStatus
#[tokio::test]
async fn the_away_mark_comes_back_once() {
    let mut w = wire(16, None).await;
    w.enter_game();
    for (asked, expected) in [
        (false, vec![]),
        (true, vec![true]),
        (true, vec![]),
        (false, vec![false]),
    ] {
        let mark = w.mark();
        w.social_rpc(&social::ServerSetStatusParams { is_away: asked });
        w.h.ack();
        assert_eq!(w.away(mark), expected, "asked for {asked}");
    }
}

// covers: rpc:SocialSystemComponent_C.Server_FriendAddRequest rpc:SocialSystemComponent_C.Server_InsertFriendVerification rpc:SocialSystemComponent_C.Server_RefreshFriendListRequest rpc:SocialSystemComponent_C.Server_RemoveFriend rpc:SocialSystemComponent_C.Server_RemoveSeekingParty rpc:SocialSystemComponent_C.Server_GetServerList
// covers: rpc:SocialSystemComponent_C.Server_RefreshSeekingPartyByFilter
#[tokio::test]
async fn a_call_no_client_sends_is_a_violation() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let mut w = wire(16, Some(&recorder)).await;
    let name = || Some(FString::new("Bea"));
    w.social_rpc(&social::ServerFriendAddRequestParams {
        target_name: name(),
    });
    w.social_rpc(&social::ServerInsertFriendVerificationParams {
        target_name: name(),
    });
    w.social_rpc(&social::ServerRefreshFriendListRequestParams {
        is_load_database: true,
    });
    w.social_rpc(&social::ServerRemoveFriendParams {
        player_id: Some(1),
        target_name: name(),
    });
    w.social_rpc(&social::ServerRemoveSeekingPartyParams {});
    w.social_rpc(&social::ServerGetServerListParams {});
    // A struct parameter is always sent, so the call carries a filter (its fields are not read).
    let filter = ro_protocol::structs::SeekingPartyFilter {
        user_nation: ro_protocol::enums::Nation::Karus,
        find_type: 0,
        by_min_level: 1,
        by_max_level: 85,
        b_location_index: 0,
        by_class_type: 0,
        by_search_page_start_index: 0,
        e_party_type: ro_protocol::enums::EFindPartyType::PartyTypeAnything,
    };
    w.social_rpc(&social::ServerRefreshSeekingPartyByFilterParams {
        filter_details: Some(filter),
        b_get_server_list: true,
    });
    let counted = handle
        .render()
        .lines()
        .find(|line| line.starts_with("ro_violations_total") && line.contains("unexpected_message"))
        .and_then(|line| line.rsplit(' ').next()?.parse::<f64>().ok());
    assert_eq!(counted, Some(7.0));
    assert_eq!(w.deliver().await, 0);
}

/// K308 (4): the friends, the party board, the whispers and the clan's messages run over the sockets, and
/// the zone copies of their records stay unsent until a recording shows them on official (recording item
/// 27). The party board with a seeking player and a leader's question, a whisper and the friend calls of
/// the zone, then three seconds of ticks: no record of the table reaches the client
/// (`common/never_sent.rs`).
// covers: rpc:MMOPlayerState_C.ClinetClanMessagePM
// covers: rpc:MMOPlayerState_C.ClinetSendSeekingPartyStatusUpdate
// covers: rpc:SocialSystemComponent_C.Client_FriendAddRequest
// covers: rpc:SocialSystemComponent_C.Client_FriendAddRequestCall
// covers: rpc:SocialSystemComponent_C.Client_FriendRequestSendStatus
// covers: rpc:SocialSystemComponent_C.Client_UpdateFriendList
#[tokio::test]
async fn what_the_sockets_carry_is_never_sent_on_the_zone() {
    // The group this test proves, read from the generated table (vacuum guard: the K308 rows of the
    // friends, the board and the clan's messages).
    let socket_only = unsent::rows("K308", "rpc:");
    assert_eq!(socket_only.len(), 6, "{socket_only:?}");

    let mut w = wire(16, None).await;
    w.enter_game();
    let bea = w.beside("Bea");
    settle().await;
    // The party board: both enter it; the viewer says that it seeks, then that it does not.
    let viewer = w.h.viewer;
    w.publish(bea).await.unwrap();
    w.publish(viewer).await.unwrap();
    w.deliver().await;
    let state = w.h.channel_of(w.h.session().actor_ids().unwrap().state);
    for seek_party_state in [Some(1), None] {
        let rpc = ps::ServerChangeSeekPartyParams { seek_party_state };
        let fields = [call(&rpc, &udp::MMO_PLAYER_STATE_C)];
        let bunch = w.h.client.actor_calls(state, true, &fields);
        w.h.send(&[bunch]);
        w.deliver().await;
    }
    // A player asks the viewer to take it into its party.
    let card = {
        let player = &w.h.instance.player(bea).unwrap().player;
        ro_game::social::roster::Card::of(player, None)
    };
    let to = Asker {
        character: w.h.character,
        admission: w.h.admission,
    };
    let input = SocialInput::Finder(finder::Word::Asks(Box::new(card)), None);
    w.h.input(InstanceInput::Social(Box::new(SocialDelivery {
        to,
        input,
    })));
    w.h.ack();
    // A whisper to Bea.
    w.h.clock.advance(Duration::from_millis(500));
    w.social_rpc(&social::ServerIsOnlineParams {
        name: Some(FString::new("Bea")),
        message: Some(FString::new("hi")),
        player_id: Some(i32::try_from(w.character(bea).0).unwrap()),
    });
    w.deliver().await;
    // The friend calls of the zone, which no client sends (the friends run over the clan socket).
    w.social_rpc(&social::ServerFriendAddRequestParams {
        target_name: Some(FString::new("Bea")),
    });
    w.social_rpc(&social::ServerRefreshFriendListRequestParams {
        is_load_database: true,
    });
    w.deliver().await;
    let tick = Duration::from_millis(1000 / u64::from(zone_join::TICK_HZ));
    for _ in 0..90 {
        w.h.clock.advance(tick);
        w.h.ack();
    }
    let tcp = w.h.tcp.drain().await;

    let seen = unsent::Seen::read(&w.h, &tcp);
    // Vacuum guards: the board's mark over TCP, the question and the whisper's window on the component,
    // and the PlayerState's channel read.
    for record in [
        "tcp:0x27:party_seeking_set",
        "rpc:SocialSystemComponent_C.Client_SeekPartyCanYouAddMeRequest",
        "rpc:SocialSystemComponent_C.Client_CommandPm",
    ] {
        assert!(seen.has(record), "{record}: {:?}", seen.records);
    }
    assert!(
        seen.bunches_of(&udp::MMO_PLAYER_STATE_C) > 0,
        "{:?}",
        seen.bunches
    );
    let checked = seen.assert_none_never_sent();
    assert!(checked >= socket_only.len(), "{checked}");
}

/// Built and never sent (Phase 6 Task 18): no Blueprint shows `Client_GetServerList`, and its request is refused
/// ([`a_call_no_client_sends_is_a_violation`]). The list of a server that shares no PvP zones is empty, writes no
/// address, and reads back as the client reads it.
// covers: rpc:SocialSystemComponent_C.Client_GetServerList
#[test]
fn the_server_list_record_is_empty_and_reads_back() {
    let record = ro_game::social::companions::server_list();
    // The empty list: an empty array is written as an absent parameter, which reads back as `None`.
    assert_eq!(record.server_list, None);
    let mut w = ro_bitstream::BitWriter::new();
    record
        .write_params(&mut w, &mut ue_client::AnyRefs)
        .unwrap();
    let bits = ro_net_ue::Bits::from_writer(w);
    let read: social::ClientGetServerListParams = ue_client::decode(&bits);
    assert_eq!(read, record);
}
