//! Spawn protection (Task 38b).

use super::*;

// --- Spawn protection (Task 38b) -------------------------------------------------------------------

/// The s2c 0x09 that ends the spawn protection of the first entry's player.
fn abnormal_type_cleared() -> TcpMessage {
    TcpMessage::ActorStateDelta(ActorStateDelta {
        actor_id: FIRST_ACTOR_ID,
        table_selector: u8::try_from(facts::TCP_ACTOR_STATE_TABLE_SELECTOR_ZONE).unwrap(),
        state_tag: u8::try_from(facts::TCP_ACTOR_STATE_TAG_ABNORMAL_TYPE).unwrap(),
        state_value: u32::try_from(facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL).unwrap(),
    })
}

fn self_compact_request() -> TcpMessage {
    TcpMessage::ActorSelfCompactRequest(ActorSelfCompactRequest {
        selector: 0,
        actor_id: FIRST_ACTOR_ID,
    })
}

/// Asserts that nothing was sent since the last message read: a keepalive sent now is answered
/// next.
async fn expect_nothing_before_pong(
    hand: &mut Hand,
    client: &mut Client<tokio::io::DuplexStream>,
    character: CharacterId,
    qpc: u64,
) {
    hand.deliver(character, keepalive(qpc));
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, qpc, false)),
        "nothing else was sent"
    );
}

// covers: tcp:0x09:actor_state_delta
#[tokio::test]
async fn spawn_protection_ends_once_at_the_self_spawn_plus_its_duration() {
    let mut hand = hand_ticked_with(common::content()).await;
    assert!(
        common::dorion().is_blink_enabled,
        "vacuum guard: Dorion blinks"
    );
    let (join, writer, mut client) = hand.join("Ali").await;
    let character = join.admission.character;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    client.expect_burst().await;
    let id = hand.instance.player_id(character).unwrap();
    let player = &hand.instance.player(id).unwrap().player;
    assert_eq!(player.abnormal_type, AbnormalType::Blinking);
    assert_eq!(
        player.spawn_protection_until(),
        None,
        "the clock waits for the self spawn"
    );

    // Loading the level takes long: nothing ends before the self spawn.
    hand.clock.advance(SPAWN_PROTECTION * 2);
    expect_nothing_before_pong(&mut hand, &mut client, character, 1).await;

    let spawned_at = hand.clock.now();
    hand.deliver(character, self_compact_request());
    assert!(matches!(
        client.recv().await,
        Some(TcpMessage::ActorSpawnSelfCompact(_))
    ));
    // A second self request does not restart the clock.
    hand.clock.advance(Duration::from_secs(1));
    hand.deliver(character, self_compact_request());
    assert!(matches!(
        client.recv().await,
        Some(TcpMessage::ActorSpawnSelfCompact(_))
    ));
    let player = &hand.instance.player(id).unwrap().player;
    assert_eq!(
        player.spawn_protection_until(),
        Some(spawned_at + SPAWN_PROTECTION)
    );

    // One millisecond before the deadline: still blinking, nothing sent.
    hand.clock
        .advance(SPAWN_PROTECTION - Duration::from_secs(1) - Duration::from_millis(1));
    expect_nothing_before_pong(&mut hand, &mut client, character, 2).await;
    assert_eq!(
        hand.instance.player(id).unwrap().player.abnormal_type,
        AbnormalType::Blinking
    );

    // At the deadline: the clear, then the player is normal.
    hand.clock.advance(Duration::from_millis(1));
    hand.tick();
    assert_eq!(client.recv().await, Some(abnormal_type_cleared()));
    let player = &hand.instance.player(id).unwrap().player;
    assert_eq!(player.abnormal_type, AbnormalType::Normal);
    assert!(player.can_attack() && player.can_be_attacked());

    // Exactly once.
    hand.clock.advance(SPAWN_PROTECTION * 4);
    hand.tick();
    hand.deliver(character, self_compact_request());
    assert!(matches!(
        client.recv().await,
        Some(TcpMessage::ActorSpawnSelfCompact(_))
    ));
    hand.clock.advance(SPAWN_PROTECTION * 4);
    expect_nothing_before_pong(&mut hand, &mut client, character, 3).await;
}

#[tokio::test]
async fn no_spawn_protection_in_a_zone_without_blink() {
    let zone = ro_content::ZoneDefinition {
        is_blink_enabled: false,
        ..common::dorion()
    };
    let mut hand = hand_ticked_with(common::content_with_zone(zone)).await;
    let (join, writer, mut client) = hand.join("Ali").await;
    let character = join.admission.character;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    client.expect_burst().await;
    let id = hand.instance.player_id(character).unwrap();
    let player = &hand.instance.player(id).unwrap().player;
    assert_eq!(player.abnormal_type, AbnormalType::Normal);
    assert_eq!(
        i64::from(player.self_state().unwrap().character.is_blinking),
        facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL
    );

    hand.deliver(character, self_compact_request());
    assert!(matches!(
        client.recv().await,
        Some(TcpMessage::ActorSpawnSelfCompact(_))
    ));
    assert_eq!(
        hand.instance
            .player(id)
            .unwrap()
            .player
            .spawn_protection_until(),
        None,
        "nothing is scheduled"
    );
    hand.clock.advance(SPAWN_PROTECTION * 2);
    expect_nothing_before_pong(&mut hand, &mut client, character, 1).await;
}

#[tokio::test]
async fn a_leave_before_the_deadline_cancels_the_clear() {
    let mut hand = hand_ticked_with(common::content()).await;
    let (join, writer, mut client) = hand.join("Ali").await;
    let character = join.admission.character;
    let admission = join.admission.admission;
    tokio::spawn(writer.run());
    hand.tx
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    hand.tick();
    client.expect_burst().await;
    hand.deliver(character, self_compact_request());
    assert!(matches!(
        client.recv().await,
        Some(TcpMessage::ActorSpawnSelfCompact(_))
    ));

    hand.clock.advance(SPAWN_PROTECTION / 2);
    hand.tx
        .try_send(InstanceInput::PlayerLeave {
            character,
            admission,
            reason: LeaveReason::Replaced,
        })
        .unwrap();
    hand.tick();
    assert_eq!(hand.instance.player_count(), 0);
    hand.clock.advance(SPAWN_PROTECTION);
    hand.tick();
    assert_eq!(
        client.recv().await,
        None,
        "the connection closed without a clear"
    );
}
