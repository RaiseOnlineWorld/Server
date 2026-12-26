//! Checks of a loaded catalog.

mod finding;
mod http;
mod idents;
mod names;
mod packet;
mod phase;
mod rep;
mod socketio;
mod tcp;
mod tcp_field;

use std::collections::{BTreeMap, BTreeSet};

pub use finding::{Severity, ValidationError};
pub(crate) use phase::Phase1Uses;
pub(crate) use rep::min_bits;
pub(crate) use tcp_field::min_size;

use crate::model::{Catalog, EnumDef, Location, Meta, NmtTy, Origin, Status};
use names::is_placeholder;

/// The phase whose records must be complete first.
pub(crate) const PHASE_1: Option<u8> = Some(1);

/// Checks the catalog and returns everything that is wrong ([`Severity::Error`]) or still open
/// ([`Severity::Warning`]), in a fixed order: findings of the loader first, then record by record.
pub fn validate(c: &Catalog) -> Vec<ValidationError> {
    let mut checker = Checker {
        catalog: c,
        enums: c.enums.iter().map(|e| (&*e.name, e)).collect(),
        structs: c.structs.iter().map(|s| &*s.name).collect(),
        phase_1_uses: Phase1Uses::new(c),
        findings: c.load_findings.clone(),
    };
    if c.record_counts().iter().all(|(_, n)| *n == 0) {
        checker.findings.push(ValidationError::EmptyCatalog);
    }
    checker.enums();
    checker.tcp();
    checker.udp();
    checker.nmt();
    checker.socketio();
    checker.packets();
    checker.http();
    checker.identifiers();
    checker.constants();
    for f in &c.facts {
        checker.record("fact", &f.key, &f.meta, false, &[]);
    }
    checker.findings.extend(crate::matrix::findings(c));
    checker.findings.extend(crate::refusal::findings(c));
    checker.findings
}

struct Checker<'c> {
    catalog: &'c Catalog,
    enums: BTreeMap<&'c str, &'c EnumDef>,
    structs: BTreeSet<&'c str>,
    phase_1_uses: Phase1Uses<'c>,
    findings: Vec<ValidationError>,
}

/// What all field types have in common.
struct FieldView<'c> {
    /// Dotted path within the record, for findings.
    path: String,
    /// Path as in `Merged::changes`.
    place: String,
    name: &'c str,
    meaning: &'c str,
    status: Option<Status>,
    ty: TyState,
    /// `Some` for a quantity, which needs a unit and a range (R-PROTO-1): its `unit` and `range`.
    quantity: Option<Quantity<'c>>,
}

/// `unit` and `range` of a field whose value is a quantity.
struct Quantity<'c> {
    unit: Option<&'c str>,
    range: Option<&'c str>,
}

impl<'c> Quantity<'c> {
    fn of(unit: Option<&'c str>, range: Option<&'c str>) -> Self {
        Self { unit, range }
    }

    /// Whether `unit` or `range` is missing or blank.
    fn is_incomplete(&self) -> bool {
        [self.unit, self.range]
            .iter()
            .any(|v| v.is_none_or(|v| v.trim().is_empty()))
    }
}

/// Whether a type can be used, with its string if not.
enum TyState {
    Known,
    Unresolved(String),
    Unknown(String),
}

/// The user decisions that may lift the Phase 1 open points of a record (`decision` key). K85
/// annotates the 18 structs of G-P1-03 (`CharacterAnimals.ItemFlag`, G-P1-05, is one of them) and
/// `Client_ReceiveSystemMessage` (G-P1-07); its fourth item, the `NMT_Login` URL options (G-P1-09),
/// needs none: the options are inside the one `URL` parameter of `NMT_Login`, which has its
/// meaning. Add a decision here only after the decision log says it lifts items.
pub const LIFTING_DECISIONS: [&str; 1] = ["K85"];

/// What is wrong with the `decision` of a record, if anything: it must look like `K85` and come
/// with a reason, and a reason needs a decision.
fn decision_problem(meta: &Meta) -> Option<String> {
    let reason = meta.decision_reason.as_deref().map(str::trim);
    match meta.decision.as_deref() {
        None => reason.map(|_| "`decision_reason` without `decision`".to_owned()),
        Some(d) => {
            if !LIFTING_DECISIONS.contains(&d) {
                Some(format!(
                    "`decision` is `{d}`, expected one of the decisions that lift Phase 1 items: {}",
                    LIFTING_DECISIONS.join(", ")
                ))
            } else if reason.is_none_or(str::is_empty) {
                Some(format!("`decision` {d} needs a `decision_reason`"))
            } else {
                None
            }
        }
    }
}

impl Checker<'_> {
    /// The checks that are the same for every record.
    fn record(
        &mut self,
        kind: &'static str,
        key: &str,
        meta: &Meta,
        phase_1: bool,
        fields: &[FieldView<'_>],
    ) {
        let layer = meta.merged.as_deref().map(|m| &m.layer.source);
        if std::iter::once(&meta.source)
            .chain(layer)
            .any(|source| source.trim().is_empty())
        {
            self.findings.push(ValidationError::EmptySource {
                kind,
                key: key.to_owned(),
            });
        }
        if let Some(reason) = decision_problem(meta) {
            self.findings.push(ValidationError::InvalidDecision {
                kind,
                key: key.to_owned(),
                reason,
            });
        }
        for f in fields {
            let (key, field) = (key.to_owned(), f.path.clone());
            if is_placeholder(f.name) {
                self.findings.push(ValidationError::ForbiddenName {
                    kind,
                    key: key.clone(),
                    field: field.clone(),
                });
            }
            match &f.ty {
                TyState::Known => {}
                TyState::Unresolved(ty) => self.findings.push(ValidationError::UnresolvedType {
                    kind,
                    key,
                    field,
                    ty: ty.clone(),
                }),
                TyState::Unknown(ty) => self.findings.push(ValidationError::UnknownType {
                    kind,
                    key,
                    field,
                    ty: ty.clone(),
                }),
            }
        }
        if phase_1 {
            self.phase_1(kind, key, meta, fields);
        }
    }

    fn phase_1(&mut self, kind: &'static str, key: &str, meta: &Meta, fields: &[FieldView<'_>]) {
        // A valid user decision accepts the open points of the record as they are.
        if meta.decision.is_some() && decision_problem(meta).is_none() {
            return;
        }
        let own = Origin {
            source: meta.source.clone(),
            status: meta.status,
        };
        let mut origins = vec![(String::new(), own.clone())];
        let merged = meta.merged.as_deref();
        // What the layer contributed is judged on its own, whatever the base says.
        if let Some(m) = merged.filter(|m| !m.changes.is_empty() && m.layer != own) {
            origins.push((String::new(), m.layer.clone()));
        }
        for f in fields {
            let Some(status) = f.status else { continue };
            let source = match merged {
                Some(m) if m.changes.contains(&format!("{}/status", f.place)) => &m.layer.source,
                Some(m) => &m.base.source,
                None => &meta.source,
            };
            let source = source.clone();
            origins.push((f.path.clone(), Origin { source, status }));
        }
        for (field, origin) in origins {
            if origin.status != Status::Verified {
                self.findings.push(ValidationError::Phase1NotVerified {
                    kind,
                    key: key.to_owned(),
                    field,
                    status: origin.status,
                    source: origin.source,
                });
            }
        }
        let empty: Vec<_> = fields
            .iter()
            .filter(|f| f.meaning.trim().is_empty())
            .map(|f| f.path.clone())
            .collect();
        if !empty.is_empty() {
            self.findings.push(ValidationError::EmptyMeaning {
                kind,
                key: key.to_owned(),
                fields: empty,
            });
        }
        // A field without meaning is reported above; its unit follows from the meaning.
        let open: Vec<_> = fields
            .iter()
            .filter(|f| !f.meaning.trim().is_empty())
            .filter(|f| f.quantity.as_ref().is_some_and(Quantity::is_incomplete))
            .map(|f| f.path.clone())
            .collect();
        if !open.is_empty() {
            self.findings.push(ValidationError::MissingUnitOrRange {
                kind,
                key: key.to_owned(),
                fields: open,
            });
        }
    }

    fn enums(&mut self) {
        for e in &self.catalog.enums {
            let phase_1 = self.phase_1_uses.enums.contains(&*e.name);
            self.record("enum", &e.name, &e.meta, phase_1, &[]);
            let Some(underlying) = e.underlying else {
                continue;
            };
            let values = e.wire_values().iter();
            for v in values.filter(|v| !underlying.contains(v.value)) {
                let reason = format!("{} does not fit into {}", v.value, underlying.as_str());
                self.invalid("enum", &e.name, &v.name, reason);
            }
        }
    }

    /// Every value of the enum must be expressible in the field, so that encoding cannot fail.
    fn enum_values_fit(
        &mut self,
        kind: &'static str,
        key: &str,
        field: &str,
        e: &EnumDef,
        fits: impl Fn(i64) -> bool,
    ) {
        if let Some(v) = e.wire_values().iter().find(|v| !fits(v.value)) {
            let reason = format!("`{}` of `{}` ({}) does not fit", v.name, e.name, v.value);
            self.invalid(kind, key, field, reason);
        }
    }

    fn nmt(&mut self) {
        let ids = self.catalog.nmt.iter();
        let ids = ids.map(|n| (n.id.to_string(), self.places("nmt", &n.name)));
        let found = duplicates("nmt_id", ids);
        self.findings.extend(found);
        for n in &self.catalog.nmt {
            let params: Vec<_> = n
                .params
                .iter()
                .map(|p| FieldView {
                    path: p.name.clone(),
                    place: format!("params/{}", p.name),
                    name: &p.name,
                    meaning: &p.meaning,
                    status: p.status,
                    ty: match &p.ty {
                        NmtTy::Unresolved(_) => TyState::Unresolved(p.ty.to_string()),
                        NmtTy::Unknown(ty) => TyState::Unknown(ty.clone()),
                        _ => TyState::Known,
                    },
                    quantity: matches!(p.ty, NmtTy::U8 | NmtTy::U16 | NmtTy::U32 | NmtTy::I32)
                        .then(|| Quantity::of(p.unit.as_deref(), p.range.as_deref())),
                })
                .collect();
            self.record("nmt", &n.name, &n.meta, n.phase == PHASE_1, &params);
        }
    }

    /// Where a record is defined and overridden.
    fn places(&self, kind: &'static str, key: &str) -> Vec<Location> {
        let id = (kind, key.to_owned());
        self.catalog.origins.get(&id).cloned().unwrap_or_default()
    }

    fn invalid(&mut self, kind: &'static str, key: &str, field: &str, reason: impl Into<String>) {
        self.findings.push(ValidationError::InvalidLayout {
            kind,
            key: key.to_owned(),
            field: field.to_owned(),
            reason: reason.into(),
        });
    }

    fn unknown_reference(&mut self, kind: &'static str, key: &str, field: &str, target: String) {
        self.findings.push(ValidationError::UnknownReference {
            kind,
            key: key.to_owned(),
            field: field.to_owned(),
            target,
        });
    }
}

/// `Duplicate` findings for values that occur more than once, with all places involved.
fn duplicates(
    kind: &'static str,
    values: impl Iterator<Item = (String, Vec<Location>)>,
) -> Vec<ValidationError> {
    let mut seen: BTreeMap<String, (usize, BTreeSet<Location>)> = BTreeMap::new();
    for (key, places) in values {
        let (count, locations) = seen.entry(key).or_default();
        *count += 1;
        locations.extend(places);
    }
    seen.into_iter()
        .filter(|(_, (count, _))| *count > 1)
        .map(|(key, (_, locations))| ValidationError::Duplicate {
            kind,
            key,
            locations: locations.into_iter().collect(),
        })
        .collect()
}
