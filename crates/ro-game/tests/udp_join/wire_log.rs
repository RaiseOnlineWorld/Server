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
pub(super) fn sub_object(h: &Harness, name: &str, checksum: u32) -> ContentObject {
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
async fn an_unserved_call_is_written_to_the_wire_log_with_its_bytes() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    h.pc_call(&[call(
        &pc::ServerPlayerRocoItemParams {
            itemslot: Some(2),
            item_num: Some(508_160_105),
        },
        pc_class(),
    )]);
    let lines = lines_of(
        &drain(&rx),
        "rpc:MMOPlayerController_C.ServerPlayerRocoItem",
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    // The field index of the client build the catalog describes (175 before the 17.0.1 package).
    let index = ro_protocol::rpcs::RPCS
        .iter()
        .find(|r| r.class == "MMOPlayerController_C" && r.name == "ServerPlayerRocoItem")
        .and_then(|r| r.index)
        .expect("the catalog gives the call its field index");
    assert!(
        line.starts_with(&format!(
            "[RPC-IN rec=rpc:MMOPlayerController_C.ServerPlayerRocoItem impl=none phase=11 \
             peer=char:{} outcome=not_served class=MMOPlayerController_C object=actor idx={index} \
             name=ServerPlayerRocoItem bits=",
            h.character.0
        )),
        "{line}"
    );
    assert!(
        line.contains("params={itemslot=Some(2), ItemNum=Some(508160105)}"),
        "{line}"
    );
    assert!(line.contains(" hex="), "{line}");
    assert!(h.closed.is_empty(), "the connection stays");
}

/// The wire log keeps the records that are not implemented: a reply that is implemented reaches the client and
/// is not written. The catalog holds no s2c stub any more (the last ones were built in Phase 9), so no reply of the
/// server is written now; the reply of the quest request, the external title bonuses, stands for them.
#[tokio::test]
async fn an_implemented_reply_is_sent_and_not_written() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    const REPLY: &str = "rpc:ModularPlayerCharacter_C.ClientExternalBonusInfo";
    assert_eq!(
        ro_protocol::matrix::record(REPLY).map(|r| r.impl_state),
        Some(ro_protocol::matrix::Impl::Implemented),
        "the test names the reply's state"
    );
    let channel = h.pawn();
    let mark = h.client.delivered.len();
    let bunch = h.client.actor_calls(
        channel,
        true,
        &[call(
            &pawn::GetServerQuestParams {},
            &udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    h.send(&[bunch]);
    // Vacuum guard: the reply reached the client.
    let sent = h
        .client
        .delivered
        .iter()
        .skip(mark)
        .filter(|d| d.channel == channel)
        .flat_map(|d| ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
        .filter(|item| matches!(item, ue_client::Item::Rpc("ClientExternalBonusInfo", _)))
        .count();
    assert_eq!(sent, 1, "the reply is sent");
    let events = drain(&rx);
    assert!(lines_of(&events, REPLY).is_empty(), "{events:?}");
    for event in events.iter().filter(|event| event.flow == Flow::Out) {
        let entry = event.entry.unwrap();
        assert!(!entry.is_implemented(), "{} is implemented", entry.id);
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
            call(
                &social::ServerPartyLeaderGetRollParams {
                    min_value: Some(1),
                    max_value: Some(100),
                },
                component,
            ),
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
    // A call no handler serves: the party leader's roll, whose answer record is open (K383 carried it to
    // phase 9; RE-BATCH-2026-12-27b B9); the guard below names it when that changes. The race test this
    // test sent before is served since P9-508.
    const UNSERVED: &str = "rpc:SocialSystemComponent_C.Server_PartyLeaderGetRoll";
    assert_eq!(
        ro_protocol::matrix::record(UNSERVED).map(|r| r.impl_state),
        Some(ro_protocol::matrix::Impl::None),
        "the test needs a call no handler serves"
    );
    let unserved = lines_of(&events, UNSERVED);
    assert_eq!(unserved.len(), 1, "{events:?}");
    assert!(
        unserved[0]
            .contains(" outcome=not_served class=SocialSystemComponent_C object=sub_object idx="),
        "{}",
        unserved[0]
    );
    assert!(
        unserved[0].contains(" name=Server_PartyLeaderGetRoll bits="),
        "{}",
        unserved[0]
    );
    let otp = lines_of(&events, "rpc:SocialSystemComponent_C.TestOTPLambdaMethod");
    // Refused on purpose since Phase 8: such a record is not written, and so its secret neither.
    assert!(otp.is_empty(), "{otp:?}");
    assert!(
        events
            .iter()
            .all(|event| !format_event(event).contains(OTP))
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
    // `autoParty` is a `stub` that takes no parameters: one bit more does not decode, and the line
    // shows the bit left over after its (empty) parameters. (Until Phase 8 Task 15 this test used
    // `ServerSetSpectatorLocation`, now an `expected` refusal that is `implemented` and so no longer
    // written.)
    h.pc_call(&[raw_call(pc_class(), "autoParty", &[true])]);
    let lines = lines_of(&drain(&rx), "rpc:MMOPlayerController_C.autoParty");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(" impl=stub "), "{}", lines[0]);
    assert!(lines[0].contains(" outcome=refused "), "{}", lines[0]);
    assert!(lines[0].contains(" bits=1 len=1 "), "{}", lines[0]);
    assert!(
        lines[0].contains(" name=autoParty bits=1 len=1 params={} rest_bits=1 "),
        "{}",
        lines[0]
    );
    assert!(lines[0].ends_with(" hex=01]"), "{}", lines[0]);
}

/// G-Q-64: a control message that does not decode is written to the wire log as `refused` with
/// its bytes from the index byte on, and the link closes as before.
#[tokio::test]
async fn a_control_message_that_does_not_decode_is_written_before_the_link_closes() {
    /// `NMT_DestructionInfo` (22): the catalog has no codec for it (never sent since K403 (1), phase 8; a client that
    /// sends it is refused).
    const NO_CODEC: u8 = 22;
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    assert!(h.closed.is_empty(), "vacuum guard: the link is open");
    let mut w = ro_bitstream::BitWriter::new();
    w.write_bits(u64::from(NO_CODEC), 8);
    w.write_bits(0xab, 8);
    let bunch = h.client.control_raw(ro_net_ue::Bits::from_writer(w));
    h.send(&[bunch]);
    let lines = lines_of(&drain(&rx), "nmt:DestructionInfo");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!(
            "[NMT-IN rec=nmt:DestructionInfo impl=implemented phase=8 peer=char:{} outcome=refused \
             index=22 name=DestructionInfo bits=16 len=2 decode_error=",
            h.character.0
        )),
        "{}",
        lines[0]
    );
    assert!(lines[0].ends_with(" hex=16ab]"), "{}", lines[0]);
    assert_eq!(h.closed, [LINK]);
}
