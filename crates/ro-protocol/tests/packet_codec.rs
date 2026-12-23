//! The generated packet-layer codecs (`ro_protocol::packet`, catalog/udp/packet.toml): round trips,
//! sizes against the engine constants, and malformed input. Golden comparisons with captured
//! packets follow in Tasks 17 and 25.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

use proptest::prelude::*;
use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::{EChannelCloseReason, EHandshakePacketType};
use ro_protocol::packet::{
    BASE_PACKET_SIZE_BITS, BunchHeader, CLIENT_ID_BITS, ENAME_ACTOR, ENAME_CONTROL,
    HANDSHAKE_CURRENT_VERSION, HANDSHAKE_MIN_VERSION, HANDSHAKE_PACKET_SIZE_BITS, HandshakePacket,
    MAX_CHSEQUENCE, NETWORK_FEATURES, NETWORK_VERSION, NOTIFY_HISTORY_WORDS, PacketHeader,
    RANDOM_DATA_BASE_BYTES, RANDOM_DATA_VARIANCE_BYTES, RESTART_RESPONSE_SIZE_BITS, SEQUENCE_BITS,
    SESSION_ID_BITS, StatelessHeader,
};
use ro_protocol::ue::Name;
use ro_protocol::{DecodeError, Dir, EncodeError};

fn bits(n: u32) -> usize {
    usize::try_from(n).unwrap()
}

/// The bytes of a writer and its exact bit count.
fn finish(w: BitWriter) -> (Vec<u8>, usize) {
    let n = w.num_bits();
    (w.finish(false), n)
}

fn handshake(packet_type: EHandshakePacketType) -> HandshakePacket {
    let body = !matches!(
        packet_type,
        EHandshakePacketType::RestartHandshake | EHandshakePacketType::VersionUpgrade
    );
    HandshakePacket {
        restart_handshake: packet_type == EHandshakePacketType::RestartHandshake,
        min_version: HANDSHAKE_MIN_VERSION,
        cur_version: HANDSHAKE_CURRENT_VERSION,
        packet_type,
        sent_count: 7,
        network_version: Some(NETWORK_VERSION),
        network_features: Some(NETWORK_FEATURES),
        secret_id: body.then_some(1),
        timestamp: body.then_some(12.5),
        cookie: body.then_some([0xa5; 20]),
        orig_cookie: (packet_type == EHandshakePacketType::RestartResponse).then_some([0x5a; 20]),
        random_padding: vec![0x11; bits(RANDOM_DATA_BASE_BYTES)],
    }
}

/// A datagram as the engine sends it: stateless header, handshake, termination bit.
fn handshake_datagram(packet: &HandshakePacket) -> Vec<u8> {
    let mut w = BitWriter::new();
    StatelessHeader {
        session_id: 0,
        client_id: 4,
        is_handshake: true,
    }
    .encode(&mut w)
    .unwrap();
    packet.encode(&mut w).unwrap();
    w.finish(true)
}

#[test]
fn handshake_challenge_has_the_catalog_bit_size() {
    let mut packet = handshake(EHandshakePacketType::Challenge);
    packet.random_padding.clear();
    let mut w = BitWriter::new();
    StatelessHeader {
        session_id: 0,
        client_id: 4,
        is_handshake: true,
    }
    .encode(&mut w)
    .unwrap();
    let prefix = w.num_bits();
    assert_eq!(prefix, bits(SESSION_ID_BITS + CLIENT_ID_BITS + 1));
    // Without padding the record is below its minimum, so it is measured field by field.
    let mut body = BitWriter::new();
    let encoded = packet.encode(&mut body);
    assert_eq!(
        encoded,
        Err(EncodeError::OutOfRange {
            field: "HandshakePacket.random_padding"
        })
    );
    assert_eq!(body.num_bits(), 0, "nothing is written on error");

    packet.random_padding = vec![0; bits(RANDOM_DATA_BASE_BYTES)];
    packet.encode(&mut w).unwrap();
    // HANDSHAKE_PACKET_SIZE_BITS counts from bHandshakePacket (the last bit of the stateless
    // header, BASE_PACKET_SIZE_BITS = 82 included) to the cookie.
    assert_eq!(HANDSHAKE_PACKET_SIZE_BITS, 307);
    assert_eq!(BASE_PACKET_SIZE_BITS, 82);
    assert_eq!(
        w.num_bits(),
        bits(SESSION_ID_BITS + CLIENT_ID_BITS + HANDSHAKE_PACKET_SIZE_BITS)
            + bits(RANDOM_DATA_BASE_BYTES) * 8
    );

    // Types without a body have the base size, RestartResponse the restart response size.
    for (packet_type, size) in [
        (
            EHandshakePacketType::RestartHandshake,
            BASE_PACKET_SIZE_BITS,
        ),
        (EHandshakePacketType::VersionUpgrade, BASE_PACKET_SIZE_BITS),
        (
            EHandshakePacketType::RestartResponse,
            RESTART_RESPONSE_SIZE_BITS,
        ),
        (
            EHandshakePacketType::InitialPacket,
            HANDSHAKE_PACKET_SIZE_BITS,
        ),
        (EHandshakePacketType::Response, HANDSHAKE_PACKET_SIZE_BITS),
        (EHandshakePacketType::Ack, HANDSHAKE_PACKET_SIZE_BITS),
    ] {
        let packet = handshake(packet_type);
        let mut w = BitWriter::new();
        packet.encode(&mut w).unwrap();
        assert_eq!(
            w.num_bits() + 1,
            bits(size) + bits(RANDOM_DATA_BASE_BYTES) * 8,
            "{packet_type:?}"
        );
    }
}

#[test]
fn handshake_packets_roundtrip_through_a_terminated_datagram() {
    for packet_type in [
        EHandshakePacketType::InitialPacket,
        EHandshakePacketType::Challenge,
        EHandshakePacketType::Response,
        EHandshakePacketType::Ack,
        EHandshakePacketType::RestartHandshake,
        EHandshakePacketType::RestartResponse,
        EHandshakePacketType::VersionUpgrade,
    ] {
        for padding in RANDOM_DATA_BASE_BYTES - RANDOM_DATA_VARIANCE_BYTES..=RANDOM_DATA_BASE_BYTES
        {
            let mut packet = handshake(packet_type);
            packet.random_padding = (0..padding).map(|i| u8::try_from(i).unwrap()).collect();
            let datagram = handshake_datagram(&packet);
            let mut r = BitReader::from_terminated(&datagram).unwrap();
            let header = StatelessHeader::decode(&mut r).unwrap();
            assert!(header.is_handshake);
            assert_eq!((header.session_id, header.client_id), (0, 4));
            assert_eq!(
                HandshakePacket::decode(&mut r).unwrap(),
                packet,
                "{packet_type:?}"
            );
            assert_eq!(r.remaining(), 0);
        }
    }
}

#[test]
fn handshake_padding_outside_the_engine_range_is_rejected() {
    for padding in [
        RANDOM_DATA_BASE_BYTES - RANDOM_DATA_VARIANCE_BYTES - 1,
        RANDOM_DATA_BASE_BYTES + 1,
    ] {
        let mut packet = handshake(EHandshakePacketType::Response);
        packet.random_padding = vec![1; bits(padding)];
        assert_eq!(
            packet.encode(&mut BitWriter::new()),
            Err(EncodeError::OutOfRange {
                field: "HandshakePacket.random_padding"
            })
        );
        // The same bits on the wire: the decoder refuses them too.
        let mut w = BitWriter::new();
        packet.random_padding = vec![1; bits(RANDOM_DATA_BASE_BYTES)];
        packet.encode(&mut w).unwrap();
        let (bytes, n) = finish(w);
        let n = n - bits(RANDOM_DATA_BASE_BYTES) * 8 + bits(padding) * 8;
        let mut extended = bytes.clone();
        extended.resize(n.div_ceil(8), 1);
        let mut r = BitReader::new(&extended, n);
        assert_eq!(
            HandshakePacket::decode(&mut r),
            Err(DecodeError::InvalidLength {
                field: "HandshakePacket.random_padding"
            })
        );
    }
    // Padding that is not whole bytes is never written by the engine.
    let packet = handshake(EHandshakePacketType::Response);
    let mut w = BitWriter::new();
    packet.encode(&mut w).unwrap();
    w.write_bit(true);
    let (bytes, n) = finish(w);
    let mut r = BitReader::new(&bytes, n);
    assert_eq!(
        HandshakePacket::decode(&mut r),
        Err(DecodeError::NonCanonical {
            field: "HandshakePacket.random_padding"
        })
    );
}

#[test]
fn unknown_handshake_packet_type_is_an_enum_error() {
    let mut w = BitWriter::new();
    w.write_bit(false); // restart_handshake
    w.write_bits(u64::from(HANDSHAKE_MIN_VERSION), 8);
    w.write_bits(u64::from(HANDSHAKE_CURRENT_VERSION), 8);
    w.write_bits(7, 8); // one past VersionUpgrade
    w.write_bits(0, 8);
    w.write_u32_le(NETWORK_VERSION);
    w.write_u16_le(NETWORK_FEATURES);
    w.write_bytes(&[0; 16]);
    let (bytes, n) = finish(w);
    let mut r = BitReader::new(&bytes, n);
    assert_eq!(
        HandshakePacket::decode(&mut r),
        Err(DecodeError::InvalidEnum {
            field: "HandshakePacket.packet_type",
            value: 7
        })
    );
}

#[test]
fn handshake_body_must_match_the_packet_type() {
    let mut packet = handshake(EHandshakePacketType::RestartHandshake);
    packet.cookie = Some([0; 20]);
    assert_eq!(
        packet.encode(&mut BitWriter::new()),
        Err(EncodeError::UnexpectedConditional {
            field: "HandshakePacket.cookie"
        })
    );
    let mut packet = handshake(EHandshakePacketType::Challenge);
    packet.timestamp = None;
    assert_eq!(
        packet.encode(&mut BitWriter::new()),
        Err(EncodeError::MissingConditional {
            field: "HandshakePacket.timestamp"
        })
    );
}

fn packet_header(seq: u16, acked: u16, words: usize) -> PacketHeader {
    PacketHeader {
        history_word_count_code: u8::try_from(words - 1).unwrap(),
        acked_seq: acked,
        seq,
        history: (0..words)
            .map(|i| 0x8000_0001 ^ u32::try_from(i).unwrap())
            .collect(),
        acked_history_seq: acked,
        has_packet_info: true,
        jitter_clock_ms: Some(587),
        has_server_frame_time: false,
        server_frame_time_ms: None,
    }
}

fn roundtrip_header(header: &PacketHeader, dir: Dir) -> PacketHeader {
    let mut w = BitWriter::new();
    header.encode(dir, &mut w).unwrap();
    let (bytes, n) = finish(w);
    let mut r = BitReader::new(&bytes, n);
    let decoded = PacketHeader::decode(dir, &mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    decoded
}

proptest! {
    #[test]
    fn packet_header_roundtrips_for_all_history_sizes(
        seq in 0u16..(1 << SEQUENCE_BITS),
        acked in 0u16..(1 << SEQUENCE_BITS),
        words in 1usize..=bits(NOTIFY_HISTORY_WORDS),
        history_seed in any::<u32>(),
        info in any::<bool>(),
        jitter in 0u32..1024,
        frame_time in proptest::option::of(any::<u8>()),
    ) {
        let mut header = packet_header(seq, acked, words);
        header.history = (0..words).map(|i| history_seed.rotate_left(u32::try_from(i).unwrap())).collect();
        header.has_packet_info = info;
        header.jitter_clock_ms = info.then_some(jitter);
        header.has_server_frame_time = info && frame_time.is_some();
        header.server_frame_time_ms = frame_time.filter(|_| info);
        prop_assert_eq!(roundtrip_header(&header, Dir::S2C), header.clone());
        // The client never writes the frame time byte.
        header.server_frame_time_ms = None;
        prop_assert_eq!(roundtrip_header(&header, Dir::C2S), header);
    }
}

#[test]
fn packet_header_layout_matches_the_packed_notify_word() {
    // FPackedHeader::Pack: Seq << 18 | AckedSeq << 4 | HistoryWordCount, one u32 LE.
    let header = packet_header(13201, 11662, 1);
    let mut w = BitWriter::new();
    header.encode(Dir::S2C, &mut w).unwrap();
    let (bytes, n) = finish(w);
    let packed = (13201u32 << 18) | (11662 << 4);
    assert_eq!(bytes[..4], packed.to_le_bytes());
    // 32 packed + 32 history + 16 acked history + 1 + 10 jitter + 1 frame time flag.
    assert_eq!(n, 92);
}

#[test]
fn history_reset_code_carries_the_full_history() {
    let mut header = packet_header(5, 4, bits(NOTIFY_HISTORY_WORDS));
    header.history_word_count_code = 15;
    assert_eq!(roundtrip_header(&header, Dir::C2S), header);
    header.history.pop();
    assert!(matches!(
        header.encode(Dir::C2S, &mut BitWriter::new()),
        Err(EncodeError::WrongCount { .. })
    ));
}

#[test]
fn history_codes_the_engine_never_writes_are_rejected() {
    for code in 8u8..15 {
        let mut header = packet_header(5, 4, 1);
        header.history_word_count_code = code;
        assert_eq!(
            header.encode(Dir::C2S, &mut BitWriter::new()),
            Err(EncodeError::OutOfRange {
                field: "PacketHeader.history_word_count_code"
            })
        );
        let mut w = BitWriter::new();
        w.write_bits(u64::from(code), 4);
        w.write_bits(0, 28);
        w.write_bytes(&[0; 64]);
        let (bytes, n) = finish(w);
        let mut r = BitReader::new(&bytes, n);
        assert_eq!(
            PacketHeader::decode(Dir::C2S, &mut r),
            Err(DecodeError::NonCanonical {
                field: "PacketHeader.history"
            })
        );
    }
}

#[test]
fn server_frame_time_exists_only_in_server_packets() {
    let mut header = packet_header(1, 2, 1);
    header.has_server_frame_time = true;
    header.server_frame_time_ms = Some(16);
    assert_eq!(roundtrip_header(&header, Dir::S2C), header);
    assert_eq!(
        header.encode(Dir::C2S, &mut BitWriter::new()),
        Err(EncodeError::UnexpectedConditional {
            field: "PacketHeader.server_frame_time_ms"
        })
    );
    header.server_frame_time_ms = None;
    assert_eq!(roundtrip_header(&header, Dir::C2S), header);
}

fn control_bunch(ch_sequence: u32, data_bits: u32) -> BunchHeader {
    BunchHeader {
        open_or_close: false,
        open: false,
        close: false,
        close_reason: None,
        is_replication_paused: false,
        reliable: true,
        ch_index: 0,
        has_package_map_exports: false,
        has_must_be_mapped_guids: false,
        partial: false,
        ch_sequence: Some(ch_sequence),
        partial_initial: false,
        partial_custom_exports_final: false,
        partial_final: false,
        ch_name: Some(Name::Hardcoded(ENAME_CONTROL)),
        bunch_data_bits: data_bits,
    }
}

fn roundtrip_bunch(bunch: &BunchHeader) -> BunchHeader {
    let mut w = BitWriter::new();
    bunch.encode(&mut w).unwrap();
    let (bytes, n) = finish(w);
    let mut r = BitReader::new(&bytes, n);
    let decoded = BunchHeader::decode(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    decoded
}

#[test]
fn reliable_control_bunch_header_is_54_bits() {
    // Prototype udp-nmt-bunch-format.md section 2: the reliable control channel bunch header.
    let bunch = control_bunch(397, 8);
    let mut w = BitWriter::new();
    bunch.encode(&mut w).unwrap();
    assert_eq!(w.num_bits(), 54);
    assert_eq!(roundtrip_bunch(&bunch), bunch);
}

#[test]
fn bunch_header_open_with_channel_name_roundtrips() {
    let open = BunchHeader {
        open_or_close: true,
        open: true,
        close: false,
        close_reason: None,
        is_replication_paused: false,
        reliable: true,
        ch_index: 43,
        has_package_map_exports: true,
        has_must_be_mapped_guids: false,
        partial: true,
        ch_sequence: Some(MAX_CHSEQUENCE - 1),
        partial_initial: true,
        partial_custom_exports_final: false,
        partial_final: false,
        ch_name: Some(Name::Hardcoded(ENAME_ACTOR)),
        bunch_data_bits: 1489,
    };
    assert_eq!(roundtrip_bunch(&open), open);

    // An unreliable open still names its channel; a text name round-trips as well.
    let mut unreliable = open.clone();
    unreliable.reliable = false;
    unreliable.ch_sequence = None;
    unreliable.ch_name = Some(Name::Text {
        name: ro_protocol::FString::new("Voice"),
        number: 0,
    });
    assert_eq!(roundtrip_bunch(&unreliable), unreliable);

    // Close with every close reason, unreliable, no name.
    for reason in [
        EChannelCloseReason::Destroyed,
        EChannelCloseReason::Dormancy,
        EChannelCloseReason::LevelUnloaded,
        EChannelCloseReason::Relevancy,
        EChannelCloseReason::TearOff,
        EChannelCloseReason::Migrated,
    ] {
        let close = BunchHeader {
            open: false,
            close: true,
            close_reason: Some(reason),
            reliable: false,
            ch_sequence: None,
            ch_name: None,
            partial: false,
            partial_initial: false,
            bunch_data_bits: 0,
            ..open.clone()
        };
        assert_eq!(roundtrip_bunch(&close), close);
    }
}

#[test]
fn bunch_header_values_outside_their_bounds_cannot_be_written() {
    let bunch = control_bunch(MAX_CHSEQUENCE, 8);
    assert_eq!(
        bunch.encode(&mut BitWriter::new()),
        Err(EncodeError::OutOfRange {
            field: "BunchHeader.ch_sequence"
        })
    );
    let mut bunch = control_bunch(1, 8);
    bunch.partial_final = true;
    assert_eq!(
        bunch.encode(&mut BitWriter::new()),
        Err(EncodeError::UnexpectedConditional {
            field: "BunchHeader.partial_final"
        })
    );
    let mut bunch = control_bunch(1, 8);
    bunch.ch_name = None;
    assert_eq!(
        bunch.encode(&mut BitWriter::new()),
        Err(EncodeError::MissingConditional {
            field: "BunchHeader.ch_name"
        })
    );
}

#[test]
fn close_reasons_outside_the_enum_are_rejected() {
    // open_or_close, open = 0, close = 1, then SerializeInt(6, 15): 0b011 then bit 3 = 0.
    let mut w = BitWriter::new();
    w.write_bit(true);
    w.write_bit(false);
    w.write_bit(true);
    w.write_int_wrapped(6, 15);
    w.write_bytes(&[0; 8]);
    let (bytes, n) = finish(w);
    let mut r = BitReader::new(&bytes, n);
    assert_eq!(
        BunchHeader::decode(&mut r),
        Err(DecodeError::InvalidEnum {
            field: "BunchHeader.close_reason",
            value: 6
        })
    );
}

#[test]
fn truncated_headers_are_errors_not_panics() {
    let mut cases: Vec<(&str, Vec<u8>, usize)> = Vec::new();
    let mut w = BitWriter::new();
    StatelessHeader {
        session_id: 3,
        client_id: 7,
        is_handshake: false,
    }
    .encode(&mut w)
    .unwrap();
    let (b, n) = finish(w);
    cases.push(("stateless", b, n));
    for packet_type in [
        EHandshakePacketType::Challenge,
        EHandshakePacketType::RestartResponse,
        EHandshakePacketType::VersionUpgrade,
    ] {
        // The shortest padding: every shorter prefix leaves too little or no whole bytes.
        let mut packet = handshake(packet_type);
        packet.random_padding =
            vec![0x33; bits(RANDOM_DATA_BASE_BYTES - RANDOM_DATA_VARIANCE_BYTES)];
        let mut w = BitWriter::new();
        packet.encode(&mut w).unwrap();
        let (b, n) = finish(w);
        cases.push(("handshake", b, n));
    }
    let mut header = packet_header(1, 2, 3);
    header.has_server_frame_time = true;
    header.server_frame_time_ms = Some(9);
    let mut w = BitWriter::new();
    header.encode(Dir::S2C, &mut w).unwrap();
    let (b, n) = finish(w);
    cases.push(("packet", b, n));
    let mut w = BitWriter::new();
    let mut open = control_bunch(5, 100);
    open.open_or_close = true;
    open.open = true;
    open.partial = true;
    open.partial_final = true;
    open.ch_index = 300;
    open.ch_name = Some(Name::Text {
        name: ro_protocol::FString::new("Control"),
        number: 1,
    });
    open.encode(&mut w).unwrap();
    let (b, n) = finish(w);
    cases.push(("bunch", b, n));

    let mut checked = 0;
    for (kind, bytes, full) in &cases {
        for len in 0..*full {
            let mut r = BitReader::new(bytes, len);
            let failed = match *kind {
                "stateless" => StatelessHeader::decode(&mut r).is_err(),
                "handshake" => HandshakePacket::decode(&mut r).is_err(),
                "packet" => PacketHeader::decode(Dir::S2C, &mut r).is_err(),
                _ => BunchHeader::decode(&mut r).is_err(),
            };
            assert!(failed, "{kind}: a prefix of {len} of {full} bits decoded");
            checked += 1;
        }
    }
    // Vacuum guard: every record was cut at every length.
    assert!(checked > 600, "only {checked} prefixes checked");
}

/// Decodes the first `n` bits of `bytes` with `decode`; a record that decodes must re-encode to
/// exactly the bits it consumed. Errors are fine, panics are not.
fn decode_any<T>(
    bytes: &[u8],
    n: usize,
    decode: impl Fn(&mut BitReader<'_>) -> Result<T, DecodeError>,
    encode: impl Fn(&T, &mut BitWriter) -> Result<(), EncodeError>,
) -> bool {
    let mut r = BitReader::new(bytes, n);
    let Ok(value) = decode(&mut r) else {
        return false;
    };
    let consumed = r.position();
    let mut again = BitWriter::new();
    encode(&value, &mut again).expect("a decoded record encodes");
    let mut original = BitWriter::new();
    original.write_raw_bits(bytes, consumed).unwrap();
    assert_eq!(again.num_bits(), consumed);
    assert_eq!(again.finish(false), original.finish(false));
    true
}

proptest! {
    #[test]
    fn arbitrary_bits_decode_without_panic_and_reencode_exactly(
        bytes in proptest::collection::vec(any::<u8>(), 0..96),
        cut in 0usize..8,
    ) {
        let n = (bytes.len() * 8).saturating_sub(cut);
        decode_any(&bytes, n, StatelessHeader::decode, |v, w| v.encode(w));
        decode_any(&bytes, n, HandshakePacket::decode, |v, w| v.encode(w));
        for dir in [Dir::S2C, Dir::C2S] {
            decode_any(&bytes, n, |r| PacketHeader::decode(dir, r), |v, w| v.encode(dir, w));
        }
        decode_any(&bytes, n, BunchHeader::decode, |v, w| v.encode(w));
    }
}

#[test]
fn arbitrary_input_vacuum_guard() {
    // The property above must reach the success path of every record, or it proves nothing about
    // the re-encoding: these inputs are taken from the encoders of this file.
    let mut w = BitWriter::new();
    control_bunch(3, 8).encode(&mut w).unwrap();
    let (bytes, n) = finish(w);
    assert!(decode_any(&bytes, n, BunchHeader::decode, |v, w| v.encode(w)));
    let mut w = BitWriter::new();
    packet_header(1, 2, 2).encode(Dir::S2C, &mut w).unwrap();
    let (bytes, n) = finish(w);
    assert!(decode_any(
        &bytes,
        n,
        |r| PacketHeader::decode(Dir::S2C, r),
        |v, w| v.encode(Dir::S2C, w)
    ));
    let datagram = handshake_datagram(&handshake(EHandshakePacketType::Ack));
    let r = BitReader::from_terminated(&datagram).unwrap();
    let n = r.remaining();
    assert!(decode_any(&datagram, n, StatelessHeader::decode, |v, w| v.encode(w)));
    let mut w = BitWriter::new();
    handshake(EHandshakePacketType::Ack).encode(&mut w).unwrap();
    let (bytes, n) = finish(w);
    assert!(decode_any(&bytes, n, HandshakePacket::decode, |v, w| v.encode(w)));
}
