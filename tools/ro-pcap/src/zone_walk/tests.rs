//! Unit tests of the zone walker (`super`): the class and archetype names, the channel closes and
//! the bunch reassembly, on built bit streams.

use super::*;
use ro_protocol::enums::EChannelCloseReason;

#[test]
fn object_names_map_to_their_classes() {
    let name = |n: &str| class_named(n).map(|c| c.name);
    assert_eq!(name("Default__MMOPlayerState_C"), Some("MMOPlayerState_C"));
    assert_eq!(name("SocialGameState_C"), Some("SocialGameState_C"));
    assert_eq!(name("ChatAreaMaradon_C_3"), Some("ChatAreaMaradon_C"));
    assert_eq!(name("ChatArea_Base_C_12"), Some("ChatArea_Base_C"));
    assert_eq!(
        name("ChatAreaMaradon_C_UAID_0A1B"),
        Some("ChatAreaMaradon_C")
    );
    assert_eq!(name("ChatAreaMaradon_Cx"), None);
    assert_eq!(name("ChatAreaMaradon_2"), Some("ChatAreaMaradon_C"));
    assert_eq!(name("AltheaPotionMerchant3"), None);
    assert_eq!(name("SomethingElse"), None);
    // A component sub-object is named after its class without the `_C` (session mining G-M1).
    assert_eq!(
        name("SocialSystemComponent"),
        Some("SocialSystemComponent_C")
    );
    assert_eq!(
        name("CharacterHelperComponent_GEN_VARIABLE"),
        Some("CharacterHelperComponent_C")
    );
    assert_eq!(name("BehaviorComponent"), None);
    // The spawned NPCs' archetype and the loot box are catalog classes (Phase 3 Task 17).
    assert_eq!(name("Default__BP_NPC_Base_C"), Some("BP_NPC_Base_C"));
    assert_eq!(name("Default__DropBox_C"), Some("DropBox_C"));
}

/// A reliable bunch of actor channel `ch` with an empty payload.
fn reliable(ch: u32, seq: u32, close: Option<EChannelCloseReason>) -> BunchHeader {
    BunchHeader {
        open_or_close: close.is_some(),
        open: false,
        close: close.is_some(),
        close_reason: close,
        is_replication_paused: false,
        reliable: true,
        ch_index: ch,
        has_package_map_exports: false,
        has_must_be_mapped_guids: false,
        partial: false,
        ch_sequence: Some(seq),
        partial_initial: false,
        partial_custom_exports_final: false,
        partial_final: false,
        ch_name: None,
        bunch_data_bits: 0,
    }
}

/// Closes of static actors by reason, as the report prints them.
fn static_closes(w: &Walker) -> Vec<(String, usize)> {
    w.level
        .closes
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect()
}

#[test]
fn a_channel_sequence_past_the_wrap_is_still_taken() {
    // Review I-1: the wire sequence wraps at MAX_CHSEQUENCE; a bunch after the wrap must not
    // be mistaken for the earlier bunch with the same wire value.
    let mut w = Walker::default();
    w.note_open(0, 1, 7, 100, 100, true);
    let total = u64::from(ro_protocol::packet::MAX_CHSEQUENCE) + 2;
    for n in 0..total {
        let seq = u32::try_from(n % u64::from(ro_protocol::packet::MAX_CHSEQUENCE)).unwrap();
        w.bunch(2 + n, 0, &reliable(7, seq, None), &[], 0);
    }
    assert_eq!(w.actors[&7].bunches, 1026);
    assert_eq!(w.reliable.resends, 0);
    // The close after the wrap (wire 2 = full 1026) closes the channel.
    w.bunch(
        2000,
        0,
        &reliable(7, 2, Some(EChannelCloseReason::Relevancy)),
        &[],
        0,
    );
    assert!(!w.actors.contains_key(&7));
    assert_eq!(static_closes(&w), [("Some(Relevancy)".to_owned(), 1)]);
}

#[test]
fn a_reused_channel_index_keeps_its_sequence_and_drops_a_late_resend() {
    // Review I-1: a channel index opened again continues its reliable sequence (the engine's
    // InReliable belongs to the index); a resend of the old channel's close must not close
    // the actor opened on the index afterwards.
    let mut w = Walker::default();
    w.note_open(0, 1, 5, 100, 100, true);
    assert!(w.reliable.accept(5, 5), "the first open");
    w.bunch(
        2,
        0,
        &reliable(5, 6, Some(EChannelCloseReason::Relevancy)),
        &[],
        0,
    );
    assert!(!w.actors.contains_key(&5));
    // The index is opened again for another actor (the open bunch is sequence 7).
    assert!(w.reliable.accept(5, 7), "the second open");
    w.note_open(0, 3, 5, 200, 200, true);
    // A late resend of the first close is dropped and counted.
    w.bunch(
        4,
        0,
        &reliable(5, 6, Some(EChannelCloseReason::Relevancy)),
        &[],
        0,
    );
    assert_eq!(w.actors.get(&5).map(|a| a.guid), Some(200));
    assert_eq!(w.reliable.resends, 1);
    // The second actor's own close is taken.
    w.bunch(
        5,
        0,
        &reliable(5, 8, Some(EChannelCloseReason::Destroyed)),
        &[],
        0,
    );
    assert!(!w.actors.contains_key(&5));
    assert_eq!(
        static_closes(&w),
        [
            ("Some(Destroyed)".to_owned(), 1),
            ("Some(Relevancy)".to_owned(), 1)
        ]
    );
}

#[test]
fn a_collected_rpc_field_is_kept_whole_and_others_are_not() {
    use ro_net_ue::replication::ContentObject;
    use ro_net_ue::rpc::{class_info, write_rpc, write_rpc_block};
    let class = class_info(TeleportUserSuccesParams::CLASS).unwrap();
    let params = TeleportUserSuccesParams {
        teleport_info: Some(ro_protocol::structs::BeaconTeleportUser {
            teleport_error: ro_protocol::FString::default(),
            teleport_guid: ro_protocol::FString::new("teleport-guid-placeholder-1"),
            player_id: 100_001,
            player_ses_idx: 1,
            zone_id: 7001,
            zone_port: 7001,
            zone_adress: ro_protocol::FString::new("203.0.113.11"),
            zone_kanal_id: 1,
        }),
        zone_name_packet: Some(ro_protocol::FString::new("L_Dorion")),
    };
    let mut block = BitWriter::new();
    write_rpc_block(
        &params,
        &ContentObject::Actor,
        class,
        &mut AnyRefs,
        &mut block,
    )
    .unwrap();
    let mut field = BitWriter::new();
    write_rpc(&params, class, &mut AnyRefs, &mut field).unwrap();
    let (n, bits) = (block.num_bits(), field.num_bits());
    let data = block.finish(false);

    let mut w = Walker {
        collect: &[TeleportUserSuccesParams::NAME],
        ..Walker::default()
    };
    w.classes.insert(5, class);
    w.bunch(42, 0, &reliable(5, 1, None), &data, n);
    assert_eq!(w.captured.len(), 1);
    let got = &w.captured[0];
    assert_eq!(
        (got.frame, got.class.name, got.bits),
        (42, class.name, bits)
    );
    assert_eq!(got.bytes, field.finish(false));

    // Not collected: the same bunch for a walker that keeps another RPC.
    let mut other = Walker {
        collect: &["SetZoneName"],
        ..Walker::default()
    };
    other.classes.insert(5, class);
    other.bunch(42, 0, &reliable(5, 1, None), &data, n);
    assert!(other.captured.is_empty());
}

#[test]
fn malformed_bunches_are_counted_and_do_not_panic() {
    // Review M-1: garbage payloads only raise the problem counters.
    let garbage = [0xFF_u8; 6];
    let mut w = Walker::default();
    // An open whose SerializeNewActor does not decode.
    let mut open = reliable(9, 1, None);
    open.open_or_close = true;
    open.open = true;
    w.bunch(1, 0, &open, &garbage, 48);
    // Exports that do not decode.
    let mut exports = reliable(9, 2, None);
    exports.has_package_map_exports = true;
    w.bunch(2, 0, &exports, &garbage, 48);
    // A partial piece without its start, and a truncated payload.
    let mut piece = reliable(9, 3, None);
    piece.partial = true;
    w.bunch(3, 0, &piece, &garbage, 48);
    w.bunch(4, 0, &reliable(9, 4, None), &garbage[..1], 48);
    // Destruction-info shapes with garbage payloads.
    let mut both = reliable(9, 5, Some(EChannelCloseReason::Destroyed));
    both.open = true;
    w.bunch(5, 0, &both, &garbage, 3);
    w.bunch(6, 0, &reliable(0, 1, None), &[NMT_DESTRUCTION_INFO], 8);
    let count = |k: &str| w.problems.get(k).copied().unwrap_or(0);
    // The garbage open fails in SerializeNewActor or names an unknown class.
    assert_eq!(count("actor bunch") + count("open of an unknown class"), 1);
    assert_eq!(count("exports"), 1);
    assert_eq!(count("partial without its start"), 1);
    assert_eq!(w.level.destruction_infos, 2);
    // Client bunches: one on a channel the server never opened, one that does not decode on a
    // channel of a known class, a partial piece without its start; none panics.
    w.classes.insert(3, &CLASSES[0]);
    w.client_bunch(7, 0, &reliable(8, 1, None), &garbage, 48);
    w.client_bunch(8, 0, &reliable(3, 1, None), &garbage, 48);
    w.client_bunch(9, 0, &piece, &garbage, 48);
    let client = |k: &str| w.client.problems.get(k).copied().unwrap_or(0);
    assert_eq!(client("bunch on a channel of an unknown class"), 1);
    assert_eq!(client("client bunch"), 1);
    assert_eq!(client("partial without its start"), 1);
    assert!(w.client.cameras.is_empty());
    // A session of datagrams that do not parse.
    let session = Session {
        file: "synthetic".to_owned(),
        start_ns: 0,
        server: std::net::SocketAddrV4::new(std::net::Ipv4Addr::new(203, 0, 113, 7), 7000),
        client_port: 50_000,
        packets: [vec![0xFF_u8; 12], vec![0x01], Vec::new()]
            .into_iter()
            .zip(1..)
            .map(|(bytes, frame)| crate::udp::session::SessionPacket {
                frame,
                dir: Dir::S2C,
                t_ns: 0,
                bytes,
                truncated: false,
            })
            .collect(),
    };
    let mut out = String::new();
    walk_session(0, &session, 0, 0, &mut out, Walker::default());
    assert!(out.contains("session 0"), "{out}");
}

#[test]
fn bits_are_taken_and_appended_in_order() {
    let mut src = BitWriter::new();
    for bit in [true, false, true, true, false] {
        src.write_bit(bit);
    }
    let n = src.num_bits();
    let bytes = src.finish(false);
    let mut r = BitReader::new(&bytes, n);
    let head = take(&mut r, 2);
    let tail = take(&mut r, 10);
    assert_eq!((head.num_bits(), tail.num_bits()), (2, 3));
    let mut joined = head;
    append(&mut joined, tail);
    let n = joined.num_bits();
    let bytes = joined.finish(false);
    let mut back = BitReader::new(&bytes, n);
    let bits: Vec<bool> = (0..n).map(|_| back.read_bit().unwrap()).collect();
    assert_eq!(bits, [true, false, true, true, false]);
}

#[test]
fn the_bunches_and_the_close_of_an_unresolved_class_go_to_its_archetype() {
    use ro_net_ue::replication::{ContentObject, write_content_block_payload};
    let mut w = Walker::default();
    // As `content` leaves a channel opened for a class the catalog does not have.
    w.note_open(0, 1, 5, 100, 100, false);
    let label = archetypes::label(None, Some("Default__Pet_C"), false);
    w.actors.get_mut(&5).unwrap().label.clone_from(&label);
    w.archetypes.entry(label.clone()).or_default().opens = 1;

    // A tape opens with its `bDoChecksum` bit, then the first handle.
    let mut tape = BitWriter::new();
    tape.write_bit(false);
    tape.write_int_packed(7);
    tape.write_bits(0b101, 3);
    let mut data = BitWriter::new();
    write_content_block_payload(&ContentObject::Actor, true, &tape, &mut AnyRefs, &mut data)
        .unwrap();
    let n = data.num_bits();
    let bytes = data.finish(false);
    w.bunch(10, 0, &reliable(5, 1, None), &bytes, n);
    let line = w.archetypes[&label].line(&label);
    assert!(
        line.starts_with("Pet_C: opens 1, class not in the catalog, closes {}; 1 bunches with content blocks (0 not read to the end); actor: 1 RepLayout blocks, 0 RPC blocks"),
        "{line}"
    );
    assert!(line.contains("first RepLayout handles {7}"), "{line}");

    // Garbage content blocks are counted, never a panic.
    w.bunch(11, 0, &reliable(5, 2, None), &[0xFF; 4], 32);
    assert!(
        w.archetypes[&label]
            .line(&label)
            .contains("2 bunches with content blocks (1 not read to the end)")
    );

    // The close is attributed to the archetype with its reason.
    w.bunch(
        12,
        0,
        &reliable(5, 3, Some(EChannelCloseReason::Destroyed)),
        &[],
        0,
    );
    assert!(!w.actors.contains_key(&5));
    assert!(
        w.archetypes[&label]
            .line(&label)
            .contains("closes {\"Some(Destroyed)\": 1}; 2 bunches")
    );

    // A channel of a catalogued class, and one the server never opened, add nothing.
    w.classes.insert(6, &CLASSES[0]);
    w.note_open(0, 1, 6, 200, 200, false);
    w.actors.get_mut(&6).unwrap().class_known = true;
    w.bunch(13, 0, &reliable(6, 1, None), &bytes, n);
    w.bunch(14, 0, &reliable(7, 1, None), &bytes, n);
    assert_eq!(w.archetypes.len(), 1);
    assert!(
        w.archetypes[&label]
            .line(&label)
            .contains("; 2 bunches with content blocks")
    );
}

#[test]
fn a_listed_rpc_prints_its_parameters_with_its_frame_in_both_directions() {
    use ro_net_ue::replication::ContentObject;
    use ro_net_ue::rpc::{class_info, write_rpc_block};
    use ro_protocol::rpcs::modular_player_character_c::{
        ChangeGoldClinetSendParams, ServerSetDisableXpGainParams,
    };
    let class = class_info(ChangeGoldClinetSendParams::CLASS).unwrap();
    let gold = ChangeGoldClinetSendParams {
        type_value: Some(2),
        new_gold: Some(1_000),
        current_gold: Some(5_000),
    };
    let mut block = BitWriter::new();
    write_rpc_block(
        &gold,
        &ContentObject::Actor,
        class,
        &mut AnyRefs,
        &mut block,
    )
    .unwrap();
    let n = block.num_bits();
    let data = block.finish(false);
    let mut w = Walker::default();
    w.classes.insert(5, class);
    w.bunch(77, 0, &reliable(5, 1, None), &data, n);

    // The client's call on the same channel.
    let option = ServerSetDisableXpGainParams { n_value: true };
    let mut block = BitWriter::new();
    write_rpc_block(
        &option,
        &ContentObject::Actor,
        class,
        &mut AnyRefs,
        &mut block,
    )
    .unwrap();
    let n = block.num_bits();
    let data = block.finish(false);
    w.client_bunch(78, 0, &reliable(5, 1, None), &data, n);

    let lines: Vec<&str> = w.lines.iter().map(|(_, line)| line.as_str()).collect();
    let gold_index = gold_field_index(class.name, ChangeGoldClinetSendParams::NAME);
    assert!(
        lines[0].starts_with(&format!(
            "frame 77: s2c ModularPlayerCharacter_C.ChangeGoldClinetSend (field {gold_index}, "
        )) && lines[0]
            .ends_with(" parameter bits): Type=2, newGold=1000, CurrentGold=5000 (0 bits left)"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1]
            .starts_with("frame 78: c2s ModularPlayerCharacter_C.Server_SetDisableXPGain (field ")
            && lines[1].ends_with("1 parameter bits): nValue=true (0 bits left)"),
        "{}",
        lines[1]
    );
    assert_eq!(lines.len(), 2);
}

fn gold_field_index(class: &str, name: &str) -> u32 {
    ro_protocol::rpcs::RPCS
        .iter()
        .find(|r| r.class == class && r.name == name)
        .and_then(|r| r.index)
        .map(u32::from)
        .unwrap()
}

/// An open bunch of a dynamic actor of `archetype` (its name, checksum and package already known
/// from earlier exports, as in a session), with `tape` as the actor's property tape.
fn dynamic_open(
    w: &mut Walker,
    ch: u32,
    actor: u64,
    archetype: (u64, &str, u32),
    tape: Option<(&[u8], usize)>,
) -> (BunchHeader, Vec<u8>, usize) {
    use ro_net_ue::NetGuid;
    use ro_net_ue::replication::{
        ContentObject, NewActor, SpawnInfo, write_content_block_payload, write_new_actor,
    };
    let (guid, name, checksum) = archetype;
    w.names.insert(guid, name.to_owned());
    w.checksums.insert(guid, checksum);
    w.outers.insert(guid, 3);
    w.names
        .insert(3, "/Game/MMO/Blueprints/DropBox/DropBox".to_owned());
    let spawn = SpawnInfo::from_transform(
        NetGuid(guid),
        NetGuid(5),
        [100.0, 200.0, 300.0],
        [0.0, 90.0, 0.0],
        [1.0, 1.0, 1.0],
        [0.0, 0.0, 0.0],
    );
    let mut data = BitWriter::new();
    write_new_actor(
        &NewActor {
            actor: NetGuid(actor),
            spawn: Some(spawn),
        },
        &mut AnyRefs,
        &mut data,
    )
    .unwrap();
    if let Some((bytes, bits)) = tape {
        let mut payload = BitWriter::new();
        let mut r = BitReader::new(bytes, bits);
        for _ in 0..bits {
            payload.write_bit(r.read_bit().unwrap());
        }
        write_content_block_payload(
            &ContentObject::Actor,
            true,
            &payload,
            &mut AnyRefs,
            &mut data,
        )
        .unwrap();
    }
    let mut h = reliable(ch, 1, None);
    h.open_or_close = true;
    h.open = true;
    let n = data.num_bits();
    (h, data.finish(false), n)
}

#[test]
fn a_loot_box_open_and_close_are_listed_with_its_life_and_its_open_is_kept() {
    use ro_protocol::enums::ENetRole;
    use ro_protocol::rep::{FieldMask, Replicated};
    use ro_protocol::udp::DropBoxCRep;
    let mut v = DropBoxCRep::default();
    v.remote_role.set(ENetRole::RoleSimulatedProxy);
    v.role.set(ENetRole::RoleAuthority);
    v.owner_party.set(-1);
    let mask =
        FieldMask::of_names(DropBoxCRep::CLASS, &["RemoteRole", "Role", "OwnerParty"]).unwrap();
    let mut tape = BitWriter::new();
    v.write_props(&mut tape, &mask, &mut AnyRefs).unwrap();
    let bits = tape.num_bits();
    let tape = tape.finish(false);

    let mut w = Walker {
        open_classes: &["DropBox_C"],
        ..Walker::default()
    };
    let archetype = (8, "Default__DropBox_C", 0xd9ac_b8d3);
    let (h, data, n) = dynamic_open(&mut w, 9, 40, archetype, Some((&tape, bits)));
    w.bunch(100, 1_000_000_000, &h, &data, n);
    // Closed 30.5 s later: the line says when, why and how long after the open.
    w.bunch(
        101,
        31_500_000_000,
        &reliable(9, 2, Some(EChannelCloseReason::Destroyed)),
        &[],
        0,
    );
    let lines: Vec<&str> = w.lines.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(
        lines,
        [
            "frame 100: DropBox_C NetGUID 40 opened on channel 9",
            "frame 101: DropBox_C NetGUID 40 closed on channel 9, reason Some(Destroyed), 30.500 s after its open in frame 100",
        ]
    );
    let stats = &w.archetypes["DropBox_C"];
    assert!(
        stats
            .line("DropBox_C")
            .starts_with("DropBox_C: opens 1, class in the catalog, closes {\"Some(Destroyed)\": 1}, archetype checksums [0xd9acb8d3]; property blocks of the actor: 1 read field by field"),
        "{}",
        stats.line("DropBox_C")
    );
    // The open is kept whole: archetype, package, spawn parts, tape.
    assert_eq!(w.opens.len(), 1);
    let open = &w.opens[0];
    assert_eq!(
        (open.frame, open.class.name, open.checksum),
        (100, "DropBox_C", Some(0xd9ac_b8d3))
    );
    assert_eq!(
        open.package.as_deref(),
        Some("/Game/MMO/Blueprints/DropBox/DropBox")
    );
    assert_eq!(open.spawn, [true, true, false, false]);
    assert_eq!(
        (open.tape.as_slice(), open.tape_bits),
        (tape.as_slice(), bits)
    );

    // A walker that keeps no opens keeps none; an open without a tape is a problem, not a record.
    let mut other = Walker::default();
    let (h, data, n) = dynamic_open(&mut other, 9, 40, archetype, Some((&tape, bits)));
    other.bunch(100, 0, &h, &data, n);
    assert!(other.opens.is_empty());
    let mut bare = Walker {
        open_classes: &["DropBox_C"],
        ..Walker::default()
    };
    let (h, data, n) = dynamic_open(&mut bare, 9, 40, archetype, None);
    bare.bunch(100, 0, &h, &data, n);
    assert!(bare.opens.is_empty());
    assert_eq!(
        bare.problems
            .get("open of a kept class without a property tape"),
        Some(&1)
    );
}

#[test]
fn an_rpc_on_a_spawned_npc_is_named_by_the_net_cache_it_shares() {
    // BP_NPC_Base_C has no RPC records of its own; its field indices are NPC_C's.
    let death = ro_protocol::rpcs::RPCS
        .iter()
        .find(|r| r.class == "NPC_C" && r.name == "DeathNotify")
        .and_then(|r| r.index)
        .map(u32::from)
        .unwrap();
    assert_eq!(rpc_name("BP_NPC_Base_C", death), "DeathNotify");
    assert_eq!(rpc_name("NPC_C", death), "DeathNotify");
    assert_eq!(rpc_name("DropBox_C", death), "?");
}

#[test]
fn a_client_names_a_sub_object_by_its_path_or_by_a_known_net_guid() {
    use ro_protocol::FString;
    use ro_protocol::ue::{ObjectExport, ObjectPath};
    let mut w = Walker::default();
    let by_path = ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH,
            path: Some(ObjectPath {
                outer: ObjectRef::new(5),
                name: FString::new("CharacterHelperComponent"),
                network_checksum: None,
            }),
        })),
    };
    let name = |w: &Walker, object: &ObjectRef| w.client_object_class(object).map(|c| c.name);
    assert_eq!(name(&w, &by_path), Some("CharacterHelperComponent_C"));
    assert_eq!(name(&w, &ObjectRef::new(77)), None);
    w.names.insert(77, "CharacterHelperComponent".to_owned());
    assert_eq!(
        name(&w, &ObjectRef::new(77)),
        Some("CharacterHelperComponent_C")
    );
}
