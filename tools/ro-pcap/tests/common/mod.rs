//! Fully synthetic converter inputs. Every value below is invented for these tests; none was cut
//! from a real frame. The helpers build `frames.jsonl` / `nmt-corpus.jsonl` look-alikes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use ro_bitstream::BitWriter;
use serde_json::json;
use std::path::{Path, PathBuf};

pub mod combat_records;
pub mod tcp_capture;
pub mod walk_report;

/// Every identity-bearing value of the synthetic inputs. Variant `b` has the same lengths,
/// character classes and equality pattern as `a` but different content.
#[derive(Clone)]
pub struct Ident {
    pub user_id: String,
    pub char_id: String,
    pub account: String,
    pub session: String,
    pub hash: String,
    pub guid: String,
    pub nonce: String,
    pub player: String,
    pub email: String,
    pub jwt: String,
    pub challenge: String,
    pub client_response: String,
    pub public_ip: String,
    pub short_name: String,
    pub tiny_clan: String,
    pub clan: String,
    pub other_id: String,
    pub device: String,
    pub token: String,
}

/// Rotates letters and digits inside their class by `k`; with `hex`, a-f/A-F stay hexadecimal.
fn rotate(s: &str, k: u8, hex: bool) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from(b'0' + (c as u8 - b'0' + k) % 10),
            'a'..='f' | 'A'..='F' if hex => {
                let base = if c.is_ascii_uppercase() { b'A' } else { b'a' };
                char::from(base + (c as u8 - base + k) % 6)
            }
            'a'..='z' => char::from(b'a' + (c as u8 - b'a' + k) % 26),
            'A'..='Z' => char::from(b'A' + (c as u8 - b'A' + k) % 26),
            other => other,
        })
        .collect()
}

impl Ident {
    pub fn a() -> Self {
        Self {
            user_id: "777123".into(),
            char_id: "888456".into(),
            account: "zorblax_test".into(),
            session: "Qq9ZxTestKey1234567890abcdef".into(),
            hash: "0f1e2d3c4b5a69788796a5b4c3d2e1f0".into(),
            guid: "1A2B3C4D-5E6F7A8B-9C0D1E2F-3A4B5C6D".into(),
            nonce: "Q7W8E9R1".into(),
            player: "Vexalon".into(),
            email: "someone.test@example.org".into(),
            jwt: "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ0ZXN0In0.c2lnbmF0dXJlMTIz".into(),
            challenge: "AB12CD34".into(),
            client_response: "resp0123456789".into(),
            public_ip: "93.184.216.34".into(),
            short_name: "Zq".into(),
            tiny_clan: "k".into(),
            clan: "Ironwolves".into(),
            other_id: "1234567".into(),
            device: "a1b2c3d4e5f60718293a4b5c6d7e8f90".into(),
            token: "Zx81KqLm92PoRt55UvWx00AbCdEf11GhIj22KlMn33OpQr44StUv55WxYz66".into(),
        }
    }

    pub fn b() -> Self {
        let a = Self::a();
        Self {
            user_id: "999345".into(),
            char_id: "111789".into(),
            account: rotate(&a.account, 3, false),
            session: rotate(&a.session, 7, false),
            hash: rotate(&a.hash, 2, true),
            guid: rotate(&a.guid, 4, true),
            nonce: rotate(&a.nonce, 5, false),
            player: rotate(&a.player, 9, false),
            email: rotate(&a.email, 6, false),
            jwt: format!("eyJ{}", rotate(&a.jwt[3..], 8, false)),
            challenge: rotate(&a.challenge, 2, false),
            client_response: rotate(&a.client_response, 4, false),
            public_ip: "17.203.145.67".into(),
            short_name: rotate(&a.short_name, 11, false),
            tiny_clan: rotate(&a.tiny_clan, 3, false),
            clan: rotate(&a.clan, 13, false),
            other_id: "7654321".into(),
            device: rotate(&a.device, 5, true),
            token: rotate(&a.token, 9, false),
        }
    }

    /// Everything that must not survive in any output byte.
    pub fn originals(&self) -> Vec<String> {
        [
            &self.user_id,
            &self.char_id,
            &self.account,
            &self.session,
            &self.hash,
            &self.guid,
            &self.nonce,
            &self.player,
            &self.email,
            &self.jwt,
            &self.challenge,
            &self.client_response,
            &self.public_ip,
        ]
        .into_iter()
        .cloned()
        .collect()
    }

    pub fn kv(&self) -> String {
        format!(
            "LoginType=1?MyUserId={}?MyCharacterId={}?MyAccountName={}?SessionKey={}?MyHash={}?MyClanId=0?EosPuid={}?EosToken={}",
            self.user_id,
            self.char_id,
            self.account,
            self.session,
            self.hash,
            self.device,
            self.token
        )
    }
}

fn u16le(v: usize) -> [u8; 2] {
    u16::try_from(v).unwrap().to_le_bytes()
}

pub fn login_request(id: &Ident) -> Vec<u8> {
    let kv = id.kv();
    let mut p = vec![0x01];
    p.extend(u16le(kv.len()));
    p.extend(kv.as_bytes());
    p.extend([0, 0, 0, 0]);
    p
}

pub fn login_result(id: &Ident) -> Vec<u8> {
    let mut p = vec![0x01, 0x01];
    p.extend(u16le(id.guid.len()));
    p.extend(id.guid.as_bytes());
    p
}

pub fn tunnel(id: &Ident) -> Vec<u8> {
    let mut p = vec![0x78, 0x79, 0x02];
    p.extend(u16le(id.nonce.len()));
    p.extend(id.nonce.as_bytes());
    p
}

pub fn pong() -> Vec<u8> {
    let mut p = vec![0x80];
    p.extend([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    p
}

pub fn opaque() -> Vec<u8> {
    let mut p = vec![0xdf];
    p.extend((1u8..36).map(|i| i.wrapping_mul(37).wrapping_add(11)));
    p
}

/// Unknown opcode carrying an e-mail and a id.jwt as ASCII and the e-mail again as UTF-16LE.
pub fn leaky_unknown(id: &Ident) -> Vec<u8> {
    let mut p = vec![0x55, 0x00, 0x01];
    p.extend(id.email.as_bytes());
    p.extend([0x00, 0xff, 0x01]);
    p.extend(id.jwt.as_bytes());
    p.extend([0x00, 0xfe]);
    for b in id.email.bytes() {
        p.extend([b, 0]);
    }
    p.extend([0x00, 0x00, 0x07]);
    p
}

/// s2c 0x08 sub 0 (party HP update): the character id as a little-endian u32.
pub fn binary_id(id: &Ident) -> Vec<u8> {
    let mut p = vec![0x08, 0x00];
    p.extend(id.user_id.parse::<u32>().unwrap().to_le_bytes());
    p.extend([0x10, 0x20, 1, 2, 3, 4, 5, 6]);
    p
}

pub const PRIVATE_IP: &str = "192.168.1.25";

/// Unknown layout, a public and a private address in one ASCII run.
pub fn ip_frame(id: &Ident) -> Vec<u8> {
    let mut p = vec![0x56, 0x01];
    p.extend(format!("peer {}:7777 lan {PRIVATE_IP}", id.public_ip).bytes());
    p.push(0x00);
    p
}

pub const START_TIME: u32 = 0x0002_1234;

fn push_ss(m: &mut Vec<u8>, text: &str) -> (usize, usize) {
    m.extend(u16le(text.len()));
    let start = m.len();
    m.extend(text.as_bytes());
    (start, m.len())
}

/// Fields of one actor of the compact lists, in layout order.
fn push_compact_tail(m: &mut Vec<u8>, name: &str, clan: &str, char_id: u32) -> Vec<(usize, usize)> {
    let mut ranges = vec![push_ss(m, name)];
    m.extend(u32::MAX.to_le_bytes()); // playerClanId
    m.push(2); // clanYetki
    ranges.push(push_ss(m, clan));
    m.extend([0, 0]); // clan leader, vice chief
    m.extend(u32::MAX.to_le_bytes()); // party id
    m.push(0);
    m.extend(7u32.to_le_bytes()); // sessionIdx
    m.extend([0, 0, 0, 0]); // three ranks, fromPreviousLevel
    m.extend(START_TIME.to_le_bytes());
    let at = m.len();
    m.extend(char_id.to_le_bytes());
    ranges.push((at, at + 4));
    m.extend([1, 0, 0, 0, 0]);
    m.extend(u32::MAX.to_le_bytes()); // clanAllianceId
    ranges
}

/// s2c 0x03 sub 6 with two actors; returns the message and the identity ranges of the layout.
pub fn remote_list(id: &Ident) -> (Vec<u8>, Vec<(usize, usize)>) {
    let mut m = vec![0x03, 0x06];
    m.extend(2u32.to_le_bytes());
    let mut ranges = Vec::new();
    for (name, clan, char_id) in [
        (&id.player, &id.clan, id.char_id.parse::<u32>().unwrap()),
        (
            &id.short_name,
            &id.tiny_clan,
            id.other_id.parse::<u32>().unwrap(),
        ),
    ] {
        m.push(0);
        m.extend([1, 0, 0, 0, 0, 0, 0, 0]); // actorId
        ranges.extend(push_compact_tail(&mut m, name, clan, char_id));
    }
    (m, ranges)
}

/// Inner message of a compressed frame.
pub fn inner_spawn_list(id: &Ident) -> Vec<u8> {
    remote_list(id).0
}

/// s2c 0x03 sub 1 compact self record (opKind 2).
pub fn compact_self(id: &Ident) -> (Vec<u8>, Vec<(usize, usize)>) {
    let mut m = vec![0x03, 0x01, 0x02];
    let ranges = push_compact_tail(&mut m, &id.player, &id.clan, id.char_id.parse().unwrap());
    (m, ranges)
}

fn push_body(m: &mut Vec<u8>, class: u8) {
    m.push(class);
    m.extend([0u8; 45]); // level .. eyeLashRgb, mask, fade
    m.extend(3u32.to_le_bytes()); // skinMorphArrayLen
    m.extend([9, 9, 9]);
    m.extend(1u32.to_le_bytes()); // equipSlotCount
    m.extend([0u8; 104]);
    m.extend([0u8; 18]);
}

/// s2c 0x03 sub 1 full self record: `nation = 1, unitType = 0, playerClass = 0x41` is what a
/// text scan would read as a one-byte string "A". It holds no identity.
pub fn full_self() -> Vec<u8> {
    let mut m = vec![0x03, 0x01, 0x01];
    m.extend([0u8; 16]);
    m.extend([1, 0]); // nation, unitType
    push_body(&mut m, 0x41);
    m
}

/// s2c 0x03 sub 5: a short-body entry with an `innerSub` 3 actor name, then a full-body entry.
pub fn full_list(id: &Ident) -> (Vec<u8>, Vec<(usize, usize)>) {
    let mut m = vec![0x03, 0x05];
    m.extend(2u32.to_le_bytes());
    let mut ranges = Vec::new();
    m.push(1); // selector: short body
    m.extend([2, 0, 0, 0, 0, 0, 0, 0]);
    m.extend([0u8; 16]);
    m.extend([1, 0]);
    ranges.push(push_ss(&mut m, &id.player));
    m.extend([0u8; 15]);
    m.push(3); // innerSub: actor name
    m.extend(u32::try_from(id.short_name.len()).unwrap().to_le_bytes());
    let start = m.len();
    m.extend(id.short_name.as_bytes());
    ranges.push((start, m.len()));
    m.push(0); // selector: full body
    m.extend([3, 0, 0, 0, 0, 0, 0, 0]);
    m.extend([0u8; 16]);
    m.extend([1, 0]);
    push_body(&mut m, 0x41);
    m.push(1); // innerSub: post state
    m.extend([0u8; 5]);
    (m, ranges)
}

/// s2c 0x08 party member updates (sub 0, 1 and 3): the character id is at offset 2.
pub fn party_updates(id: &Ident) -> Vec<(Vec<u8>, (usize, usize))> {
    let cid = id.char_id.parse::<u32>().unwrap().to_le_bytes();
    let mut out = Vec::new();
    for (sub, tail) in [(0u8, 8usize), (1, 10), (3, 2)] {
        let mut m = vec![0x08, sub];
        m.extend(cid);
        m.extend((0..tail).map(|i| u8::try_from(i).unwrap() + 1));
        out.push((m, (2, 6)));
    }
    out
}

/// s2c 0x31 sub 1 with one item in the backpack and one shortcut.
pub fn inventory(id: &Ident) -> (Vec<u8>, Vec<(usize, usize)>) {
    let mut m = vec![0x31, 0x01];
    m.extend(0u32.to_le_bytes());
    m.extend(1u32.to_le_bytes());
    m.extend([0x11u8; 104]);
    m.extend(0u32.to_le_bytes());
    m.extend(1u32.to_le_bytes());
    m.extend([1, 2, 0, 0, 5, 0, 0, 0]);
    let mut ranges = Vec::new();
    for value in [&id.char_id, &id.user_id] {
        let at = m.len();
        m.extend(value.parse::<u32>().unwrap().to_le_bytes());
        ranges.push((at, at + 4));
    }
    ranges.push(push_ss(&mut m, &id.session));
    ranges.push(push_ss(&mut m, &id.player));
    m.extend([0u8; 20]);
    push_ss(&mut m, "123456");
    m.extend([0u8; 7 * 4 + 11 * 4 + 7 * 4 + 4]);
    push_ss(&mut m, "77");
    push_ss(&mut m, "0");
    m.extend([0u8; 13]);
    push_ss(&mut m, "5");
    m.extend([0u8; 1 + 4]);
    m.extend(0u32.to_le_bytes());
    m.extend([0u8; 8]);
    (m, ranges)
}

pub fn zlib_wrap(inner: &[u8]) -> Vec<u8> {
    let mut p = vec![0x04];
    p.extend(u16le(inner.len()));
    p.extend(ro_zlib::compress_level6(inner).unwrap());
    p
}

/// A valid zlib stream (stored block) that level 6 would never produce.
pub fn zlib_stored_wrap(inner: &[u8]) -> Vec<u8> {
    let mut p = vec![0x04];
    p.extend(u16le(inner.len()));
    p.extend([0x78, 0x01, 0x01]);
    p.extend(u16le(inner.len()));
    p.extend((!u16::try_from(inner.len()).unwrap()).to_le_bytes());
    p.extend(inner);
    let (mut a, mut b) = (1u32, 0u32);
    for &x in inner {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    p.extend(((b << 16) | a).to_be_bytes());
    p
}

pub struct Frame {
    pub dir: &'static str,
    pub proto: &'static str,
    pub payload: Vec<u8>,
    pub frame: u64,
}

pub fn frame_json(f: &Frame) -> String {
    json!({
        "pcap": "some\\dir/mini_00001.pcap", "frame": f.frame, "direction": f.dir, "proto": f.proto,
        "port": 27000, "t_rel": 1.5, "type": 1, "length": f.payload.len() + 7, "payload_len": f.payload.len(),
        "wire_opcode": f.payload.first().copied().unwrap_or(0), "plain_opcode": f.payload.first().copied().unwrap_or(0),
        "hex": "00", "plaintext_hex": hex::encode(&f.payload),
    })
    .to_string()
}

pub fn mini_frames(id: &Ident) -> Vec<Frame> {
    let c = |payload, frame| Frame {
        dir: "c2s",
        proto: "TCP",
        payload,
        frame,
    };
    let s = |payload, frame| Frame {
        dir: "s2c",
        proto: "TCP",
        payload,
        frame,
    };
    vec![
        c(login_request(id), 10),
        s(login_result(id), 11),
        s(tunnel(id), 12),
        s(pong(), 13),
        s(zlib_wrap(&inner_spawn_list(id)), 14),
        c(login_request(id), 15),
        c(opaque(), 16),
        s(leaky_unknown(id), 17),
        s(binary_id(id), 20),
        s(ip_frame(id), 21),
        s(compact_self(id).0, 22),
        s(full_self(), 23),
        s(full_list(id).0, 24),
        s(inventory(id).0, 25),
        s(party_updates(id)[0].0.clone(), 26),
        s(party_updates(id)[1].0.clone(), 27),
        s(party_updates(id)[2].0.clone(), 28),
        Frame {
            dir: "c2s",
            proto: "TCP",
            payload: vec![],
            frame: 18,
        },
        Frame {
            dir: "s2c",
            proto: "UDP",
            payload: vec![1, 2, 3],
            frame: 19,
        },
    ]
}

pub fn write_frames(path: &Path, frames: &[Frame]) {
    let text: Vec<String> = frames.iter().map(frame_json).collect();
    std::fs::write(path, text.join("\n") + "\n").unwrap();
}

pub fn nmt_login(id: &Ident) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    w.write_bits(5, 8);
    w.write_fstring(&id.client_response).unwrap();
    w.write_fstring(&format!("/Game/Map?{}", id.kv())).unwrap();
    w.write_bits(0b101, 3);
    w.write_bytes(&[1, 2, 3]);
    let bits = w.num_bits();
    (w.finish(true), bits)
}

pub fn nmt_challenge(id: &Ident) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    w.write_bits(3, 8);
    w.write_fstring(&id.challenge).unwrap();
    let bits = w.num_bits();
    (w.finish(true), bits)
}

pub fn nmt_hello() -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    w.write_bits(0, 8);
    w.write_bits(0xdead_beef, 32);
    let bits = w.num_bits();
    (w.finish(true), bits)
}

/// A message the sanitizer has no layout for, with a token at an unaligned bit position.
pub fn nmt_welcome(id: &Ident) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    w.write_bits(1, 8);
    w.write_bits(0b10110, 5);
    w.write_fstring(&id.email).unwrap();
    w.write_bits(1, 1);
    let bits = w.num_bits();
    (w.finish(true), bits)
}

pub fn write_nmt(path: &Path, id: &Ident) {
    let rows = [
        ("Login", 5u64, nmt_login(id)),
        ("Challenge", 3, nmt_challenge(id)),
        ("Hello", 0, nmt_hello()),
        ("Welcome", 1, nmt_welcome(id)),
    ];
    let text: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, (name, idx, (bytes, bits)))| {
            json!({
                "pcap": "mini_00001.pcap", "frame": 100 + i, "direction": "c2s", "nmt_name": name, "nmt_index": idx,
                "body_bits_full": bits, "body_hex_full": hex::encode(bytes),
                "bOpen": true, "bClose": false, "bPartial": false, "chSequence": 0, "datagram_hex": "00", "datagram_len": 1,
                "nmt_body_bits": 1, "nmt_body_hex": "00",
            })
            .to_string()
        })
        .collect();
    std::fs::write(path, text.join("\n") + "\n").unwrap();
}

pub struct Setup {
    pub dir: tempfile::TempDir,
    pub frames: PathBuf,
    pub nmt: PathBuf,
}

pub fn setup(frames: &[Frame], id: &Ident) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let frames_path = dir.path().join("frames.jsonl");
    let nmt = dir.path().join("nmt-corpus.jsonl");
    write_frames(&frames_path, frames);
    write_nmt(&nmt, id);
    Setup {
        dir,
        frames: frames_path,
        nmt,
    }
}

pub fn options(s: &Setup, out: &Path) -> ro_pcap::ConvertOptions {
    ro_pcap::ConvertOptions {
        frames: s.frames.clone(),
        nmt: s.nmt.clone(),
        build: "2026-12-04".to_owned(),
        out: out.to_path_buf(),
        expected: None,
        min_samples_tcp: 5,
        min_samples_nmt: 3,
        udp: None,
    }
}
