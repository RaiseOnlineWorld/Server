//! Bunches against the captured zone sessions (`tests/golden/2026-12-04/udp-bunches.jsonl`,
//! `udp-packets.jsonl`; R-TEST-3, R-TEST-4):
//!
//! - every captured bunch reads with [`WireBunch::read`], matches the fixture's decoded header and
//!   is written back bit for bit;
//! - the first reliable control bunch of each side of each session carries the side's initial
//!   packet sequence modulo 1024 plus one; our connection accepts the client's and writes its own
//!   with that number;
//! - every complete captured partial bunch has the piece layout our connection produces for the
//!   same export section and data sizes (only sizes are taken from the capture, no payload).
//!
//! No tolerance: a difference is fixed in the code, never in the fixture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::time::{Duration, Instant};

use common::Client;
use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::{Bits, BunchPayload, InitialSequences, UeConnection, WireBunch};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::nmt::{Netspeed, NmtMessage};
use ro_protocol::ue::Name;
use serde_json::Value;

const BUILD: &str = "2026-12-04";
/// Complete partial bunches in the fixture (106 groups: an export bunch and the data, once with
/// three data pieces); the vacuum bound of the layout test.
const MIN_PARTIAL_GROUPS: usize = 106;

fn int(v: &Value, k: &str) -> u64 {
    v.get(k)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{k}"))
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| panic!("{k}"))
}

fn text(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{k}"))
        .to_owned()
}

#[test]
fn captured_bunch_headers_roundtrip() {
    let fx = load_fixture(BUILD, "udp-bunches");
    let mut compared = 0;
    for rec in &fx.records {
        let at = text(rec, "source_ref");
        let bits = usize::try_from(int(rec, "bits")).unwrap();
        let bytes = hex::decode(text(rec, "hex")).unwrap();
        let mut r = BitReader::new(&bytes, bits);
        let bunch = WireBunch::read(&mut r).unwrap_or_else(|e| panic!("{at}: {e}"));
        assert_eq!(r.remaining(), 0, "{at}: bits after the bunch");
        // The fixture's header fields were decoded by `ro-pcap` with the same `BunchHeader::decode`,
        // so the field comparisons below only check the reader against itself; the independent
        // evidence is the bit-exact write-back and the payload size (review M-5).
        let h = bunch.header();
        assert_eq!(u64::from(h.ch_index), int(rec, "channel"), "{at}");
        assert_eq!(h.open, flag(rec, "open"), "{at}");
        assert_eq!(h.close, flag(rec, "close"), "{at}");
        assert_eq!(
            h.close_reason.map(|r| u64::from(u8::from(r))),
            rec.get("close_reason").and_then(Value::as_u64),
            "{at}"
        );
        assert_eq!(h.reliable, flag(rec, "reliable"), "{at}");
        assert_eq!(
            h.ch_sequence.map(u64::from),
            rec.get("ch_seq").and_then(Value::as_u64),
            "{at}"
        );
        assert_eq!(h.partial, flag(rec, "partial"), "{at}");
        assert_eq!(h.partial_initial, flag(rec, "partial_initial"), "{at}");
        assert_eq!(
            h.partial_custom_exports_final,
            flag(rec, "partial_custom_exports_final"),
            "{at}"
        );
        assert_eq!(h.partial_final, flag(rec, "partial_final"), "{at}");
        assert_eq!(
            h.has_package_map_exports,
            flag(rec, "has_package_map_exports"),
            "{at}"
        );
        assert_eq!(
            h.has_must_be_mapped_guids,
            flag(rec, "has_must_be_mapped_guids"),
            "{at}"
        );
        assert_eq!(
            h.is_replication_paused,
            flag(rec, "is_replication_paused"),
            "{at}"
        );
        assert_eq!(bunch.data().len() as u64, int(rec, "data_bits"), "{at}");
        let expected_name = match text(rec, "channel_name").as_str() {
            "Control" => common::control_name(),
            "Actor" => common::actor_name(),
            other => panic!("{at}: channel name {other}"),
        };
        if h.open || h.reliable {
            assert_eq!(h.ch_name.as_ref(), Some(&expected_name), "{at}");
        }
        let mut w = BitWriter::new();
        bunch.write(&mut w).unwrap();
        assert_eq!(w.num_bits(), bits, "{at}: size");
        assert_eq!(
            Bits::from_writer(w).as_bytes(),
            bytes.as_slice(),
            "{at}: bits"
        );
        compared += 1;
    }
    assert_non_vacuous(compared, &fx);
}

/// Session and direction → the first data packet's sequence and client id.
fn first_packets() -> HashMap<(u64, String), (u16, u8)> {
    let fx = load_fixture(BUILD, "udp-packets");
    let mut first = HashMap::new();
    for rec in &fx.records {
        if text(rec, "kind") != "data" {
            continue;
        }
        let h = &rec["header"];
        first
            .entry((int(rec, "session"), text(rec, "dir")))
            .or_insert((
                u16::try_from(int(h, "seq")).unwrap(),
                u8::try_from(int(h, "client_id")).unwrap(),
            ));
    }
    first
}

#[test]
fn first_reliable_sequences_follow_the_initial_packet_sequences() {
    let first = first_packets();
    let fx = load_fixture(BUILD, "udp-bunches");
    let mut first_bunch: HashMap<(u64, String), u32> = HashMap::new();
    for rec in &fx.records {
        if int(rec, "channel") == 0 && flag(rec, "reliable") {
            first_bunch
                .entry((int(rec, "session"), text(rec, "dir")))
                .or_insert(u32::try_from(int(rec, "ch_seq")).unwrap());
        }
    }
    let mut sessions = 0;
    let t = Instant::now();
    for session in 0..u64::MAX {
        let Some(&(client_first, client_id)) = first.get(&(session, "c2s".to_owned())) else {
            break;
        };
        let (server_first, _) = first[&(session, "s2c".to_owned())];
        let c2s = first_bunch[&(session, "c2s".to_owned())];
        let s2c = first_bunch[&(session, "s2c".to_owned())];
        assert_eq!(
            c2s,
            u32::from(client_first) % 1024 + 1,
            "session {session} c2s"
        );
        assert_eq!(
            s2c,
            u32::from(server_first) % 1024 + 1,
            "session {session} s2c"
        );

        // Our connection accepts the client's first control bunch and numbers its own the same.
        let seqs = InitialSequences {
            server: server_first,
            client: client_first,
        };
        let mut server = UeConnection::new(client_id, seqs, t);
        let mut client = Client::new(client_id, server_first, client_first);
        let msg = NmtMessage::Netspeed(Netspeed { rate: 1 });
        let open = client.control(std::slice::from_ref(&msg), true);
        assert_eq!(open.header().ch_sequence, Some(c2s));
        let got = server.on_datagram(&client.packet(&[open]), t).unwrap();
        assert_eq!(got, vec![ro_net_ue::Incoming::Control(msg.clone())]);
        server.send_control(&msg).unwrap();
        let datagrams = server.poll_transmit(t + Duration::from_millis(1));
        assert_eq!(datagrams.len(), 1);
        client.receive(&datagrams[0]);
        assert_eq!(
            client.delivered.len(),
            1,
            "session {session}: the client took it"
        );
        let ro_net_ue::Datagram::Connection { mut bunches, .. } =
            ro_net_ue::read_datagram(&datagrams[0], ro_protocol::Dir::S2C).unwrap()
        else {
            panic!("handshake");
        };
        let ours = WireBunch::read(&mut bunches).unwrap();
        assert_eq!(ours.header().ch_sequence, Some(s2c), "session {session}");
        assert_eq!(ours.header().ch_name, Some(Name::Hardcoded(255)));
        sessions += 1;
    }
    let bound = Fixture {
        records: Vec::new(),
        min_samples: 8,
    };
    assert_non_vacuous(sessions, &bound);
}

/// One piece: open, exports, must-be-mapped GUIDs, partial initial, partial final, payload bits.
type Layout = (bool, bool, bool, bool, bool, usize);

#[test]
fn captured_partial_bunches_have_our_split_layout() {
    let fx = load_fixture(BUILD, "udp-bunches");
    // Complete groups: a partial initial bunch, then consecutive reliable sequences to the final.
    let mut open_groups: HashMap<(u64, String, u64), Vec<&Value>> = HashMap::new();
    let mut groups = Vec::new();
    for rec in &fx.records {
        if !flag(rec, "partial") {
            continue;
        }
        let key = (int(rec, "session"), text(rec, "dir"), int(rec, "channel"));
        if flag(rec, "partial_initial") {
            open_groups.insert(key.clone(), vec![rec]);
        } else if let Some(group) = open_groups.get_mut(&key)
            && group
                .last()
                .is_some_and(|last| int(last, "ch_seq") + 1 == int(rec, "ch_seq"))
        {
            group.push(rec);
        } else {
            open_groups.remove(&key);
            continue;
        }
        if flag(rec, "partial_final")
            && let Some(group) = open_groups.remove(&key)
        {
            groups.push(group);
        }
    }

    let t = Instant::now();
    let mut compared = 0;
    for group in &groups {
        let at = text(group[0], "source_ref");
        let captured: Vec<Layout> = group
            .iter()
            .map(|r| {
                (
                    flag(r, "open"),
                    flag(r, "has_package_map_exports"),
                    flag(r, "has_must_be_mapped_guids"),
                    flag(r, "partial_initial"),
                    flag(r, "partial_final"),
                    usize::try_from(int(r, "data_bits")).unwrap(),
                )
            })
            .collect();
        let exports: Vec<Bits> = captured
            .iter()
            .filter(|p| p.1)
            .map(|p| Bits::from_bytes(&vec![0; p.5.div_ceil(8)], p.5))
            .collect();
        let data_bits: usize = captured.iter().filter(|p| !p.1).map(|p| p.5).sum();
        // The engine sets the flag on every data piece; take it from the capture.
        let must_be_mapped = captured.iter().any(|p| !p.1 && p.2);
        let payload = BunchPayload {
            exports,
            has_must_be_mapped_guids: must_be_mapped,
            data: Bits::from_bytes(&vec![0; data_bits.div_ceil(8)], data_bits),
        };

        let seqs = InitialSequences {
            server: 100,
            client: 200,
        };
        let mut server = UeConnection::new(0, seqs, t);
        let mut client = Client::new(0, 100, 200);
        let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })], true);
        server.on_datagram(&client.packet(&[hello]), t).unwrap();
        let ch = server.open_actor_channel().unwrap();
        if !captured[0].0 {
            // The captured group is not the channel's open: open it first.
            server
                .send_bunch(ch, &BunchPayload::default(), true)
                .unwrap();
        }
        server.send_bunch(ch, &payload, true).unwrap();
        for d in server.poll_transmit(t + Duration::from_millis(1)) {
            client.receive(&d);
        }
        let ours: Vec<Layout> = client
            .seen
            .iter()
            .filter(|s| s.channel == ch.get())
            .skip(usize::from(!captured[0].0))
            .map(|s| {
                (
                    s.open,
                    s.exports,
                    s.must_be_mapped,
                    s.partial_initial,
                    s.partial_final,
                    s.data_bits,
                )
            })
            .collect();
        assert_eq!(ours, captured, "{at}");
        compared += 1;
    }
    let bound = Fixture {
        records: Vec::new(),
        min_samples: MIN_PARTIAL_GROUPS,
    };
    assert_non_vacuous(compared, &bound);
}

/// L5 (Phase 8 Task 4): the client's bunches of the captured join, all of them, with the first
/// reliable one of each channel arriving last, so that every later one waits. That is the most a real
/// join can make the connection hold, and it is under a sixty-fourth of the limit.
#[test]
fn a_real_join_stays_under_the_receive_budget() {
    let fx = load_fixture(BUILD, "udp-bunches");
    let join: Vec<WireBunch> = fx
        .records
        .iter()
        .filter(|rec| int(rec, "session") == 0 && text(rec, "dir") == "c2s")
        .map(|rec| {
            let bytes = hex::decode(text(rec, "hex")).unwrap();
            let bits = usize::try_from(int(rec, "bits")).unwrap();
            WireBunch::read(&mut BitReader::new(&bytes, bits)).unwrap()
        })
        .collect();
    assert_eq!(join.len(), 21, "vacuum guard: the whole join of session 0");
    let first = join[0].header().ch_sequence.unwrap();
    let client_first = u16::try_from(first - 1).unwrap();
    let now = Instant::now();
    let sequences = InitialSequences {
        server: 0,
        client: client_first,
    };
    let mut server = UeConnection::new(0, sequences, now);
    let mut client = Client::new(0, 0, client_first);
    server
        .on_datagram(&client.packet(&join[..1]), now)
        .expect("the control channel opens");
    // The channels the server opened during the join.
    let highest = join.iter().map(|b| b.header().ch_index).max().unwrap();
    while server.open_actor_channel().unwrap().get() < highest {}

    let mut held_back: HashMap<u32, WireBunch> = HashMap::new();
    let mut most = 0;
    for bunch in &join[1..] {
        let h = bunch.header();
        if h.reliable
            && let Entry::Vacant(first) = held_back.entry(h.ch_index)
        {
            first.insert(bunch.clone());
            continue;
        }
        server
            .on_datagram(&client.packet(std::slice::from_ref(bunch)), now)
            .unwrap();
        most = most.max(server.receive_bytes());
    }
    // More than the 1,670 payload bytes of the longest wait, on channel 3, proves that they wait.
    assert!(most > 1_670, "{most} bytes waited");
    assert!(
        most <= ro_net_ue::DEFAULT_RECEIVE_LIMIT / 64,
        "{most} bytes waited"
    );
    for bunch in held_back.values() {
        server
            .on_datagram(&client.packet(std::slice::from_ref(bunch)), now)
            .unwrap();
    }
    assert_eq!(server.receive_bytes(), 0, "every gap is closed");
}
