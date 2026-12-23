//! The conversion: read, verify, sanitize, prove, then write (nothing is written on failure).

use crate::fixture::valid_name;
use crate::guard::check_input_path;
use crate::input::{self, NmtRecord, TcpRecord};
use crate::output::{self, Meta, NmtRow, TcpRow};
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::tcp::Dir;
use crate::sanitize::{LayoutError, Sanitizer, Sweeper, nmt, tcp};
use crate::udp::{self, UdpOptions, UdpSummary};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `tcp-frames.min_samples`: frames the Node prototype can decode (`docs/tcp-field-matrix.md`).
pub const MIN_SAMPLES_TCP: usize = 948;
/// `nmt.min_samples`: the whole NMT corpus.
pub const MIN_SAMPLES_NMT: usize = 29;

/// Frames that are not packets: cipher-sync noise from a mid-stream resynchronization.
/// Source: the prototype's `docs/pcap-tcp-byte-truth.md` ("High-byte opcodes ... are cipher-sync
/// noise from mid-stream resync drift ... not real opcodes"), which names exactly these
/// (direction, opcode) pairs. The field matrix has no layout for any of them, so none is among
/// the 948 decodable frames. Their plaintext might still be recoverable and might carry
/// identity data, and they are no golden sample, so they are not written.
const CIPHER_SYNC_NOISE: &[(Dir, u8)] = &[
    (Dir::C2s, 0x45),
    (Dir::C2s, 0x56),
    (Dir::C2s, 0x73),
    (Dir::C2s, 0x96),
    (Dir::C2s, 0xab),
    (Dir::C2s, 0xc4),
    (Dir::C2s, 0xdf),
    (Dir::C2s, 0xf4),
    (Dir::S2c, 0x3e),
    (Dir::S2c, 0x62),
    (Dir::S2c, 0x70),
    (Dir::S2c, 0x96),
];

fn is_noise(record: &TcpRecord) -> bool {
    let dir = if record.c2s { Dir::C2s } else { Dir::S2c };
    CIPHER_SYNC_NOISE.contains(&(dir, record.opcode))
}

/// Opcode of the zlib envelope (`PAYLOAD_REFRAME_ZLIB`).
pub(crate) const OPCODE_ZLIB: u8 = 0x04;
/// Bytes before the zlib stream: opcode and the u16 inflated length.
pub(crate) const ZLIB_HEADER: usize = 3;

/// Record counts the input is expected to have; any difference stops the conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedCounts {
    /// TCP frames in `frames.jsonl`.
    pub tcp: usize,
    /// UDP frames in `frames.jsonl`.
    pub udp: usize,
    /// TCP frames with a non-empty `plaintext_hex`.
    pub written: usize,
    /// Of those, frames excluded as cipher-sync noise.
    pub excluded: usize,
    /// Records of `nmt-corpus.jsonl`.
    pub nmt: usize,
}

impl ExpectedCounts {
    /// The numbers of the Task 16 brief for the 2026-12-04 inputs.
    pub const BRIEF: Self = Self {
        tcp: 1048,
        udp: 9694,
        written: 1042,
        excluded: 51,
        nmt: 29,
    };
}

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct ConvertOptions {
    /// `frames.jsonl`.
    pub frames: PathBuf,
    /// `nmt-corpus.jsonl`.
    pub nmt: PathBuf,
    /// Build label, a single path component such as `2026-12-04`.
    pub build: String,
    /// Output directory.
    pub out: PathBuf,
    /// Counts to verify against the input, if any.
    pub expected: Option<ExpectedCounts>,
    /// Written as `tcp-frames.min_samples`.
    pub min_samples_tcp: usize,
    /// Written as `nmt.min_samples`.
    pub min_samples_nmt: usize,
    /// The UDP fixtures to build as well; `None` writes no UDP fixture.
    pub udp: Option<UdpOptions>,
}

impl ConvertOptions {
    /// The brief's settings: counts verified, `min_samples` 948 and 29.
    #[must_use]
    pub fn brief(frames: PathBuf, nmt: PathBuf, build: String, out: PathBuf) -> Self {
        Self {
            frames,
            nmt,
            build,
            out,
            expected: Some(ExpectedCounts::BRIEF),
            min_samples_tcp: MIN_SAMPLES_TCP,
            min_samples_nmt: MIN_SAMPLES_NMT,
            udp: None,
        }
    }

    /// Adds the UDP fixtures with the brief's settings ([`UdpOptions::brief`]).
    #[must_use]
    pub fn with_udp(mut self, captures: Vec<PathBuf>, data: PathBuf) -> Self {
        self.udp = Some(UdpOptions::brief(captures, data));
        self
    }
}

/// What a successful conversion wrote.
#[derive(Debug, Clone)]
pub struct ConvertSummary {
    /// Records of `tcp-frames.jsonl`.
    pub tcp_written: usize,
    /// Records of `nmt.jsonl`.
    pub nmt_written: usize,
    /// Compressed frames whose original recompression matched byte for byte.
    pub zlib_frames: usize,
    /// Excluded frames per `<dir>_<opcode>`.
    pub excluded: BTreeMap<String, usize>,
    /// Replacements per kind (kinds and counts only, never values).
    pub counts: BTreeMap<&'static str, usize>,
    /// The UDP fixtures, if they were built.
    pub udp: Option<UdpSummary>,
}

/// Why a conversion stopped. No variant carries a value from the input data.
#[derive(Debug, thiserror::Error)]
pub enum ConvertError {
    /// The input path is under `captures` or names a `session-keys` file (R-SEC-1).
    #[error("input refused: {reason}")]
    ForbiddenInput {
        /// Which rule matched.
        reason: &'static str,
    },
    /// A file operation failed.
    #[error("cannot access {what}")]
    Io {
        /// Which file.
        what: &'static str,
        /// Cause.
        #[source]
        source: std::io::Error,
    },
    /// A record does not have the expected shape.
    #[error("{file} line {line}: {reason}")]
    BadRecord {
        /// Input file.
        file: &'static str,
        /// 1-based line, 0 for the whole file.
        line: usize,
        /// Fixed reason.
        reason: &'static str,
    },
    /// The build label is not a single safe path component.
    #[error("invalid build label")]
    BadBuild,
    /// The input has a different number of records than expected.
    #[error("{what}: expected {expected}, found {actual}")]
    CountMismatch {
        /// Which count.
        what: &'static str,
        /// Expected.
        expected: usize,
        /// Found.
        actual: usize,
    },
    /// Fewer records than the `min_samples` to be written.
    #[error("{what}: {records} records, fewer than min_samples {min_samples}")]
    TooFewSamples {
        /// Which fixture.
        what: &'static str,
        /// Records found.
        records: usize,
        /// Required minimum.
        min_samples: usize,
    },
    /// `min_samples` of zero would guard nothing.
    #[error("min_samples must be positive")]
    ZeroMinSamples,
    /// Recompressing the original inner bytes did not reproduce the frame.
    #[error("frame {frame}: stock zlib level 6 does not reproduce the captured stream")]
    ZlibNotReproducible {
        /// Frame number in the pcap.
        frame: u64,
    },
    /// A frame or NMT body lacks a field the sanitizer needs.
    #[error("{source_ref}: {reason}")]
    Layout {
        /// `<pcap file>#<frame>`.
        source_ref: String,
        /// Fixed reason.
        reason: &'static str,
    },
    /// The compressor failed.
    #[error("zlib failure: {0}")]
    Zlib(#[from] ro_zlib::ZlibError),
    /// The output still contains originals or token patterns (counts per kind only).
    #[error("sanitization check failed: originals {originals:?}, token patterns {tokens:?}")]
    Leak {
        /// Originals still present, per kind.
        originals: Vec<(&'static str, usize)>,
        /// Token patterns still present, per kind.
        tokens: Vec<(&'static str, usize)>,
    },
    /// Serializing a row failed.
    #[error("cannot render the output")]
    Render,
}

/// A frame being worked on: the message is the inflated inner message for compressed frames.
struct Work {
    dir: Dir,
    message: Vec<u8>,
    /// The message as captured; only used to prove which bytes changed, never written.
    captured: Vec<u8>,
    zlib: bool,
}

fn layout(source_ref: &str) -> impl Fn(LayoutError) -> ConvertError + '_ {
    move |e| ConvertError::Layout {
        source_ref: source_ref.to_owned(),
        reason: e.0,
    }
}

fn open(record: &TcpRecord) -> Result<Work, ConvertError> {
    let dir = if record.c2s { Dir::C2s } else { Dir::S2c };
    if record.opcode != OPCODE_ZLIB {
        return Ok(Work {
            dir,
            message: record.payload.clone(),
            captured: record.payload.clone(),
            zlib: false,
        });
    }
    let reject = || ConvertError::Layout {
        source_ref: record.source_ref.clone(),
        reason: "compressed frame header or stream is invalid",
    };
    let header = record.payload.get(..ZLIB_HEADER).ok_or_else(reject)?;
    let inflated_len = usize::from(u16::from_le_bytes([header[1], header[2]]));
    let stream = record.payload.get(ZLIB_HEADER..).ok_or_else(reject)?;
    let inner = ro_zlib::decompress(stream, inflated_len).map_err(|_| reject())?;
    // The oracle check: stock zlib must reproduce the captured stream from the original bytes.
    if ro_zlib::compress_level6(&inner)? != stream {
        return Err(ConvertError::ZlibNotReproducible {
            frame: record.frame,
        });
    }
    Ok(Work {
        dir,
        captured: inner.clone(),
        message: inner,
        zlib: true,
    })
}

fn close(work: &Work) -> Result<Vec<u8>, ConvertError> {
    if !work.zlib {
        return Ok(work.message.clone());
    }
    let len = u16::try_from(work.message.len()).map_err(|_| ConvertError::Render)?;
    let mut payload = vec![OPCODE_ZLIB];
    payload.extend(len.to_le_bytes());
    payload.extend(ro_zlib::compress_level6(&work.message)?);
    Ok(payload)
}

/// The changed bytes of a message must lie inside the identity fields its layout names. A
/// message without a layout may change only where the token net or the sweep of a known
/// original acted. Anything else means the sanitizer touched data it should not have.
fn prove_only_identity_bytes_changed(
    work: &Work,
    outcome: &tcp::Outcome,
    swept: &[(usize, usize)],
) -> Result<(), LayoutError> {
    let inside = |i: usize, ranges: &[(usize, usize)]| ranges.iter().any(|r| r.0 <= i && i < r.1);
    for (i, (a, b)) in work.captured.iter().zip(&work.message).enumerate() {
        if a == b {
            continue;
        }
        let allowed = if outcome.parsed {
            inside(i, &outcome.identity)
        } else {
            inside(i, &outcome.net) || inside(i, swept)
        };
        if !allowed {
            return Err(LayoutError("changed bytes outside the identity fields"));
        }
    }
    Ok(())
}

fn check_counts(
    expected: &ExpectedCounts,
    frames: &input::Frames,
    excluded: usize,
    nmt: &[NmtRecord],
) -> Result<(), ConvertError> {
    let pairs = [
        ("tcp frames", expected.tcp, frames.tcp_total),
        ("udp frames", expected.udp, frames.udp_total),
        (
            "tcp frames with a plaintext",
            expected.written,
            frames.tcp.len(),
        ),
        ("excluded noise frames", expected.excluded, excluded),
        ("nmt records", expected.nmt, nmt.len()),
    ];
    for (what, expected, actual) in pairs {
        if expected != actual {
            return Err(ConvertError::CountMismatch {
                what,
                expected,
                actual,
            });
        }
    }
    Ok(())
}

fn sanitize_nmt(
    sanitizer: &mut Sanitizer,
    records: &[NmtRecord],
) -> Result<Vec<Vec<u8>>, ConvertError> {
    let mut bodies = Vec::new();
    for r in records {
        let mut bytes = r.bytes.clone();
        nmt::sanitize_body(sanitizer, &r.name, r.index, &mut bytes, r.bits)
            .map_err(layout(&r.source_ref))?;
        bodies.push(bytes);
    }
    Ok(bodies)
}

/// Converts the prototype corpora into the sanitized golden fixtures of `options.out`.
///
/// Order of work: path guard, read, count check, verify that stock zlib reproduces every
/// compressed frame from its original bytes, sanitize everything in memory, scan the result for
/// every original and for token patterns, and only then write `tcp-frames.jsonl`, `nmt.jsonl`
/// and `fixtures.toml`. On any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`].
pub fn convert(options: &ConvertOptions) -> Result<ConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples_tcp == 0 || options.min_samples_nmt == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let frames_path = check_input_path(&options.frames)?;
    let nmt_path = check_input_path(&options.nmt)?;
    let mut frames = input::read_frames(&frames_path)?;
    let nmt_records = input::read_nmt(&nmt_path)?;
    let excluded_total = frames.tcp.iter().filter(|r| is_noise(r)).count();
    if let Some(expected) = &options.expected {
        check_counts(expected, &frames, excluded_total, &nmt_records)?;
    }
    let input_records = frames.tcp.len();
    let mut excluded: BTreeMap<String, usize> = BTreeMap::new();
    for r in frames.tcp.iter().filter(|r| is_noise(r)) {
        let dir = if r.c2s { "c2s" } else { "s2c" };
        *excluded
            .entry(format!("{dir}_0x{:02x}", r.opcode))
            .or_insert(0) += 1;
    }
    frames.tcp.retain(|r| !is_noise(r));
    for (what, records, min_samples) in [
        ("tcp-frames", frames.tcp.len(), options.min_samples_tcp),
        ("nmt", nmt_records.len(), options.min_samples_nmt),
    ] {
        if records < min_samples {
            return Err(ConvertError::TooFewSamples {
                what,
                records,
                min_samples,
            });
        }
    }

    let mut works = frames.tcp.iter().map(open).collect::<Result<Vec<_>, _>>()?;
    let zlib_frames = works.iter().filter(|w| w.zlib).count();

    let mut sanitizer = Sanitizer::new();
    let mut outcomes = Vec::with_capacity(works.len());
    for (work, record) in works.iter_mut().zip(&frames.tcp) {
        outcomes.push(
            tcp::sanitize_message(&mut sanitizer, work.dir, &mut work.message)
                .map_err(layout(&record.source_ref))?,
        );
    }
    let nmt_bodies = sanitize_nmt(&mut sanitizer, &nmt_records)?;
    let sweeper = Sweeper::new(&sanitizer);
    for ((work, outcome), record) in works.iter_mut().zip(&outcomes).zip(&frames.tcp) {
        let swept = sweeper.sweep(&mut sanitizer, &mut work.message);
        prove_only_identity_bytes_changed(work, outcome, &swept)
            .map_err(layout(&record.source_ref))?;
    }

    let udp_output = match &options.udp {
        Some(udp_options) => Some(udp::convert_udp(udp_options, &mut sanitizer)?),
        None => None,
    };

    let mut report = LeakReport::default();
    for o in udp_output.iter() {
        for buf in o.datagrams.iter().chain(&o.streams) {
            leak::scan(&sanitizer, buf, true, &mut report);
        }
    }
    let mut tcp_rows = Vec::with_capacity(works.len());
    let mut payloads = Vec::with_capacity(works.len());
    for work in &works {
        let payload = close(work)?;
        leak::scan(&sanitizer, &payload, false, &mut report);
        if work.zlib {
            leak::scan(&sanitizer, &work.message, false, &mut report);
        }
        payloads.push(payload);
    }
    for body in &nmt_bodies {
        leak::scan(&sanitizer, body, true, &mut report);
    }
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }

    for ((record, work), payload) in frames.tcp.iter().zip(&works).zip(payloads) {
        let dir = if work.dir == Dir::C2s { "c2s" } else { "s2c" };
        tcp_rows.push(TcpRow {
            dir,
            opcode: record.opcode,
            payload_hex: hex::encode(payload),
            source_ref: &record.source_ref,
        });
    }
    let nmt_rows: Vec<NmtRow<'_>> = nmt_records
        .iter()
        .zip(&nmt_bodies)
        .map(|(r, body)| NmtRow {
            name: &r.name,
            index: r.index,
            bits: r.bits,
            hex: hex::encode(body),
            source_ref: &r.source_ref,
        })
        .collect();

    let counts = sanitizer.counts().clone();
    let summary_excluded = excluded;
    let meta = Meta {
        build: &options.build,
        tcp_records: tcp_rows.len(),
        input_records,
        excluded: &summary_excluded,
        nmt_records: nmt_rows.len(),
        min_samples_tcp: options.min_samples_tcp,
        min_samples_nmt: options.min_samples_nmt,
        zlib_frames,
        counts: &counts,
        udp: udp_output
            .as_ref()
            .zip(options.udp.as_ref())
            .map(|(o, u)| (&o.summary, u)),
    };
    let mut files = vec![
        ("tcp-frames.jsonl", output::jsonl(&tcp_rows)?),
        ("nmt.jsonl", output::jsonl(&nmt_rows)?),
    ];
    if let Some(o) = &udp_output {
        files.push(("udp-packets.jsonl", output::jsonl(&o.packets)?));
        files.push(("udp-bunches.jsonl", output::jsonl(&o.bunches)?));
    }
    // The tables of every other writer (`convert-http`, `convert-teleport`, `convert-sio-chat`,
    // `convert-gate-text` and any later one) belong to it and are kept, in their order.
    let side_tables = other_writers_tables(&options.out)?;
    let mut fixtures_toml = output::fixtures_toml(&meta);
    fixtures_toml.push_str(&side_tables);
    files.push(("fixtures.toml", fixtures_toml));
    output::write_all(&options.out, &files)?;
    Ok(ConvertSummary {
        tcp_written: tcp_rows.len(),
        nmt_written: nmt_rows.len(),
        zlib_frames,
        excluded: summary_excluded,
        counts,
        udp: udp_output.map(|o| o.summary),
    })
}

/// The parts of every other writer in the `fixtures.toml` of `out` ([`output::side_tables`]), in
/// their order; empty when the file does not exist yet. Any other read error stops the
/// conversion: a file that cannot be read would otherwise lose every other writer's tables.
fn other_writers_tables(out: &Path) -> Result<String, ConvertError> {
    match std::fs::read_to_string(out.join("fixtures.toml")) {
        Ok(text) => Ok(output::side_tables(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(ConvertError::Io {
            what: "fixtures.toml",
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_fixtures_toml_counts_as_empty() {
        // Review M5 of the fixed-point fix: a missing file (or output directory) has no other
        // writer's tables; a file that cannot be read stops the conversion instead of losing
        // them.
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(other_writers_tables(dir.path()).unwrap(), "");
        assert_eq!(other_writers_tables(&dir.path().join("none")).unwrap(), "");
        let later = "\n# Generated by `ro-pcap convert-later`; do not edit by hand.\n[udp-later]\nmin_samples = 1\n";
        let file = dir.path().join("fixtures.toml");
        std::fs::write(
            &file,
            format!("build = \"b\"\n\n[nmt]\nmin_samples = 1\n{later}"),
        )
        .unwrap();
        assert_eq!(other_writers_tables(dir.path()).unwrap(), later);
        // Not UTF-8.
        std::fs::write(&file, b"build = \"\xff\"\n").unwrap();
        assert!(matches!(
            other_writers_tables(dir.path()),
            Err(ConvertError::Io {
                what: "fixtures.toml",
                ..
            })
        ));
        // A directory where the file should be.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join("fixtures.toml")).unwrap();
        assert!(matches!(
            other_writers_tables(other.path()),
            Err(ConvertError::Io {
                what: "fixtures.toml",
                ..
            })
        ));
    }
}
