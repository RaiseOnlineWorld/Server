//! `ro-codegen import-legacy nmt`: the control channel messages.
//!
//! The layouts come from the message table of `nmt-wire-formats.md` (UE 5.8 `DataChannel.h`), with
//! the type and parameter decisions of `legacy/udp-fixes.toml`. The corpus (`nmt-corpus.jsonl`)
//! decides the status: a message is `verified` when every captured body of it decodes with the
//! layout to the last byte, `guessed` when it was never captured (engine source only). A captured
//! body that does not decode stops the import. Phase 1: the messages of the Dorion login capture up
//! to the boundary of the fix table. No captured value leaves this module.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use super::udp_fixes::{self, NMT_OWNER_PREFIX, UDP_FIXES_NAME, UdpFixes};
use super::{ImportSummary, LegacyError, emit, read, write_files};
use crate::model::{Meta, NmtDir, NmtMessage, NmtParam, NmtTy, Status};

const DOC: &str = "nmt-wire-formats.md";
const CORPUS: &str = "nmt-corpus.jsonl";

/// The result of a conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct NmtImport {
    /// Messages by id.
    pub messages: Vec<NmtMessage>,
}

#[derive(Deserialize)]
struct CorpusLine {
    nmt_index: u8,
    nmt_body_hex: String,
    pcap: String,
    frame: u64,
}

fn convert(what: &str, message: &str) -> LegacyError {
    LegacyError::Convert(format!("{what}: {message}"))
}

/// The NMT type of a type name, with the basis when the fix table gives it.
fn nmt_type(name: &str, fixes: &UdpFixes) -> Option<(NmtTy, Option<String>)> {
    let plain = match name {
        "uint8" => Some(NmtTy::U8),
        "uint16" => Some(NmtTy::U16),
        "uint32" => Some(NmtTy::U32),
        "int32" => Some(NmtTy::I32),
        "FString" => Some(NmtTy::FString),
        "FGuid" => Some(NmtTy::Guid),
        "FNetworkGUID" => Some(NmtTy::NetGuid),
        "FUniqueNetIdRepl" => Some(NmtTy::UniqueNetId),
        _ => None,
    };
    if let Some(ty) = plain {
        return Some((ty, None));
    }
    let row = fixes.nmt_type.iter().find(|t| t.name == name)?;
    Some((
        NmtTy::from(row.ty.clone()),
        Some(format!(
            "{name} as {} ({UDP_FIXES_NAME}: {})",
            row.ty, row.basis
        )),
    ))
}

/// One row of the document's table.
struct Row {
    id: u8,
    name: String,
    direction: NmtDir,
    /// `(type, name)`; the name is empty when the document gives none.
    params: Vec<(String, String)>,
    line: String,
}

fn rows(doc: &str) -> Result<Vec<Row>, LegacyError> {
    let mut out = Vec::new();
    for (n, line) in doc.lines().enumerate() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let (Some(id), Some(name), Some(dir), Some(fields), Some(at)) = (
            cells.get(1),
            cells.get(2),
            cells.get(3),
            cells.get(4),
            cells.get(5),
        ) else {
            continue;
        };
        let Ok(id) = id.parse::<u8>() else { continue };
        let error = |message: String| LegacyError::Source {
            file: DOC.into(),
            line: n + 1,
            message,
        };
        let direction = match dir.trim_matches('*') {
            "c2s" => NmtDir::C2S,
            "s2c" => NmtDir::S2C,
            "bidi" => NmtDir::Both,
            other => return Err(error(format!("direction `{other}`"))),
        };
        let mut params = Vec::new();
        if fields.starts_with('`') {
            let inner = fields
                .trim_start_matches('`')
                .split('`')
                .next()
                .unwrap_or_default();
            for part in inner.split(',') {
                let mut words = part.split_whitespace();
                let ty = words
                    .next()
                    .ok_or_else(|| error("empty parameter".into()))?;
                params.push((ty.to_owned(), words.next().unwrap_or_default().to_owned()));
            }
        } else if !fields.starts_with("*(") {
            return Err(error(format!("fields `{fields}`")));
        }
        out.push(Row {
            id,
            name: (*name).to_owned(),
            direction,
            params,
            line: at.trim_start_matches(':').to_owned(),
        });
    }
    Ok(out)
}

/// Reads a little-endian body by the layout; `None` when it does not fit to the last byte.
fn decodes(body: &[u8], params: &[NmtParam]) -> bool {
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let slice = body.get(at..at.checked_add(n)?)?;
        at += n;
        Some(slice)
    };
    for p in params {
        let ok = match &p.ty {
            NmtTy::U8 => take(1).is_some(),
            NmtTy::U16 => take(2).is_some(),
            NmtTy::U32 | NmtTy::I32 => take(4).is_some(),
            NmtTy::Guid => take(16).is_some(),
            NmtTy::FString => (|| {
                let len = i32::from_le_bytes(take(4)?.try_into().ok()?);
                let bytes = match len {
                    0 => 0,
                    n if n > 0 => usize::try_from(n).ok()?,
                    n => usize::try_from(n.checked_neg()?).ok()?.checked_mul(2)?,
                };
                take(bytes).map(|_| ())
            })()
            .is_some(),
            // Only the empty form (flags IsEncoded | IsEmpty, nothing follows) can be checked
            // without a platform codec.
            NmtTy::UniqueNetId => take(1).is_some_and(|f| f.first() == Some(&0x03)),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    at == body.len()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Converts the document table and checks it against the corpus.
pub fn convert_nmt(doc: &str, corpus: &str) -> Result<NmtImport, LegacyError> {
    convert_with(doc, corpus, &udp_fixes::load()?)
}

/// As [`convert_nmt`], with the fix table read from `fixes` (the text of a `udp-fixes.toml`)
/// instead of the committed one: for tests that prove what a row of the table does.
pub fn convert_nmt_with_fixes(
    doc: &str,
    corpus: &str,
    fixes: &str,
) -> Result<NmtImport, LegacyError> {
    convert_with(doc, corpus, &udp_fixes::parse(fixes)?)
}

fn convert_with(doc: &str, corpus: &str, fixes: &UdpFixes) -> Result<NmtImport, LegacyError> {
    let mut bodies: BTreeMap<u8, Vec<(Vec<u8>, String, u64)>> = BTreeMap::new();
    for (n, line) in corpus
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let row: CorpusLine = serde_json::from_str(line).map_err(|e| LegacyError::Source {
            file: CORPUS.into(),
            line: n + 1,
            message: e.to_string(),
        })?;
        let body = unhex(&row.nmt_body_hex).ok_or_else(|| LegacyError::Source {
            file: CORPUS.into(),
            line: n + 1,
            message: "nmt_body_hex is not hex".into(),
        })?;
        bodies
            .entry(row.nmt_index)
            .or_default()
            .push((body, row.pcap, row.frame));
    }
    let rule = &fixes.phase1;
    let mut messages = Vec::new();
    let mut used_fixes = BTreeSet::new();
    let mut used_meanings = BTreeSet::new();
    for row in rows(doc)? {
        let mut params = Vec::new();
        let owner = format!("{NMT_OWNER_PREFIX}{}", row.name);
        for (ty_name, name) in &row.params {
            let secret = fixes.is_secret(&owner, name);
            let sensitive = fixes.is_sensitive(&owner, name);
            let fix = fixes.nmt_param.iter().find(|f| {
                f.message == row.name
                    && match f.replaces.as_deref() {
                        Some(doc_name) => doc_name == name,
                        None => name.is_empty(),
                    }
            });
            let (name, client_name, meaning, note) = match (name.is_empty(), fix) {
                (false, Some(f)) => {
                    used_fixes.insert((f.message.clone(), f.name.clone()));
                    (
                        f.name.clone(),
                        Some(name.clone()),
                        f.meaning.clone(),
                        Some(format!("Renamed ({UDP_FIXES_NAME}): {}", f.basis)),
                    )
                }
                (false, None) => {
                    let meaning = fixes
                        .nmt_meaning
                        .iter()
                        .position(|m| m.message == row.name && m.param == *name)
                        .and_then(|i| {
                            used_meanings.insert(i);
                            fixes.nmt_meaning.get(i)
                        })
                        .map(|m| m.meaning.clone())
                        .unwrap_or_default();
                    (name.clone(), None, meaning, None)
                }
                (true, Some(f)) => {
                    used_fixes.insert((f.message.clone(), f.name.clone()));
                    (
                        f.name.clone(),
                        None,
                        f.meaning.clone(),
                        Some(format!("Name from {UDP_FIXES_NAME}: {}", f.basis)),
                    )
                }
                (true, None) => {
                    return Err(convert(
                        &row.name,
                        &format!(
                            "a parameter without name and no [[nmt_param]] in {UDP_FIXES_NAME}"
                        ),
                    ));
                }
            };
            let (ty, type_note) = nmt_type(ty_name, fixes)
                .unwrap_or_else(|| (NmtTy::Unresolved(ty_name.clone()), None));
            let note = match (note, type_note) {
                (Some(a), Some(b)) => Some(format!("{a} {b}")),
                (a, b) => a.or(b),
            };
            params.push(NmtParam {
                name,
                client_name,
                status: matches!(ty, NmtTy::Unresolved(_)).then_some(Status::Guessed),
                ty,
                meaning,
                secret,
                sensitive,
                unit: None,
                range: None,
                value_source: None,
                note,
            });
        }
        if row.params.is_empty() {
            for f in fixes
                .nmt_param
                .iter()
                .filter(|f| f.message == row.name && f.replaces.is_none())
            {
                used_fixes.insert((f.message.clone(), f.name.clone()));
                let ty = NmtTy::from(f.ty.clone().unwrap_or_default());
                params.push(NmtParam {
                    name: f.name.clone(),
                    client_name: None,
                    status: Some(Status::Guessed),
                    ty,
                    meaning: f.meaning.clone(),
                    secret: fixes.is_secret(&owner, &f.name),
                    sensitive: fixes.is_sensitive(&owner, &f.name),
                    unit: None,
                    range: None,
                    value_source: None,
                    note: Some(format!("{UDP_FIXES_NAME}: {}", f.basis)),
                });
            }
        }
        let captured = bodies.get(&row.id).map(Vec::as_slice).unwrap_or_default();
        let mut source = format!("{DOC}: UE 5.8 DataChannel.h:{}", row.line);
        let status = if captured.is_empty() {
            source.push_str("; never captured, engine source only");
            Status::Guessed
        } else if captured.iter().all(|(b, _, _)| decodes(b, &params)) {
            source.push_str(&format!(
                "; {CORPUS}: {} captured bodies decode with this layout to the last byte",
                captured.len()
            ));
            Status::Verified
        } else {
            return Err(convert(
                &row.name,
                &format!("a captured body of {CORPUS} does not decode with the layout"),
            ));
        };
        let phase = captured
            .iter()
            .any(|(_, pcap, frame)| {
                pcap.starts_with(&rule.capture) && *frame <= rule.boundary_frame
            })
            .then_some(1);
        messages.push(NmtMessage {
            id: row.id,
            name: row.name,
            direction: Some(row.direction),
            phase,
            impl_state: None,
            refusal: None,
            never_sent: None,
            meta: Meta {
                source,
                status,
                decision: None,
                decision_reason: None,
                merged: None,
            },
            params,
        });
    }
    for f in &fixes.nmt_param {
        if !used_fixes.contains(&(f.message.clone(), f.name.clone())) {
            return Err(convert(
                &f.message,
                &format!(
                    "[[nmt_param]] {} of {UDP_FIXES_NAME} was not applied",
                    f.name
                ),
            ));
        }
    }
    if let Some(unused) = fixes.unused_nmt_secrets().into_iter().next() {
        return Err(LegacyError::Convert(unused));
    }
    for (i, m) in fixes.nmt_meaning.iter().enumerate() {
        if !used_meanings.contains(&i) {
            return Err(convert(
                &m.message,
                &format!(
                    "[[nmt_meaning]] {} of {UDP_FIXES_NAME} matched no parameter",
                    m.param
                ),
            ));
        }
    }
    for required in &rule.required_nmt {
        if !messages
            .iter()
            .any(|m| m.name == *required && m.phase == Some(1))
        {
            return Err(convert(
                required,
                "a Phase 1 NMT message is not in the capture up to the boundary",
            ));
        }
    }
    messages.sort_by_key(|m| m.id);
    Ok(NmtImport { messages })
}

/// Converts and writes `nmt.toml` below `out`.
pub fn import_nmt(doc: &Path, corpus: &Path, out: &Path) -> Result<ImportSummary, LegacyError> {
    let import = convert_nmt(&read(doc)?, &read(corpus)?)?;
    let header = "Generated by `ro-codegen import-legacy nmt` from nmt-wire-formats.md, checked \
                  against nmt-corpus.jsonl, with udp-fixes.toml.\nMay be maintained by hand; a \
                  rerun overwrites the file.";
    let files = write_files(
        out,
        &BTreeMap::from([(
            "nmt.toml".to_owned(),
            emit::nmt_file(header, &import.messages),
        )]),
    )?;
    let phase1: Vec<&str> = import
        .messages
        .iter()
        .filter(|m| m.phase == Some(1))
        .map(|m| m.name.as_str())
        .collect();
    let verified = import
        .messages
        .iter()
        .filter(|m| m.meta.status == Status::Verified)
        .count();
    Ok(ImportSummary {
        files,
        records: import.messages.len(),
        warnings: Vec::new(),
        notes: vec![
            format!("{verified} messages verified against the corpus"),
            format!("Phase 1: {}", phase1.join(", ")),
        ],
    })
}
