//! Instance level: a hand-ticked instance, a connection over an in-memory stream.

use super::*;

async fn hand_ticked() -> Hand {
    hand_ticked_with(common::content()).await
}

#[tokio::test]
async fn entry_carries_the_bank_money_slot_actor_id_and_start_time() {
    let mut hand = hand_ticked().await;
    let (join, writer, mut client) = hand.join("Ali").await;
    assert_eq!(
        join.admission.bank_money.0, BANK_MONEY,
        "the bank money is loaded with the character"
    );
    let character = join.admission.character;
    tokio::spawn(writer.run());

    // The instance started 90 s before the entry (injected clock).
    hand.clock.advance(Duration::from_secs(90));
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();

    let id = hand
        .instance
        .player_id(character)
        .expect("the player is in");
    let player = &hand.instance.player(id).unwrap().player;
    assert_eq!(player.bank_money.0, BANK_MONEY);
    assert_eq!(player.actor_id.get(), FIRST_ACTOR_ID);
    assert_eq!(player.session.session_idx, 1);
    assert_eq!(player.session.start_time_s, 90);
    assert!(!player.session.from_previous_level);
    client.expect_burst().await;
}

#[tokio::test]
async fn join_and_leave_queued_together_leave_nothing_behind() {
    // Task 31 note: the client left while World resolved its login, so its leave is queued right
    // behind its join, and a request may be too. They are taken in queue order: the input behind
    // the join opens the next tick, where the player is in.
    let mut hand = hand_ticked().await;
    let (join, writer, mut client) = hand.join("Ali").await;
    let character = join.admission.character;
    let admission = join.admission.admission;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tx
        .try_send(InstanceInput::Tcp {
            character,
            admission,
            msg: keepalive(3),
        })
        .unwrap();
    hand.tx
        .try_send(InstanceInput::PlayerLeave {
            character,
            admission,
            reason: LeaveReason::Disconnected,
        })
        .unwrap();
    hand.tick();
    assert!(
        hand.instance.player_id(character).is_some(),
        "the join is in"
    );
    hand.tick();

    assert_eq!(hand.instance.player_count(), 0);
    assert!(hand.instance.player_id(character).is_none());
    // The request behind the join was answered before the leave, after the burst.
    client.expect_burst().await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 3, false))
    );
    // The admission's final save was committed and reported (not `Failed`).
    wait_for_final_save(&hand.accounts.characters, character).await;
    assert_eq!(failed_final_saves(&hand.metrics), 0.0);
}

// covers: tcp:0x02:position_smoothsync_state
#[tokio::test]
async fn smoothsync_moves_the_player_and_a_position_that_is_not_finite_is_refused() {
    let mut hand = hand_ticked().await;
    let (join, writer, _client) = hand.join("Ali").await;
    let character = join.admission.character;
    let admission = join.admission.admission;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    let id = hand.instance.player_id(character).unwrap();

    // Yaw byte 64 is a quarter turn (catalog 0x02 `yaw_byte`: 1/256 turn).
    hand.tx
        .try_send(InstanceInput::Tcp {
            character,
            admission,
            msg: smoothsync(Vec3::new(1.5, 2.5, 3.5), 64),
        })
        .unwrap();
    hand.tick();
    let unit = hand.instance.unit(UnitRef::Player(id)).unwrap();
    assert_eq!(unit.position, Vec3::new(1.5, 2.5, 3.5));
    assert_eq!(unit.yaw_deg, 90.0);

    hand.tx
        .try_send(InstanceInput::Tcp {
            character,
            admission,
            msg: smoothsync(Vec3::new(f32::NAN, 0.0, 0.0), 0),
        })
        .unwrap();
    hand.tick();
    let player = hand.instance.player(id).unwrap();
    assert_eq!(
        player.unit().position,
        Vec3::new(1.5, 2.5, 3.5),
        "position kept"
    );
    assert_eq!(
        sample(
            &hand.metrics,
            "ro_violations_total",
            &["kind=\"malformed_packet\""]
        ),
        1.0
    );

    // Rotation only (`sync_flags` 0x02): the position stays, the yaw turns (128 = half a turn).
    let TcpMessage::PositionSmoothsyncState(mut turn) = smoothsync(Vec3::ZERO, 128) else {
        unreachable!()
    };
    let state = &mut turn.smooth_sync_state;
    state.sync_flags = 0x02;
    (state.position_x, state.position_y, state.position_z) = (None, None, None);
    // A later client time than the accepted move's (a state that is not newer is refused, Task 21).
    (state.owner_timestamp, state.world_time_seconds) = (2.0, 2.0);
    hand.tx
        .try_send(InstanceInput::Tcp {
            character,
            admission,
            msg: TcpMessage::PositionSmoothsyncState(turn),
        })
        .unwrap();
    hand.tick();
    let unit = hand.instance.unit(UnitRef::Player(id)).unwrap();
    assert_eq!(unit.position, Vec3::new(1.5, 2.5, 3.5));
    assert_eq!(unit.yaw_deg, 180.0);
}

#[tokio::test]
async fn a_replaced_player_gets_what_was_queued_then_its_connection_closes() {
    // World replaces the player of a newer login of the account (spec 8): the server ends the old
    // connection after writing what was queued for it.
    let mut hand = hand_ticked().await;
    let (join, writer, mut client) = hand.join("Ali").await;
    let character = join.admission.character;
    let admission = join.admission.admission;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    hand.tx
        .try_send(InstanceInput::Tcp {
            character,
            admission,
            msg: keepalive(4),
        })
        .unwrap();
    hand.tx
        .try_send(InstanceInput::PlayerLeave {
            character,
            admission,
            reason: LeaveReason::Replaced,
        })
        .unwrap();
    hand.tick();

    assert_eq!(hand.instance.player_count(), 0);
    client.expect_burst().await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 4, false))
    );
    assert_eq!(
        client.recv().await,
        None,
        "the server closed the connection"
    );
}

#[tokio::test]
async fn shutdown_then_join_in_one_tick_takes_no_player() {
    // Task 32 review I1: a join queued behind a shutdown must not enter an instance that ends after
    // this tick (its leave would never be reported and the account would stay locked).
    let mut hand = hand_ticked().await;
    let (join, writer, mut client) = hand.join("Ali").await;
    let account = join.admission.account;
    let character = join.admission.character;
    tokio::spawn(writer.run());
    hand.tx.try_send(InstanceInput::Shutdown).unwrap();
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    assert!(hand.instance.is_stopped());
    assert_eq!(hand.instance.player_count(), 0);

    // The task ends: the join still queued is dropped with it, its connection closes without a
    // login result, and its admission reports `NotLoaded`.
    let Hand {
        accounts, instance, ..
    } = hand;
    drop(instance);
    assert_eq!(client.recv().await, None, "no s2c 0x01, only the close");

    // The account is not locked: a new zone login is admitted at once.
    let row = ro_db::AccountRepo::find_by_login(accounts.accounts.as_ref(), "Ali")
        .await
        .unwrap()
        .unwrap();
    let key = accounts
        .world
        .open_session(SessionAccount::from(&row))
        .await
        .unwrap();
    accounts
        .world
        .select(account, &key, character)
        .await
        .unwrap();
    tokio::time::timeout(
        WAIT,
        accounts
            .world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character),
    )
    .await
    .expect("the handover barrier is open")
    .unwrap();
}

#[tokio::test]
async fn instance_shutdown_closes_the_connection_after_what_was_queued() {
    let mut hand = hand_ticked().await;
    let (join, writer, mut client) = hand.join("Ali").await;
    let character = join.admission.character;
    let admission = join.admission.admission;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    hand.tx
        .try_send(InstanceInput::Tcp {
            character,
            admission,
            msg: keepalive(6),
        })
        .unwrap();
    hand.tx.try_send(InstanceInput::Shutdown).unwrap();
    hand.tick();

    assert!(hand.instance.is_stopped());
    assert_eq!(hand.instance.player_count(), 0);
    client.expect_burst().await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 6, false))
    );
    assert_eq!(
        client.recv().await,
        None,
        "the server closed the connection"
    );
    // The shut-down player's final save was committed and reported (not `Failed`).
    wait_for_final_save(&hand.accounts.characters, character).await;
    assert_eq!(failed_final_saves(&hand.metrics), 0.0);
    assert!(
        hand.instance.is_finished(),
        "no final save waits in the instance"
    );
}

// covers: tcp:0x82:client_clean_status_report
#[tokio::test]
async fn client_clean_status_report_is_logged_without_an_answer_or_a_kick() {
    // K91 item 12 (G-P1-12): counted, no kick (`gm/client_report.rs`).
    let zone = zone().await;
    let (mut client, _, _) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    client.send(&clean_status_report("--VirtualMouse>>")).await;
    client.send(&keepalive(9)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 9, false)),
        "no answer to the report; the connection stays"
    );
    assert_eq!(zone.players(), 1.0);
}

/// K113 Q5 (Phase 2 Task 30), Phase 8 Task 23: a chat line on TCP 0x27 is refused: counted, never answered,
/// and the connection stays (chat runs on Socket.IO; R-08 #10: the client was not seen sending one).
#[tokio::test]
async fn tcp_0x27_chat_is_refused_and_the_connection_stays() {
    let zone = zone().await;
    let (mut client, _, _) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    let text = || Utf8String::from("merhaba");
    let lines = [
        TcpMessage::ChatSaySend(ChatSaySend { message: text() }),
        TcpMessage::ChatYellSend(ChatYellSend { message: text() }),
        TcpMessage::ChatGeneralSend(ChatGeneralSend { message: text() }),
        TcpMessage::ChatClanSend(ChatClanSend { message: text() }),
        TcpMessage::ChatPrivateSend(ChatPrivateSend {
            message: text(),
            target_player_id: 7,
        }),
    ];
    for line in &lines {
        client.send(line).await;
    }
    client.send(&keepalive(11)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 11, false)),
        "no answer to a chat sub; the connection stays"
    );
    let counted: Vec<String> = zone
        .metrics
        .render()
        .lines()
        .filter(|l| l.starts_with("ro_violations_total") && !l.ends_with(" 0"))
        .map(str::to_owned)
        .collect();
    assert_eq!(counted.len(), 1, "{counted:?}");
    assert!(
        counted[0].contains("refused_call") && counted[0].ends_with(" 5"),
        "{counted:?}"
    );
    assert_eq!(zone.players(), 1.0);
}

/// The player carries the server's configured local time, in which its records name every end
/// (docs/phase-4/wire-times.md).
#[tokio::test]
async fn a_player_enters_with_the_servers_local_time() {
    for hours in [-5, 3] {
        let zone = ro_game::server_zone::ServerZone::from_hours(hours).unwrap();
        let mut hand = hand_ticked_in(common::content(), zone).await;
        let (join, _writer, _client) = hand.join("Zoned").await;
        let character = join.admission.character;
        hand.tx
            .try_send(InstanceInput::PlayerJoin(Box::new(join)))
            .unwrap();
        hand.tick();
        let id = hand.instance.player_id(character).unwrap();
        assert_eq!(hand.instance.player(id).unwrap().player.server_zone, zone);
    }
}

/// P9-466 (K372 (4)): a player that arrives from another zone at a spot beside the level's navmesh (a
/// gate's arrival drawn without this level's mesh) enters on the mesh; the burst and the player carry
/// the moved spot. A spot the mesh accepts (within the agent's 35 cm), a fresh login and a level without
/// a mesh keep the stored one.
#[tokio::test]
async fn an_arrival_beside_the_navmesh_enters_on_it() {
    use ro_content::navmesh::sketch::squares;
    // Four squares in a row: the mesh ends at y = 100.
    let mesh = Arc::new(squares(&["...."]).unwrap());
    let half = ro_content::ground::PLAYER_HALF_HEIGHT_CM;
    let enter = |nav: Arc<dyn ro_game::nav::NavValidator>, stored: Vec3, fresh: bool| async move {
        let zone = ro_game::server_zone::ServerZone::default();
        let mut hand = hand_ticked_over(common::content(), zone, nav).await;
        let (mut join, _writer, _client) = hand.join("Arriving").await;
        let character = join.admission.character;
        join.admission.is_fresh_entry = fresh;
        join.admission.row.position = stored.as_ivec3();
        hand.tx
            .try_send(InstanceInput::PlayerJoin(Box::new(join)))
            .unwrap();
        hand.tick();
        let id = hand
            .instance
            .player_id(character)
            .expect("the player is in");
        hand.instance.player(id).unwrap().player.unit.position
    };
    let on_mesh = || -> Arc<dyn ro_game::nav::NavValidator> {
        Arc::new(ro_game::nav::NavMeshValidator::new(Some(Arc::clone(&mesh))))
    };
    // 50 cm beside the mesh: moved onto its edge, the height kept (the content has no ground grid).
    let beside = Vec3::new(200.0, 150.0, half);
    assert_eq!(
        enter(on_mesh(), beside, false).await,
        Vec3::new(200.0, 100.0, half)
    );
    // 20 cm beside it: the mesh accepts it.
    let near = Vec3::new(200.0, 120.0, half);
    assert_eq!(enter(on_mesh(), near, false).await, near);
    // Vacuum guards: a login from the character list, and a level without a mesh.
    assert_eq!(enter(on_mesh(), beside, true).await, beside);
    assert_eq!(enter(Arc::new(AlwaysWalkable), beside, false).await, beside);
}

/// K406 (official play), P9-532: a login from the character list continues where the player left, also on a level
/// whose `IsResetPosition` is true (the column chooses no login place; its meaning is open), and an arrival from another
/// zone keeps its place too.
#[tokio::test]
async fn a_login_continues_where_the_player_left_whatever_the_reset_column_says() {
    let stored = Vec3::new(123.0, 456.0, 300.0);
    let content = || {
        common::content_builder(common::dorion())
            .level_resetting_position("L_Dorion")
            .build()
            .unwrap()
    };
    assert!(
        content().level_rules.resets_position(common::DORION_LEVEL),
        "vacuum guard: the level's column is true"
    );
    let enter = |fresh: bool| async move {
        let zone = ro_game::server_zone::ServerZone::default();
        let mut hand = hand_ticked_over(content(), zone, Arc::new(AlwaysWalkable)).await;
        let (mut join, _writer, _client) = hand.join("Resetting").await;
        let character = join.admission.character;
        join.admission.is_fresh_entry = fresh;
        join.admission.row.position = stored.as_ivec3();
        hand.tx
            .try_send(InstanceInput::PlayerJoin(Box::new(join)))
            .unwrap();
        hand.tick();
        let id = hand
            .instance
            .player_id(character)
            .expect("the player is in");
        hand.instance.player(id).unwrap().player.unit.position
    };
    assert_eq!(enter(true).await, stored, "a fresh login keeps its place");
    assert_eq!(enter(false).await, stored, "an arrival keeps its place");
}
