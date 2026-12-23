//! Reading the prototype's `frames.jsonl` and `nmt-corpus.jsonl`.
//!
//! Errors carry the file, the line number and a fixed reason; never a value from the data.

use crate::ConvertError;
use serde_json::Value;
use std::path::Path;

/// One TCP frame with a decrypted payload, as read.
pub(crate) struct TcpRecord {
    pub(crate) c2s: bool,
    pub(crate) opcode: u8,
    pub(crate) payload: Vec<u8>,
    pub(crate) source_ref: String,
    pub(crate) frame: u64,
}

/// One NMT record, as read.
pub(crate) struct NmtRecord {
    pub(crate) name: String,
    pub(crate) index: u8,
    pub(crate) bits: usize,
    pub(crate) bytes: Vec<u8>,
    pub(crate) source_ref: String,
}

/// What `frames.jsonl` holds.
pub(crate) struct Frames {
    pub(crate) tcp_total: usize,
    pub(crate) udp_total: usize,
    pub(crate) tcp: Vec<TcpRecord>,
}

fn bad(file: &'static str, line: usize, reason: &'static str) -> ConvertError {
    ConvertError::BadRecord { file, line, reason }
}

fn read_lines(path: &Path, file: &'static str) -> Result<Vec<(usize, Value)>, ConvertError> {
    let bytes = std::fs::read(path).map_err(|source| ConvertError::Io { what: file, source })?;
    let text = String::from_utf8(bytes).map_err(|_| bad(file, 0, "not valid UTF-8"))?;
    let mut rows = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let number = i.saturating_add(1);
        let value = serde_json::from_str(line).map_err(|_| bad(file, number, "not valid JSON"))?;
        rows.push((number, value));
    }
    Ok(rows)
}

fn str_field<'a>(
    v: &'a Value,
    key: &str,
    file: &'static str,
    line: usize,
) -> Result<&'a str, ConvertError> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(file, line, "missing text field"))
}

fn u64_field(v: &Value, key: &str, file: &'static str, line: usize) -> Result<u64, ConvertError> {
    v.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| bad(file, line, "missing number field"))
}

/// `<pcap file name>#<frame>`: no directory part, so no machine path ends up in a fixture.
fn source_ref(v: &Value, file: &'static str, line: usize) -> Result<String, ConvertError> {
    let pcap = str_field(v, "pcap", file, line)?;
    let name = pcap.rsplit(['/', '\\']).next().unwrap_or(pcap);
    let frame = u64_field(v, "frame", file, line)?;
    Ok(format!("{name}#{frame}"))
}

fn decode_hex(text: &str, file: &'static str, line: usize) -> Result<Vec<u8>, ConvertError> {
    hex::decode(text).map_err(|_| bad(file, line, "not valid hex"))
}

pub(crate) fn read_frames(path: &Path) -> Result<Frames, ConvertError> {
    const FILE: &str = "frames.jsonl";
    let mut frames = Frames {
        tcp_total: 0,
        udp_total: 0,
        tcp: Vec::new(),
    };
    for (line, v) in read_lines(path, FILE)? {
        match str_field(&v, "proto", FILE, line)? {
            "UDP" => {
                frames.udp_total += 1;
                continue;
            }
            "TCP" => frames.tcp_total += 1,
            _ => continue,
        }
        let hex_text = str_field(&v, "plaintext_hex", FILE, line)?;
        if hex_text.is_empty() {
            continue;
        }
        let payload = decode_hex(hex_text, FILE, line)?;
        let opcode = *payload
            .first()
            .ok_or_else(|| bad(FILE, line, "empty payload"))?;
        if u64::from(opcode) != u64_field(&v, "plain_opcode", FILE, line)? {
            return Err(bad(
                FILE,
                line,
                "plain_opcode differs from the first payload byte",
            ));
        }
        let c2s = match str_field(&v, "direction", FILE, line)? {
            "c2s" => true,
            "s2c" => false,
            _ => return Err(bad(FILE, line, "direction is neither c2s nor s2c")),
        };
        frames.tcp.push(TcpRecord {
            c2s,
            opcode,
            payload,
            source_ref: source_ref(&v, FILE, line)?,
            frame: u64_field(&v, "frame", FILE, line)?,
        });
    }
    Ok(frames)
}

pub(crate) fn read_nmt(path: &Path) -> Result<Vec<NmtRecord>, ConvertError> {
    const FILE: &str = "nmt-corpus.jsonl";
    let mut out = Vec::new();
    for (line, v) in read_lines(path, FILE)? {
        let bytes = decode_hex(str_field(&v, "body_hex_full", FILE, line)?, FILE, line)?;
        let bits = usize::try_from(u64_field(&v, "body_bits_full", FILE, line)?)
            .map_err(|_| bad(FILE, line, "bit count too large"))?;
        if bits > bytes.len().saturating_mul(8) {
            return Err(bad(FILE, line, "bit count exceeds the body"));
        }
        out.push(NmtRecord {
            name: str_field(&v, "nmt_name", FILE, line)?.to_owned(),
            index: u8::try_from(u64_field(&v, "nmt_index", FILE, line)?)
                .map_err(|_| bad(FILE, line, "nmt_index is not a byte"))?,
            bits,
            bytes,
            source_ref: source_ref(&v, FILE, line)?,
        });
    }
    Ok(out)
}
