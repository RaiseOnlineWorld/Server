//! Converter behaviour on small, fully synthetic inputs (no real frame is used here).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use std::sync::LazyLock;

static A: LazyLock<Ident> = LazyLock::new(Ident::a);
use ro_bitstream::BitReader;
use ro_pcap::{ConvertError, ExpectedCounts, convert, is_name_placeholder};
use serde_json::Value;
use std::path::Path;

fn read_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// Field names in the order they appear in the raw line (a parsed `Value` sorts them).
fn key_order(line: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(line).unwrap();
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort_by_key(|k| line.find(&format!("\"{k}\":")).unwrap());
    keys
}

fn payload(v: &Value) -> Vec<u8> {
    hex::decode(v["payload_hex"].as_str().unwrap()).unwrap()
}

fn run(frames: &[Frame], id: &Ident) -> (Setup, tempfile::TempDir, ro_pcap::ConvertSummary) {
    let s = setup(frames, id);
    let out = tempfile::tempdir().unwrap();
    let summary = convert(&options(&s, out.path())).unwrap();
    (s, out, summary)
}

fn utf16(s: &str) -> Vec<u8> {
    s.bytes().flat_map(|b| [b, 0]).collect()
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn shifted(bytes: &[u8], k: u32) -> Vec<u8> {
    (0..bytes.len())
        .map(|i| {
            let hi = bytes.get(i + 1).copied().unwrap_or(0);
            (bytes[i] >> k) | hi.checked_shl(8 - k).unwrap_or(0)
        })
        .collect()
}

fn leaks(bytes: &[u8]) -> Vec<String> {
    A.originals()
        .into_iter()
        .filter(|o| find(bytes, o.as_bytes()) || find(bytes, &utf16(o)))
        .collect()
}

/// Every changed byte lies inside one of `ranges`, and every range is changed somewhere.
fn assert_changes_only_inside(want: &[u8], got: &[u8], ranges: &[(usize, usize)]) {
    assert_eq!(want.len(), got.len(), "length changed");
    for (i, (a, b)) in want.iter().zip(got).enumerate() {
        if a != b {
            assert!(
                ranges.iter().any(|r| r.0 <= i && i < r.1),
                "byte {i} changed outside the identity fields"
            );
        }
    }
    for r in ranges {
        assert_ne!(
            &want[r.0..r.1],
            &got[r.0..r.1],
            "identity range {r:?} was kept"
        );
    }
}

fn class(b: u8) -> u8 {
    match b {
        b'a'..=b'z' => b'a',
        b'A'..=b'Z' => b'A',
        b'0'..=b'9' => b'0',
        other => other,
    }
}

fn same_shape(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| class(*x) == class(*y))
}

#[test]
fn writes_only_the_documented_tcp_fields_in_order() {
    let (_s, out, summary) = run(&mini_frames(&A), &A);
    let text = std::fs::read_to_string(out.path().join("tcp-frames.jsonl")).unwrap();
    assert_eq!(
        key_order(text.lines().next().unwrap()),
        ["dir", "opcode", "payload_hex", "source_ref"]
    );
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    // 12 inputs: one TCP frame with an empty plaintext and one UDP frame are not written.
    assert_eq!(rows.len(), 16);
    assert_eq!(summary.tcp_written, 16);
    assert_eq!(summary.zlib_frames, 1);
    assert_eq!(rows[0]["dir"], "c2s");
    assert_eq!(rows[0]["opcode"], 1);
    assert_eq!(rows[1]["dir"], "s2c");
    // source_ref is the pcap file name and the frame number, no directory part.
    assert_eq!(rows[0]["source_ref"], "mini_00001.pcap#10");
    assert_eq!(rows[6]["source_ref"], "mini_00001.pcap#17");
}

#[test]
fn writes_the_documented_nmt_fields() {
    let (_s, out, summary) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("nmt.jsonl"));
    assert_eq!(summary.nmt_written, 4);
    let text = std::fs::read_to_string(out.path().join("nmt.jsonl")).unwrap();
    assert_eq!(
        key_order(text.lines().next().unwrap()),
        ["name", "index", "bits", "hex", "source_ref"]
    );
    assert_eq!(rows[0]["name"], "Login");
    assert_eq!(rows[0]["index"], 5);
    assert_eq!(rows[0]["bits"], nmt_login(&A).1);
    assert_eq!(
        rows[0]["hex"].as_str().unwrap().len(),
        nmt_login(&A).0.len() * 2
    );
    assert_eq!(rows[0]["source_ref"], "mini_00001.pcap#100");
}

#[test]
fn no_original_value_survives_in_any_output_byte() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let ids: Vec<[u8; 4]> = [&A.user_id, &A.char_id, &A.other_id]
        .iter()
        .map(|v| v.parse::<u32>().unwrap().to_le_bytes())
        .collect();
    for row in read_lines(&out.path().join("tcp-frames.jsonl")) {
        let p = payload(&row);
        for id in &ids {
            assert!(!find(&p, id), "a 4-byte id survived in a raw frame");
        }
        assert_eq!(leaks(&p), Vec::<String>::new(), "raw frame leaks");
        if p[0] == 0x04 {
            let n = usize::from(u16::from_le_bytes([p[1], p[2]]));
            let inner = ro_zlib::decompress(&p[3..], n).unwrap();
            assert_eq!(leaks(&inner), Vec::<String>::new(), "inflated frame leaks");
        }
    }
    for row in read_lines(&out.path().join("nmt.jsonl")) {
        let bytes = hex::decode(row["hex"].as_str().unwrap()).unwrap();
        for k in 0..8 {
            assert_eq!(
                leaks(&shifted(&bytes, k)),
                Vec::<String>::new(),
                "nmt leaks at shift {k}"
            );
        }
    }
    let all = std::fs::read_to_string(out.path().join("fixtures.toml")).unwrap();
    for o in A.originals() {
        assert!(!all.contains(&o), "fixtures.toml leaks");
    }
}

#[test]
fn login_request_changes_only_values_and_keeps_shape() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let got = payload(&rows[0]);
    let want = login_request(&A);
    assert_eq!(got.len(), want.len());
    let kv = A.kv();
    // Positions of the values that must be replaced (LoginType and the 1-char ClanId stay).
    let mut changed_allowed = vec![false; want.len()];
    let mut pos = 3;
    for seg in kv.split('?') {
        if let Some((k, v)) = seg.split_once('=') {
            let start = pos + k.len() + 1;
            if k != "LoginType" && v.len() >= 3 {
                for flag in changed_allowed.iter_mut().skip(start).take(v.len()) {
                    *flag = true;
                }
            }
        }
        pos += seg.len() + 1;
    }
    for (i, (a, b)) in want.iter().zip(&got).enumerate() {
        if !changed_allowed[i] {
            assert_eq!(a, b, "byte {i} outside a value changed");
        } else if a.is_ascii_alphanumeric() {
            // Characters are drawn independently of the original: one may coincide.
            assert_eq!(class(*a), class(*b), "byte {i} changed class");
        } else {
            assert_eq!(a, b, "separator byte {i} inside a value changed");
        }
    }
    for value in [&A.user_id, &A.char_id, &A.account, &A.session, &A.hash] {
        assert!(
            !String::from_utf8_lossy(&got).contains(value.as_str()),
            "a whole value was kept"
        );
    }
    let text = String::from_utf8_lossy(&got).into_owned();
    assert!(text.contains("LoginType=1?MyUserId="));
    assert!(text.contains("?MyClanId=0"));
}

#[test]
fn the_same_original_always_maps_to_the_same_synthetic_value() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    assert_eq!(
        payload(&rows[0]),
        payload(&rows[5]),
        "identical logins differ"
    );
    // The NMT Login URL carries the same session key as the TCP login: same synthetic value.
    let tcp = String::from_utf8_lossy(&payload(&rows[0])).into_owned();
    let tcp_key = tcp
        .split("SessionKey=")
        .nth(1)
        .unwrap()
        .split('?')
        .next()
        .unwrap()
        .to_owned();
    let nmt = read_lines(&out.path().join("nmt.jsonl"));
    let bytes = hex::decode(nmt[0]["hex"].as_str().unwrap()).unwrap();
    let mut r = BitReader::new(
        &bytes,
        usize::try_from(nmt[0]["bits"].as_u64().unwrap()).unwrap(),
    );
    r.read_bits(8).unwrap();
    r.read_fstring(4096).unwrap();
    let url = r.read_fstring(4096).unwrap();
    let nmt_key = url
        .split("SessionKey=")
        .nth(1)
        .unwrap()
        .split('?')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(tcp_key.len(), A.session.len());
    assert_eq!(tcp_key, nmt_key);
    assert_ne!(tcp_key, A.session);
}

#[test]
fn guid_and_nonce_keep_their_class_and_names_their_length() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let guid = &payload(&rows[1])[4..];
    assert!(same_shape(guid, A.guid.as_bytes()));
    assert_ne!(guid, A.guid.as_bytes());
    assert!(
        guid.iter().all(|b| b.is_ascii_hexdigit() || *b == b'-'),
        "guid left the hex class"
    );
    let nonce = &payload(&rows[2])[5..];
    assert!(same_shape(nonce, A.nonce.as_bytes()));
    assert_ne!(nonce, A.nonce.as_bytes());
    let p = payload(&rows[4]);
    let n = usize::from(u16::from_le_bytes([p[1], p[2]]));
    assert_eq!(n, inner_spawn_list(&A).len(), "the length field changed");
    let inner = ro_zlib::decompress(&p[3..], n).unwrap();
    let (want, ranges) = remote_list(&A);
    assert_changes_only_inside(&want, &inner, &ranges);
    // A name keeps its length and nothing else: the fixed name form (Phase 3 Task 26 fix round
    // 3, review S-1).
    let name = &inner[ranges[0].0..ranges[0].1];
    assert_eq!(name.len(), A.player.len());
    assert!(is_name_placeholder(name));
    // The compressed part is exactly what stock zlib level 6 makes of the sanitized inner bytes.
    assert_eq!(
        &p[3..],
        ro_zlib::compress_level6(&inner).unwrap().as_slice()
    );
}

#[test]
fn frames_without_identity_data_are_byte_identical() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    assert_eq!(payload(&rows[3]), pong());
    // The opaque c2s 0xdf frame is cipher-sync noise: it is not written at all.
    assert!(
        rows.iter().all(|r| r["opcode"] != 0xdf),
        "an excluded frame was written"
    );
    assert_eq!(rows.len(), 16);
}

#[test]
fn tokens_in_unknown_frames_are_replaced_as_ascii_and_utf16() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let got = payload(&rows[6]);
    let want = leaky_unknown(&A);
    assert_eq!(got.len(), want.len());
    assert!(got.starts_with(&[0x55, 0x00, 0x01]) && got.ends_with(&[0x00, 0x00, 0x07]));
    let text = String::from_utf8_lossy(&got).into_owned();
    assert!(text.contains('@'), "e-mail structure was lost");
    assert!(
        text.contains("eyJ") || got.windows(3).all(|w| w != b"eyJ"),
        "jwt"
    );
}

#[test]
fn a_numeric_id_is_replaced_in_its_four_byte_form_too() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let got = payload(&rows[7]);
    let want = binary_id(&A);
    assert_eq!(got.len(), want.len());
    assert_eq!(&got[..2], &want[..2]);
    assert_eq!(&got[6..], &want[6..]);
    let id = u32::from_le_bytes([got[2], got[3], got[4], got[5]]);
    assert_ne!(id, A.user_id.parse::<u32>().unwrap());
    assert_eq!(
        id.to_string().len(),
        A.user_id.len(),
        "same number of digits"
    );
    // The login request got the same synthetic id.
    let login = String::from_utf8_lossy(&payload(&rows[0])).into_owned();
    assert!(
        login.contains(&format!("MyUserId={id}?")),
        "ids of different frames disagree"
    );
}

#[test]
fn public_ip_addresses_are_replaced_and_private_ones_stay() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let got = String::from_utf8(payload(&rows[8])[2..].to_vec()).unwrap();
    assert!(got.contains(&format!("lan {PRIVATE_IP}")));
    let public = got.split_whitespace().nth(1).unwrap();
    let ip = public.split(':').next().unwrap();
    assert!(public.ends_with(":7777"));
    assert_ne!(ip, A.public_ip);
    assert_eq!(ip.len(), A.public_ip.len());
    let octets: Vec<u32> = ip.split('.').map(|g| g.parse().unwrap()).collect();
    assert_eq!(octets.len(), 4);
    assert!(octets.iter().all(|o| *o <= 255));
}

#[test]
fn nmt_bits_and_untouched_messages_stay_identical() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("nmt.jsonl"));
    assert_eq!(rows[1]["bits"], nmt_challenge(&A).1);
    assert_eq!(rows[2]["bits"], nmt_hello().1);
    assert_eq!(rows[2]["hex"].as_str().unwrap(), hex::encode(nmt_hello().0));
    let bytes = hex::decode(rows[1]["hex"].as_str().unwrap()).unwrap();
    assert_eq!(bytes.len(), nmt_challenge(&A).0.len());
    let mut r = BitReader::new(&bytes, nmt_challenge(&A).1);
    r.read_bits(8).unwrap();
    let challenge = r.read_fstring(64).unwrap();
    assert!(same_shape(challenge.as_bytes(), A.challenge.as_bytes()));
    assert_ne!(challenge, A.challenge);
}

#[test]
fn two_runs_give_byte_identical_files_without_paths_or_crlf() {
    let s = setup(&mini_frames(&A), &A);
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    convert(&options(&s, a.path())).unwrap();
    convert(&options(&s, b.path())).unwrap();
    for name in ["tcp-frames.jsonl", "nmt.jsonl", "fixtures.toml"] {
        let x = std::fs::read(a.path().join(name)).unwrap();
        let y = std::fs::read(b.path().join(name)).unwrap();
        assert_eq!(x, y, "{name} differs between runs");
        assert!(!x.contains(&b'\r'), "{name} has CR");
        let text = String::from_utf8(x).unwrap();
        for p in [a.path(), b.path(), s.dir.path()] {
            assert!(
                !text.contains(p.to_str().unwrap()),
                "{name} holds a machine path"
            );
        }
        assert!(
            !text.contains("\\\\") && !text.contains("some\\\\dir"),
            "{name} holds a path"
        );
    }
}

#[test]
fn fixtures_toml_records_the_sanitization_and_valid_min_samples() {
    let (_s, out, summary) = run(&mini_frames(&A), &A);
    let text = std::fs::read_to_string(out.path().join("fixtures.toml")).unwrap();
    let t: toml::Table = text.parse().unwrap();
    assert_eq!(t["tcp-frames"]["min_samples"].as_integer(), Some(5));
    assert_eq!(t["nmt"]["min_samples"].as_integer(), Some(3));
    assert_eq!(t["sanitization"]["sanitized"].as_bool(), Some(true));
    assert!(t["sanitization"]["method"].as_str().unwrap().len() > 40);
    let counts = t["sanitization"]["counts"].as_table().unwrap();
    assert!(!counts.is_empty());
    for (kind, n) in &summary.counts {
        assert_eq!(counts[*kind].as_integer(), Some(i64::try_from(*n).unwrap()));
    }
    for kind in [
        "session_guid",
        "cipher_nonce",
        "player_name",
        "email",
        "jwt",
        "login_kv_session_key",
    ] {
        assert!(
            counts[kind].as_integer().unwrap() > 0,
            "no count for {kind}"
        );
    }
}

#[test]
fn a_count_that_differs_from_the_expectation_stops_without_output() {
    let s = setup(&mini_frames(&A), &A);
    let out = tempfile::tempdir().unwrap().keep().join("never");
    let mut o = options(&s, &out);
    o.expected = Some(ExpectedCounts {
        tcp: 18,
        udp: 2,
        written: 17,
        excluded: 1,
        nmt: 4,
    });
    let err = convert(&o).unwrap_err();
    assert!(matches!(err, ConvertError::CountMismatch { .. }), "{err}");
    assert!(!out.exists(), "output was created");
    o.expected = Some(ExpectedCounts {
        tcp: 18,
        udp: 1,
        written: 17,
        excluded: 1,
        nmt: 4,
    });
    convert(&o).unwrap();
}

#[test]
fn fewer_records_than_min_samples_is_an_error() {
    let s = setup(&mini_frames(&A), &A);
    let out = tempfile::tempdir().unwrap();
    let mut o = options(&s, out.path());
    o.min_samples_tcp = 17;
    assert!(matches!(
        convert(&o).unwrap_err(),
        ConvertError::TooFewSamples { .. }
    ));
    assert!(!out.path().join("tcp-frames.jsonl").exists());
}

#[test]
fn a_compressed_frame_that_stock_zlib_does_not_reproduce_stops_without_output() {
    let mut frames = mini_frames(&A);
    frames.push(Frame {
        dir: "s2c",
        proto: "TCP",
        payload: zlib_stored_wrap(&inner_spawn_list(&A)),
        frame: 30,
    });
    let s = setup(&frames, &A);
    let out = tempfile::tempdir().unwrap();
    let err = convert(&options(&s, out.path())).unwrap_err();
    assert!(
        matches!(err, ConvertError::ZlibNotReproducible { .. }),
        "{err}"
    );
    assert!(!out.path().join("tcp-frames.jsonl").exists());
    assert!(!out.path().join("fixtures.toml").exists());
}

#[test]
fn a_fixtures_toml_that_cannot_be_read_stops_without_output() {
    // Review M5 of the fixed-point fix: only a missing `fixtures.toml` counts as empty. Any other
    // read error (here: not UTF-8) would lose every other writer's tables, so the conversion stops
    // and the file stays as it was.
    let s = setup(&mini_frames(&A), &A);
    let out = tempfile::tempdir().unwrap();
    let unreadable = b"build = \"\xff\"\n".to_vec();
    std::fs::write(out.path().join("fixtures.toml"), &unreadable).unwrap();
    let err = convert(&options(&s, out.path())).unwrap_err();
    assert!(
        matches!(
            err,
            ConvertError::Io {
                what: "fixtures.toml",
                ..
            }
        ),
        "{err}"
    );
    assert_eq!(
        std::fs::read(out.path().join("fixtures.toml")).unwrap(),
        unreadable
    );
    assert!(!out.path().join("tcp-frames.jsonl").exists());
    assert!(!out.path().join("nmt.jsonl").exists());
}

#[test]
fn inputs_under_a_captures_directory_are_refused_before_reading() {
    let s = setup(&mini_frames(&A), &A);
    let captures = s.dir.path().join("Captures");
    std::fs::create_dir_all(&captures).unwrap();
    std::fs::copy(&s.frames, captures.join("frames.jsonl")).unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut o = options(&s, out.path());
    o.frames = captures.join("frames.jsonl");
    assert!(matches!(
        convert(&o).unwrap_err(),
        ConvertError::ForbiddenInput { .. }
    ));
}

fn outputs(id: &Ident) -> Vec<Vec<u8>> {
    let s = setup(&mini_frames(id), id);
    let out = tempfile::tempdir().unwrap();
    convert(&options(&s, out.path())).unwrap();
    ["tcp-frames.jsonl", "nmt.jsonl", "fixtures.toml"]
        .iter()
        .map(|n| std::fs::read(out.path().join(n)).unwrap())
        .collect()
}

#[test]
fn output_does_not_depend_on_the_content_of_identity_fields() {
    // Same lengths, character classes and equality pattern, different content: if any
    // replacement were computed from its original, the files would differ.
    let (a, b) = (Ident::a(), Ident::b());
    assert_ne!(a.originals(), b.originals());
    for (x, y) in a.originals().iter().zip(b.originals()) {
        assert_eq!(x.len(), y.len());
    }
    let (out_a, out_b) = (outputs(&a), outputs(&b));
    for (i, name) in ["tcp-frames.jsonl", "nmt.jsonl", "fixtures.toml"]
        .iter()
        .enumerate()
    {
        assert!(out_a[i] == out_b[i], "{name} depends on identity content");
    }
}

/// The attack on the first version: replacement = original + step, with the steps taken from
/// the public generator in draw order. It must recover nothing now.
#[test]
fn the_published_step_sequence_does_not_invert_the_synthetic_values() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let got = payload(&rows[0]);
    let text = String::from_utf8(got[3..got.len() - 4].to_vec()).unwrap();
    let value = |key: &str| {
        text.split(&format!("{key}="))
            .nth(1)
            .unwrap()
            .split('?')
            .next()
            .unwrap()
            .to_owned()
    };
    let values = [
        (value("MyUserId"), A.user_id.clone()),
        (value("MyCharacterId"), A.char_id.clone()),
        (value("MyAccountName"), A.account.clone()),
        (value("SessionKey"), A.session.clone()),
    ];
    let mut state: u64 = 0x5249_5345_5341_4e49;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let (mut recovered, mut total) = (0, 0);
    for (out_value, original) in &values {
        for (o, g) in original.bytes().zip(out_value.bytes()) {
            let (base, n) = match o {
                b'0'..=b'9' => (b'0', 10u64),
                b'a'..=b'z' => (b'a', 26),
                b'A'..=b'Z' => (b'A', 26),
                _ => continue,
            };
            let step = 1 + next() % (n - 1);
            let guess = base + u8::try_from((u64::from(g - base) + n - step) % n).unwrap();
            total += 1;
            recovered += usize::from(guess == o);
        }
    }
    assert!(total > 40);
    // Chance level is about 1/26 .. 1/10; the old scheme recovered every character.
    assert!(
        recovered * 4 < total,
        "inverter recovered {recovered} of {total}"
    );
}

#[test]
fn replacements_of_different_originals_never_merge() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let text = String::from_utf8(payload(&rows[0])[3..].to_vec()).unwrap_or_default();
    let get = |key: &str| {
        text.split(&format!("{key}="))
            .nth(1)
            .map(|v| v.split('?').next().unwrap_or("").to_owned())
    };
    assert_ne!(get("MyUserId"), get("MyCharacterId"));
}

#[test]
fn opaque_frames_are_excluded_and_recorded_with_their_reason() {
    let mut frames = mini_frames(&A);
    for (op, n) in [
        (0x45u8, 1u64),
        (0x96, 2),
        (0xab, 3),
        (0xf4, 4),
        (0x56, 5),
        (0x73, 6),
        (0xc4, 7),
    ] {
        frames.push(Frame {
            dir: "c2s",
            proto: "TCP",
            payload: vec![op, 1, 2, 3, 4, 5],
            frame: 40 + n,
        });
    }
    // The same opcode from the server is a real message (s2c 0x80 is a pong) and stays.
    let s = setup(&frames, &A);
    let out = tempfile::tempdir().unwrap();
    let summary = convert(&options(&s, out.path())).unwrap();
    assert_eq!(summary.tcp_written, 16);
    assert_eq!(summary.excluded.values().sum::<usize>(), 8);
    assert_eq!(summary.excluded["c2s_0xdf"], 1);
    let t: toml::Table = std::fs::read_to_string(out.path().join("fixtures.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(t["tcp-frames"]["records"].as_integer(), Some(16));
    assert_eq!(t["tcp-frames"]["input_records"].as_integer(), Some(24));
    assert_eq!(
        t["tcp-frames"]["excluded"]["c2s_0xdf"].as_integer(),
        Some(1)
    );
    assert_eq!(
        t["tcp-frames"]["excluded"]["c2s_0x45"].as_integer(),
        Some(1)
    );
    assert!(
        t["tcp-frames"]["excluded_reason"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("cipher")
    );
    assert!(
        t["sanitization"]["method"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("host names")
    );
}

#[test]
fn layouts_replace_names_of_one_and_two_bytes_and_ids_but_leave_numbers_alone() {
    let (_s, out, _) = run(&mini_frames(&A), &A);
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    // sub 6: the second actor has a two-byte name, a one-byte clan and another player's id.
    let p = payload(&rows[4]);
    let n = usize::from(u16::from_le_bytes([p[1], p[2]]));
    let inner = ro_zlib::decompress(&p[3..], n).unwrap();
    let (want, ranges) = remote_list(&A);
    assert_eq!(ranges.len(), 6);
    assert_changes_only_inside(&want, &inner, &ranges);
    for r in &ranges {
        let (a, b) = (&want[r.0..r.1], &inner[r.0..r.1]);
        assert_eq!(a.len(), b.len());
    }
    let start = START_TIME.to_le_bytes();
    assert_eq!(
        inner.windows(4).filter(|w| *w == start).count(),
        2,
        "startTime was changed"
    );
    let id_range = ranges[5];
    let new_id = u32::from_le_bytes(inner[id_range.0..id_range.1].try_into().unwrap());
    assert_ne!(new_id, A.other_id.parse::<u32>().unwrap());
    assert_eq!(new_id.to_string().len(), A.other_id.len());
    // sub 1 compact: name, clan and own id, the id equal to the login blob's synthetic id.
    let (want, ranges) = compact_self(&A);
    let got = payload(&rows[9]);
    assert_changes_only_inside(&want, &got, &ranges);
    let own = u32::from_le_bytes(got[ranges[2].0..ranges[2].1].try_into().unwrap());
    let login = String::from_utf8_lossy(&payload(&rows[0])).into_owned();
    assert!(
        login.contains(&format!("MyCharacterId={own}?")),
        "own id disagrees with the login"
    );
    // sub 1 full: "nation = 1, unitType = 0, playerClass = 0x41" is numbers, not a name.
    assert_eq!(payload(&rows[10]), full_self());
    // sub 5: short-body name and innerSub 3 actor name; the number-heavy rest stays.
    let (want, ranges) = full_list(&A);
    assert_changes_only_inside(&want, &payload(&rows[11]), &ranges);
    // 0x31: character id, account id, session key and name; decimal game values stay.
    let (want, ranges) = inventory(&A);
    let got = payload(&rows[12]);
    assert_changes_only_inside(&want, &got, &ranges);
    let uid = u32::from_le_bytes(got[ranges[1].0..ranges[1].1].try_into().unwrap());
    assert!(
        login.contains(&format!("MyUserId={uid}?")),
        "account id disagrees with the login"
    );
}

#[test]
fn frames_that_do_not_match_their_layout_or_have_no_text_parser_are_errors() {
    let bad = |payload: Vec<u8>| {
        let mut frames = mini_frames(&A);
        frames.push(Frame {
            dir: "s2c",
            proto: "TCP",
            payload,
            frame: 90,
        });
        let s = setup(&frames, &A);
        let out = tempfile::tempdir().unwrap();
        let err = convert(&options(&s, out.path())).unwrap_err();
        assert!(!out.path().join("tcp-frames.jsonl").exists());
        err
    };
    // Two bytes: one more is the form of client 17.0.0 and later (`is_clan_premium`), which the layout reads too.
    let mut extra = compact_self(&A).0;
    extra.extend([0, 0]);
    assert!(
        matches!(bad(extra), ConvertError::Layout { .. }),
        "bytes left over"
    );
    let mut cut = compact_self(&A).0;
    cut.truncate(cut.len() - 3);
    assert!(matches!(bad(cut), ConvertError::Layout { .. }), "cut off");
    // Chat has player names and free text and no parser: stop instead of scanning.
    assert!(matches!(
        bad(vec![0x27, 0x10, 1, 2, 3]),
        ConvertError::Layout { .. }
    ));
    let mut not_utf8 = vec![0x01, 0x01];
    not_utf8.extend([2, 0, 0xff, 0xfe]);
    assert!(matches!(bad(not_utf8), ConvertError::Layout { .. }));
}

#[test]
fn small_ids_named_by_a_layout_are_replaced_and_agree_with_the_login_blob() {
    // Ids below 10000 are still ids where a layout names the field (only 0 and -1 are sentinels).
    let mut id = Ident::a();
    id.char_id = "1234".into();
    id.user_id = "4321".into();
    let s = setup(&mini_frames(&id), &id);
    let out = tempfile::tempdir().unwrap();
    convert(&options(&s, out.path())).unwrap();
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    let login = String::from_utf8_lossy(&payload(&rows[0])).into_owned();
    let value = |key: &str| {
        login
            .split(&format!("{key}="))
            .nth(1)
            .unwrap()
            .split('?')
            .next()
            .unwrap()
            .to_owned()
    };
    let (cid, uid) = (value("MyCharacterId"), value("MyUserId"));
    assert_eq!((cid.len(), uid.len()), (4, 4));
    assert_ne!(cid, id.char_id);
    let at = |p: &[u8], r: (usize, usize)| {
        u32::from_le_bytes(p[r.0..r.1].try_into().unwrap()).to_string()
    };
    // 0x03 sub 6 (own id in the first actor), sub 1 compact, 0x31 and the three 0x08 messages.
    let (_, ranges) = remote_list(&id);
    let inner = {
        let p = payload(&rows[4]);
        ro_zlib::decompress(&p[3..], usize::from(u16::from_le_bytes([p[1], p[2]]))).unwrap()
    };
    assert_eq!(at(&inner, ranges[2]), cid, "sub 6 own id");
    let (_, ranges) = compact_self(&id);
    assert_eq!(at(&payload(&rows[9]), ranges[2]), cid, "sub 1 id");
    let (_, ranges) = inventory(&id);
    let inv = payload(&rows[12]);
    assert_eq!(at(&inv, ranges[0]), cid, "0x31 characterId");
    assert_eq!(at(&inv, ranges[1]), uid, "0x31 userId");
    for (i, (_, r)) in party_updates(&id).iter().enumerate() {
        assert_eq!(at(&payload(&rows[13 + i]), *r), cid, "0x08 sub frame {i}");
    }
}

#[test]
fn the_sentinels_zero_and_minus_one_stay() {
    let mut id = Ident::a();
    id.char_id = "0".into();
    let zero = party_updates(&id)[0].0.clone();
    assert_eq!(&zero[2..6], &[0, 0, 0, 0]);
    let mut minus_one = zero.clone();
    minus_one[2..6].copy_from_slice(&u32::MAX.to_le_bytes());
    let frames: Vec<Frame> = (1..=6)
        .map(|n| Frame {
            dir: "s2c",
            proto: "TCP",
            payload: if n % 2 == 0 {
                zero.clone()
            } else {
                minus_one.clone()
            },
            frame: n,
        })
        .collect();
    let s = setup(&frames, &Ident::a());
    let out = tempfile::tempdir().unwrap();
    convert(&options(&s, out.path())).unwrap();
    let rows = read_lines(&out.path().join("tcp-frames.jsonl"));
    assert_eq!(payload(&rows[0]), minus_one);
    assert_eq!(payload(&rows[1]), zero);
}
