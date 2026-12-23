//! Development wire log (Task 41).

use super::*;

// --- Development wire log (Task 41) ------------------------------------------------------------

#[tokio::test]
async fn tcp_stubs_are_written_to_the_wire_log_and_implemented_messages_are_not() {
    let (wire, rx) = WireDump::channel(256);
    let zone = zone_with(wire).await;
    let (mut client, _, character) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    // c2s 0x82 is a stub the session answers with nothing (K91 item 12). The 0x18 state flags
    // (Task 24) and the setup complete 0x03/0x0a (Task 22) are implemented now; the sit request,
    // the other zone TCP stub, is echoed by the instance and would race the pong.
    let report = clean_status_report("CLEAN");
    let mut sent = Vec::new();
    report.encode(&mut sent).unwrap();
    client.send(&report).await;
    client.send(&keepalive(5)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 5, false))
    );
    // The reader handled the ack before the ping, so its event is queued by now.
    let mut events = Vec::new();
    while let Some(event) = rx.try_recv() {
        events.push(event);
    }
    assert_eq!(events.len(), 1, "only the stub: {events:?}");
    let event = &events[0];
    assert_eq!(
        (event.flow, event.outcome, &event.peer),
        (Flow::In, Outcome::Received, &Peer::Character(character.0))
    );
    let Body::Tcp { payload } = &event.body else {
        panic!("{event:?}");
    };
    assert_eq!(payload, &sent);
    let line = format_event(event);
    assert!(
        line.starts_with(&format!(
            "[TCP-IN rec=tcp:0x82:client_clean_status_report impl=stub phase=8 peer=char:{} outcome=received opcode=0x82",
            character.0
        )),
        "{line}"
    );
    let hex: String = sent.iter().map(|b| format!("{b:02x}")).collect();
    assert!(line.contains(&format!(" hex={hex}")), "{line}");
}

/// G-Q-63: a c2s frame the reader refuses reaches the wire log with its plaintext bytes, and the
/// refusal is what it is without the log: a violation each, the unknown sub-opcode keeps the
/// connection, the malformed known record closes it.
#[tokio::test]
async fn refused_frames_are_written_to_the_wire_log_with_their_bytes() {
    let (wire, rx) = WireDump::channel(256);
    let zone = zone_with(wire).await;
    let (mut client, _, character) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    // c2s 0x05 sub-opcode 0x02 is not modeled (0x03, the gate request of the live test, is since
    // Phase 2 Task 15).
    client.send_payload(vec![0x05, 0x02, 0xaa, 0xbb]).await;
    client.send(&keepalive(6)).await;
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 6, false)),
        "the connection is kept"
    );
    // c2s 0x05/0x01 `town_return_request` has no field: a byte after the sub-opcode is malformed.
    client.send_payload(vec![0x05, 0x01, 0xff]).await;
    assert_eq!(client.recv().await, None, "the malformed frame closes");
    // The reader wrote each line before it went on (the pong, the close).
    let lines: Vec<_> = std::iter::from_fn(|| rx.try_recv())
        .filter(|e| e.flow == Flow::In)
        .map(|e| format_event(&e))
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        format!(
            "[TCP-IN rec=? impl=unknown phase=? peer=char:{} outcome=refused opcode=0x05 \
             sub=0x02 len=4 decode_error=no layout for opcode 0x05, sub-opcode Some(2), c2s \
             hex=0502aabb]",
            character.0
        )
    );
    let ack = ro_protocol::matrix::record("tcp:0x05:town_return_request").unwrap();
    assert!(
        lines[1].starts_with(&format!(
            "[TCP-IN rec={} impl={} phase={} peer=char:{} outcome=refused opcode=0x05 sub=0x01 \
             len=3 decode_error=",
            ack.id,
            ack.impl_state.as_str(),
            ack.phase,
            character.0
        )),
        "{}",
        lines[1]
    );
    assert!(lines[1].ends_with(" hex=0501ff]"), "{}", lines[1]);
    for kind in ["kind=\"unknown_opcode\"", "kind=\"malformed_packet\""] {
        wait_for_sample(&zone.metrics, "ro_violations_total", &[kind], 1.0).await;
    }
}

/// Sends one s2c 0x02/0x01 `position_set_facing_yaw` (matrix `none`, no frame kind yet) to the
/// first player it sees.
struct SendFacingYawOnce(std::sync::atomic::AtomicBool);

impl ro_game::instance::System for SendFacingYawOnce {
    fn name(&self) -> &'static str {
        "test: send facing yaw once"
    }

    fn run(
        &self,
        instance: &Instance,
        _now: std::time::Instant,
        out: &mut Vec<ro_game::effect::Effect>,
    ) {
        let Some((id, _)) = instance.players().next() else {
            return;
        };
        if self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        out.push(ro_game::effect::Effect::SendTcp {
            unit: UnitRef::Player(id),
            msg: TcpMessage::PositionSetFacingYaw(ro_protocol::tcp::PositionSetFacingYaw {
                actor_kind: 0,
                actor_id: FIRST_ACTOR_ID,
                yaw_degrees: 90.0,
            }),
        });
    }
}

/// Fix round 1, M9: the instance's TCP OUT hook writes a line for a message whose record is not
/// implemented, with what became of it (this one has no frame kind: `dropped`).
#[tokio::test]
async fn the_tcp_out_hook_writes_a_line_for_an_unimplemented_message() {
    let (wire, rx) = WireDump::channel(256);
    let system: Box<dyn ro_game::instance::System> =
        Box::new(SendFacingYawOnce(std::sync::atomic::AtomicBool::new(false)));
    let zone = zone_with_systems(wire, vec![system]).await;
    let (mut client, _, character) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    // The instance task ticks on its own; wait (bounded) for the line.
    let deadline = tokio::time::Instant::now() + WAIT;
    let event = loop {
        if let Some(event) = rx.try_recv() {
            break event;
        }
        assert!(tokio::time::Instant::now() < deadline, "no TCP-OUT line");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert!(rx.try_recv().is_none(), "only the unimplemented message");
    let line = format_event(&event);
    assert!(
        line.starts_with(&format!(
            "[TCP-OUT rec=tcp:0x02:position_set_facing_yaw impl=none phase=8 peer=char:{} outcome=dropped opcode=0x02 sub=0x01",
            character.0
        )),
        "{line}"
    );
    assert!(line.contains(" hex=0201"), "{line}");
}
