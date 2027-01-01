//! The GM panel's calls of Phase 8 (Task 21) in the instance and through World: the user card, the zone
//! list, the time and the map count, a kill of everything of a kind, the bag expansion, the typed commands
//! (with those of K291), and the row each one leaves.

use super::*;
use std::num::NonZeroU8;

use ro_content::event::EventRows;
use ro_content::event::definition::EventDefinitionRow;
use ro_game::event::message::{Attach, EventInput, EventReport, EventReporter};
use ro_game::event::run::{RoomFacts, RunKey, RunSetup};
use ro_game::gm::{BanNotice, GmAction, GmAudit, GmClientCall, GmOrder};
use ro_game::instance::InstanceInput;
use ro_game::unit::PlayerId;
use ro_game::world::{HomePlace, RoomKey, RoomPlace, RoomSeat};
use ro_protocol::enums::{AuthorityTypes, EGmModeType};
use ro_protocol::ue::Name;
use ro_util::Clock as _;
use tokio::sync::oneshot;

/// The panel's calls of this task without a kill, `who` the named player.
fn calls(who: &str) -> Vec<BitWriter> {
    vec![
        call(
            &social::ServerGmGetUserInfoParams {
                str_player_name: name(who),
            },
            component(),
        ),
        call(
            &social::ServerGmGetActiveZoneListParams {
                process_index: Some(3),
            },
            component(),
        ),
        call(&social::ServerGmGetGameTimeParams {}, component()),
        call(
            &social::ServerSocialCommandGetMapCountParams {},
            component(),
        ),
        call(
            &social::ServerGmUpdatePlayerAuthorityParams {
                str_player_name: name(who),
                new_authority: Some(AuthorityTypes::AuthorityLimitedGameMaster),
            },
            component(),
        ),
    ]
}

fn typed(command: &str, message: &str) -> BitWriter {
    call(
        &social::ServerExecuteServerCommandParams {
            command: Some(Name::Text {
                name: FString::new(command),
                number: 0,
            }),
            message: name(message),
        },
        component(),
    )
}

fn bag_expansion(index: i32) -> BitWriter {
    call(
        &pawn::RobBagExpansionSlotsParams {
            i_bag_index: Some(index),
        },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )
}

fn audited(g: &mut Gm) -> mpsc::Receiver<GmAudit> {
    let (tx, rows) = mpsc::channel(16);
    g.h.instance.set_gm_audit(tx);
    rows
}

/// Every call of this task from a lower rank does nothing: the player's and the limited GM's alike. The
/// buttons of the panel are a violation of a changed client; a typed command is not.
// covers: rpc:SocialSystemComponent_C.Server_GmUpdatePlayerAuthority
#[tokio::test]
async fn a_player_and_a_limited_gm_get_no_gm_answer() {
    for rank in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let mut g = gm(rank).await;
        let mut rows = audited(&mut g);
        let own = g.name();
        let buttons = calls(&own);
        let count = buttons.len();
        g.panel(&buttons);
        g.pawn_calls(&[bag_expansion(0)]);
        assert_eq!(g.violations("unauthorized_gm"), (count + 1) as f64);
        assert_eq!(g.violations("unexpected_message"), 0.0, "vacuum guard");
        g.panel(&[typed("GiveItem", "389020000"), typed("LevelJump", "85")]);
        assert_eq!(g.violations("unauthorized_gm"), (count + 1) as f64);
        assert_eq!(g.violations("unexpected_message"), 2.0);
        assert!(g.forwards.try_recv().is_err(), "{rank:?}: nothing goes on");
        assert!(rows.try_recv().is_err(), "{rank:?}: no row");
        g.no_item_job();
        assert_eq!((g.player().level, g.player().authority), (82, rank));
        let lines = g.h.tcp.drain().await;
        assert!(
            !lines
                .iter()
                .any(|m| matches!(m, TcpMessage::WriteLogFromServer(_))),
            "{rank:?}"
        );
    }
}

// covers: rpc:SocialSystemComponent_C.Server_GmGetUserInfo
// covers: rpc:SocialSystemComponent_C.Client_OutputUserInfoDetails
// covers: rpc:SocialSystemComponent_C.Server_GmGetActiveZoneList
// covers: rpc:SocialSystemComponent_C.Client_Client_GetActiveZoneList
// covers: rpc:SocialSystemComponent_C.Server_GmGetGameTime
// covers: rpc:SocialSystemComponent_C.Server_SocialCommand_GetMapCount
#[tokio::test]
async fn a_full_gm_reads_the_card_the_list_the_time_and_the_count() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let own = g.name();
    let mut questions = calls(&own);
    questions.truncate(4);
    g.panel(&questions);
    let mark = g.mark();

    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    let cards = g.social_rpcs::<social::ClientOutputUserInfoDetailsParams>(mark);
    let expected = {
        let p = g.player();
        social::ClientOutputUserInfoDetailsParams {
            user_name: name(&own),
            player_class: Some(p.class),
            player_race: Some(p.race),
            player_nation: Some(p.nation),
        }
    };
    assert_eq!(cards, [expected]);

    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    let lists = g.social_rpcs::<social::ClientClientGetActiveZoneListParams>(mark);
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].process_index, Some(3));
    let zones = lists[0].zone_list.as_ref().unwrap();
    assert_eq!(zones.len(), 1, "the one channel of the test");
    assert_eq!(zones[0].total_user, 1, "the GM");
    assert_eq!(zones[0].zone_ip, FString::new(""));

    let Ok(GmOutcome::Text(time)) = g.forwarded().await else {
        panic!("the time is a line");
    };
    assert!(time.starts_with("Server time: 20"), "{time}");
    let Ok(GmOutcome::Text(count)) = g.forwarded().await else {
        panic!("the count is a line");
    };
    assert!(count.starts_with("Players: 1 - "), "{count}");
}

/// `AllSsid`: everything of the target's kind in this instance dies, and nothing without it.
#[tokio::test]
async fn a_kill_of_all_stays_in_its_instance() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut rows = audited(&mut g);
    let spawned = g
        .execute(GmCommand::SpawnMonster {
            near: g.h.character,
            npc: world::MONSTER,
            count: 3,
            at: None,
            radius_cm: 100.0,
        })
        .await;
    assert_eq!(spawned, Ok(GmOutcome::Spawned { count: 3 }));
    g.h.update();
    let alive = |g: &Gm| {
        g.h.instance
            .npcs()
            .iter()
            .filter(|(_, n)| n.is_alive())
            .count()
    };
    assert_eq!(alive(&g), 4);
    let kill = |g: &Gm, all| {
        call(
            &social::ServerGmKillNpcParams {
                p_target: Some(g.object(g.npc)),
                force_kill: false,
                all_ssid: all,
            },
            component(),
        )
    };
    let all = kill(&g, true);
    g.panel(&[all]);
    assert_eq!(alive(&g), 0);
    assert_eq!(
        rows.try_recv().unwrap().detail,
        "Server_GmKillNpc all of its kind: done"
    );

    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.execute(GmCommand::SpawnMonster {
        near: g.h.character,
        npc: world::MONSTER,
        count: 3,
        at: None,
        radius_cm: 100.0,
    })
    .await
    .unwrap();
    g.h.update();
    let one = kill(&g, false);
    g.panel(&[one]);
    assert_eq!(alive(&g), 3);
}

/// `RobBagExpansionSlots` gives: the GM's instance hands it on, and it becomes an exchange of the item core
/// like every give.
// covers: rpc:ModularPlayerCharacter_C.RobBagExpansionSlots
#[tokio::test]
async fn a_gm_opens_a_bag_and_another_index_does_nothing() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut rows = audited(&mut g);
    for index in [-1, 2] {
        g.pawn_calls(&[bag_expansion(index)]);
        assert!(g.forwards.try_recv().is_err(), "{index}");
        let row = rows.try_recv().unwrap();
        assert_eq!(
            row.detail,
            format!("RobBagExpansionSlots {index}: out_of_range")
        );
    }
    g.pawn_calls(&[bag_expansion(1)]);
    let forward = g.forwards.try_recv().unwrap();
    assert_eq!(forward.call, GmCall::BagExpansion { index: 1 });
    assert_eq!(forward.call.pieces_given(), 1, "it counts for the hour");
}

/// P9-590: a full audit queue loses no GM action. The rows the queue cannot take wait in the instance, in
/// their order, and go out on the next ticks once the writer has taken the earlier ones; the tick never waits.
#[tokio::test]
async fn a_full_audit_queue_loses_no_gm_action() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let (tx, mut rows) = mpsc::channel(1);
    g.h.instance.set_gm_audit(tx);
    let indexes = [-1, 2, -3];
    for index in indexes {
        g.pawn_calls(&[bag_expansion(index)]);
    }
    let mut details = Vec::new();
    for _ in 0..indexes.len() {
        let row = rows.try_recv().expect("one row a tick, none dropped");
        details.push(row.detail);
        g.h.tick();
    }
    assert!(rows.try_recv().is_err(), "no row twice");
    let wanted: Vec<String> = indexes
        .iter()
        .map(|index| format!("RobBagExpansionSlots {index}: out_of_range"))
        .collect();
    assert_eq!(details, wanted, "vacuum guard: three rows in their order");
}

/// A typed command is read in the GM's instance and carried out through World, on the GM itself.
// covers: rpc:SocialSystemComponent_C.Server_ExecuteServerCommand
#[tokio::test]
async fn a_typed_command_is_carried_out() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.panel(&[typed("LEVELJUMP", "60"), typed("shutdown", "now")]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.player().level, 60);
    assert_eq!(
        g.forwarded().await,
        Err(GmError::NotServed("there is no such command"))
    );
}

/// The rights end with the order, before the client has closed itself; it hears both records.
// covers: rpc:SocialSystemComponent_C.Client_UpdatePlayerAuthority
// covers: rpc:SocialSystemComponent_C.ClientUpdatePlayerAuthorityBp
#[tokio::test]
async fn a_gm_who_lost_the_rank_has_no_rights_from_then_on() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    // The sub-object of the answers exists after the first call.
    g.panel(&[call(&social::ServerGmGetGameTimeParams {}, component())]);
    let _ = g.forwards.try_recv();
    let mark = g.mark();
    let (reply, _answer) = oneshot::channel();
    g.h.input(InstanceInput::Gm(Box::new(GmOrder {
        action: GmAction::Tell {
            character: g.h.character,
            call: GmClientCall::AuthorityChanged(Authority::AuthorityPlayer),
        },
        reply,
    })));
    g.h.ack();
    let own = g.social_rpcs::<social::ClientUpdatePlayerAuthorityParams>(mark);
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].new_authority, Some(AuthorityTypes::AuthorityPlayer));
    let twin = g.social_rpcs::<social::ClientUpdatePlayerAuthorityBpParams>(mark);
    assert_eq!(twin.len(), 1);
    assert_eq!(twin[0].new_authority, Some(1));
    let before = g.violations("unauthorized_gm");
    g.panel(&[call(&social::ServerGmGetGameTimeParams {}, component())]);
    assert_eq!(g.violations("unauthorized_gm"), before + 1.0);
    assert!(g.forwards.try_recv().is_err());
}

/// K377 (2): World's ban notice reaches the client of every joined player of the instance, a GM's or not, as
/// `Client_CommandBan` with the character's name (the client prints "NOTICE : /// <name> has been banned"), its
/// end as `Client_CommandUnBan`. A player without a joined UDP session gets nothing, and the instance goes on.
// covers: rpc:SocialSystemComponent_C.Client_CommandBan rpc:SocialSystemComponent_C.Client_CommandUnBan
#[tokio::test]
async fn a_ban_notice_reaches_every_joined_client_with_the_name() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    // The sub-object of the answers exists after the first call.
    g.panel(&[call(&social::ServerGmGetGameTimeParams {}, component())]);
    let _ = g.forwards.try_recv();
    let at = g.h.viewer_at();
    let (unjoined, _) = g.h.subject(at + Vec3::new(300.0, 0.0, 0.0));
    assert!(
        g.h.instance.udp_session(unjoined).is_none(),
        "vacuum guard: a player without a UDP session"
    );
    let notice = |is_banned| {
        InstanceInput::BanNotice(BanNotice {
            name: "Alihero".to_owned(),
            is_banned,
        })
    };
    let mark = g.mark();
    g.h.input(notice(true));
    g.h.ack();
    assert_eq!(
        g.social_rpcs::<social::ClientCommandBanParams>(mark),
        [social::ClientCommandBanParams {
            character_name: Some(FString::new("Alihero")),
        }]
    );
    assert!(
        g.social_rpcs::<social::ClientCommandUnBanParams>(mark)
            .is_empty()
    );
    let mark = g.mark();
    g.h.input(notice(false));
    g.h.ack();
    assert_eq!(
        g.social_rpcs::<social::ClientCommandUnBanParams>(mark),
        [social::ClientCommandUnBanParams {
            character_name: Some(FString::new("Alihero")),
        }]
    );
    assert!(
        g.social_rpcs::<social::ClientCommandBanParams>(mark)
            .is_empty()
    );
    assert!(
        g.h.instance.player(unjoined).is_some(),
        "the instance goes on"
    );
}

/// K291 `/RobItem <Slot>`: the item of that slot of the GM's own inventory goes the client's own destroy way,
/// with the client's answer; an empty or missing slot is refused and changes nothing.
#[tokio::test]
async fn a_typed_rob_item_destroys_the_item_of_the_gms_own_slot() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let at = SlotRef::new(Container::Inventory, 4).unwrap();
    {
        let player = g.h.instance.player_mut(g.h.viewer).unwrap();
        let held = ItemInstance::plain(ItemSerial(501), ARMOUR, 1, 100);
        player.inventory.place(at, held, false).unwrap();
    }
    let mark = g.mark();
    g.panel(&[typed("RobItem", "4")]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert!(g.player().inventory.get(at).is_none(), "destroyed");
    let told = g.pawn_rpcs::<pawn::DestroyInventoryStackClinetParams>(mark);
    assert_eq!(told.len(), 1);
    assert!(told[0].succes);
    g.next_job().done.send(Ok(())).unwrap();

    g.panel(&[typed("RobItem", "4"), typed("RobItem", "60000")]);
    assert_eq!(
        g.forwarded().await,
        Err(GmError::Refused(GmRefusal::EmptySlot(4)))
    );
    assert_eq!(
        g.forwarded().await,
        Err(GmError::Refused(GmRefusal::NoSuchSlot(60_000)))
    );
    g.no_item_job();
}

/// K291 `/NpcKill <number>`: only the nearest living monster of that number dies, and the GM hears its name
/// as after the panel's kill; a number nobody here has kills nothing.
// covers: rpc:SocialSystemComponent_C.Client_CommandNpcKill
#[tokio::test]
async fn a_typed_npc_kill_kills_the_nearest_of_its_number() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let spawned = g
        .execute(GmCommand::SpawnMonster {
            near: g.h.character,
            npc: world::MONSTER,
            count: 2,
            at: None,
            radius_cm: 50.0,
        })
        .await;
    assert_eq!(spawned, Ok(GmOutcome::Spawned { count: 2 }));
    g.h.update();
    let alive = |g: &Gm| {
        g.h.instance
            .npcs()
            .iter()
            .filter(|(_, n)| n.is_alive())
            .count()
    };
    assert_eq!(alive(&g), 3, "vacuum guard: the zone's monster and the two");
    let mark = g.mark();
    g.panel(&[typed("NpcKill", &world::MONSTER.0.to_string())]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(alive(&g), 2, "one dies");
    assert!(
        g.h.instance.npc(g.npc).unwrap().is_alive(),
        "the zone's monster stands 300 cm away, the spawned ones within 50 cm"
    );
    let heard = g.social_rpcs::<social::ClientCommandNpcKillParams>(mark);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].monstername, name(world::MONSTER_NAME));

    g.panel(&[typed("NpcKill", "999")]);
    assert_eq!(
        g.forwarded().await,
        Err(GmError::Refused(GmRefusal::NoSuchMonster(999)))
    );
    assert_eq!(alive(&g), 2);
}

/// K291 `/Hide <name>` and `/UnHide <name>`: a GM's character takes the panel's `HideGmMode` and leaves it;
/// a player's character is never hidden (the rank of the target is read when the order arrives).
#[tokio::test]
async fn only_the_character_of_a_gm_is_hidden_and_shown_again() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let own = g.name();
    g.panel(&[typed("Hide", &own)]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.player().gm_mode, EGmModeType::HideGmMode);
    g.panel(&[typed("UnHide", &own), typed("UnHide", &own)]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.player().gm_mode, EGmModeType::NoGmMode);
    assert_eq!(
        g.forwarded().await,
        Err(GmError::Refused(GmRefusal::NotHidden))
    );

    // Sent by a full GM, carried out after the character became a player's.
    g.panel(&[typed("Hide", &own)]);
    g.h.instance.player_mut(g.h.viewer).unwrap().authority = Authority::AuthorityPlayer;
    assert_eq!(
        g.forwarded().await,
        Err(GmError::Refused(GmRefusal::NotAGmCharacter))
    );
    assert_eq!(g.player().gm_mode, EGmModeType::NoGmMode);
}

/// K291 `/whisper <name> <message>` ("is the character online"): a line says whether the player plays.
#[tokio::test]
async fn a_typed_whisper_says_whether_the_player_plays() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let own = g.name();
    g.panel(&[
        typed("whisper", &format!("{own} hello")),
        typed("w", "Nobody hello"),
        typed("whisper", "Nobody hello"),
    ]);
    assert_eq!(
        g.forwarded().await,
        Ok(GmOutcome::Text(format!("{own} is online.")))
    );
    // The server knows the names of the rows only; a shortcut such as `w` is the client's to resolve.
    assert_eq!(
        g.forwarded().await,
        Err(GmError::NotServed("there is no such command"))
    );
    assert_eq!(
        g.forwarded().await,
        Ok(GmOutcome::Text("Player is not online".to_owned()))
    );
}

// ------------------------------------------------------------------ the commands of an event room (K291)

/// The war of the room tests: two teams in Dorion's level, ten minutes, no pause of the players.
const WAR: ro_util::EventId = ro_util::EventId(-6);
/// Its room.
const ROOM_RUN: ro_db::EventRoomRunId = ro_db::EventRoomRunId(7);
const ROOM: RunKey = RunKey::Room(ROOM_RUN);

fn war_row() -> EventDefinitionRow {
    EventDefinitionRow {
        event: WAR,
        code: "war".to_owned(),
        name: "war".to_owned(),
        module: "team_war".to_owned(),
        room_type: None,
        zone: Some(common::dorion().zone_id),
        run_mode: "instance".to_owned(),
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

fn room_content() -> Content {
    content()
        .events(EventRows {
            definitions: vec![war_row()],
            ..EventRows::default()
        })
        .build()
        .unwrap()
}

/// A full GM of team A and a player of team B in a room whose fight runs; the room's reports.
async fn gm_in_room() -> (Gm, PlayerId, mpsc::UnboundedReceiver<EventReport>) {
    let mut g = gm_with(Authority::AuthorityGameMaster, room_content()).await;
    let place = RoomPlace {
        position: Vec3::ZERO,
        rotation_yaw: 0.0,
    };
    let seat = |team| RoomSeat {
        run: ROOM_RUN,
        key: RoomKey {
            zone: ZoneId(17_000),
            room: 1,
        },
        event: WAR,
        room_type: ro_protocol::enums::RoomType::Event,
        team: NonZeroU8::new(team),
        home: HomePlace {
            zone: ZoneId(7000),
            channel: None,
            place,
        },
    };
    let (opponent, _) = g.h.subject(VIEWER + Vec3::X * 600.0);
    for (player, team) in [(g.h.viewer, 1), (opponent, 2)] {
        g.h.instance.player_mut(player).unwrap().room = Some(seat(team));
    }
    let facts = RoomFacts {
        expected: 2,
        ..RoomFacts::default()
    };
    let setup = RunSetup::room(&room_content(), WAR, ROOM_RUN, facts).unwrap();
    let (reports, reported) = EventReporter::channel();
    g.h.input(InstanceInput::Event(EventInput::Attach(Box::new(Attach {
        setup: Arc::new(setup),
        reports,
    }))));
    g.h.ack();
    later(&mut g, Duration::from_secs(1));
    assert!(
        room(&g).state().is_running(),
        "vacuum guard: the fight runs"
    );
    (g, opponent, reported)
}

fn room(g: &Gm) -> &ro_game::event::run::EventRun {
    g.h.instance.event_run(ROOM).unwrap()
}

fn later(g: &mut Gm, time: Duration) {
    g.h.clock.advance(time);
    g.h.ack();
    g.h.ack();
}

/// The lines the GM read since the last call.
async fn gm_lines(g: &mut Gm) -> Vec<String> {
    g.h.tcp
        .drain()
        .await
        .iter()
        .filter_map(|m| match m {
            TcpMessage::WriteLogFromServer(line) => {
                Some(line.log_text.to_str().unwrap().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// `/PauseEvent`: the fight of the room the GM stands in stands, though the event allows the players no pause;
/// the second command lets it go on after its countdown. The GM's instance carries it out; nothing goes to World.
#[tokio::test]
async fn a_gm_pauses_the_room_and_lets_it_go_on() {
    let (mut g, _, _reports) = gm_in_room().await;
    let mut rows = audited(&mut g);
    gm_lines(&mut g).await;
    g.panel(&[typed("PauseEvent", "")]);
    assert!(!room(&g).state().is_running(), "paused");
    assert_eq!(gm_lines(&mut g).await, ["The event is paused."]);
    assert!(g.forwards.try_recv().is_err(), "the instance served it");
    assert_eq!(rows.try_recv().unwrap().detail, "command PauseEvent: done");
    later(&mut g, Duration::from_secs(60));
    assert!(
        !room(&g).state().is_running(),
        "a GM's pause has no players' limit"
    );
    g.panel(&[typed("PauseEvent", "")]);
    assert_eq!(
        gm_lines(&mut g).await,
        ["The event goes on after its countdown."]
    );
    for _ in 0..12 {
        later(&mut g, Duration::from_millis(500));
    }
    assert!(room(&g).state().is_running(), "it goes on");
}

/// `/ForceCloseEvent`: the fight ends now and its result goes to the director as at the end of its time.
#[tokio::test]
async fn a_gm_closes_the_room_and_its_result_is_reported() {
    let (mut g, _, mut reports) = gm_in_room().await;
    let finished = |reports: &mut mpsc::UnboundedReceiver<EventReport>| {
        let mut count = 0;
        while let Ok(report) = reports.try_recv() {
            if matches!(report, EventReport::Finished(_)) {
                count += 1;
            }
        }
        count
    };
    assert_eq!(finished(&mut reports), 0, "vacuum guard");
    gm_lines(&mut g).await;
    g.panel(&[typed("ForceCloseEvent", "")]);
    assert_eq!(gm_lines(&mut g).await, ["The event ends now."]);
    later(&mut g, Duration::from_secs(2));
    assert_eq!(finished(&mut reports), 1);
    assert!(!room(&g).state().is_running());
    // A room whose fight is over is closed no second time.
    g.panel(&[typed("ForceCloseEvent", "")]);
    assert_eq!(
        gm_lines(&mut g).await,
        ["Not done: the fight of the room does not run now."]
    );
}

/// `/ModifyEventTime dk`: the fight ends so many minutes from now; a negative number changes nothing.
#[tokio::test]
async fn a_gm_gives_the_room_another_time() {
    let (mut g, _, _reports) = gm_in_room().await;
    let left = |g: &Gm| room(g).seconds_left(g.h.clock.now());
    assert!(
        left(&g).is_some_and(|seconds| seconds > 9 * 60),
        "vacuum guard: ten minutes from the start"
    );
    gm_lines(&mut g).await;
    g.panel(&[typed("ModifyEventTime", "3")]);
    assert_eq!(left(&g), Some(3 * 60));
    assert_eq!(gm_lines(&mut g).await, ["The event ends in 3 minutes."]);
    g.panel(&[typed("ModifyEventTime", "-5")]);
    assert_eq!(left(&g), Some(3 * 60));
    assert_eq!(
        g.forwarded().await,
        Err(GmError::OutOfRange("minutes")),
        "a wrong argument is answered by World, as for every typed command"
    );
}

/// `/ModifyEventScore A B`: the scores of the two teams are set.
#[tokio::test]
async fn a_gm_sets_the_scores_of_the_room() {
    let (mut g, _, _reports) = gm_in_room().await;
    assert_eq!(room(&g).scores(), [0, 0], "vacuum guard");
    gm_lines(&mut g).await;
    g.panel(&[typed("ModifyEventScore", "3 4")]);
    assert_eq!(room(&g).scores(), [3, 4]);
    assert_eq!(gm_lines(&mut g).await, ["The scores are 3 to 4."]);
}

/// `/RebaseUsers 1`: the players of team A go to the start point of their team (Karus' point of the level), the
/// players of team B stay where they are.
#[tokio::test]
async fn a_gm_sends_one_team_back_to_its_base() {
    let (mut g, opponent, _reports) = gm_in_room().await;
    let content = room_content();
    let level = content
        .events
        .definition(WAR)
        .and_then(|definition| definition.level_path.clone())
        .unwrap();
    let base = content
        .zones
        .start_point(&level, Nation::Karus)
        .unwrap()
        .location_cm;
    let at = |g: &Gm, who| g.h.instance.player(who).unwrap().player.unit.position;
    let opponent_was = at(&g, opponent);
    // The viewer joins at `VIEWER`, 0.6 cm from the Karus town point of L_Dorion (`KARUS_TOWN`),
    // which is team A's base: it is first taken 6 m north of the base, so the way back is seen.
    g.h.instance.player_mut(g.h.viewer).unwrap().unit.position = base + Vec3::Y * 600.0;
    assert!(
        at(&g, g.h.viewer).truncate().distance(base.truncate()) > 100.0,
        "vacuum guard"
    );
    gm_lines(&mut g).await;
    g.panel(&[typed("RebaseUsers", "1")]);
    later(&mut g, Duration::from_millis(100));
    assert!(at(&g, g.h.viewer).truncate().distance(base.truncate()) < 1.0);
    assert_eq!(at(&g, opponent), opponent_was);
    assert_eq!(gm_lines(&mut g).await, ["1 players go back to their base."]);
}

/// The five commands need a room: in a channel each is answered so and changes nothing. `/zcpvp` stays refused by
/// name (P8-G3-1).
#[tokio::test]
async fn an_event_command_outside_a_room_changes_nothing() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut rows = audited(&mut g);
    gm_lines(&mut g).await;
    let commands = [
        ("PauseEvent", ""),
        ("ForceCloseEvent", ""),
        ("ModifyEventTime", "5"),
        ("ModifyEventScore", "3 4"),
        ("RebaseUsers", "0"),
    ];
    for (name, message) in commands {
        g.panel(&[typed(name, message)]);
        assert_eq!(
            gm_lines(&mut g).await,
            ["Not done: no event room runs where the GM stands."],
            "{name}"
        );
        assert!(
            rows.try_recv().unwrap().detail.ends_with(": refused"),
            "{name}"
        );
    }
    assert!(g.forwards.try_recv().is_err(), "nothing goes to World");
    g.panel(&[typed("zcpvp", "7000")]);
    assert!(matches!(
        g.forwarded().await,
        Err(GmError::NotServed(why)) if why.contains("MapPort")
    ));
}
