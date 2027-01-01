//! Rendering and writing the fixture files: LF line endings, no dates, no machine paths.

use crate::ConvertError;
use crate::udp::{JOIN_WINDOW_NS, UdpOptions, UdpSummary};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub(crate) struct TcpRow<'a> {
    pub(crate) dir: &'a str,
    pub(crate) opcode: u8,
    pub(crate) payload_hex: String,
    pub(crate) source_ref: &'a str,
}

#[derive(Serialize)]
pub(crate) struct NmtRow<'a> {
    pub(crate) name: &'a str,
    pub(crate) index: u8,
    pub(crate) bits: usize,
    pub(crate) hex: String,
    pub(crate) source_ref: &'a str,
}

pub(crate) fn jsonl<T: Serialize>(rows: &[T]) -> Result<String, ConvertError> {
    let mut text = String::new();
    for row in rows {
        text.push_str(&serde_json::to_string(row).map_err(|_| ConvertError::Render)?);
        text.push('\n');
    }
    Ok(text)
}

/// Everything `fixtures.toml` records.
pub(crate) struct Meta<'a> {
    pub(crate) build: &'a str,
    pub(crate) tcp_records: usize,
    pub(crate) input_records: usize,
    pub(crate) excluded: &'a BTreeMap<String, usize>,
    pub(crate) nmt_records: usize,
    pub(crate) min_samples_tcp: usize,
    pub(crate) min_samples_nmt: usize,
    pub(crate) zlib_frames: usize,
    pub(crate) counts: &'a BTreeMap<&'static str, usize>,
    pub(crate) udp: Option<(&'a UdpSummary, &'a UdpOptions)>,
}

const UDP_METHOD: &str = "UDP fixtures (udp-packets.jsonl, udp-bunches.jsonl) use the same sanitizer after the TCP and NMT frames, so an identity has the same replacement in every fixture. Replaced: the character names and the character, title owner and clan ids the prototype's walker decoded in actor opens (data/pcap-actor-opens-walk.jsonl), at their exact positions (ids also as 4-byte values elsewhere from 10000 up, names as text everywhere; a name by the fixed-form name placeholder of the TCP fixtures); the MAC address and hardware id the walker decoded in Server_SetMyMacAddressAndHardwareID; the 20-byte cookie of every stateless handshake packet except its first four bytes, which hold the initial packet sequences every packet header shows anyway (one original cookie maps to one synthetic cookie, so Challenge, Response and Ack still agree); the NMT Login and Challenge strings of the control bunches as in nmt.jsonl; and in every bunch payload, at each of the eight bit offsets, every original the sanitizer knows (names, ids as text and as 4-byte values) and the token net over every position that starts an FString (hexadecimal ids such as a hardware id, GUIDs, e-mail addresses, JWTs, public IPv4 addresses, long tokens). Packet headers, bunch headers, sizes and every other bit are unchanged; the conversion decodes every sanitized datagram again and compares the headers. Every datagram and the merged payload of every written partial bunch were scanned for the originals and token patterns at all eight bit offsets.";

const UDP_PACKETS_DESCRIPTION: &str = "Every datagram of the first 2 s (join window) of each captured zone session (stateless handshake and NMT join), and every later datagram of the reference session that carries a bunch of udp-bunches.jsonl. A session is a UDP flow whose first datagram is the client's handshake InitialPacket of this build, with a public server address; copies of a session on a second capture interface are dropped.";

const UDP_PACKETS_FIELDS: &str = "session: index of the session in session_refs (chronological). dir: c2s or s2c. kind: handshake or data. window: join (within join_window_ms of the session's first datagram) or bunches (a later datagram kept for its bunches). t_us: microseconds since the session's first datagram. bits: bits before the termination bits (one after a handshake packet, two after a connection packet; facts udp.packet.handshake_termination_bits and udp.packet.connection_termination_bits). hex: the whole datagram. header: the decoded StatelessHeader with the HandshakePacket (handshake: session_id, client_id, restart_handshake, min_version, cur_version, packet_type, sent_count, network_version, network_features, secret_id, timestamp, timestamp_bits = the f64 bit pattern, cookie, orig_cookie, random_padding) or the PacketHeader (data: session_id, client_id, history_word_count_code, acked_seq, seq, history, acked_history_seq, has_packet_info, jitter_clock_ms, has_server_frame_time, server_frame_time_ms, bunches = number of bunches). source_ref: <capture file>#<Wireshark frame number>.";

const UDP_BUNCHES_DESCRIPTION: &str = "Every bunch of the data packets of udp-packets.jsonl, in capture order, so that every packet reassembles from its records. guid_map lists the NetGUIDs of the bunch in bit order, each read at its exact position: exports, must-be-mapped GUIDs and SerializeNewActor by the engine grammar; sub-object references of content block headers, object properties of RepLayout tapes and object parameters that come first in an RPC along the content blocks the prototype's walker decoded (data/pcap-rpc-sequence.jsonl); and the object properties of actor opens at the positions of data/pcap-actor-opens-walk.jsonl. A value that is not at its position stops the conversion. The normalized index is the order of first use within the session (fact udp.netguid.values_session_dependent) over the control, actor_open and pc_sequence bunches only; packet_mate bunches list their captured NetGUIDs with a null index and take no part in the numbering, so a server that writes the opens and the PC sequence uses its NetGUIDs in the same order. packet_mate bunches the prototype did not decode may reference NetGUIDs that are not listed.";

const UDP_BUNCHES_FIELDS: &str = "session, dir, source_ref: as in udp-packets.jsonl (source_ref names the datagram). index: position of the bunch in its datagram. channel: ChIndex. channel_name: Control or Actor (the channel's ChName). role: control (control channel), actor_open (reference session: every piece of the opens of its PlayerController, pawn and PlayerState, SocialGameState_C and the level actors, WorldSettings included), pc_sequence (every piece of the bunches of the prototype's docs/pc-rpc-sequence.md Sequence), packet_mate (any other bunch of the same datagrams). class: actor class of the channel from data/udp-channel-map.json, checked against the archetype export Default__<class> where the bunch exports it; null on the control channel. open, close, close_reason, is_replication_paused, reliable, ch_seq, has_package_map_exports, has_must_be_mapped_guids, partial, partial_initial, partial_custom_exports_final, partial_final, data_bits: the decoded BunchHeader. bits and hex: bunch header and payload as captured after sanitization. guid_map: [captured NetGUID, normalized index or null].";

const METHOD: &str = "Credentials and identities were replaced in memory before writing. Replacements keep the byte length, and one original always maps to one synthetic value, so packets still refer to each other consistently. A player or clan name gets the fixed-form name placeholder of its byte length, n, then x up to the length, then the number of the distinct name in decimal, which keeps the length and nothing else of the name (no letter case, digit, separator or non-ASCII byte; Phase 3 Task 26 fix round 3); every other replacement keeps the character class (letters stay letters of the same case, digits stay digits, hexadecimal text stays hexadecimal, separators stay). Replaced: the key-value credential blob of TCP opcode 0x01 and of the NMT Login URL (every value except LoginType and values shorter than three bytes), session GUIDs, cipher nonces, session keys, player and clan names in the spawn and inventory messages (parsed with their layouts; texts without a letter, digit or non-ASCII character, such as an underscore placeholder, are kept), the NMT Login ClientResponse and Challenge strings, every character id and account id in a 4-byte field that a layout names (playerCharacterId of the actors of s2c 0x03 sub 1 compact and sub 6, characterId and userId of the inventory sync, characterId of the s2c 0x08 party updates), whatever its size, except the values 0 and -1; the same ids as decimal text in the login blob; and, for ids of 10000 and above, every other place where they occur as a 4-byte value (all consistent with each other), and, as a safety net over all bytes (ASCII and UTF-16LE), e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids of 16 or more digits and base64-like tokens of 32 or more characters. Compressed frames (opcode 0x04) were inflated, sanitized and recompressed with stock zlib level 6; their u16 field is the inflated length, which does not change. Host names in the URLs of the zone info message (s2c 0x35) are kept: they are public service endpoints, and IP addresses and tokens are replaced. All lengths, counts, NMT bit counts and every other byte are unchanged. The result was scanned for every replaced original and for the token patterns; the originals are not stored anywhere.";

const EXCLUDED_REASON: &str = "Cipher-sync noise from a mid-stream resynchronization, not real packets (prototype docs/pcap-tcp-byte-truth.md: c2s 0x45, 0x56, 0x73, 0x96, 0xab, 0xc4, 0xdf, 0xf4 and s2c 0x3e, 0x62, 0x70, 0x96 are not real opcodes). They have no layout in the field matrix, so none is among the 948 decodable frames. Not written, because their true plaintext is unknown and might hold identity data.";

pub(crate) fn fixtures_toml(meta: &Meta<'_>) -> String {
    let mut t = String::new();
    t.push_str("# Generated by `ro-pcap convert`; do not edit by hand.\n");
    t.push_str(
        "# A test corpus only: nothing in production code may read these fixtures (R-PROTO-9).\n",
    );
    t.push_str(&format!("build = \"{}\"\n\n", meta.build));
    t.push_str("[sanitization]\nsanitized = true\n");
    t.push_str(&format!("method = \"{METHOD}\"\n"));
    t.push_str(&format!("zlib_frames_reencoded = {}\n", meta.zlib_frames));
    if meta.udp.is_some() {
        t.push_str(&format!("udp_method = \"{UDP_METHOD}\"\n"));
    }
    t.push('\n');
    t.push_str("[sanitization.counts]\n");
    for (kind, count) in meta.counts {
        t.push_str(&format!("{kind} = {count}\n"));
    }
    t.push_str(&format!(
        "\n[tcp-frames]\nmin_samples = {}\nrecords = {}\ninput_records = {}\nexcluded_reason = \"{EXCLUDED_REASON}\"\n\n[tcp-frames.excluded]\n",
        meta.min_samples_tcp, meta.tcp_records, meta.input_records
    ));
    for (key, count) in meta.excluded {
        t.push_str(&format!("{key} = {count}\n"));
    }
    t.push_str(&format!(
        "\n[nmt]\nmin_samples = {}\nrecords = {}\n",
        meta.min_samples_nmt, meta.nmt_records
    ));
    if let Some((summary, options)) = meta.udp {
        let refs: Vec<String> = summary
            .session_refs
            .iter()
            .map(|r| format!("\"{r}\""))
            .collect();
        t.push_str(&format!(
            "\n[udp-packets]\nmin_samples = {}\nrecords = {}\nsessions = {}\nsession_refs = [{}]\nduplicate_flows = {}\njoin_window_ms = {}\ndescription = \"{UDP_PACKETS_DESCRIPTION}\"\nfields = \"{UDP_PACKETS_FIELDS}\"\n",
            options.min_samples_packets,
            summary.packets,
            summary.sessions,
            refs.join(", "),
            summary.duplicate_flows,
            JOIN_WINDOW_NS / 1_000_000,
        ));
        t.push_str(&format!(
            "\n[udp-bunches]\nmin_samples = {}\nrecords = {}\ndescription = \"{UDP_BUNCHES_DESCRIPTION}\"\nfields = \"{UDP_BUNCHES_FIELDS}\"\n\n[udp-bunches.roles]\n",
            options.min_samples_bunches, summary.bunches,
        ));
        for (role, count) in &summary.roles {
            t.push_str(&format!("{role} = {count}\n"));
        }
    }
    t
}

/// Writes all files; if one write fails, the ones already written are removed again.
pub(crate) fn write_all(out: &Path, files: &[(&str, String)]) -> Result<(), ConvertError> {
    let io = |source| ConvertError::Io {
        what: "output",
        source,
    };
    std::fs::create_dir_all(out).map_err(io)?;
    let mut written: Vec<PathBuf> = Vec::new();
    for (name, text) in files {
        let path = out.join(name);
        if let Err(e) = std::fs::write(&path, text.as_bytes()) {
            for p in &written {
                let _ = std::fs::remove_file(p);
            }
            let _ = std::fs::remove_file(&path);
            return Err(io(e));
        }
        written.push(path);
    }
    Ok(())
}

/// Comment line `convert-http` writes above its tables.
pub(crate) const HTTP_COMMENT: &str = "# Generated by `ro-pcap convert-http`; do not edit by hand.";

/// Comment line `convert-teleport` writes above its tables.
pub(crate) const TELEPORT_COMMENT: &str =
    "# Generated by `ro-pcap convert-teleport`; do not edit by hand.";

/// Comment line `convert-sio-chat` writes above its tables.
pub(crate) const SIO_CHAT_COMMENT: &str =
    "# Generated by `ro-pcap convert-sio-chat`; do not edit by hand.";

/// Comment line `convert-gate-text` writes above its tables.
pub(crate) const GATE_TEXT_COMMENT: &str =
    "# Generated by `ro-pcap convert-gate-text`; do not edit by hand.";

/// Comment line `convert-combat` writes at the top of a `fixtures.toml` it creates.
pub(crate) const COMBAT_COMMENT: &str =
    "# Generated by `ro-pcap convert-combat`; do not edit by hand.";

/// Comment line `convert-opens` writes above its tables.
pub(crate) const OPENS_COMMENT: &str =
    "# Generated by `ro-pcap convert-opens`; do not edit by hand.";

/// Comment line `convert-npc-updates` writes above its tables (P11-103).
pub(crate) const NPC_UPDATES_COMMENT: &str =
    "# Generated by `ro-pcap convert-npc-updates`; do not edit by hand.";

/// Comment line `convert-death` writes above its tables.
pub(crate) const DEATH_COMMENT: &str =
    "# Generated by `ro-pcap convert-death`; do not edit by hand.";

/// Comment line `convert-loot` writes above its tables.
pub(crate) const LOOT_COMMENT: &str = "# Generated by `ro-pcap convert-loot`; do not edit by hand.";

/// The roots of the tables [`fixtures_toml`] writes: `convert` writes them again, every other
/// part of the file belongs to another writer and is kept ([`side_tables`]).
const CONVERT_ROOTS: [&str; 5] = [
    "sanitization",
    "tcp-frames",
    "nmt",
    "udp-packets",
    "udp-bunches",
];

/// One writer's part of a `fixtures.toml` text: the tables under one root name (`[root]` and
/// `[root.<sub>]`) with the comment lines right above its first table (the writer's "Generated
/// by" line). Its lines may end in blank lines (the separator before the next part); rendering
/// drops them ([`push_lines`]).
struct Part<'a> {
    root: &'a str,
    lines: Vec<&'a str>,
}

/// A `fixtures.toml` text cut into its head (every line before the first table that is not right
/// above it: the comment lines and `build = ...` of the writer that created the file) and the
/// parts of its writers, in file order.
struct Layout<'a> {
    head: Vec<&'a str>,
    parts: Vec<Part<'a>>,
}

impl<'a> Layout<'a> {
    /// The lines of the last part, or the head before the first part.
    fn tail(&mut self) -> &mut Vec<&'a str> {
        match self.parts.last_mut() {
            Some(part) => &mut part.lines,
            None => &mut self.head,
        }
    }

    /// The text again: the head, then every part after one blank line, each without its
    /// trailing blank lines, every line ending with one newline.
    fn render(&self) -> String {
        let mut text = String::new();
        push_lines(&mut text, &self.head);
        for part in &self.parts {
            if !text.is_empty() {
                text.push('\n');
            }
            push_lines(&mut text, &part.lines);
        }
        text
    }
}

/// The root name of the table a line opens (`udp-death` for `[udp-death.sanitization]`), if it
/// opens one. The writers write every value on one line, so only a table header starts with `[`.
fn table_root(line: &str) -> Option<&str> {
    let name = line.trim().strip_prefix('[')?.strip_suffix(']')?;
    name.split('.').next().map(str::trim)
}

/// Cuts `text` into its head and its writers' parts (see [`Layout`]). Comment lines right above
/// a table (no blank line between) belong to that table; a table under the root of the part
/// before it continues that part.
fn layout(text: &str) -> Layout<'_> {
    let mut layout = Layout {
        head: Vec::new(),
        parts: Vec::new(),
    };
    let mut comments: Vec<&str> = Vec::new();
    for line in text.lines() {
        if let Some(root) = table_root(line) {
            match layout.parts.last_mut() {
                Some(part) if part.root == root => {
                    part.lines.append(&mut comments);
                    part.lines.push(line);
                }
                _ => {
                    let mut lines = std::mem::take(&mut comments);
                    lines.push(line);
                    layout.parts.push(Part { root, lines });
                }
            }
        } else if line.trim_start().starts_with('#') {
            comments.push(line);
        } else {
            let tail = layout.tail();
            tail.append(&mut comments);
            tail.push(line);
        }
    }
    layout.tail().append(&mut comments);
    layout
}

/// Appends `lines` up to the last one that is not blank, each with its newline.
fn push_lines(text: &mut String, lines: &[&str]) {
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    for line in lines.iter().take(end) {
        text.push_str(line);
        text.push('\n');
    }
}

/// `text` with the part of the writer of the tables `root` (`[root]`, `[root.<sub>]` and the
/// comment line right above them) replaced by `part` in place: every other writer's part keeps
/// its place and its bytes, whichever writer runs later, so a file is a fixed point of each of its
/// writers. Without tables of `root` the part is appended. `part` is the writer's text, its
/// leading blank line optional; one blank line separates the parts.
pub(crate) fn put_part(text: &str, root: &str, part: &str) -> String {
    put_part_among(text, root, part, |_| false)
}

/// [`put_part`], except that without tables of `root` the part goes among its siblings (the parts
/// whose root `sibling` accepts) in the order of the root names: before the first sibling whose
/// root sorts after `root`, else after the last sibling, else at the end.
pub(crate) fn put_part_among(
    text: &str,
    root: &str,
    part: &str,
    sibling: impl Fn(&str) -> bool,
) -> String {
    let Layout { head, parts } = layout(text);
    let at = parts
        .iter()
        .position(|p| p.root == root)
        .or_else(|| parts.iter().position(|p| sibling(p.root) && p.root > root))
        .or_else(|| {
            parts
                .iter()
                .rposition(|p| sibling(p.root))
                .map(|last| last + 1)
        })
        .unwrap_or(parts.len());
    let mut new = Some(Part {
        root,
        lines: part.trim_start_matches('\n').lines().collect(),
    });
    let mut placed = Vec::with_capacity(parts.len() + 1);
    for (i, p) in parts.into_iter().enumerate() {
        if i == at {
            placed.extend(new.take());
        }
        if p.root != root {
            placed.push(p);
        }
    }
    placed.extend(new);
    Layout {
        head,
        parts: placed,
    }
    .render()
}

/// The parts of every other writer in `text` (each part whose root `convert` does not write,
/// [`CONVERT_ROOTS`]), in file order, each with a blank line before it; empty when there are
/// none. `convert` writes them after its own tables.
pub(crate) fn side_tables(text: &str) -> String {
    let mut kept = String::new();
    for part in layout(text)
        .parts
        .iter()
        .filter(|part| !CONVERT_ROOTS.contains(&part.root))
    {
        kept.push('\n');
        push_lines(&mut kept, &part.lines);
    }
    kept
}

/// Test support: the first line of `text` (1-based) that breaks the convention [`layout`] relies
/// on, with the rule it breaks; `None` when every line keeps it. The writers write every value as
/// one key-value on one line (so only a table header starts with `[`), every table header bare,
/// without a trailing comment (so [`table_root`] recognizes it), and their comment line directly
/// above their first table (so it belongs to their part, not to the part before it).
#[cfg(test)]
pub(crate) fn convention_broken(text: &str) -> Option<(usize, &'static str)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut after_a_table = false;
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') {
            if table_root(line).is_none() || trimmed.parse::<toml::Table>().is_err() {
                return Some((
                    i + 1,
                    "a line that starts with `[` is not a bare table header",
                ));
            }
            after_a_table = true;
        } else if trimmed.starts_with('#') {
            let apart = lines.get(i + 1).is_none_or(|next| next.trim().is_empty());
            if after_a_table && apart {
                return Some((
                    i + 1,
                    "a comment line after a table is not directly above a line",
                ));
            }
        } else if !matches!(trimmed.parse::<toml::Table>(), Ok(t) if t.len() == 1) {
            return Some((i + 1, "a line is not one key-value"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Generated by `ro-pcap convert`; do not edit by hand.\nbuild = \"b\"\n\n[nmt]\nmin_samples = 1\n\n# Generated by `ro-pcap convert-http`; do not edit by hand.\n[http]\nmin_samples = 2\n\n[http.excluded]\nx = 1\n\n# Generated by `ro-pcap convert-teleport`; do not edit by hand.\n[udp-teleport]\nmin_samples = 3\n\n[udp-teleport.counts]\nteleport_guid = 2\n\n# Generated by `ro-pcap convert-sio-chat`; do not edit by hand.\n[sio-chat]\nmin_samples = 4\n\n# Generated by `ro-pcap convert-gate-text`; do not edit by hand.\n[tcp-gate-text]\nmin_samples = 5\n\n[tcp-gate-text.sanitization]\nmethod = \"m\"\n";

    #[test]
    fn each_side_writer_owns_its_tables_and_its_comment_line() {
        // A part in the middle is replaced in place, its sub-table with it.
        let teleport = format!("\n{TELEPORT_COMMENT}\n[udp-teleport]\nmin_samples = 9\n");
        assert_eq!(
            put_part(TEXT, "udp-teleport", &teleport),
            TEXT.replace(
                "min_samples = 3\n\n[udp-teleport.counts]\nteleport_guid = 2\n",
                "min_samples = 9\n"
            )
        );
        // The first side writer's part, written again as it stands, keeps its sub-table and its
        // place before the others.
        let http = format!("\n{HTTP_COMMENT}\n[http]\nmin_samples = 2\n\n[http.excluded]\nx = 1\n");
        assert_eq!(put_part(TEXT, "http", &http), TEXT);
    }

    /// Three writers' parts after the head; the last writer's comment line is in no list.
    const THREE: &str = "# Generated by `ro-pcap convert-combat`; do not edit by hand.\nbuild = \"b\"\n\n# Generated by `ro-pcap convert-loot`; do not edit by hand.\n[udp-loot]\nmin_samples = 1\n\n[udp-loot.records_per_rpc]\nA = 1\n\n# Generated by `ro-pcap convert-death`; do not edit by hand.\n[udp-death]\nmin_samples = 2\n\n[udp-death.sanitization]\nnames = 2\n\n# Generated by `ro-pcap convert-later`; do not edit by hand.\n[udp-later]\nmin_samples = 3\n";

    /// The three parts of [`THREE`] as their writers write them: the first, the middle and the
    /// last one, whose comment line no list names.
    fn three_parts() -> [(&'static str, String); 3] {
        [
            (
                "udp-loot",
                format!("\n{LOOT_COMMENT}\n[udp-loot]\nmin_samples = 1\n\n[udp-loot.records_per_rpc]\nA = 1\n"),
            ),
            (
                "udp-death",
                format!(
                    "\n{DEATH_COMMENT}\n[udp-death]\nmin_samples = 2\n\n[udp-death.sanitization]\nnames = 2\n"
                ),
            ),
            (
                "udp-later",
                "\n# Generated by `ro-pcap convert-later`; do not edit by hand.\n[udp-later]\nmin_samples = 3\n"
                    .to_owned(),
            ),
        ]
    }

    #[test]
    fn a_writer_replaces_its_own_part_in_place() {
        let death = format!(
            "\n{DEATH_COMMENT}\n[udp-death]\nmin_samples = 5\n\n[udp-death.sanitization]\nnames = 4\n"
        );
        let expected = THREE.replace(
            "min_samples = 2\n\n[udp-death.sanitization]\nnames = 2\n",
            "min_samples = 5\n\n[udp-death.sanitization]\nnames = 4\n",
        );
        assert_ne!(expected, THREE);
        assert_eq!(put_part(THREE, "udp-death", &death), expected);
        // Each part written again as it stands leaves the file as it is.
        let parts = three_parts();
        for (root, part) in &parts {
            assert_eq!(put_part(THREE, root, part), THREE, "{root}");
        }
        // The old death part written into the new file gives the old file back.
        assert_eq!(put_part(&expected, "udp-death", &parts[1].1), THREE);
    }

    #[test]
    fn two_parts_of_one_root_become_one_at_the_place_of_the_first() {
        // Review M2: `[a]`, `[b]`, `[a.sub]` hold two parts of the root `a`. A rewrite of `a` puts
        // one part where the first was, with no duplicate, and keeps `[b]`.
        let text = "build = \"b\"\n\n[a]\nx = 1\n\n[b]\ny = 2\n\n[a.sub]\nz = 3\n";
        let roots: Vec<&str> = layout(text).parts.iter().map(|p| p.root).collect();
        assert_eq!(roots, ["a", "b", "a"]);
        assert_eq!(
            put_part(text, "a", "\n[a]\nx = 9\n\n[a.sub]\nz = 8\n"),
            "build = \"b\"\n\n[a]\nx = 9\n\n[a.sub]\nz = 8\n\n[b]\ny = 2\n"
        );
        // A rewrite of `b` leaves both parts of `a` where they are.
        assert_eq!(put_part(text, "b", "\n[b]\ny = 2\n"), text);
    }

    #[test]
    fn line_endings_and_blank_lines_between_parts_are_normalized() {
        // Review M2: a CRLF file, a file without its final newline and a file with several blank
        // lines between its parts come back from any writer's rewrite as the canonical text: LF,
        // one newline at the end, one blank line between parts.
        let crlf = THREE.replace('\n', "\r\n");
        let unterminated = THREE.trim_end_matches('\n').to_owned();
        let spread = THREE.replace("\n\n# Generated", "\n\n\n\n# Generated");
        for (what, text) in [
            ("CRLF", crlf),
            ("no final newline", unterminated),
            ("several blank lines", spread),
        ] {
            assert_ne!(text, THREE, "{what}");
            for (root, part) in &three_parts() {
                assert_eq!(put_part(&text, root, part), THREE, "{what}, {root}");
            }
        }
    }

    #[test]
    fn the_convention_the_parser_relies_on_is_checked() {
        // Review M3: what `layout` assumes of a file (see `convention_broken`). The writers' texts
        // keep it (each writer's own tables test checks its text too).
        for text in [TEXT, THREE] {
            assert_eq!(convention_broken(text), None);
        }
        // Each way to break it is found, and the parser then misreads the file as documented:
        // a header with a trailing comment is no header to it,
        let commented = "build = \"b\"\n\n[a] # x\nk = 1\n";
        assert_eq!(table_root("[a] # x"), None);
        assert!(layout(commented).parts.is_empty());
        assert_eq!(convention_broken(commented).map(|b| b.0), Some(3));
        // a value over several lines with a line that starts with `[` opens a table to it,
        let array = "build = \"b\"\n\n[a]\nk = [\n[1, 2]\n]\n";
        let roots: Vec<&str> = layout(array).parts.iter().map(|p| p.root).collect();
        assert_eq!(roots, ["a", "1, 2"]);
        assert_eq!(convention_broken(array).map(|b| b.0), Some(4));
        // and a comment line apart from its table belongs to the part before it.
        let apart = format!("build = \"b\"\n\n[a]\nk = 1\n\n{LOOT_COMMENT}\n\n[udp-loot]\nk = 2\n");
        let parts = layout(&apart).parts;
        assert_eq!(parts.len(), 2);
        assert!(parts[0].lines.contains(&LOOT_COMMENT));
        assert_eq!(parts[1].lines.first(), Some(&"[udp-loot]"));
        assert_eq!(convention_broken(&apart).map(|b| b.0), Some(6));
    }

    #[test]
    fn a_writer_without_tables_appends_its_part() {
        let opens = format!("\n{OPENS_COMMENT}\n[udp-opens]\nmin_samples = 6\n");
        let once = put_part(THREE, "udp-opens", &opens);
        assert_eq!(once, format!("{THREE}{opens}"));
        assert_eq!(put_part(&once, "udp-opens", &opens), once);
        // A root that only starts other tables' names owns nothing of them.
        assert_eq!(
            put_part(THREE, "udp", "\n[udp]\nx = 1\n"),
            format!("{THREE}\n[udp]\nx = 1\n")
        );
        // A file of its head alone, and a file without a head.
        assert_eq!(
            put_part("build = \"b\"\n", "udp-opens", &opens),
            format!("build = \"b\"\n{opens}")
        );
        assert_eq!(
            put_part("[x]\ny = 1\n", "udp-opens", &opens),
            format!("[x]\ny = 1\n{opens}")
        );
    }

    #[test]
    fn convert_keeps_the_tables_of_a_writer_no_list_names() {
        let later = "\n# Generated by `ro-pcap convert-later`; do not edit by hand.\n[udp-later]\nmin_samples = 6\n";
        let kept = side_tables(&format!("{TEXT}{later}"));
        assert!(kept.ends_with(later), "{kept}");
    }

    #[test]
    fn convert_keeps_the_tables_of_every_side_writer() {
        let kept = side_tables(TEXT);
        assert!(!kept.contains("[nmt]") && !kept.contains("build"));
        for (root, comment) in [
            ("http", HTTP_COMMENT),
            ("udp-teleport", TELEPORT_COMMENT),
            ("sio-chat", SIO_CHAT_COMMENT),
            ("tcp-gate-text", GATE_TEXT_COMMENT),
        ] {
            assert!(kept.contains(comment), "{root}");
            assert!(kept.contains(&format!("[{root}]")), "{root}");
        }
        // In their order, byte for byte.
        let from_http = TEXT.find(&format!("\n{HTTP_COMMENT}")).unwrap();
        assert_eq!(kept, TEXT[from_http..]);
        let joined = format!("build = \"b\"\n{kept}");
        let table: toml::Table = joined.parse().unwrap();
        assert_eq!(table["udp-teleport"]["min_samples"].as_integer(), Some(3));
        assert_eq!(table["sio-chat"]["min_samples"].as_integer(), Some(4));
        assert_eq!(table["tcp-gate-text"]["min_samples"].as_integer(), Some(5));
        assert_eq!(side_tables("build = \"b\"\n[nmt]\nmin_samples = 1\n"), "");
    }

    #[test]
    fn convert_writes_exactly_the_tables_of_its_roots() {
        let (excluded, counts) = (BTreeMap::new(), BTreeMap::new());
        let summary = UdpSummary::default();
        let options = UdpOptions::brief(Vec::new(), PathBuf::new());
        for (udp, roots) in [(None, 3), (Some((&summary, &options)), 5)] {
            let text = fixtures_toml(&Meta {
                build: "b",
                tcp_records: 1,
                input_records: 1,
                excluded: &excluded,
                nmt_records: 1,
                min_samples_tcp: 1,
                min_samples_nmt: 1,
                zlib_frames: 0,
                counts: &counts,
                udp,
            });
            let written: Vec<&str> = layout(&text).parts.iter().map(|p| p.root).collect();
            assert_eq!(written, CONVERT_ROOTS[..roots]);
            assert_eq!(side_tables(&text), "");
            assert_eq!(convention_broken(&text), None);
        }
    }
}
