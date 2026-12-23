//! `ro-pcap convert-sio-chat` (Phase 2 Task 34 step 3): the chat Socket.IO payloads of the client
//! and the official server as a sanitized golden fixture (`sio-chat.jsonl` and the `[sio-chat]`
//! tables of `fixtures.toml`).
//!
//! Inputs, read-only:
//! - proxy records (`--records`): the Node prototype's per-socket records of a proxied official
//!   session (`logs/pcap/chat-*.jsonl`, one JSON object per line with `dir`, `ev` and `args`); the
//!   prototype parsed each payload and wrote it again, so a number keeps its value but not its
//!   form (the client's `6.0` is written `6`), and the keys keep their order;
//! - development wire logs (`--wire-log`): `logs/wire.log.<date>` of this server with the real
//!   client, the `SIO-IN` lines of the `chat_auction` service (`json=` the payload as serde_json
//!   writes it again: keys sorted, a float stays a float). `SIO-OUT` lines are this server's own
//!   output, not evidence, and are not written.
//!
//! Kept: c2s `chatMessage`, `pmBlock` and `ClientRegistration`, s2c `chatMessage`. Each payload is
//! sanitized by an allow-list of its keys (R-SEC-1, K125): character ids (`IRP`, `RMP`,
//! `PlayerId`), clan ids (`clanID`, `channelId` other than -1 and 0) and chat text (`Message`) get
//! synthetic values of the same length and character class, character names (`PlayerName`) the
//! fixed-form name placeholder of their length (one original always maps to one value), the sender's address in `address` gets an IPv4
//! address of the documentation ranges (RFC 5737) and the port `50000 + n`; `MessageType` (a
//! number), `PlayerNation` and `isGM` (small whole numbers), `zoneID` (a zone number), `action`
//! `unblock` and the ids -1 and 0 stay. A payload with a key, a value type or a kept value outside
//! the allow-list is not written (counted by a fixed reason, never by input text). The keys keep
//! their order and the values their JSON type. Every written value is scanned for every original
//! and the token patterns before anything is written; originals shorter than the scan sees (under
//! three characters, numeric ids under six digits) are replaced by the allow-list all the same.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::guard::check_input_path;
use crate::output;
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::{Kind, Sanitizer};

/// Fewest payloads to write (the c2s lines of both inputs and the s2c lines of official session
/// 3).
pub const MIN_SAMPLES_SIO_CHAT: usize = 300;

/// The Socket.IO service of the chat (`catalog/socketio`).
const SERVICE: &str = "chat_auction";

/// The events kept, per direction.
const EVENTS: [(&str, &str); 4] = [
    ("c2s", "chatMessage"),
    ("c2s", "pmBlock"),
    ("c2s", "ClientRegistration"),
    ("s2c", "chatMessage"),
];

/// The `pmBlock` actions that stay (captured: `unblock`).
const KEPT_ACTIONS: [&str; 1] = ["unblock"];

/// Ids that are no identity: no clan, no channel.
const KEPT_IDS: [&str; 2] = ["-1", "0"];

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct SioChatConvertOptions {
    /// Proxy record files of the prototype (`logs/pcap/chat-*.jsonl`).
    pub records: Vec<PathBuf>,
    /// Development wire logs of this server (`logs/wire.log.<date>`).
    pub wire_logs: Vec<PathBuf>,
    /// Build label of the output directory, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `sio-chat.jsonl` is written there and the `[sio-chat]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest payloads to write.
    pub min_samples: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct SioChatConvertSummary {
    /// Payloads written.
    pub written: usize,
    /// Payloads of the kept events seen in the inputs.
    pub input_records: usize,
    /// Payloads not written, per reason.
    pub excluded: BTreeMap<String, usize>,
    /// Replacements per kind.
    pub counts: BTreeMap<&'static str, usize>,
}

/// A JSON object with its keys in their written order (serde_json's own map sorts them).
#[derive(Debug, Clone, PartialEq)]
struct Ordered(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = Ordered;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, Value>()? {
                    entries.push(entry);
                }
                Ok(Ordered(entries))
            }
        }
        d.deserialize_map(Entries)
    }
}

impl Ordered {
    /// The object as compact JSON, keys in their order.
    fn render(&self) -> Result<String, ConvertError> {
        let mut text = String::from("{");
        for (i, (key, value)) in self.0.iter().enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&serde_json::to_string(key).map_err(|_| ConvertError::Render)?);
            text.push(':');
            text.push_str(&serde_json::to_string(value).map_err(|_| ConvertError::Render)?);
        }
        text.push('}');
        Ok(text)
    }
}

/// An argument of a proxy record: the payload object, or anything else.
#[derive(Deserialize)]
#[serde(untagged)]
enum Arg {
    Object(Ordered),
    Other(
        #[expect(
            dead_code,
            reason = "read only to accept the record: such an argument is not a payload"
        )]
        Value,
    ),
}

/// One line of a proxy record file.
#[derive(Deserialize)]
struct ProxyLine {
    dir: String,
    ev: String,
    #[serde(default)]
    args: Vec<Arg>,
}

/// Where a payload comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Origin {
    /// A proxy record of an official session (the prototype).
    ProxyRecord,
    /// The development wire log of this server.
    WireLog,
}

/// A payload found in an input.
struct Found {
    origin: Origin,
    dir: &'static str,
    event: &'static str,
    payload: Result<Ordered, &'static str>,
    source_ref: String,
}

/// One fixture record.
#[derive(Serialize)]
struct Row<'a> {
    service: &'static str,
    dir: &'static str,
    event: &'static str,
    json: String,
    origin: Origin,
    source_ref: &'a str,
}

fn io(what: &'static str) -> impl Fn(std::io::Error) -> ConvertError {
    move |source| ConvertError::Io { what, source }
}

/// The kept event of a direction and name.
fn kept(dir: &str, event: &str) -> Option<(&'static str, &'static str)> {
    EVENTS
        .iter()
        .find(|(d, e)| *d == dir && *e == event)
        .copied()
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_records(path: &std::path::Path, found: &mut Vec<Found>) -> Result<(), ConvertError> {
    let file = check_input_path(path)?;
    let name = file_name(&file);
    let text = std::fs::read_to_string(&file).map_err(io("proxy records"))?;
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let record: ProxyLine =
            serde_json::from_str(line).map_err(|_| ConvertError::BadRecord {
                file: "proxy records",
                line: i.saturating_add(1),
                reason: "not a proxy record line",
            })?;
        let Some((dir, event)) = kept(&record.dir, &record.ev) else {
            continue;
        };
        let payload = match record.args.as_slice() {
            [Arg::Object(object)] => Ok(object.clone()),
            _ => Err("not_one_object"),
        };
        found.push(Found {
            origin: Origin::ProxyRecord,
            dir,
            event,
            payload,
            source_ref: format!("{name}:{}", i.saturating_add(1)),
        });
    }
    Ok(())
}

/// The value of `key=` in a wire log line, up to the next space.
fn wire_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let at = line.find(&format!(" {key}="))?;
    let rest = line.get(at + key.len() + 2..)?;
    Some(rest.split(' ').next().unwrap_or_default())
}

fn read_wire_log(
    path: &std::path::Path,
    found: &mut Vec<Found>,
    excluded: &mut BTreeMap<String, usize>,
) -> Result<(), ConvertError> {
    let file = check_input_path(path)?;
    let name = file_name(&file);
    let text = std::fs::read_to_string(&file).map_err(io("wire log"))?;
    for (i, line) in text.lines().enumerate() {
        let incoming = line.contains("[SIO-IN ");
        if !(incoming || line.contains("[SIO-OUT ")) {
            continue;
        }
        if wire_value(line, "service") != Some(SERVICE) {
            continue;
        }
        let dir = if incoming { "c2s" } else { "s2c" };
        let Some((dir, event)) = wire_value(line, "event").and_then(|e| kept(dir, e)) else {
            continue;
        };
        if !incoming {
            *excluded.entry("server_output".to_owned()).or_default() += 1;
            continue;
        }
        let payload = match line.find(" json=") {
            None => Err("no_payload"),
            Some(at) => line
                .get(at + " json=".len()..)
                .and_then(|rest| rest.trim_end().strip_suffix(']'))
                .and_then(|json| serde_json::from_str::<Ordered>(json).ok())
                .ok_or("not_an_object"),
        };
        found.push(Found {
            origin: Origin::WireLog,
            dir,
            event,
            payload,
            source_ref: format!("{name}:{}", i.saturating_add(1)),
        });
    }
    Ok(())
}

/// Why a payload is not written: fixed reasons, never input text (the reasons are committed in
/// `fixtures.toml`).
const UNKNOWN_KEY: &str = "unknown_key";
const UNEXPECTED_TYPE: &str = "unexpected_type";
const UNEXPECTED_VALUE: &str = "unexpected_value";
const DUPLICATE_KEY: &str = "duplicate_key";

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// The largest kept `PlayerNation` / `isGM` (small enum values).
const MAX_SMALL: u64 = 255;

/// The most digits a kept zone number has (`zoneID`; zone numbers are four digits).
const MAX_ZONE_DIGITS: usize = 6;

/// Port placeholders are this plus their number.
const PORT_BASE: usize = 50_000;

/// A kept value, if it has the expected form; otherwise the payload is not written.
fn kept_if(value: &Value, expected: bool) -> Result<Value, &'static str> {
    if expected {
        Ok(value.clone())
    } else {
        Err(UNEXPECTED_VALUE)
    }
}

/// A zone number as a digit string or a whole number.
fn is_zone_number(value: &Value) -> bool {
    match value {
        Value::String(text) => is_digits(text) && text.len() <= MAX_ZONE_DIGITS,
        Value::Number(n) => n
            .as_u64()
            .is_some_and(|v| v.to_string().len() <= MAX_ZONE_DIGITS),
        _ => false,
    }
}

/// A port placeholder numbered `n` from 1.
fn placeholder_port(n: usize) -> Option<Vec<u8>> {
    let port = n.checked_add(PORT_BASE)?;
    (port <= usize::from(u16::MAX)).then(|| port.to_string().into_bytes())
}

/// The synthetic value of a string.
fn replaced(sanitizer: &mut Sanitizer, text: &str, kind: Kind) -> Value {
    let made = sanitizer.replace(text.as_bytes(), kind);
    Value::String(String::from_utf8_lossy(&made).into_owned())
}

/// A decimal id as a string: kept when it is -1 or 0, else replaced (same digit count).
fn id_string(sanitizer: &mut Sanitizer, value: &Value, kind: Kind) -> Result<Value, &'static str> {
    match value {
        Value::String(text) if KEPT_IDS.contains(&text.as_str()) => Ok(value.clone()),
        Value::String(text) if is_digits(text) => Ok(replaced(sanitizer, text, kind)),
        _ => Err(UNEXPECTED_VALUE),
    }
}

/// A decimal id as a string or a number: kept when it is -1 or 0, else replaced in its type.
fn id_any(sanitizer: &mut Sanitizer, value: &Value, kind: Kind) -> Result<Value, &'static str> {
    match value {
        Value::Number(n) if n.as_i64().is_some_and(|v| v == -1 || v == 0) => Ok(value.clone()),
        Value::Number(n) if n.as_u64().is_some() => {
            let made = replaced(sanitizer, &n.to_string(), kind);
            made.as_str()
                .and_then(|t| t.parse::<u64>().ok())
                .map(Value::from)
                .ok_or(UNEXPECTED_VALUE)
        }
        _ => id_string(sanitizer, value, kind),
    }
}

/// A free text or a name: replaced (same length; a name in the fixed name form, any other text
/// with its character classes).
fn text(sanitizer: &mut Sanitizer, value: &Value, kind: Kind) -> Result<Value, &'static str> {
    match value {
        Value::String(text) => Ok(replaced(sanitizer, text, kind)),
        _ => Err(UNEXPECTED_TYPE),
    }
}

/// An IPv4 address of the documentation ranges (RFC 5737), numbered `n` from 1.
fn documentation_ipv4(n: usize) -> Option<Vec<u8>> {
    const RANGES: [&str; 3] = ["192.0.2.", "198.51.100.", "203.0.113."];
    let index = n.checked_sub(1)?;
    let prefix = RANGES.get(index / 254)?;
    Some(format!("{prefix}{}", index % 254 + 1).into_bytes())
}

/// `ip:port` (or a bare IPv4 address): the address and the port replaced.
fn address(sanitizer: &mut Sanitizer, value: &Value) -> Result<Value, &'static str> {
    let Value::String(text) = value else {
        return Err(UNEXPECTED_TYPE);
    };
    let (ip, port) = match text.rsplit_once(':') {
        Some((ip, port)) if is_digits(port) => (ip, Some(port)),
        _ => (text.as_str(), None),
    };
    let groups: Vec<&str> = ip.split('.').collect();
    if groups.len() != 4 || !groups.iter().all(|g| is_digits(g) && g.len() <= 3) {
        return Err(UNEXPECTED_VALUE);
    }
    let made = sanitizer
        .replace_fixed(ip.as_bytes(), Kind::IpAddress, documentation_ipv4)
        .ok_or(UNEXPECTED_VALUE)?;
    let made = String::from_utf8_lossy(&made).into_owned();
    Ok(Value::String(match port {
        Some(port) => {
            let port = sanitizer
                .replace_fixed(port.as_bytes(), Kind::Port, placeholder_port)
                .ok_or(UNEXPECTED_VALUE)?;
            format!("{made}:{}", String::from_utf8_lossy(&port))
        }
        None => made,
    }))
}

/// The sanitized payload, or why it is not written.
fn sanitize(
    sanitizer: &mut Sanitizer,
    dir: &str,
    event: &str,
    payload: &Ordered,
) -> Result<Ordered, &'static str> {
    let mut keys = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(payload.0.len());
    for (key, value) in &payload.0 {
        if !keys.insert(key.as_str()) {
            return Err(DUPLICATE_KEY);
        }
        let new = match (dir, event, key.as_str()) {
            ("c2s", "chatMessage", "IRP") => {
                let Value::Array(ids) = value else {
                    return Err(UNEXPECTED_TYPE);
                };
                let ids = ids
                    .iter()
                    .map(|id| id_string(sanitizer, id, Kind::CharacterId))
                    .collect::<Result<Vec<_>, _>>()?;
                Value::Array(ids)
            }
            ("c2s", "chatMessage", "RMP") | ("s2c", "chatMessage", "PlayerId") => {
                id_string(sanitizer, value, Kind::CharacterId)?
            }
            (_, "chatMessage", "Message") => text(sanitizer, value, Kind::ChatText)?,
            ("s2c", "chatMessage", "PlayerName") => text(sanitizer, value, Kind::PlayerName)?,
            ("s2c", "chatMessage", "channelId") | ("c2s", "ClientRegistration", "clanID") => {
                id_any(sanitizer, value, Kind::ClanId)?
            }
            ("s2c", "chatMessage", "address") => address(sanitizer, value)?,
            (_, "chatMessage", "MessageType") => kept_if(value, value.is_number())?,
            ("s2c", "chatMessage", "PlayerNation" | "isGM") => {
                kept_if(value, value.as_u64().is_some_and(|v| v <= MAX_SMALL))?
            }
            ("c2s", "ClientRegistration", "zoneID") => kept_if(value, is_zone_number(value))?,
            ("c2s", "pmBlock", "action") => match value.as_str() {
                Some(action) if KEPT_ACTIONS.contains(&action) => value.clone(),
                _ => return Err(UNEXPECTED_VALUE),
            },
            _ => return Err(UNKNOWN_KEY),
        };
        out.push((key.clone(), new));
    }
    Ok(Ordered(out))
}

/// Converts the inputs into `sio-chat.jsonl` and the `[sio-chat]` tables of `fixtures.toml`.
///
/// Order of work: path guard, read, sanitize in memory, scan the result for every original, and
/// only then write. On any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`].
pub fn convert_sio_chat(
    options: &SioChatConvertOptions,
) -> Result<SioChatConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let mut summary = SioChatConvertSummary::default();
    let mut found = Vec::new();
    let mut records = options.records.clone();
    records.sort();
    for path in &records {
        read_records(path, &mut found)?;
    }
    let mut logs = options.wire_logs.clone();
    logs.sort();
    for path in &logs {
        read_wire_log(path, &mut found, &mut summary.excluded)?;
    }
    summary.input_records = found.len() + summary.excluded.values().sum::<usize>();

    let mut sanitizer = Sanitizer::new();
    let mut written = Vec::new();
    // Every value written, one per line: what the leak scan reads. The keys are the allow-list's
    // names (a chat text such as `zone` is part of the key `zoneID`) and the other row fields are
    // constants and input file names, so they are not scanned.
    let mut values = String::new();
    for f in &found {
        let outcome = match &f.payload {
            Ok(payload) => sanitize(&mut sanitizer, f.dir, f.event, payload),
            Err(why) => Err(*why),
        };
        match outcome {
            Ok(payload) => {
                for (_, value) in &payload.0 {
                    values
                        .push_str(&serde_json::to_string(value).map_err(|_| ConvertError::Render)?);
                    values.push('\n');
                }
                written.push((f, payload.render()?));
            }
            Err(why) => *summary.excluded.entry(why.to_owned()).or_default() += 1,
        }
    }
    if written.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "sio-chat",
            records: written.len(),
            min_samples: options.min_samples,
        });
    }
    let rows: Vec<Row<'_>> = written
        .into_iter()
        .map(|(f, json)| Row {
            service: SERVICE,
            dir: f.dir,
            event: f.event,
            json,
            origin: f.origin,
            source_ref: &f.source_ref,
        })
        .collect();
    let jsonl = output::jsonl(&rows)?;
    let mut report = LeakReport::default();
    leak::scan(&sanitizer, values.as_bytes(), false, &mut report);
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    summary.written = rows.len();
    summary.counts = sanitizer.counts().clone();

    let existing = match std::fs::read_to_string(options.out.join("fixtures.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            format!("build = \"{}\"\n", options.build)
        }
        Err(e) => return Err(io("fixtures.toml")(e)),
    };
    let toml = output::put_part(
        &existing,
        "sio-chat",
        &sio_chat_tables(&summary, options.min_samples),
    );
    output::write_all(
        &options.out,
        &[("sio-chat.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

const DESCRIPTION: &str = "The chat Socket.IO payloads (service chat_auction) of c2s chatMessage, pmBlock and ClientRegistration and of s2c chatMessage, in input order. proxy_record: the Node prototype's records of the proxied official session 3 (docs/phase-2/official-session.md S3.1, S3.5; logs/pcap/chat-*.jsonl of the prototype): the client's and the official server's payloads as the prototype parsed and wrote them again (key order kept; a number keeps its value, not its form: the client's 6.0 is written 6). wire_log: this server's development wire log of 2026-12-10 with the real client (docs/phase-2/blockers.md R-08), the SIO-IN payloads as serde_json writes them again (keys sorted, a float stays a float: MessageType 1.0).";

const FIELDS: &str = "service: chat_auction. dir: c2s or s2c. event: the Socket.IO event name. json: the sanitized payload as JSON text (keys in their order, values in their JSON type). origin: proxy_record or wire_log. source_ref: <input file name>:<line>.";

const EXCLUDED_REASON: &str = "server_output: a SIO-OUT line of the wire log (this server's own output, not evidence). no_payload: a wire log line without the payload. not_one_object / not_an_object: the payload is not one JSON object. unknown_key, unexpected_type, unexpected_value, duplicate_key: the payload is outside the sanitizer's allow-list (a key, a value type or a kept value) and is not written.";

const METHOD: &str = "Each payload was sanitized in memory by an allow-list of its keys with the sanitizer of the other fixtures: character ids (IRP, RMP, PlayerId), clan ids (clanID, channelId; -1 and 0 stay), character names (PlayerName) got the fixed-form name placeholder of its byte length, n, then x up to the length, then the number of the distinct name in decimal, which keeps the length and nothing else of the name (no letter case, digit, separator or non-ASCII byte; Phase 3 Task 26 fix round 3), and chat text (Message) a synthetic value of the same length and character class, one original always mapping to one value; the sender's address in address got an IPv4 address of the documentation ranges (RFC 5737) and the port 50000 + n (n numbers the distinct originals). MessageType (a number), PlayerNation and isGM (small whole numbers), zoneID (a zone number) and the pmBlock action unblock stay; a payload whose kept value has another form is not written. Every written value was scanned for every replaced original and for the token patterns (the keys are the allow-list's names); originals shorter than the scan sees (under three characters, numeric ids under six digits) are replaced by the allow-list all the same. The originals are not stored anywhere.";

fn sio_chat_tables(summary: &SioChatConvertSummary, min_samples: usize) -> String {
    let mut t = format!("\n{}\n[sio-chat]\n", output::SIO_CHAT_COMMENT);
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.written));
    t.push_str(&format!("input_records = {}\n", summary.input_records));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!("excluded_reason = \"{EXCLUDED_REASON}\"\n"));
    t.push_str("\n[sio-chat.excluded]\n");
    for (why, n) in &summary.excluded {
        t.push_str(&format!("{why} = {n}\n"));
    }
    t.push_str(&format!(
        "\n[sio-chat.sanitization]\nmethod = \"{METHOD}\"\n"
    ));
    t.push_str("\n[sio-chat.sanitization.counts]\n");
    for (kind, n) in &summary.counts {
        t.push_str(&format!("{kind} = {n}\n"));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDS: &str = concat!(
        r#"{"ts":1,"dir":"c2s","sid":"s1","ev":"ClientRegistration","args":[{"clanID":"4321","zoneID":"7000"}]}"#,
        "\n",
        r#"{"ts":2,"dir":"c2s","sid":"s1","ev":"chatMessage","args":[{"IRP":["765432","765433"],"Message":"merhaba dunya","MessageType":1}]}"#,
        "\n",
        r#"{"ts":3,"dir":"s2c","sid":"s1","ev":"chatMessage","args":[{"PlayerId":"765433","PlayerName":"Zorblaxor","PlayerNation":2,"channelId":"0","isGM":0,"MessageType":2,"Message":"çok güzel","address":"10.20.30.40:50123"}]}"#,
        "\n",
        r#"{"ts":4,"dir":"c2s","sid":"s1","ev":"chatMessage","args":[{"Message":"psst","MessageType":6,"RMP":"765433"}]}"#,
        "\n",
        r#"{"ts":5,"dir":"c2s","sid":"s1","ev":"pmBlock","args":[{}]}"#,
        "\n",
        r#"{"ts":6,"dir":"c2s","sid":"s1","ev":"pmBlock","args":[{"action":"unblock"}]}"#,
        "\n",
        r#"{"ts":7,"dir":"c2s","sid":"s1","ev":"pazarMessage","args":[{"MessageType":1}]}"#,
        "\n",
        r#"{"ts":8,"dir":"c2s","sid":"s1","ev":"chatMessage","args":[{"Message":"x","MessageType":8,"Secret":"Zorblaxor"}]}"#,
        "\n",
    );

    const WIRE: &str = concat!(
        "2026-12-10 19:01:14.479 [SIO-IN rec=socketio:chat_auction.c2s.client_registration impl=stub phase=2 peer=sid:A outcome=handled service=chat_auction event=ClientRegistration len=31 json={\"clanID\":\"-1\",\"zoneID\":\"7000\"}]\n",
        "2026-12-10 19:01:15.000 [SIO-IN rec=socketio:chat_auction.c2s.chat_message impl=stub phase=2 peer=sid:A outcome=handled service=chat_auction event=chatMessage len=50 json={\"IRP\":[\"765432\"],\"Message\":\"selam\",\"MessageType\":1.0}]\n",
        "2026-12-10 19:01:16.000 [SIO-OUT rec=socketio:chat_auction.s2c.chat_message_out impl=stub phase=2 peer=sid:A outcome=sent service=chat_auction event=chatMessage len=9 json={\"PlayerId\":\"1\"}]\n",
        "2026-12-10 19:01:17.000 [SIO-IN rec=? impl=unknown phase=? peer=sid:A outcome=ignored redacted=true service=chat_auction event=pmBlock len=2]\n",
        "2026-12-10 19:01:18.000 [SIO-IN rec=socketio:clan.c2s.get_server impl=stub phase=6 peer=sid:B outcome=handled service=clan event=get-server len=2 json={}]\n",
        "2026-12-10 19:01:19.000 something else\n",
    );

    fn run() -> (tempfile::TempDir, SioChatConvertSummary, Vec<Value>, String) {
        let dir = tempfile::tempdir().unwrap();
        let records = dir.path().join("chat-1.jsonl");
        std::fs::write(&records, RECORDS).unwrap();
        let wire = dir.path().join("wire.log.2026-12-10");
        std::fs::write(&wire, WIRE).unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            out.join("fixtures.toml"),
            "build = \"b\"\n\n[nmt]\nmin_samples = 1\n",
        )
        .unwrap();
        let summary = convert_sio_chat(&SioChatConvertOptions {
            records: vec![records],
            wire_logs: vec![wire],
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 1,
        })
        .unwrap();
        let jsonl = std::fs::read_to_string(out.join("sio-chat.jsonl")).unwrap();
        let rows = jsonl
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let toml = std::fs::read_to_string(out.join("fixtures.toml")).unwrap();
        assert_eq!(output::convention_broken(&toml), None);
        (dir, summary, rows, toml)
    }

    #[test]
    fn identities_and_text_are_replaced_and_shapes_kept() {
        let (_dir, summary, rows, toml) = run();
        assert_eq!(summary.written, 8);
        assert_eq!(summary.input_records, 11);
        assert_eq!(summary.excluded["unknown_key"], 1);
        assert_eq!(summary.excluded["server_output"], 1);
        assert_eq!(summary.excluded["no_payload"], 1);
        let all: String = rows.iter().map(|r| r.to_string()).collect();
        for original in [
            "765432",
            "765433",
            "4321",
            "merhaba",
            "Zorblaxor",
            "10.20.30.40",
            "50123",
            "psst",
            "selam",
            "güzel",
        ] {
            assert!(!all.contains(original), "{original} survived");
        }
        let json = |i: usize| rows[i]["json"].as_str().unwrap().to_owned();
        // The client's registration: the clan id replaced (4 digits), the zone kept.
        let registration: Value = serde_json::from_str(&json(0)).unwrap();
        assert_eq!(registration["zoneID"], "7000");
        assert_eq!(registration["clanID"].as_str().unwrap().len(), 4);
        // The s2c line: key order and JSON types kept, address and port replaced.
        let line = json(2);
        let keys: Vec<&str> = [
            "PlayerId",
            "PlayerName",
            "PlayerNation",
            "channelId",
            "isGM",
            "MessageType",
            "Message",
            "address",
        ]
        .to_vec();
        let mut at = 0;
        for key in keys {
            let found = line[at..].find(&format!("\"{key}\":")).unwrap();
            at += found;
        }
        let s2c: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(s2c["PlayerNation"], 2);
        assert_eq!(s2c["isGM"], 0);
        assert_eq!(s2c["channelId"], "0");
        assert_eq!(s2c["address"], "192.0.2.1:50001");
        assert_eq!(s2c["PlayerName"].as_str().unwrap().len(), "Zorblaxor".len());
        assert_eq!(
            s2c["Message"].as_str().unwrap().chars().count(),
            "çok güzel".chars().count()
        );
        // One original keeps one value: the recipient of the Say is the sender of the s2c line and
        // the target of the whisper.
        let say: Value = serde_json::from_str(&json(1)).unwrap();
        assert_eq!(say["IRP"][1], s2c["PlayerId"]);
        let whisper: Value = serde_json::from_str(&json(3)).unwrap();
        assert_eq!(whisper["RMP"], s2c["PlayerId"]);
        assert_eq!(whisper["MessageType"], 6);
        assert_eq!(json(4), "{}");
        assert_eq!(json(5), "{\"action\":\"unblock\"}");
        // The wire log keeps the client's float and the kept ids.
        assert_eq!(rows[6]["origin"], "wire_log");
        assert_eq!(json(6), "{\"clanID\":\"-1\",\"zoneID\":\"7000\"}");
        assert!(json(7).ends_with(",\"MessageType\":1.0}"));
        assert_eq!(rows[7]["source_ref"], "wire.log.2026-12-10:2");
        assert_eq!(rows[1]["source_ref"], "chat-1.jsonl:2");
        // The other tables are kept.
        let t: toml::Table = toml.parse().unwrap();
        assert_eq!(t["nmt"]["min_samples"].as_integer(), Some(1));
        assert_eq!(t["sio-chat"]["records"].as_integer(), Some(8));
        assert_eq!(
            t["sio-chat"]["excluded"]["server_output"].as_integer(),
            Some(1)
        );
    }

    #[test]
    fn kept_values_of_another_form_and_unknown_keys_are_excluded_by_a_fixed_reason() {
        let mut s = Sanitizer::new();
        let cases = [
            (
                "c2s",
                "chatMessage",
                r#"{"Message":"a","MessageType":"1"}"#,
                UNEXPECTED_VALUE,
            ),
            (
                "s2c",
                "chatMessage",
                r#"{"PlayerNation":"Karus"}"#,
                UNEXPECTED_VALUE,
            ),
            ("s2c", "chatMessage", r#"{"isGM":4096}"#, UNEXPECTED_VALUE),
            (
                "c2s",
                "ClientRegistration",
                r#"{"zoneID":"Dorion"}"#,
                UNEXPECTED_VALUE,
            ),
            (
                "c2s",
                "ClientRegistration",
                r#"{"zoneID":[7000]}"#,
                UNEXPECTED_VALUE,
            ),
            (
                "c2s",
                "pmBlock",
                r#"{"action":"block Zorblaxor"}"#,
                UNEXPECTED_VALUE,
            ),
            ("c2s", "pmBlock", r#"{"name":"Zorblaxor"}"#, UNKNOWN_KEY),
            (
                "s2c",
                "chatMessage",
                r#"{"address":"somewhere"}"#,
                UNEXPECTED_VALUE,
            ),
            (
                "c2s",
                "chatMessage",
                r#"{"Message":"a","Message":"b"}"#,
                DUPLICATE_KEY,
            ),
        ];
        for (dir, event, json, why) in cases {
            let payload: Ordered = serde_json::from_str(json).unwrap();
            assert_eq!(sanitize(&mut s, dir, event, &payload), Err(why), "{json}");
        }
        let fine: Ordered = serde_json::from_str(r#"{"zoneID":7001,"clanID":-1}"#).unwrap();
        assert_eq!(
            sanitize(&mut s, "c2s", "ClientRegistration", &fine)
                .unwrap()
                .render()
                .unwrap(),
            r#"{"zoneID":7001,"clanID":-1}"#
        );
    }

    #[test]
    fn a_chat_text_that_is_part_of_a_key_name_is_no_leak() {
        // The user labelled a line with its channel: "zone" is in the key zoneID of the output.
        let dir = tempfile::tempdir().unwrap();
        let records = dir.path().join("chat-3.jsonl");
        std::fs::write(
            &records,
            concat!(
                r#"{"dir":"c2s","ev":"ClientRegistration","args":[{"clanID":"-1","zoneID":"7000"}]}"#,
                "\n",
                r#"{"dir":"c2s","ev":"chatMessage","args":[{"Message":"zone","MessageType":2}]}"#,
                "\n",
            ),
        )
        .unwrap();
        let out = dir.path().join("out");
        let summary = convert_sio_chat(&SioChatConvertOptions {
            records: vec![records],
            wire_logs: Vec::new(),
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 2,
        })
        .unwrap();
        assert_eq!(summary.written, 2);
        let jsonl = std::fs::read_to_string(out.join("sio-chat.jsonl")).unwrap();
        let line: Value = serde_json::from_str(jsonl.lines().nth(1).unwrap()).unwrap();
        let payload: Value = serde_json::from_str(line["json"].as_str().unwrap()).unwrap();
        assert_ne!(payload["Message"], "zone");
        assert_eq!(payload["Message"].as_str().unwrap().len(), 4);
        // A value that still held it would be found.
        let mut s = Sanitizer::new();
        s.replace(b"zone", Kind::ChatText);
        let mut report = LeakReport::default();
        leak::scan(&s, b"\"zone\"\n", false, &mut report);
        assert_eq!(report.originals, vec![("chat_text", 1)]);
    }

    #[test]
    fn a_second_run_is_identical() {
        let (dir, _, rows, toml) = run();
        let out = dir.path().join("out");
        convert_sio_chat(&SioChatConvertOptions {
            records: vec![dir.path().join("chat-1.jsonl")],
            wire_logs: vec![dir.path().join("wire.log.2026-12-10")],
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 1,
        })
        .unwrap();
        let again: Vec<Value> = std::fs::read_to_string(out.join("sio-chat.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(again, rows);
        assert_eq!(
            std::fs::read_to_string(out.join("fixtures.toml")).unwrap(),
            toml
        );
    }

    #[test]
    fn too_few_payloads_write_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let records = dir.path().join("chat-2.jsonl");
        std::fs::write(&records, RECORDS).unwrap();
        let out = dir.path().join("out");
        let result = convert_sio_chat(&SioChatConvertOptions {
            records: vec![records],
            wire_logs: Vec::new(),
            build: "b".to_owned(),
            out: out.clone(),
            min_samples: 100,
        });
        assert!(matches!(result, Err(ConvertError::TooFewSamples { .. })));
        assert!(!out.exists());
    }

    #[test]
    fn documentation_addresses_are_numbered() {
        assert_eq!(documentation_ipv4(1).unwrap(), b"192.0.2.1");
        assert_eq!(documentation_ipv4(254).unwrap(), b"192.0.2.254");
        assert_eq!(documentation_ipv4(255).unwrap(), b"198.51.100.1");
        assert_eq!(documentation_ipv4(763), None);
        assert_eq!(documentation_ipv4(0), None);
    }
}
