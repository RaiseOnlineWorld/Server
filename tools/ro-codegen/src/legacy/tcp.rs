//! `ro-codegen import-legacy tcp`: the prototype's TCP field matrix to `catalog/tcp/opcodes/`.
//!
//! Each matrix layout needs a row in `legacy/tcp-fixes.toml` with its status (user decision D1:
//! verified only when real frames decode byte-exactly, otherwise guessed) and, where needed, a new
//! name, a `when`, or a structural correction: a dropped layout, a selector byte instead of a
//! sub-opcode (D2), a struct with a byte length, missing fields, or replacement messages. Field
//! corrections, string encodings and text rewrites come from the same table. The opcode and the
//! sub-opcode bytes are not fields.
//!
//! Texts: `semantic` becomes the meaning, `valueSource` the value source, `evidence` and the layout
//! description are imported without captured values (D4, [`sanitize_evidence`]), and every text
//! passes the secret guard. `pcapFrameExamples`, `serverKey` and `category` are not imported.
//!
//! The Phase 1 marker ([`mark_phase1`]) is computed from the Dorion login capture.

mod fields;
mod fixes;
mod matrix;
mod phase1;

use std::collections::BTreeMap;
use std::path::Path;

pub use fixes::{FieldRef, Phase1Rule, Required};
pub use phase1::{Frame, Phase1Report, mark_phase1, read_frames};

use self::fields::{Converter, convert};
use self::fixes::{FIXES_NAME, LayoutFix, TcpFixes};
use self::matrix::{Layout, Matrix, parse_hex};
use super::text::{guard_hits, join_sentences, sanitize_evidence};
use super::{ImportSummary, LegacyError, emit, file_name, read, write_files};
use crate::model::{
    CatalogFile, Cond, EnumDef, IntTy, LenSpec, Meta, Status, TcpField, TcpMessage, TcpOpcode,
    TcpTy,
};

/// The name the matrix is cited with in `source` texts.
const MATRIX: &str = "tcp-field-matrix.json";

/// The result of a conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct TcpImport {
    /// The opcodes in matrix order, messages in matrix order.
    pub opcodes: Vec<TcpOpcode>,
    /// Fixes that were not applied.
    pub warnings: Vec<String>,
}

/// The committed Phase 1 rule.
pub fn phase1_rule() -> Result<Phase1Rule, LegacyError> {
    Ok(fixes::load()?.phase1)
}

/// Converts the matrix JSON. `enums` are the catalog enums a field's semantic may name.
pub fn convert_tcp(matrix_json: &str, enums: &[EnumDef]) -> Result<TcpImport, LegacyError> {
    let matrix: Matrix = serde_json::from_str(matrix_json).map_err(|e| LegacyError::Source {
        file: MATRIX.into(),
        line: e.line(),
        message: e.to_string(),
    })?;
    let fixes = fixes::load()?;
    let mut converter = Converter::new(&fixes, enums);
    let layout_fixes: BTreeMap<&str, &LayoutFix> =
        fixes.layout.iter().map(|l| (l.key.as_str(), l)).collect();

    let mut opcodes: Vec<TcpOpcode> = Vec::new();
    let mut used_layouts = Vec::new();
    for layout in &matrix.opcodes {
        let key = layout.key();
        let fix = layout_fixes.get(key.as_str()).copied().ok_or_else(|| {
            LegacyError::Convert(format!("{key}: no [[layout]] row in {FIXES_NAME}"))
        })?;
        used_layouts.push(fix.key.as_str());
        let id = parse_hex(&layout.opcode)
            .and_then(|v| u8::try_from(v).ok())
            .ok_or_else(|| convert(&key, "", "opcode is not a byte"))?;
        let messages = messages(&mut converter, layout, &key, fix)?;
        let index = match opcodes.iter().position(|o| o.id == id) {
            Some(index) => index,
            None => {
                opcodes.push(opcode(&fixes, id)?);
                opcodes.len() - 1
            }
        };
        if let Some(o) = opcodes.get_mut(index) {
            o.sub_opcodes.extend(messages);
        }
    }
    for o in &mut opcodes {
        if o.sub_opcodes
            .iter()
            .any(|m| m.meta.status == Status::Verified)
        {
            o.meta.status = Status::Verified;
        }
    }
    let mut warnings = converter.unused();
    for l in &fixes.layout {
        if !used_layouts.contains(&l.key.as_str()) {
            warnings.push(format!(
                "{FIXES_NAME}: layout {} is not in the matrix",
                l.key
            ));
        }
    }
    Ok(TcpImport { opcodes, warnings })
}

fn opcode(fixes: &TcpFixes, id: u8) -> Result<TcpOpcode, LegacyError> {
    let fix = fixes.opcode.iter().find(|o| o.id == id).ok_or_else(|| {
        LegacyError::Convert(format!(
            "opcode {id:#04x}: no [[opcode]] row in {FIXES_NAME}"
        ))
    })?;
    Ok(TcpOpcode {
        id,
        name: fix.name.clone(),
        group: fix.group.clone(),
        phase: None,
        meta: Meta {
            source: format!(
                "{MATRIX}: the layouts of opcode {id:#04x}; name and group from {FIXES_NAME}; \
                 verified when one of its messages is"
            ),
            status: Status::Guessed,
            decision: None,
            decision_reason: None,
            merged: None,
        },
        sub_opcodes: Vec::new(),
    })
}

/// The `source` text of a message converted from `layout`.
fn source(layout: &Layout, basis: &str, note: Option<&str>) -> Result<String, LegacyError> {
    let mut text = format!(
        "{MATRIX}: {} ({}), handler {}",
        layout.name, layout.source, layout.handler
    );
    if let Some(owner) = &layout.owner_ufunction {
        text.push_str(&format!(", UFunction {owner}"));
    }
    let status = format!("Status: {basis}");
    let description = layout
        .description
        .as_deref()
        .and_then(sanitize_evidence)
        .map(|d| format!("Description (captured values removed): {d}"));
    let rest = join_sentences(
        [Some(status.as_str()), note, description.as_deref()]
            .into_iter()
            .flatten(),
    );
    text.push_str(&format!(". {rest}"));
    let hits = guard_hits(&text);
    if hits.is_empty() {
        Ok(text)
    } else {
        Err(convert(
            &layout.key(),
            "",
            &format!("source text matches the secret guard ({})", hits.join(", ")),
        ))
    }
}

fn meta(source: String, status: Status) -> Meta {
    Meta {
        source,
        status,
        decision: None,
        decision_reason: None,
        merged: None,
    }
}

fn messages(
    converter: &mut Converter<'_>,
    layout: &Layout,
    key: &str,
    fix: &LayoutFix,
) -> Result<Vec<TcpMessage>, LegacyError> {
    if fix.drop.is_some() {
        return Ok(Vec::new());
    }
    if !fix.replace.is_empty() {
        return fix
            .replace
            .iter()
            .map(|r| {
                Ok(TcpMessage {
                    sub_id: Some(r.sub_id),
                    direction: layout.direction,
                    when: None,
                    name: r.name.clone(),
                    phase: None,
                    impl_state: None,
                    refusal: None,
                    never_sent: None,
                    meta: meta(source(layout, &r.basis, fix.note.as_deref())?, r.status),
                    fields: r.fields.clone(),
                })
            })
            .collect();
    }

    let sub = match &layout.sub_op {
        Some(text) => Some(
            parse_hex(text)
                .and_then(|v| u16::try_from(v).ok())
                .ok_or_else(|| convert(key, "", "sub-opcode is not a number"))?,
        ),
        None => None,
    };
    let (first, rest) = layout
        .fields
        .split_first()
        .ok_or_else(|| convert(key, "", "layout without fields"))?;
    if first.name != "opcode" || first.size != Some(1) {
        return Err(convert(
            key,
            &first.name,
            "the first field is not the opcode byte",
        ));
    }
    let mut leading = Vec::new();
    let body = match sub {
        Some(_) => {
            let (sub_field, body) = rest
                .split_first()
                .ok_or_else(|| convert(key, "", "sub-opcode byte missing"))?;
            if sub_field.size != Some(1) {
                return Err(convert(
                    key,
                    &sub_field.name,
                    "the sub-opcode is not one byte",
                ));
            }
            if let Some(as_field) = &fix.sub_as_field {
                let mut note = Vec::new();
                if let Some(e) = sanitize_evidence(&sub_field.evidence) {
                    note.push(format!("Evidence (captured values removed): {e}"));
                }
                leading.push(TcpField {
                    absent: false,
                    name: as_field.name.clone(),
                    client_name: Some(sub_field.name.clone()),
                    ty: TcpTy::Int(IntTy::U8),
                    enum_name: None,
                    len: None,
                    inflated_len: None,
                    encoding: None,
                    constant: None,
                    const_policy: None,
                    cond: None,
                    meaning: as_field.meaning.clone(),
                    secret: false,
                    sensitive: false,
                    unit: None,
                    range: None,
                    value_source: None,
                    status: None,
                    note: (!note.is_empty())
                        .then(|| join_sentences(note.iter().map(String::as_str))),
                    fields: Vec::new(),
                });
            }
            body
        }
        None => rest,
    };
    let mut fields = converter.list(key, "", body, &mut Vec::new())?;
    if let Some(wrap) = &fix.wrap {
        let at = body
            .iter()
            .position(|f| f.name == wrap.after)
            .ok_or_else(|| convert(key, &wrap.after, "wrap: field not found"))?;
        let members = fields.split_off(at + 1);
        let len_field = fields
            .get(at)
            .map(|f| f.name.clone())
            .ok_or_else(|| convert(key, &wrap.after, "wrap: field not found"))?;
        fields.push(TcpField {
            absent: false,
            name: wrap.name.clone(),
            client_name: None,
            ty: TcpTy::Struct(wrap.struct_name.clone()),
            enum_name: None,
            len: Some(LenSpec::Field(len_field)),
            inflated_len: None,
            encoding: None,
            constant: None,
            const_policy: None,
            cond: None,
            meaning: wrap.meaning.clone(),
            secret: false,
            sensitive: false,
            unit: None,
            range: None,
            value_source: None,
            status: None,
            note: None,
            fields: members,
        });
    }
    fields.extend(fix.append.iter().cloned());
    leading.extend(fields);

    let when = match &fix.when {
        Some(text) => Some(Cond::parse(text).map_err(|e| convert(key, "", &e.to_string()))?),
        None => None,
    };
    let name = match &fix.name {
        Some(name) => name.clone(),
        None => crate::ident::snake(&layout.name)
            .map_err(|e| convert(key, "", &format!("message name {e}")))?,
    };
    let sub_id = if fix.sub_as_field.is_some() {
        None
    } else {
        sub
    };
    Ok(vec![TcpMessage {
        sub_id,
        direction: layout.direction,
        when,
        name,
        phase: None,
        impl_state: None,
        refusal: None,
        never_sent: None,
        meta: meta(source(layout, &fix.basis, fix.note.as_deref())?, fix.status),
        fields: leading,
    }])
}

/// The enums of every `*.toml` below `dir` (no layering).
fn enums_in(dir: &Path) -> Result<Vec<EnumDef>, LegacyError> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let entries = std::fs::read_dir(&current).map_err(|source| LegacyError::Io {
            path: current.clone(),
            source,
        })?;
        for entry in entries {
            let path = entry
                .map_err(|source| LegacyError::Io {
                    path: current.clone(),
                    source,
                })?
                .path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "toml") {
                let file: CatalogFile =
                    toml::from_str(&read(&path)?).map_err(|e| LegacyError::Source {
                        file: path.display().to_string(),
                        line: 0,
                        message: e.to_string(),
                    })?;
                out.extend(file.enums);
            }
        }
    }
    Ok(out)
}

/// Converts the matrix at `matrix`, marks Phase 1 from the frames at `frames` with the committed
/// rule and writes one file per group below `out`. Enum names are looked up in `enums_dir`.
pub fn import_tcp(
    matrix: &Path,
    frames: &Path,
    enums_dir: &Path,
    out: &Path,
) -> Result<ImportSummary, LegacyError> {
    let frames = read_frames(&read(frames)?, &file_name(frames))?;
    import_tcp_with(&read(matrix)?, &frames, enums_dir, out, &phase1_rule()?)
}

/// [`import_tcp`] with the matrix text, the frames and the rule given.
pub fn import_tcp_with(
    matrix_json: &str,
    frames: &[Frame],
    enums_dir: &Path,
    out: &Path,
    rule: &Phase1Rule,
) -> Result<ImportSummary, LegacyError> {
    let enums = enums_in(enums_dir)?;
    let mut import = convert_tcp(matrix_json, &enums)?;
    let report = mark_phase1(&mut import.opcodes, frames, rule)?;
    let mut groups: BTreeMap<String, Vec<TcpOpcode>> = BTreeMap::new();
    for o in &import.opcodes {
        groups
            .entry(format!("{}.toml", o.group))
            .or_default()
            .push(o.clone());
    }
    let header = format!(
        "Generated by `ro-codegen import-legacy tcp` from {MATRIX} with {FIXES_NAME}; Phase 1 \
         marked from capture {}.\nMay be maintained by hand; a rerun overwrites the file.",
        rule.capture
    );
    let texts: BTreeMap<String, String> = groups
        .iter_mut()
        .map(|(file, opcodes)| {
            opcodes.sort_by_key(|o| o.id);
            (file.clone(), emit::opcode_file(&header, opcodes))
        })
        .collect();
    let mut warnings = import.warnings;
    warnings.extend(report.without_layout.iter().map(|(what, n)| {
        format!("Phase 1 capture: {n} frame(s) of {what} have no layout in the catalog (gap list)")
    }));
    let files = write_files(out, &texts)?;
    warnings.extend(super::stale_files(out, &files)?);
    Ok(ImportSummary {
        files,
        records: import.opcodes.len(),
        warnings,
        notes: vec![
            format!(
                "Phase 1: boundary at frame {} after {} frames of capture {}",
                report.boundary_frame, report.frames, rule.capture
            ),
            format!(
                "Phase 1: {} messages: {}",
                report.messages.len(),
                report.messages.join(", ")
            ),
        ],
    })
}
