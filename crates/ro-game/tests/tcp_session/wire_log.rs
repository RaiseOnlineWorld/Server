//! Development wire log (Task 41).

use super::*;

// --- Development wire log (Task 41) ------------------------------------------------------------

/// The TCP hooks write a message whose record is not `implemented` (here the s2c
/// `magic_trigger_clear` the instance sends) and nothing for an implemented one: c2s 0x37/0x03 `event_unregister`, served since
/// Phase 7, and the system message it is answered with.
#[tokio::test]
async fn tcp_stubs_are_written_to_the_wire_log_and_implemented_messages_are_not() {
    // No c2s record is left that is not `implemented` (`event_unregister`, the last one this test
    // sent, is served since Phase 7), so the stub line comes from the OUT hook. When the catalog
    // gains a c2s record that is not implemented, send it here again.
    let unserved: Vec<&str> = ro_protocol::matrix::tcp_keys()
        .iter()
        .filter(|(_, dir, _, _)| *dir == Dir::C2S)
        .map(|(_, _, _, id)| *id)
        .filter(|id| ro_protocol::matrix::record(id).is_some_and(|e| !e.is_implemented()))
        .collect();
    assert_eq!(unserved, Vec::<&str>::new(), "a c2s stub to send here");
    let unregister = ro_protocol::matrix::record("tcp:0x37:event_unregister").unwrap();
    assert!(unregister.is_implemented(), "{unregister:?}");
    let (wire, rx) = WireDump::channel(256);
    let system: Box<dyn ro_game::instance::System> = Box::new(SendTriggerClearOnce(
        std::sync::atomic::AtomicBool::new(false),
    ));
    let zone = zone_with_systems(wire, vec![system]).await;
    let (mut client, _, character) = zone.logged_in("Ali").await;
    client.expect_burst().await;
    client
        .send(&TcpMessage::EventUnregister(
            ro_protocol::tcp::EventUnregister { event_id: 7 },
        ))
        .await;
    client.send(&keepalive(5)).await;
    let answer = client.recv().await;
    assert!(
        matches!(answer, Some(TcpMessage::WriteLogFromServer(_))),
        "the unregistration is answered: {answer:?}"
    );
    assert_eq!(
        client.recv().await,
        Some(pong(PingKeepalive::SUB_OPCODE, 5, false))
    );
    // The reader handled the unregistration before the ping; the instance task ticks on its own,
    // so wait (bounded) for the stub's line.
    let deadline = tokio::time::Instant::now() + WAIT;
    let mut events = Vec::new();
    while events.is_empty() {
        while let Some(event) = rx.try_recv() {
            events.push(event);
        }
        assert!(tokio::time::Instant::now() < deadline, "no TCP-OUT line");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    while let Some(event) = rx.try_recv() {
        events.push(event);
    }
    assert_eq!(events.len(), 1, "only the stub: {events:?}");
    let event = &events[0];
    assert_eq!(
        (event.flow, event.outcome, &event.peer),
        (Flow::Out, Outcome::Dropped, &Peer::Character(character.0))
    );
    let Body::Tcp { payload } = &event.body else {
        panic!("{event:?}");
    };
    let line = format_event(event);
    // `magic_trigger_clear` is a phase 9 record (K383; P9-554: its clear type waits for the RE). It
    // is dropped, not sent: it was never captured, so the catalog gives it no frame kind and the
    // outbox writes no frame without one (`tick::replicate::write_outbox`). The HP set 0x07/0x00
    // this test sent before is never sent (K398 (1)).
    assert!(
        line.starts_with(&format!(
            "[TCP-OUT rec=tcp:0x81:magic_trigger_clear impl=none phase=11 peer=char:{} outcome=dropped opcode=0x81",
            character.0
        )),
        "{line}"
    );
    let hex: String = payload.iter().map(|b| format!("{b:02x}")).collect();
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

/// Sends one s2c 0x81/0x02 `magic_trigger_clear` (matrix `none`, no frame kind yet) to the first
/// player it sees.
struct SendTriggerClearOnce(std::sync::atomic::AtomicBool);

impl ro_game::instance::System for SendTriggerClearOnce {
    fn name(&self) -> &'static str {
        "test: send trigger clear once"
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
        let Some(who_is_called) = ro_protocol::text::AnsiString::from_ascii("Caster") else {
            return;
        };
        out.push(ro_game::effect::Effect::SendTcp {
            unit: UnitRef::Player(id),
            msg: TcpMessage::MagicTriggerClear(ro_protocol::tcp::MagicTriggerClear {
                trigger_clear_type: 1,
                caller_skill_id: 30_000_000,
                who_is_called,
            }),
        });
    }
}

/// Fix round 1, M9: the instance's TCP OUT hook writes a line for a message whose record is not
/// implemented, with what became of it (this one has no frame kind: `dropped`).
#[tokio::test]
async fn the_tcp_out_hook_writes_a_line_for_an_unimplemented_message() {
    let (wire, rx) = WireDump::channel(256);
    let system: Box<dyn ro_game::instance::System> = Box::new(SendTriggerClearOnce(
        std::sync::atomic::AtomicBool::new(false),
    ));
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
            "[TCP-OUT rec=tcp:0x81:magic_trigger_clear impl=none phase=11 peer=char:{} outcome=dropped opcode=0x81 sub=0x02",
            character.0
        )),
        "{line}"
    );
    assert!(line.contains(" hex=810201"), "{line}");
}
