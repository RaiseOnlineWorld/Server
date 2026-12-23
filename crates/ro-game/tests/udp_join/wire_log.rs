//! Development wire log (Task 41): the calls and replies of a join as wire log lines.

use super::*;

fn lines_of(events: &[WireEvent], record: &str) -> Vec<String> {
    events
        .iter()
        .filter(|e| e.record_id() == record)
        .map(format_event)
        .collect()
}

/// A client reference to the player controller's sub-object `name` by path, with `checksum`.
fn sub_object(h: &Harness, name: &str, checksum: u32) -> ContentObject {
    let pc = h.session_actor_guids()[0];
    ContentObject::ClientSubObject(ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
            path: Some(ObjectPath {
                outer: ObjectRef::new(pc.0),
                name: FString::new(name),
                network_checksum: Some(checksum),
            }),
        })),
    })
}

/// An RPC field of `class` with raw parameter bits (refused parameters).
fn raw_call(class: &ro_protocol::tables::ClassInfo, name: &str, bits: &[bool]) -> bytes_writer::W {
    let info = ro_protocol::rpcs::RPCS
        .iter()
        .find(|r| r.class == class.name && r.name == name)
        .unwrap();
    let mut w = ro_bitstream::BitWriter::new();
    w.write_int_wrapped(
        u32::from(info.index.unwrap()),
        u32::from(class.net_field_count.unwrap()) + 1,
    );
    w.write_int_packed(u32::try_from(bits.len()).unwrap());
    for bit in bits {
        w.write_bit(*bit);
    }
    w
}

#[tokio::test]
async fn the_anticheat_call_is_written_to_the_wire_log_with_its_bytes() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    h.pc_call(&[call(
        &pc::AntiCheatMessageToServerParams {
            message: Some(vec![0xde, 0xad, 0xbe, 0xef]),
        },
        pc_class(),
    )]);
    let lines = lines_of(
        &drain(&rx),
        "rpc:MMOPlayerController_C.AntiCheatMessageToServer",
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert!(
        line.starts_with(&format!(
            "[RPC-IN rec=rpc:MMOPlayerController_C.AntiCheatMessageToServer impl=none phase=8 \
             peer=char:{} outcome=not_served class=MMOPlayerController_C object=actor idx=95 \
             name=AntiCheatMessageToServer bits=",
            h.character.0
        )),
        "{line}"
    );
    assert!(
        line.contains("params={Message=ByteProperty[4]:deadbeef}"),
        "{line}"
    );
    assert!(line.contains(" hex="), "{line}");
    assert!(h.closed.is_empty(), "the connection stays");
}

#[tokio::test]
async fn the_stub_replies_of_the_join_are_written_as_out_lines() {
    let (mut h, rx) = wired().await;
    h.join();
    let events = drain(&rx);
    // Vacuum guard: the join sends stub RPCs (the NFT list, K115).
    let nft = lines_of(&events, "rpc:MMOPlayerController_C.ClinetSendNft");
    assert_eq!(nft.len(), 1, "{events:?}");
    assert!(
        nft[0].starts_with(&format!(
            "[RPC-OUT rec=rpc:MMOPlayerController_C.ClinetSendNft impl=stub phase=8 peer=char:{} \
             outcome=sent class=MMOPlayerController_C object=actor idx=",
            h.character.0
        )),
        "{}",
        nft[0]
    );
    assert!(nft[0].contains(" params={newNftArray="), "{}", nft[0]);
    assert!(nft[0].contains(" hex="), "{}", nft[0]);
    for event in &events {
        let entry = event.entry.unwrap();
        assert!(!entry.is_implemented(), "{} is implemented", entry.id);
        assert_eq!(event.flow, Flow::Out, "{}", entry.id);
        assert_eq!(event.outcome, Outcome::Sent, "{}", entry.id);
    }
}

#[tokio::test]
async fn sub_object_calls_are_written_with_their_class() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    const OTP: &str = "OTP-SECRET-1234";
    let component = &udp::SOCIAL_SYSTEM_COMPONENT_C;
    let target = sub_object(&h, "SocialSystemComponent", component.checksum.unwrap());
    let channel = h.pc();
    let bunch = h.client.object_calls(
        channel,
        &target,
        &[
            call(&social::ServerPingParams {}, component),
            call(
                &social::TestOtpLambdaMethodParams {
                    otp_key: Some(FString::new(OTP)),
                },
                component,
            ),
        ],
    );
    h.send(&[bunch]);
    let events = drain(&rx);
    let ping = lines_of(&events, "rpc:SocialSystemComponent_C.ServerPing");
    assert_eq!(ping.len(), 1, "{events:?}");
    assert!(
        ping[0]
            .contains(" outcome=not_served class=SocialSystemComponent_C object=sub_object idx="),
        "{}",
        ping[0]
    );
    assert!(
        ping[0].contains(" name=ServerPing bits=0 len=0 params={}"),
        "{}",
        ping[0]
    );
    let otp = lines_of(&events, "rpc:SocialSystemComponent_C.TestOTPLambdaMethod");
    assert_eq!(otp.len(), 1, "{events:?}");
    assert!(otp[0].contains(" redacted=true"), "{}", otp[0]);
    assert!(otp[0].contains("OtpKey=<redacted>"), "{}", otp[0]);
    assert!(
        !otp[0].contains("hex=") && !otp[0].contains(OTP),
        "{}",
        otp[0]
    );
    assert!(h.closed.is_empty(), "the connection stays");
}

#[tokio::test]
async fn a_sub_object_of_an_unknown_class_is_written_with_its_bytes() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    let target = sub_object(&h, "NoSuchComponent", 0x0bad_c0de);
    let channel = h.pc();
    let mut field = ro_bitstream::BitWriter::new();
    field.write_bits(0x5a5a, 16);
    let bunch = h.client.object_calls(channel, &target, &[field]);
    h.send(&[bunch]);
    let events = drain(&rx);
    assert_eq!(events.len(), 1, "{events:?}");
    let line = format_event(&events[0]);
    assert_eq!(
        line,
        format!(
            "[RPC-IN rec=? impl=unknown phase=? peer=char:{} outcome=not_served \
             object=unresolved_sub_object object_name=NoSuchComponent checksum=0x0badc0de bits=16 len=2 hex=5a5a]",
            h.character.0
        )
    );
}

#[tokio::test]
async fn a_refused_stub_call_is_written_and_stays_a_violation() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    h.pc_call(&[raw_call(pc_class(), "ServerSetSpectatorLocation", &[true])]);
    let lines = lines_of(
        &drain(&rx),
        "rpc:MMOPlayerController_C.ServerSetSpectatorLocation",
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(" outcome=refused "), "{}", lines[0]);
    assert!(lines[0].contains(" bits=1 len=1 "), "{}", lines[0]);
    assert!(lines[0].contains(" decode_error="), "{}", lines[0]);
    assert!(lines[0].ends_with(" hex=01]"), "{}", lines[0]);
}
