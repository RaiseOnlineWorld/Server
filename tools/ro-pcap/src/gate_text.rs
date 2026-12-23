//! `ro-pcap convert-gate-text` (Phase 2 gate level text, review I-1): the official server's s2c
//! 0x27/0x15 `write_log_from_server` answers to gate requests outside the destination's level range
//! as a golden fixture (`tcp-gate-text.jsonl` and the `[tcp-gate-text]` tables of
//! `fixtures.toml`).
//!
//! The zone TCP of a capture is encrypted. Each server stream starts with the nonce frame, which
//! names the session's nonce under the fixed nonce-frame key; with the catalog's cipher key it gives
//! the session cipher (`ro-net-tcp`). Nothing outside the capture is read: no session-key file
//! (K125: the decryption stays local, the nonce is never written or printed).
//!
//! The converter reassembles every TCP direction of the capture in sequence order (a retransmitted
//! segment is taken once), splits it into frames, and takes a server stream when its first frame is
//! a nonce frame. A cipher frame is decrypted; a frame that decodes as `write_log_from_server`
//! whose text has the form of the catalog template `tcp.write_log.gate_level_text` is a record, its
//! two numbers the destination's `MinLevel` and `MaxLevel` the text names. The payload is game text
//! and enum values; the token net of the other fixtures still scans it before anything is written.

use std::collections::BTreeMap;
use std::net::SocketAddrV4;
use std::path::PathBuf;

use bytes::BytesMut;
use ro_net_tcp::{CipherKey, FrameCodec, FrameType, SessionCipher, read_nonce_frame};
use ro_protocol::tcp::WriteLogFromServer;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};
use serde::Serialize;
use tokio_util::codec::Decoder;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::guard::check_capture;
use crate::output;
use crate::sanitize::Sanitizer;
use crate::sanitize::leak::{self, LeakReport};
use crate::udp::capture::{Segment, read_segments};

/// Fewest gate level refusals to write: the one of official session 2 (frames 20901 → 20903).
pub const MIN_SAMPLES_GATE_TEXT: usize = 1;

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct GateTextConvertOptions {
    /// A pcapng capture with zone sessions.
    pub capture: PathBuf,
    /// Build label of the output directory, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `tcp-gate-text.jsonl` is written there and the `[tcp-gate-text]` tables
    /// of `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest records to write.
    pub min_samples: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct GateTextConvertSummary {
    /// Records written.
    pub written: usize,
    /// Server streams decrypted (those that start with a nonce frame).
    pub streams: usize,
}

/// One fixture record.
#[derive(Serialize)]
struct Row {
    dir: &'static str,
    payload_hex: String,
    min_level: i32,
    max_level: i32,
    source_ref: String,
}

/// One TCP direction, its bytes in sequence order and the frame of each segment's first byte.
#[derive(Default)]
pub(crate) struct Stream {
    pub(crate) bytes: Vec<u8>,
    /// `(offset, frame)` of each segment taken, in offset order.
    starts: Vec<(usize, u64)>,
    /// Bytes of the segments that were still waiting behind a gap when the capture ended: the
    /// direction went on, but the capture does not hold the bytes before them.
    pub(crate) behind_gap: usize,
}

impl Stream {
    /// The capture frame that holds the byte at `offset`.
    pub(crate) fn frame_at(&self, offset: usize) -> u64 {
        let index = self.starts.partition_point(|(at, _)| *at <= offset);
        index
            .checked_sub(1)
            .and_then(|i| self.starts.get(i))
            .map_or(0, |(_, frame)| *frame)
    }
}

/// The data of each direction in sequence order, relative to the direction's first data segment,
/// as a receiver takes it: segments in capture order, one that arrives early waits for the bytes
/// before it, and a byte already taken (a retransmission) is taken once, from the frame that first
/// carried it. A direction ends at a gap no later segment fills.
pub(crate) fn streams(segments: &[Segment]) -> BTreeMap<(SocketAddrV4, SocketAddrV4), Stream> {
    let mut by_direction: BTreeMap<(SocketAddrV4, SocketAddrV4), Vec<&Segment>> = BTreeMap::new();
    for segment in segments.iter().filter(|s| !s.truncated) {
        by_direction
            .entry((segment.src, segment.dst))
            .or_default()
            .push(segment);
    }
    let mut out = BTreeMap::new();
    for (direction, list) in by_direction {
        let Some(first) = list.first().map(|s| s.seq) else {
            continue;
        };
        let mut stream = Stream::default();
        let mut waiting: BTreeMap<usize, Vec<&Segment>> = BTreeMap::new();
        for segment in list {
            // A segment from before the first one wraps far beyond 2^31: it is not data of this
            // stream any more.
            let rel = segment.seq.wrapping_sub(first);
            let Ok(rel) = usize::try_from(rel) else {
                continue;
            };
            if rel >= 1 << 31 {
                continue;
            }
            waiting.entry(rel).or_default().push(segment);
            while let Some(entry) = waiting.first_entry() {
                let at = *entry.key();
                let have = stream.bytes.len();
                if at > have {
                    break;
                }
                for segment in entry.remove() {
                    let have = stream.bytes.len();
                    let skip = have.saturating_sub(at);
                    if let Some(new) = segment.payload.get(skip..)
                        && !new.is_empty()
                    {
                        stream.starts.push((have, segment.frame));
                        stream.bytes.extend_from_slice(new);
                    }
                }
            }
        }
        stream.behind_gap = waiting_bytes(&waiting);
        out.insert(direction, stream);
    }
    out
}

/// The stream bytes the segments still waiting behind a gap hold, each byte once: a segment the
/// capture holds twice, or again with more bytes, is not counted twice.
fn waiting_bytes(waiting: &BTreeMap<usize, Vec<&Segment>>) -> usize {
    let mut counted_to = 0usize;
    let mut total = 0usize;
    for (at, segments) in waiting {
        let longest = segments.iter().map(|s| s.payload.len()).max().unwrap_or(0);
        let end = at.saturating_add(longest);
        total = total.saturating_add(end.saturating_sub((*at).max(counted_to)));
        counted_to = counted_to.max(end);
    }
    total
}

/// The levels a gate level refusal names, if `text` has the form of the catalog template: its
/// literal parts in order with a decimal number for each `%d`.
fn levels(text: &str) -> Option<(i32, i32)> {
    let mut parts = facts::TCP_WRITE_LOG_GATE_LEVEL_TEXT.split("%d");
    let mut rest = text.strip_prefix(parts.next()?)?;
    let mut numbers = Vec::with_capacity(2);
    for literal in parts {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (number, after) = rest.split_at(digits);
        numbers.push(number.parse::<i32>().ok()?);
        rest = after.strip_prefix(literal)?;
    }
    match (rest.is_empty(), numbers.as_slice()) {
        (true, [minimum, maximum]) => Some((*minimum, *maximum)),
        _ => None,
    }
}

/// One gate level refusal of a server stream.
struct Refusal {
    /// The decrypted frame payload.
    payload: Vec<u8>,
    /// The levels the text names.
    min_level: i32,
    max_level: i32,
    /// The capture frame that holds the frame's first byte.
    frame: u64,
}

/// The gate level refusals of one server stream; `None` when the stream does not start with a
/// nonce frame (a client stream, or not zone TCP).
fn refusals(stream: &Stream) -> Option<Vec<Refusal>> {
    let mut codec = FrameCodec::new(u16::MAX);
    let mut buffer = BytesMut::from(stream.bytes.as_slice());
    let total = buffer.len();
    let first = codec.decode(&mut buffer).ok().flatten()?;
    let nonce = read_nonce_frame(&first).ok()?;
    let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce);
    let mut found = Vec::new();
    loop {
        let start = total - buffer.len();
        let Ok(Some(frame)) = codec.decode(&mut buffer) else {
            break;
        };
        let mut payload = frame.payload.to_vec();
        if frame.frame_type == FrameType::Cipher {
            cipher.apply(&mut payload);
        }
        let Ok(TcpMessage::WriteLogFromServer(line)) = decode_tcp(Dir::S2C, &payload) else {
            continue;
        };
        let Some((min_level, max_level)) = gate_levels(&line) else {
            continue;
        };
        found.push(Refusal {
            payload,
            min_level,
            max_level,
            frame: stream.frame_at(start),
        });
    }
    Some(found)
}

fn gate_levels(line: &WriteLogFromServer) -> Option<(i32, i32)> {
    levels(line.log_text.to_str().ok()?)
}

/// Converts the gate level refusals of the capture into `tcp-gate-text.jsonl` and the
/// `[tcp-gate-text]` tables of `fixtures.toml`.
///
/// Order of work: capture guard, reassembly, decryption in memory, the token net over every
/// record, and only then write. On any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; fewer records than `min_samples` is [`ConvertError::TooFewSamples`].
pub fn convert_gate_text(
    options: &GateTextConvertOptions,
) -> Result<GateTextConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let (canonical, bytes) = check_capture(&options.capture)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let segments = read_segments(&bytes)?;
    let mut summary = GateTextConvertSummary::default();
    let mut found = Vec::new();
    for stream in streams(&segments).values() {
        if let Some(lines) = refusals(stream) {
            summary.streams += 1;
            found.extend(lines);
        }
    }
    found.sort_by_key(|refusal| refusal.frame);
    let sanitizer = Sanitizer::new();
    let mut report = LeakReport::default();
    let mut rows = Vec::with_capacity(found.len());
    for refusal in found {
        leak::scan(&sanitizer, &refusal.payload, false, &mut report);
        rows.push(Row {
            dir: "s2c",
            payload_hex: hex::encode(&refusal.payload),
            min_level: refusal.min_level,
            max_level: refusal.max_level,
            source_ref: format!("{file}#{}", refusal.frame),
        });
    }
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    if rows.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "tcp-gate-text",
            records: rows.len(),
            min_samples: options.min_samples,
        });
    }
    summary.written = rows.len();
    let jsonl = output::jsonl(&rows)?;
    let existing = match std::fs::read_to_string(options.out.join("fixtures.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            format!("build = \"{}\"\n", options.build)
        }
        Err(source) => {
            return Err(ConvertError::Io {
                what: "fixtures.toml",
                source,
            });
        }
    };
    let toml = output::put_part(
        &existing,
        "tcp-gate-text",
        &gate_text_tables(&summary, &file, options.min_samples),
    );
    output::write_all(
        &options.out,
        &[("tcp-gate-text.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

const DESCRIPTION: &str = "Every s2c 0x27/0x15 write_log_from_server frame of the capture's zone TCP whose text has the form of the catalog template tcp.write_log.gate_level_text: the official server's answer to a gate request outside the destination's level range (official session 2, Lunaskar: the c2s 0x05/0x03 of frame 20901 answered 17 ms later by frame 20903). The zone TCP was decrypted in memory with the session cipher the capture's own nonce frame names (K125: nothing outside the capture was read, the nonce is not written); each record is the decrypted frame payload, opcode first.";

const FIELDS: &str = "dir: s2c. payload_hex: the decrypted frame payload (opcode 0x27, sub-opcode 0x15, the members). min_level and max_level: the two numbers of the text, the destination's MinLevel and MaxLevel. source_ref: <capture file>#<Wireshark frame number of the TCP segment that holds the frame's first byte>.";

const METHOD: &str = "Nothing was replaced: a gate level refusal holds a game text the server renders and three enum values, no name, id, address, token or credential. Every record was scanned with the token net of the other fixtures (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens) before anything was written.";

fn gate_text_tables(summary: &GateTextConvertSummary, file: &str, min_samples: usize) -> String {
    let mut t = format!("\n{}\n[tcp-gate-text]\n", output::GATE_TEXT_COMMENT);
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.written));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!(
        "\n[tcp-gate-text.sanitization]\nmethod = \"{METHOD}\"\n"
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn the_levels_come_from_a_text_of_the_template_form() {
        assert_eq!(
            levels("You are not allowed to enter this gate at your current level Min=59 / Max=85"),
            Some((59, 85))
        );
        assert_eq!(
            levels("You are not allowed to enter this gate at your current level Min=1 / Max=9"),
            Some((1, 9))
        );
        for other in [
            "You cannot use the Auction House System at this map.",
            "You are not allowed to enter this gate at your current level Min= / Max=85",
            "You are not allowed to enter this gate at your current level Min=59 / Max=85!",
            "",
        ] {
            assert_eq!(levels(other), None, "{other}");
        }
    }

    fn segment(frame: u64, seq: u32, payload: &[u8]) -> Segment {
        Segment {
            frame,
            src: SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 7), 22_000),
            dst: SocketAddrV4::new(Ipv4Addr::new(198, 51, 100, 9), 50_000),
            seq,
            payload: payload.to_vec(),
            truncated: false,
        }
    }

    #[test]
    fn a_direction_is_reassembled_in_sequence_order_once() {
        let segments = [
            segment(1, 100, b"abc"),
            segment(3, 106, b"ghi"),
            segment(2, 103, b"def"),
            // a retransmission overlapping what was taken, with one new byte
            segment(4, 105, b"fghij"),
            // after a gap: not taken; the same bytes again and one more behind them
            segment(5, 200, b"zzz"),
            segment(6, 200, b"zzz"),
            segment(7, 202, b"zy"),
        ];
        let all = streams(&segments);
        let stream = all.values().next().unwrap();
        assert_eq!(stream.bytes, b"abcdefghij");
        assert_eq!(
            stream.behind_gap, 4,
            "the bytes after the gap are counted once each, not taken"
        );
        assert_eq!(stream.frame_at(0), 1);
        assert_eq!(stream.frame_at(4), 2);
        assert_eq!(stream.frame_at(6), 3);
        assert_eq!(stream.frame_at(9), 4);
    }
}
