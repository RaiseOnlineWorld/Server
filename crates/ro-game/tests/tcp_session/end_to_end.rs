//! End to end: World, one instance task and the TCP endpoint over loopback.

use super::*;

// --- End to end ----------------------------------------------------------------------------------

// covers: tcp:0x79:login_push tcp:0x01:login_request tcp:0x01:login_result tcp:0x35:zone_info
// covers: tcp:0x08:party_member_hp_update tcp:0x08:party_member_mp_update
// covers: tcp:0x12:item_weight_update tcp:0x13:char_state_attr_delta
#[tokio::test]
async fn join_sends_the_burst_before_any_other_message() {
    let zone = zone().await;
    let (mut client, _, _) = zone.logged_in("Ali").await;
    // A ping sent right behind the login, before the burst arrived: its answer comes after the
    // whole burst.
    client.send(&keepalive(41)).await;
    client.expect_burst().await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 41, false))
    );
    wait_for_sample(
        &zone.metrics,
        "ro_instance_players",
        &["instance_id=\"1\""],
        1.0,
    )
    .await;
}

// covers: tcp:0x03:actor_self_compact_request tcp:0x03:actor_spawn_self_compact
// covers: tcp:0x03:actor_self_full_request tcp:0x03:actor_spawn_self_full
// covers: tcp:0x04:zlib_envelope_s2c
#[tokio::test]
async fn self_state_request_is_answered_in_the_envelope() {
    let zone = zone().await;
    let (mut client, _, character) = zone.logged_in("Ali").await;
    client.expect_burst().await;

    // 0x03/0x03 for the own actor: the self identity, 0x03/0x01 compact.
    client
        .send(&TcpMessage::ActorSelfCompactRequest(
            ActorSelfCompactRequest {
                selector: 0,
                actor_id: FIRST_ACTOR_ID,
            },
        ))
        .await;
    match client.recv().await {
        Some(TcpMessage::ActorSpawnSelfCompact(identity)) => {
            assert_eq!(identity.name.as_bytes(), b"Ali_hero");
            assert_eq!(
                i64::from(identity.player_character_id),
                character.0,
                "the character id"
            );
            assert_eq!(identity.session_idx, 1, "the lowest free session slot");
        }
        other => panic!("expected the self identity, got {other:?}"),
    }

    // 0x03/0x01: the self state, 0x03/0x01 full inside the zlib envelope 0x04.
    client
        .send(&TcpMessage::ActorSelfFullRequest(ActorSelfFullRequest {
            selector: 0,
            actor_id: FIRST_ACTOR_ID,
        }))
        .await;
    match client.recv().await {
        Some(TcpMessage::ZlibEnvelopeS2c(envelope)) => match *envelope.compressed_block {
            TcpMessage::ActorSpawnSelfFull(state) => {
                assert_eq!(
                    (state.character.hp, state.character.max_hp),
                    (41, 41),
                    "the stored vitals"
                );
                assert_eq!(state.character.equip_slots.len(), 40);
            }
            other => panic!("expected the self state in the envelope, got {other:?}"),
        },
        other => panic!("expected the 0x04 envelope, got {other:?}"),
    }

    // A request naming another actor is not answered: a violation, then the next answer is the
    // ping's.
    let before = sample(
        &zone.metrics,
        "ro_violations_total",
        &["kind=\"unexpected_message\""],
    );
    client
        .send(&TcpMessage::ActorSelfFullRequest(ActorSelfFullRequest {
            selector: 0,
            actor_id: FIRST_ACTOR_ID + 1,
        }))
        .await;
    client.send(&keepalive(5)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 5, false))
    );
    assert_eq!(
        sample(
            &zone.metrics,
            "ro_violations_total",
            &["kind=\"unexpected_message\""]
        ),
        before + 1.0
    );
}

// covers: tcp:0x80:ping_keepalive tcp:0x80:ping_widget tcp:0x80:ping_foreground_process_watchdog
// covers: tcp:0x80:ping_session_init_skill_token_seed tcp:0x80:pong
#[tokio::test]
async fn ping_is_answered() {
    let zone = zone().await;
    let (mut client, _, _) = zone.logged_in("Ali").await;
    client.expect_burst().await;

    client.send(&keepalive(123_456_789)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 123_456_789, false))
    );
    client
        .send(&TcpMessage::PingWidget(PingWidget {
            qpc_ticks: 77,
            widget_ping: true,
        }))
        .await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingWidget::SUB_OPCODE, 77, true))
    );
    client
        .send(&TcpMessage::PingForegroundProcessWatchdog(
            PingForegroundProcessWatchdog {
                watchdog_qpc_ticks: 99,
            },
        ))
        .await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingForegroundProcessWatchdog::SUB_OPCODE, 99, false))
    );
    client
        .send(&TcpMessage::PingSessionInitSkillTokenSeed(
            PingSessionInitSkillTokenSeed { qpc_ticks: 31 },
        ))
        .await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingSessionInitSkillTokenSeed::SUB_OPCODE, 31, false))
    );
}

#[tokio::test]
async fn unknown_opcode_follows_the_policy() {
    let zone = zone().await;
    let (mut client, _, _) = zone.logged_in("Ali").await;
    client.expect_burst().await;

    // K91 item 3: an `UnknownOpcode` violation (logged at warn), the frame dropped, the connection
    // kept: the ping behind it is answered and the player stays.
    client.send_payload(vec![UNKNOWN_OPCODE, 0x01, 0x02]).await;
    client.send(&keepalive(8)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 8, false))
    );
    assert_eq!(
        sample(
            &zone.metrics,
            "ro_violations_total",
            &["kind=\"unknown_opcode\""]
        ),
        1.0
    );
    assert_eq!(zone.players(), 1.0);
}

#[tokio::test]
async fn tcp_close_leaves_the_instance_with_a_final_save() {
    let zone = zone().await;
    let (mut client, account, character) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    client
        .send(&smoothsync(Vec3::new(150.0, -200.0, 300.0), 64))
        .await;
    client.send(&keepalive(1)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 1, false))
    );
    wait_for_sample(
        &zone.metrics,
        "ro_instance_players",
        &["instance_id=\"1\""],
        1.0,
    )
    .await;

    // The connection ends: the endpoint reports `PlayerLeave { Disconnected }`, the player leaves
    // and its leave goes to World.
    drop(client);
    wait_for_sample(
        &zone.metrics,
        "ro_instance_players",
        &["instance_id=\"1\""],
        0.0,
    )
    .await;

    // The final save is committed with the moved position (Task 29); its report opens World's
    // handover barrier, so the account enters again and loads it.
    let saved = wait_for_final_save(&zone.accounts.characters, character).await;
    assert_eq!(saved.position, glam::IVec3::new(150, -200, 300));
    let key = zone
        .accounts
        .world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    zone.accounts
        .world
        .select(account.id, &key, character)
        .await
        .unwrap();
    let mut again = Client::handshake(TcpStream::connect(zone.addr).await.unwrap()).await;
    again.send(&login(&account, character, &key)).await;
    again.expect_burst().await;
    // A new entry gets a new actor id (K94 P5) and the freed session slot.
    again
        .send(&TcpMessage::ActorSelfCompactRequest(
            ActorSelfCompactRequest {
                selector: 0,
                actor_id: FIRST_ACTOR_ID + 1,
            },
        ))
        .await;
    match again.recv().await {
        Some(TcpMessage::ActorSpawnSelfCompact(identity)) => assert_eq!(identity.session_idx, 1),
        other => panic!("expected the self identity, got {other:?}"),
    }
    assert_eq!(
        failed_final_saves(&zone.metrics),
        0.0,
        "the leave was reported with a committed final save"
    );
}
