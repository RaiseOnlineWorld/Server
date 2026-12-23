//! `docs/protocol/coverage.md`: how much of the catalog is established, counted by record, by field
//! and by both provenances of merged records, how much has a codec, and per phase-1 record what is
//! still missing.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::Model;
use super::docs::escape;
use super::rep_codec::{class_has_codec, has_codec as rep_has_codec};
use super::rpcs::rpc_has_codec;
use super::tcp::{has_codec as tcp_has_codec, message_key};
use crate::kind::rpc_key;
use crate::model::{Catalog, Meta, NmtTy, PacketTy, Status, TcpField};
use crate::validate::{PHASE_1, Phase1Uses, ValidationError, validate};

/// Status counts: verified, observed, guessed.
#[derive(Default, Clone, Copy)]
struct Counts([usize; 3]);

impl Counts {
    fn add(&mut self, status: Status) {
        let i = match status {
            Status::Verified => 0,
            Status::Observed => 1,
            Status::Guessed => 2,
        };
        if let Some(n) = self.0.get_mut(i) {
            *n += 1;
        }
    }

    fn total(self) -> usize {
        self.0.iter().sum()
    }

    fn cells(self) -> Vec<String> {
        let mut out = vec![self.total().to_string()];
        out.extend(self.0.iter().map(ToString::to_string));
        out
    }
}

/// The worse of two statuses.
fn worse(a: Status, b: Status) -> Status {
    let rank = |s: Status| match s {
        Status::Verified => 0,
        Status::Observed => 1,
        Status::Guessed => 2,
    };
    if rank(b) > rank(a) { b } else { a }
}

/// What one kind of record adds up to.
#[derive(Default)]
struct KindStats {
    records: Counts,
    merged: usize,
    layer: Counts,
    effective: Counts,
    fields: Counts,
    with_codec: usize,
    without_codec: usize,
}

impl KindStats {
    fn record(&mut self, meta: &Meta, codec: Option<bool>) {
        self.records.add(meta.status);
        let mut effective = meta.status;
        if let Some(m) = &meta.merged {
            self.merged += 1;
            self.layer.add(m.layer.status);
            if !m.changes.is_empty() {
                effective = worse(effective, m.layer.status);
            }
        }
        self.effective.add(effective);
        match codec {
            Some(true) => self.with_codec += 1,
            Some(false) => self.without_codec += 1,
            None => {}
        }
    }

    /// A field: its own status, or that of the record; when the build layer changed the field, the
    /// worse of that and the layer's status.
    fn field(&mut self, meta: &Meta, own: Option<Status>, place: &str) {
        let mut status = own.unwrap_or(meta.status);
        if let Some(m) = &meta.merged
            && m.changes
                .iter()
                .any(|c| c.starts_with(&format!("{place}/")) || c == place)
        {
            status = worse(status, m.layer.status);
        }
        self.fields.add(status);
    }
}

fn tcp_fields(stats: &mut KindStats, meta: &Meta, fields: &[TcpField], place: &str) {
    for f in fields {
        let place = format!("{place}fields/{}", f.name);
        stats.field(meta, f.status, &place);
        tcp_fields(stats, meta, &f.fields, &format!("{place}/"));
    }
}

fn row(cells: &[String]) -> String {
    format!("| {} |\n", cells.join(" | "))
}

/// Every kind's statistics and the records needed in phase 1.
fn collect<'c>(m: &Model<'c>) -> (BTreeMap<&'static str, KindStats>, Vec<Phase1Record<'c>>) {
    let c = m.catalog;
    let mut kinds: BTreeMap<&'static str, KindStats> = BTreeMap::new();
    let mut phase_1: Vec<Phase1Record<'c>> = Vec::new();
    let uses = Phase1Uses::new(c);

    for e in &c.enums {
        kinds.entry("enum").or_default().record(&e.meta, None);
        if uses.enums.contains(e.name.as_str()) {
            phase_1.push(("enum", e.name.clone(), true, &e.meta));
        }
    }
    for s in &c.structs {
        let codec = s.fields.iter().all(|f| rep_has_codec(c, &f.ty));
        let stats = kinds.entry("struct").or_default();
        stats.record(&s.meta, Some(codec));
        for f in &s.fields {
            stats.field(&s.meta, f.status, &format!("fields/{}", f.name));
        }
        if uses.structs.contains(s.name.as_str()) {
            phase_1.push(("struct", s.name.clone(), codec, &s.meta));
        }
    }
    for opcode in &c.tcp {
        kinds
            .entry("tcp_opcode")
            .or_default()
            .record(&opcode.meta, None);
        for message in &opcode.sub_opcodes {
            let codec = tcp_has_codec(&message.fields);
            let stats = kinds.entry("tcp_message").or_default();
            stats.record(&message.meta, Some(codec));
            tcp_fields(stats, &message.meta, &message.fields, "");
            if message.phase.or(opcode.phase) == PHASE_1 {
                phase_1.push((
                    "tcp_message",
                    message_key(opcode, message),
                    codec,
                    &message.meta,
                ));
            }
        }
    }
    for class in &c.udp_classes {
        let codec = class_has_codec(c, class);
        let stats = kinds.entry("udp_class").or_default();
        stats.record(&class.meta, Some(codec));
        for f in &class.fields {
            stats.field(&class.meta, f.status, &format!("fields/{}", f.name));
        }
        if class.phase == PHASE_1 {
            phase_1.push(("udp_class", class.name.clone(), codec, &class.meta));
        }
    }
    for rpc in &c.rpcs {
        let codec = rpc_has_codec(m, rpc);
        let stats = kinds.entry("rpc").or_default();
        stats.record(&rpc.meta, Some(codec));
        for p in &rpc.params {
            stats.field(&rpc.meta, p.status, &format!("params/{}", p.name));
        }
        if rpc.phase == PHASE_1 {
            phase_1.push(("rpc", rpc_key(&rpc.class, &rpc.name), codec, &rpc.meta));
        }
    }
    for n in &c.nmt {
        let codec = n
            .params
            .iter()
            .all(|p| !matches!(p.ty, NmtTy::Unresolved(_) | NmtTy::Unknown(_)));
        let stats = kinds.entry("nmt").or_default();
        stats.record(&n.meta, Some(codec));
        for p in &n.params {
            stats.field(&n.meta, p.status, &format!("params/{}", p.name));
        }
        if n.phase == PHASE_1 {
            phase_1.push(("nmt", n.name.clone(), codec, &n.meta));
        }
    }
    for r in &c.packets {
        let codec = r
            .fields
            .iter()
            .all(|f| !matches!(f.ty, PacketTy::Unknown(_)));
        let stats = kinds.entry("packet").or_default();
        stats.record(&r.meta, Some(codec));
        for f in &r.fields {
            stats.field(&r.meta, f.status, &format!("fields/{}", f.name));
        }
        if r.phase == PHASE_1 {
            phase_1.push(("packet", r.name.clone(), codec, &r.meta));
        }
    }
    // Every login HTTP API object is needed in phase 1 (validate/http.rs).
    for o in &c.http_objects {
        kinds
            .entry("http_object")
            .or_default()
            .record(&o.meta, None);
        phase_1.push(("http_object", o.name.clone(), true, &o.meta));
    }
    for k in &c.constants {
        kinds.entry("constant").or_default().record(&k.meta, None);
    }
    for f in &c.facts {
        kinds.entry("fact").or_default().record(&f.meta, None);
    }
    (kinds, phase_1)
}

pub(super) fn document(m: &Model<'_>) -> String {
    let (kinds, phase_1) = collect(m);
    let mut out = String::from(
        "# Coverage\n\nCounts of the catalog by status. *Records* uses the status of the base record; *build layer* the status of the \
         layer record of merged records; *effective* the worse of both where the layer changed something. A field has its own \
         status or that of its record, and the layer's status where the layer changed it. *Codec* counts the records that have a \
         generated codec.\n\n## Records\n\n",
    );
    out.push_str(&row(&[
        "Kind",
        "Records",
        "Verified",
        "Observed",
        "Guessed",
        "With build layer",
        "Layer verified",
        "Layer observed",
        "Layer guessed",
        "Effective verified",
        "Effective observed",
        "Effective guessed",
        "Codec",
        "No codec",
    ]
    .map(str::to_owned)));
    out.push_str(&row(&["---"; 14].map(str::to_owned)));
    for (kind, s) in &kinds {
        let mut cells = vec![escape(kind)];
        cells.extend(s.records.cells());
        cells.push(s.merged.to_string());
        cells.extend(s.layer.0.iter().map(ToString::to_string));
        cells.extend(s.effective.0.iter().map(ToString::to_string));
        cells.push(s.with_codec.to_string());
        cells.push(s.without_codec.to_string());
        out.push_str(&row(&cells));
    }
    out.push_str("\n## Fields\n\n");
    out.push_str(&row(
        &["Kind", "Fields", "Verified", "Observed", "Guessed"].map(str::to_owned)
    ));
    out.push_str(&row(&["---"; 5].map(str::to_owned)));
    for (kind, s) in &kinds {
        if s.fields.total() == 0 {
            continue;
        }
        let mut cells = vec![escape(kind)];
        cells.extend(s.fields.cells());
        out.push_str(&row(&cells));
    }

    let findings = validate(m.catalog);
    out.push_str("\n## Phase 1 gate\n\n");
    let gate = gate_of(&phase_1, &findings);
    let _ = writeln!(
        out,
        "Records needed for phase 1: {}. Complete: {}. Lifted by a user decision: {}. With guessed values (each needs a row in \
         `docs/phase-1/guessed-values.md`, R-PROTO-10): {}. Observed only: {}. Open: {}.\n",
        gate.total,
        gate.complete,
        gate.lifted.len(),
        gate.guessed_records(),
        gate.observed.len(),
        gate.open.len()
    );
    for (title, items) in [
        ("Lifted by a user decision", &gate.lifted),
        ("Guessed", &gate.guessed),
        ("Observed, not proven (needs a ruling)", &gate.observed),
        ("Open", &gate.open),
    ] {
        if items.is_empty() {
            continue;
        }
        let _ = writeln!(out, "### {title}\n");
        for item in items {
            let place = if item.field.is_empty() {
                String::new()
            } else {
                format!(" field {}", escape(&item.field))
            };
            let _ = writeln!(
                out,
                "- {} `{}`{place}: {}",
                item.kind,
                item.key.replace('`', "'"),
                escape(&item.detail)
            );
        }
        out.push('\n');
    }

    out.push_str("## Required for phase 1\n\n");
    if phase_1.is_empty() {
        out.push_str("No record is marked for phase 1.\n");
    }
    for (kind, key, codec, meta) in &phase_1 {
        // A key is code: it needs no escaping and contains no backtick.
        let _ = write!(out, "- {kind} `{}`:", key.replace('`', "'"));
        if let Some(decision) = lifted(&findings, kind, key, meta) {
            let _ = writeln!(out, " lifted by {}", escape(&decision));
            continue;
        }
        let missing = missing(&findings, kind, key, *codec);
        if missing.is_empty() {
            out.push_str(" complete\n");
        } else {
            out.push('\n');
            for item in missing {
                let _ = writeln!(out, "  - {}", escape(&item.text));
            }
        }
    }
    out
}

/// A record needed in phase 1: kind, key, whether it has a codec, and its provenance.
type Phase1Record<'c> = (&'static str, String, bool, &'c Meta);

/// One point of the phase 1 gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateItem {
    /// Record kind.
    pub kind: &'static str,
    /// Record key.
    pub key: String,
    /// The field, or empty when the record itself is meant.
    pub field: String,
    /// What it is: the decision and its reason, or what is missing.
    pub detail: String,
}

/// Where the records needed in phase 1 stand. Closed when `open` is empty.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Phase1Gate {
    /// Records needed in phase 1.
    pub total: usize,
    /// Records with nothing missing.
    pub complete: usize,
    /// Records an explicit user decision (`decision` key) accepts as they are.
    pub lifted: Vec<GateItem>,
    /// Fields or records whose only open point is the status `guessed`; the register lists them.
    pub guessed: Vec<GateItem>,
    /// Seen in captures or official logs but not proven (status `observed`): neither verified nor
    /// guessed, so it needs the user's ruling before the gate counts it as closed.
    pub observed: Vec<GateItem>,
    /// Everything else: no meaning, open type, no codec, invalid decision.
    pub open: Vec<GateItem>,
}

impl Phase1Gate {
    /// How many distinct records carry guessed values.
    pub fn guessed_records(&self) -> usize {
        let keys: std::collections::BTreeSet<_> =
            self.guessed.iter().map(|g| (g.kind, &g.key)).collect();
        keys.len()
    }
}

/// The phase 1 gate of a catalog.
pub fn phase1_gate(c: &Catalog) -> Phase1Gate {
    let model = Model::new(c);
    let (_, phase_1) = collect(&model);
    gate_of(&phase_1, &validate(c))
}

fn gate_of(phase_1: &[Phase1Record<'_>], findings: &[ValidationError]) -> Phase1Gate {
    let mut gate = Phase1Gate {
        total: phase_1.len(),
        ..Phase1Gate::default()
    };
    for (kind, key, codec, meta) in phase_1 {
        let item = |field: &str, detail: String| GateItem {
            kind,
            key: key.clone(),
            field: field.to_owned(),
            detail,
        };
        if let Some(decision) = lifted(findings, kind, key, meta) {
            gate.lifted.push(item("", decision));
            continue;
        }
        let missing = missing(findings, kind, key, *codec);
        if missing.is_empty() {
            gate.complete += 1;
        }
        for point in missing {
            let target = if point.guessed {
                &mut gate.guessed
            } else if point.observed {
                &mut gate.observed
            } else {
                &mut gate.open
            };
            target.push(item(&point.field, point.text));
        }
    }
    for e in findings {
        if let ValidationError::InvalidDecision { kind, key, reason } = e {
            gate.open.push(GateItem {
                kind,
                key: key.clone(),
                field: String::new(),
                detail: reason.clone(),
            });
        }
    }
    gate
}

/// The decision of a record and its reason, when it is valid.
fn lifted(findings: &[ValidationError], kind: &str, key: &str, meta: &Meta) -> Option<String> {
    let invalid = findings.iter().any(|f| {
        matches!(f, ValidationError::InvalidDecision { kind: k, key: r, .. } if *k == kind && r == key)
    });
    match (&meta.decision, &meta.decision_reason) {
        (Some(d), Some(reason)) if !invalid => Some(format!("{d}: {reason}")),
        _ => None,
    }
}

/// One open point of a phase-1 record.
struct Missing {
    /// Only the status `guessed` stands in the way.
    guessed: bool,
    /// Only the status `observed` stands in the way.
    observed: bool,
    /// The field, or empty.
    field: String,
    text: String,
}

/// What a phase-1 record still misses, from the validation warnings.
fn missing(findings: &[ValidationError], kind: &str, key: &str, codec: bool) -> Vec<Missing> {
    let mut out = Vec::new();
    let open = |text: String| Missing {
        guessed: false,
        observed: false,
        field: String::new(),
        text,
    };
    if !codec {
        out.push(open(
            "no codec: a type is unresolved or has no wire form in the model".to_owned(),
        ));
    }
    for f in findings {
        let item = match f {
            ValidationError::Phase1NotVerified {
                kind: k,
                key: r,
                field,
                status,
                source,
            } if *k == kind && r == key => {
                let what = if field.is_empty() {
                    "record".to_owned()
                } else {
                    format!("field {field}")
                };
                Missing {
                    guessed: *status == Status::Guessed,
                    observed: *status == Status::Observed,
                    field: field.clone(),
                    text: format!("{what} is {} (source: {source})", status.as_str()),
                }
            }
            ValidationError::EmptyMeaning {
                kind: k,
                key: r,
                fields,
            } if *k == kind && r == key => open(format!("no meaning: {}", fields.join(", "))),
            ValidationError::UnresolvedType {
                kind: k,
                key: r,
                field,
                ty,
            } if *k == kind && r == key => open(format!("type of {field} is open: {ty}")),
            ValidationError::UnresolvedEncoding {
                kind: k,
                key: r,
                field,
            } if *k == kind && r == key => open(format!("encoding of {field} is open")),
            ValidationError::MissingHandle { class, fields }
                if kind == "udp_class" && class == key =>
            {
                open(format!("no handle: {}", fields.join(", ")))
            }
            ValidationError::MissingQuantization { class, field }
                if kind == "udp_class" && class == key =>
            {
                open(format!("no quantization: {field}"))
            }
            ValidationError::MissingIndex { key: r } if kind == "rpc" && r == key => {
                open("no index".to_owned())
            }
            _ => continue,
        };
        out.push(item);
    }
    out
}
