//! `ro-pcap walk-tcp` (Phase 3 Task 15a, T4-G5): the zone TCP streams of one capture, decrypted in
//! memory, as per-stream counts and frame ranges per opcode and sub-opcode and, for a frame range,
//! per frame the catalog record name with its decoded fields.
//!
//! The decryption is the one of `convert-gate-text`: the fixed catalog key and the nonce of the
//! stream's own nonce frame (K125: no session-key file is read, the nonce is never printed). The
//! client's direction of the same connection is decrypted with the same cipher, from the nonce
//! frame on: what the client sends before it (its 0x79) is plain (catalog `tcp.cipher.start`). A
//! compression envelope is inflated and counted as its inner record; a record's frame is the
//! capture frame that completes it.
//!
//! A connection is a zone stream when its first encrypted records are the client's login request
//! and the server's answer. Any other connection that begins with a nonce frame (the framing
//! serves other sockets too) is counted by first byte only: the rules below are argued from the
//! zone catalog and say nothing about another protocol.
//!
//! What the report shows of a record is deny by default ([`fields`]): a text is never shown as
//! text but as its character count (the one exception is the list of game texts the report
//! prints at its head), a record the catalog marks as naming a player shows no field unless it has
//! a printer of its own, and a record no catalog layout decodes shows its position and length,
//! with its raw bytes only for the few opcodes whose catalog records hold no text. So no name and
//! no chat line of a capture reaches the report (K125), and no field without a catalog meaning is
//! named or guessed (R-PROTO-1).
//!
//! Every decode is fallible and never panics on a short or malformed capture (R-PROTO-7).

mod fields;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::RangeInclusive;
use std::path::Path;

use bytes::BytesMut;
use ro_net_tcp::{
    CipherKey, FrameCodec, FrameType, MAX_UNCOMPRESSED_LEN, SessionCipher, ZLIB_OPCODE,
    read_nonce_frame,
};
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts, matrix};
use tokio_util::codec::Decoder;

use crate::ConvertError;
use crate::gate_text::{Stream, streams};
use crate::guard::check_capture;
use crate::udp::capture::{Segment, read_segments};

/// Bytes before the zlib stream of a compression envelope: the opcode and the u16 inflated length
/// (catalog: tcp `0x04`, `uncompressed_length`).
const ENVELOPE_HEADER: usize = size_of::<u8>() + size_of::<u16>();

/// Whether two texts are equal, at compile time.
const fn same_text(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

// Where the session cipher starts is the catalog's rule, as in `ro_net_tcp::conn`: in both
// directions every frame of the cipher type after the nonce frame is encrypted, and before it
// there are only the client's 0x79 and the nonce frame, which the session cipher does not touch.
// The walker implements this value of the fact; another one stops the build.
const _: () = assert!(
    same_text(facts::TCP_CIPHER_START, "after-nonce-frame"),
    "the walker decrypts the frames after the nonce frame"
);
const _: () = assert!(
    facts::TCP_CIPHER_NONCE_FRAME_BEFORE_START,
    "the nonce frame itself is not encrypted with the session cipher"
);

/// One record of a zone stream.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    /// Direction relative to the server.
    pub(crate) dir: Dir,
    /// The capture frame that completes the record.
    pub(crate) frame: u64,
    /// The decrypted payload, opcode first; the inflated inner payload for an envelope.
    pub(crate) payload: Vec<u8>,
    /// Whether the record came in a compression envelope.
    pub(crate) enveloped: bool,
    /// Whether the frame was of the cipher kind (else plain).
    pub(crate) ciphered: bool,
}

/// One zone TCP connection, both directions in capture order.
#[derive(Debug)]
pub(crate) struct ZoneStream {
    /// The server's TCP port.
    pub(crate) port: u16,
    /// Whether the first encrypted records are the client's login request and the server's
    /// answer (the comment of `tcp.cipher.start`): a zone connection. Without them the
    /// connection only shares the framing, and the zone catalog says nothing about its records.
    pub(crate) login: bool,
    /// Frame of the first record.
    pub(crate) first_frame: u64,
    /// The records, in capture order.
    pub(crate) records: Vec<Record>,
    /// Bytes of the server and of the client direction after the last whole frame (a capture that
    /// ends inside a frame, or bytes that are no frame).
    pub(crate) unframed: (usize, usize),
    /// Bytes of the server and of the client direction that the capture holds behind a gap it
    /// never fills: the stream went on, its records after the gap are not in the report.
    pub(crate) behind_gap: (usize, usize),
}

/// The inner payload of a compression envelope, `None` when it is not a valid envelope.
fn inflate(payload: &[u8]) -> Option<Vec<u8>> {
    let (header, stream) = payload.split_at_checked(ENVELOPE_HEADER)?;
    let &[_, low, high] = header else {
        return None;
    };
    let expected = usize::from(u16::from_le_bytes([low, high]));
    ro_zlib::decompress_with_limit(stream, expected, MAX_UNCOMPRESSED_LEN).ok()
}

/// The records of one direction and the bytes left after the last whole frame. The first `skip`
/// frames are not records (the nonce frame). A frame of the cipher type is decrypted with `cipher`
/// when it comes after the nonce frame (`tcp.cipher.start`). For the client's direction
/// `plain_before` is the capture frame of the nonce frame: a frame completed before it was sent
/// without a cipher and is taken as it is. The server sends nothing before its nonce frame, so
/// for its direction `plain_before` is `None` and every frame after the skipped one is decrypted.
fn read_records(
    dir: Dir,
    stream: &Stream,
    cipher: &SessionCipher,
    skip: usize,
    plain_before: Option<u64>,
) -> (Vec<Record>, usize) {
    let mut codec = FrameCodec::new(u16::MAX);
    let mut buffer = BytesMut::from(stream.bytes.as_slice());
    let total = buffer.len();
    let mut records = Vec::new();
    let mut index = 0usize;
    let mut framed = 0usize;
    while let Ok(Some(frame)) = codec.decode(&mut buffer) {
        framed = total.saturating_sub(buffer.len());
        index = index.saturating_add(1);
        if index <= skip {
            continue;
        }
        let at = stream.frame_at(framed.saturating_sub(1));
        let mut payload = frame.payload.to_vec();
        let after_nonce = plain_before.is_none_or(|nonce| at > nonce);
        if frame.frame_type == FrameType::Cipher && after_nonce {
            cipher.apply(&mut payload);
        }
        let (payload, enveloped) = match (payload.first() == Some(&ZLIB_OPCODE))
            .then(|| inflate(&payload))
            .flatten()
        {
            Some(inner) => (inner, true),
            None => (payload, false),
        };
        records.push(Record {
            dir,
            frame: at,
            payload,
            enveloped,
            ciphered: frame.frame_type == FrameType::Cipher,
        });
    }
    (records, total.saturating_sub(framed))
}

/// Whether the first encrypted records of a connection are the client's login request and the
/// server's answer. `records` are in capture order; the client's records before `nonce_frame`
/// are plain and do not count.
fn logged_in(records: &[Record], nonce_frame: u64) -> bool {
    let request = records
        .iter()
        .find(|r| r.dir == Dir::C2S && r.frame > nonce_frame)
        .map(|r| decode_tcp(Dir::C2S, &r.payload));
    let answer = records
        .iter()
        .find(|r| r.dir == Dir::S2C)
        .map(|r| decode_tcp(Dir::S2C, &r.payload));
    matches!(request, Some(Ok(TcpMessage::LoginRequest(_))))
        && matches!(answer, Some(Ok(TcpMessage::LoginResult(_))))
}

/// The TCP connections of a capture whose server direction starts with a nonce frame, each with
/// the client direction of the same connection, sorted by the frame of the first record. Only
/// those with [`ZoneStream::login`] are zone connections.
pub(crate) fn zone_streams(segments: &[Segment]) -> Vec<ZoneStream> {
    let all = streams(segments);
    let mut out = Vec::new();
    for ((server, client), s2c) in &all {
        let mut codec = FrameCodec::new(u16::MAX);
        let mut buffer = BytesMut::from(s2c.bytes.as_slice());
        let Some(nonce) = codec
            .decode(&mut buffer)
            .ok()
            .flatten()
            .and_then(|first| read_nonce_frame(&first).ok())
        else {
            continue;
        };
        // The capture frame that completes the nonce frame.
        let nonce_len = s2c.bytes.len().saturating_sub(buffer.len());
        let nonce_frame = s2c.frame_at(nonce_len.saturating_sub(1));
        let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce);
        let (mut records, unframed_s2c) = read_records(Dir::S2C, s2c, &cipher, 1, None);
        let mut unframed_c2s = 0;
        let mut behind_gap_c2s = 0;
        if let Some(c2s) = all.get(&(*client, *server)) {
            let (client_records, left) = read_records(Dir::C2S, c2s, &cipher, 0, Some(nonce_frame));
            records.extend(client_records);
            unframed_c2s = left;
            behind_gap_c2s = c2s.behind_gap;
        }
        // Stable: the records of one frame keep their order in the stream.
        records.sort_by_key(|r| r.frame);
        let first_frame = records.first().map_or(0, |r| r.frame);
        out.push(ZoneStream {
            port: server.port(),
            login: logged_in(&records, nonce_frame),
            first_frame,
            records,
            unframed: (unframed_s2c, unframed_c2s),
            behind_gap: (s2c.behind_gap, behind_gap_c2s),
        });
    }
    out.sort_by_key(|s| s.first_frame);
    out
}

/// `c2s` or `s2c`.
pub(crate) fn dir_name(dir: Dir) -> &'static str {
    match dir {
        Dir::C2S => "c2s",
        Dir::S2C => "s2c",
    }
}

/// The record name of a decoded message (the last segment of the catalog record id).
fn record_name(message: &TcpMessage) -> &'static str {
    matrix::tcp_record(message)
        .and_then(|entry| entry.id.rsplit(':').next())
        .unwrap_or("?")
}

/// The counts key of a record: opcode, whether c2s, and the sub-opcode when the catalog gives the
/// opcode sub-opcodes in this direction.
fn key_of(record: &Record) -> Option<(u8, bool, Option<u8>)> {
    let opcode = *record.payload.first()?;
    let sub = matrix::tcp_has_sub_opcodes(record.dir, opcode)
        .then(|| record.payload.get(1).copied())
        .flatten();
    Some((opcode, record.dir == Dir::C2S, sub))
}

/// `0x15/0x02`, or `0x06` for an opcode without sub-opcodes.
fn code_text(opcode: u8, sub: Option<u8>) -> String {
    match sub {
        Some(sub) => format!("{opcode:#04x}/{sub:#04x}"),
        None => format!("{opcode:#04x}"),
    }
}

/// What the counts keep per opcode, direction and sub-opcode.
#[derive(Default)]
struct Tally {
    count: usize,
    first: u64,
    last: u64,
    names: BTreeMap<&'static str, usize>,
    open: usize,
}

impl Tally {
    fn add(&mut self, frame: u64) {
        if self.count == 0 {
            self.first = frame;
        }
        self.count = self.count.saturating_add(1);
        self.last = frame;
    }
}

/// What a stream's report keeps while its records are read.
#[derive(Default)]
struct StreamReport {
    tallies: BTreeMap<(u8, bool, Option<u8>), Tally>,
    /// Entries of the spawn lists per unit type: count, first and last frame.
    units: BTreeMap<String, Tally>,
    /// The character ids of the party member updates, in the order of their first appearance.
    characters: Vec<u32>,
    lines: Vec<String>,
}

impl StreamReport {
    /// The 1-based order of first appearance of a character id.
    fn alias(&mut self, id: u32) -> u32 {
        let known = self.characters.iter().position(|c| *c == id);
        let index = known.unwrap_or_else(|| {
            self.characters.push(id);
            self.characters.len().saturating_sub(1)
        });
        u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
    }

    fn add(&mut self, record: &Record, detail: Option<&RangeInclusive<u64>>) {
        let decoded = decode_tcp(record.dir, &record.payload).ok();
        let key = key_of(record);
        if let Some(key) = key {
            let tally = self.tallies.entry(key).or_default();
            tally.add(record.frame);
            match &decoded {
                Some(message) => {
                    let count = tally.names.entry(record_name(message)).or_default();
                    *count = count.saturating_add(1);
                }
                None => tally.open = tally.open.saturating_add(1),
            }
        }
        if let Some(TcpMessage::ActorSpawnFullList(list)) = &decoded {
            for entry in &list.entries {
                self.units
                    .entry(format!("{:?}", entry.character.unit_type))
                    .or_default()
                    .add(record.frame);
            }
        }
        // The fields are rendered for every record, so the character aliases do not depend on the
        // frame range asked for.
        let body = match &decoded {
            Some(message) => format!(
                "{}: {}",
                record_name(message),
                fields::of(record, message, |id| self.alias(id))
            ),
            None => fields::open_line(record),
        };
        if detail.is_some_and(|range| range.contains(&record.frame)) {
            let code = key.map_or_else(String::new, |(opcode, _, sub)| code_text(opcode, sub));
            let envelope = if record.enveloped { " (enveloped)" } else { "" };
            self.lines.push(format!(
                "  frame {} {} {code} {body}{envelope}",
                record.frame,
                dir_name(record.dir)
            ));
        }
    }
}

/// Walks the zone TCP streams of the capture at `path` and returns the report. `detail` lists
/// every record whose frame is in the range with its record name and fields.
///
/// # Errors
/// The capture is refused ([`check_capture`]) or does not read.
pub fn walk_tcp(path: &Path, detail: Option<RangeInclusive<u64>>) -> Result<String, ConvertError> {
    let (canonical, bytes) = check_capture(path)?;
    let segments = read_segments(&bytes)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let zone = zone_streams(&segments);
    let zones = zone.iter().filter(|stream| stream.login).count();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{file}: {zones} zone TCP streams, {} other connections that begin with a nonce frame (counted by first byte only)",
        zone.len().saturating_sub(zones)
    );
    for text in &fields::GAME_TEXTS {
        let _ = writeln!(
            out,
            "a text is shown as its character count; shown as text: {}, {} ({})",
            text.record, text.field, text.reason
        );
    }
    for line in &fields::OPEN_BYTES {
        let _ = writeln!(
            out,
            "the bytes of a record no catalog layout decodes are shown for opcode {:#04x} up to {} bytes ({})",
            line.opcode, line.longest, line.reason
        );
    }
    let _ = writeln!(
        out,
        "ids of players (actor, character, clan and player ids) are shown as numbers: this report is local evidence, never quote such an id in a committed file (K125)"
    );
    for (n, stream) in zone.iter().enumerate() {
        report_stream(&mut out, n, stream, detail.as_ref());
    }
    Ok(out)
}

fn report_stream(
    out: &mut String,
    n: usize,
    stream: &ZoneStream,
    detail: Option<&RangeInclusive<u64>>,
) {
    let c2s = stream.records.iter().filter(|r| r.dir == Dir::C2S).count();
    let last = stream.records.last().map_or(0, |r| r.frame);
    if !stream.login {
        // Not a zone connection: no catalog name, no field and no byte, whatever was asked for.
        let _ = writeln!(
            out,
            "\nstream {n}: port {}, no zone login after the nonce frame, {} records ({c2s} c2s), frames {}..{last}: counted by first byte, no field and no byte is shown",
            stream.port,
            stream.records.len(),
            stream.first_frame
        );
        let mut counts: BTreeMap<(bool, u8), Tally> = BTreeMap::new();
        for record in &stream.records {
            if let Some(first) = record.payload.first() {
                counts
                    .entry((record.dir == Dir::C2S, *first))
                    .or_default()
                    .add(record.frame);
            }
        }
        for ((client, first), tally) in &counts {
            let dir = if *client { "c2s" } else { "s2c" };
            let _ = writeln!(
                out,
                "  {dir} {first:#04x}: {} ({}..{})",
                tally.count, tally.first, tally.last
            );
        }
        return;
    }
    let _ = writeln!(
        out,
        "\nstream {n}: zone port {}, {} records ({c2s} c2s), frames {}..{last}, bytes after the last whole frame: s2c {}, c2s {}, bytes behind a capture gap: s2c {}, c2s {}",
        stream.port,
        stream.records.len(),
        stream.first_frame,
        stream.unframed.0,
        stream.unframed.1,
        stream.behind_gap.0,
        stream.behind_gap.1
    );
    let mut report = StreamReport::default();
    for record in &stream.records {
        report.add(record, detail);
    }
    for ((opcode, c2s, sub), tally) in &report.tallies {
        let dir = if *c2s { "c2s" } else { "s2c" };
        let mut items: Vec<String> = tally
            .names
            .iter()
            .map(|(name, count)| format!("{name} {count}"))
            .collect();
        if tally.open > 0 {
            items.push(format!("open {}", tally.open));
        }
        let _ = writeln!(
            out,
            "  {dir} {}: {} ({}..{}) [{}]",
            code_text(*opcode, *sub),
            tally.count,
            tally.first,
            tally.last,
            items.join(", ")
        );
    }
    for (unit, tally) in &report.units {
        let _ = writeln!(
            out,
            "  spawn list entries {unit}: {} ({}..{})",
            tally.count, tally.first, tally.last
        );
    }
    for line in &report.lines {
        let _ = writeln!(out, "{line}");
    }
}
