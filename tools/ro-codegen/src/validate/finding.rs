//! What validation reports.

use std::fmt;

use crate::model::{Location, Status};

/// Whether a finding makes the catalog unusable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The catalog is wrong; nothing may be generated from it.
    Error,
    /// The catalog is consistent but incomplete.
    Warning,
}

/// A finding of [`validate`](crate::validate()).
///
/// `kind` is the record kind (`tcp_opcode`, `tcp_message`, `rep_field`, …) and `key` the key of the
/// record, with the keys of the enclosing records in front: `0x03/0x01 s2c`. `field` is the dotted
/// path of a field within its record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    /// Two records of one layer, or two entries of one list, have the same key.
    Duplicate {
        /// Record kind, or the kind of number that must be unique (`nmt_id`, `rpc_index`, …).
        kind: &'static str,
        /// The shared key.
        key: String,
        /// The records involved; a single one when the duplicates are in a list of that record.
        locations: Vec<Location>,
    },
    /// Two login HTTP API endpoints answer the same method and path.
    DuplicateRoute {
        /// The method, for example `POST`.
        method: &'static str,
        /// The path, for example `/login`.
        path: String,
        /// The endpoints involved.
        locations: Vec<Location>,
    },
    /// The build layer overrides something the base layer does not contain.
    DanglingOverride {
        /// Record kind.
        kind: &'static str,
        /// Key without counterpart in the base.
        key: String,
        /// The overriding record.
        location: Location,
    },
    /// The base layer contains values that vary by build (R-PROTO-11).
    BuildValueInBase {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The values, for example `checksum` or `fields/RemoteRole/handle`.
        values: Vec<String>,
        /// The record.
        location: Location,
    },
    /// A catalog file directly in `builds/`. It belongs to no build and is never read.
    FileOutsideLayer {
        /// Path relative to the catalog root.
        file: String,
    },
    /// A type string outside the vocabulary.
    UnknownType {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field.
        field: String,
        /// The type string.
        ty: String,
    },
    /// A name that points to nothing: an enum, a struct, or a field used by `len`, `cond`, `when`.
    UnknownReference {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field that contains the reference.
        field: String,
        /// What is referenced, for example `enum ENetRole`.
        target: String,
    },
    /// The parts of a record contradict each other, so no codec can be derived from it.
    InvalidLayout {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field, or empty when the record itself is meant.
        field: String,
        /// What is wrong.
        reason: String,
    },
    /// A name that cannot become a Rust identifier, or that becomes the same identifier as another
    /// name of its namespace (see [`ident`](crate::ident) for the conversion).
    InvalidIdentifier {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field, or empty when the name of the record itself is meant.
        field: String,
        /// What is wrong.
        reason: String,
    },
    /// A Socket.IO event record whose wire name is not in the vocabulary of its service for that
    /// direction.
    UnknownEventName {
        /// Key of the event record.
        key: String,
        /// The service.
        service: &'static str,
        /// `c2s` or `s2c`.
        direction: &'static str,
        /// The wire name.
        event: String,
    },
    /// `source` is empty.
    EmptySource {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
    },
    /// `decision` is not a decision number like `K85`, or `decision_reason` is missing or empty,
    /// or a reason stands without a decision.
    InvalidDecision {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// What is wrong.
        reason: String,
    },
    /// A placeholder instead of a meaningful name (R-PROTO-1).
    ForbiddenName {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field, or empty when the name of the record itself is meant.
        field: String,
    },
    /// A type that is explicitly marked as not known.
    UnresolvedType {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field.
        field: String,
        /// The type string.
        ty: String,
    },
    /// A string whose encoding is explicitly marked as not known.
    UnresolvedEncoding {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field.
        field: String,
    },
    /// A record needed in phase 1, or one of its fields, is not `verified`. For a merged record both
    /// contributions are checked on their own.
    Phase1NotVerified {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The field with its own status, or empty when the record itself is meant.
        field: String,
        /// The status it has.
        status: Status,
        /// The source that gives this status; for a field the source of its record.
        source: String,
    },
    /// A record needed in phase 1 has fields without a meaning (R-PROTO-1).
    EmptyMeaning {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The fields.
        fields: Vec<String>,
    },
    /// A record needed in phase 1 has quantities (numbers, vectors, rotators, times) with a meaning
    /// but without `unit` or `range` (R-PROTO-1). Enum values, constants and booleans need neither.
    MissingUnitOrRange {
        /// Record kind.
        kind: &'static str,
        /// Record key.
        key: String,
        /// The fields.
        fields: Vec<String>,
    },
    /// Fields of a class have no handle after merging the build layer.
    MissingHandle {
        /// Class name.
        class: String,
        /// The fields.
        fields: Vec<String>,
    },
    /// A `rep_movement` field has no `quantization` (the actor's levels): it gets no codec until
    /// the levels are in the catalog. A warning, so that the legacy import, which has no source for
    /// them, stays valid.
    MissingQuantization {
        /// Class name.
        class: String,
        /// The field.
        field: String,
    },
    /// An RPC has no index after merging the build layer.
    MissingIndex {
        /// Key of the RPC.
        key: String,
    },
    /// There is no directory `builds/<build>`: only the base layer was read.
    NoBuildLayer {
        /// The requested build.
        build: String,
    },
    /// The catalog has no records, so nothing was checked.
    EmptyCatalog,
    /// A message record lacks a key of the implementation matrix (K112) or has an invalid one:
    /// no `phase`, a `phase` outside 1..=11 or no `impl`; a `refusal` or `never_sent` that does not
    /// hold (K219 (7)); or the matrix settings are invalid.
    MatrixKey {
        /// Record kind, or `implementation_matrix` for the settings.
        kind: &'static str,
        /// Record key.
        key: String,
        /// What is wrong.
        problem: String,
    },
}

impl ValidationError {
    /// Whether the finding is an error or a warning.
    pub fn severity(&self) -> Severity {
        match self {
            Self::Duplicate { .. }
            | Self::DuplicateRoute { .. }
            | Self::DanglingOverride { .. }
            | Self::BuildValueInBase { .. }
            | Self::FileOutsideLayer { .. }
            | Self::UnknownType { .. }
            | Self::UnknownReference { .. }
            | Self::InvalidLayout { .. }
            | Self::InvalidIdentifier { .. }
            | Self::UnknownEventName { .. }
            | Self::EmptySource { .. }
            | Self::InvalidDecision { .. }
            | Self::ForbiddenName { .. }
            | Self::MatrixKey { .. } => Severity::Error,
            // A missing handle or index is a warning: for component classes such as
            // SocialSystemComponent_C the sources list the properties but no RepLayout handles, and
            // such a class must be importable before it is needed. Encoding it needs the handle, so
            // the generated table has to carry an Option or leave the field out.
            Self::UnresolvedType { .. }
            | Self::UnresolvedEncoding { .. }
            | Self::Phase1NotVerified { .. }
            | Self::EmptyMeaning { .. }
            | Self::MissingUnitOrRange { .. }
            | Self::MissingHandle { .. }
            | Self::MissingQuantization { .. }
            | Self::MissingIndex { .. }
            | Self::NoBuildLayer { .. }
            | Self::EmptyCatalog => Severity::Warning,
        }
    }

    /// The name of the variant, for counting.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Duplicate { .. } => "Duplicate",
            Self::DuplicateRoute { .. } => "DuplicateRoute",
            Self::DanglingOverride { .. } => "DanglingOverride",
            Self::BuildValueInBase { .. } => "BuildValueInBase",
            Self::FileOutsideLayer { .. } => "FileOutsideLayer",
            Self::UnknownType { .. } => "UnknownType",
            Self::UnknownReference { .. } => "UnknownReference",
            Self::InvalidLayout { .. } => "InvalidLayout",
            Self::InvalidIdentifier { .. } => "InvalidIdentifier",
            Self::UnknownEventName { .. } => "UnknownEventName",
            Self::EmptySource { .. } => "EmptySource",
            Self::InvalidDecision { .. } => "InvalidDecision",
            Self::ForbiddenName { .. } => "ForbiddenName",
            Self::UnresolvedType { .. } => "UnresolvedType",
            Self::UnresolvedEncoding { .. } => "UnresolvedEncoding",
            Self::Phase1NotVerified { .. } => "Phase1NotVerified",
            Self::EmptyMeaning { .. } => "EmptyMeaning",
            Self::MissingUnitOrRange { .. } => "MissingUnitOrRange",
            Self::MissingHandle { .. } => "MissingHandle",
            Self::MissingQuantization { .. } => "MissingQuantization",
            Self::MissingIndex { .. } => "MissingIndex",
            Self::NoBuildLayer { .. } => "NoBuildLayer",
            Self::EmptyCatalog => "EmptyCatalog",
            Self::MatrixKey { .. } => "MatrixKey",
        }
    }
}

/// `kind key` or `kind key, field f`.
struct Place<'a>(&'a str, &'a str, &'a str);

impl fmt::Display for Place<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} `{}`", self.0, self.1)?;
        if !self.2.is_empty() {
            write!(f, ", field `{}`", self.2)?;
        }
        Ok(())
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate {
                kind,
                key,
                locations,
            } => {
                write!(f, "duplicate {kind} `{key}`:")?;
                locations.iter().try_for_each(|l| write!(f, " {l}"))
            }
            Self::DuplicateRoute {
                method,
                path,
                locations,
            } => {
                write!(f, "duplicate route `{method} {path}`:")?;
                locations.iter().try_for_each(|l| write!(f, " {l}"))
            }
            Self::DanglingOverride {
                kind,
                key,
                location,
            } => write!(
                f,
                "{location}: overrides {kind} `{key}`, which is not in the base layer"
            ),
            Self::BuildValueInBase {
                kind,
                key,
                values,
                location,
            } => write!(
                f,
                "{location}: {kind} `{key}` has values in the base layer that vary by build: {}",
                values.join(", ")
            ),
            Self::FileOutsideLayer { file } => write!(
                f,
                "{file}: belongs to no build and is not read; move it to `builds/<build>/`"
            ),
            Self::UnknownType {
                kind,
                key,
                field,
                ty,
            } => write!(f, "{}: unknown type `{ty}`", Place(kind, key, field)),
            Self::UnknownReference {
                kind,
                key,
                field,
                target,
            } => write!(
                f,
                "{}: refers to {target}, which does not exist there",
                Place(kind, key, field)
            ),
            Self::InvalidLayout {
                kind,
                key,
                field,
                reason,
            } => write!(f, "{}: {reason}", Place(kind, key, field)),
            Self::InvalidIdentifier {
                kind,
                key,
                field,
                reason,
            } => write!(f, "{}: {reason}", Place(kind, key, field)),
            Self::UnknownEventName {
                key,
                service,
                direction,
                event,
            } => write!(
                f,
                "{}: event name `{event}` is not in the {direction} vocabulary of service `{service}`",
                Place("socketio_event", key, "")
            ),
            Self::EmptySource { kind, key } => {
                write!(f, "{}: `source` is empty", Place(kind, key, ""))
            }
            Self::InvalidDecision { kind, key, reason } => {
                write!(f, "{}: {reason}", Place(kind, key, ""))
            }
            Self::ForbiddenName { kind, key, field } => write!(
                f,
                "{}: placeholder name (R-PROTO-1)",
                Place(kind, key, field)
            ),
            Self::UnresolvedType {
                kind,
                key,
                field,
                ty,
            } => write!(f, "{}: type is open (`{ty}`)", Place(kind, key, field)),
            Self::UnresolvedEncoding { kind, key, field } => {
                write!(f, "{}: encoding is open", Place(kind, key, field))
            }
            Self::Phase1NotVerified {
                kind,
                key,
                field,
                status,
                source,
            } => write!(
                f,
                "{}: needed in phase 1 but {} (source: {source})",
                Place(kind, key, field),
                status.as_str()
            ),
            Self::EmptyMeaning { kind, key, fields } => write!(
                f,
                "{}: needed in phase 1, no meaning for: {}",
                Place(kind, key, ""),
                fields.join(", ")
            ),
            Self::MissingUnitOrRange { kind, key, fields } => write!(
                f,
                "{}: needed in phase 1, no unit or range for: {}",
                Place(kind, key, ""),
                fields.join(", ")
            ),
            Self::MissingHandle { class, fields } => write!(
                f,
                "{}: no handle for: {}",
                Place("udp_class", class, ""),
                fields.join(", ")
            ),
            Self::MissingQuantization { class, field } => write!(
                f,
                "{}: no `quantization` (the actor's levels), so no codec",
                Place("udp_class", class, field)
            ),
            Self::MissingIndex { key } => write!(f, "{}: no index", Place("rpc", key, "")),
            Self::NoBuildLayer { build } => write!(
                f,
                "there is no layer `builds/{build}`: only the base layer was read"
            ),
            Self::EmptyCatalog => f.write_str("the catalog has no records: nothing was checked"),
            Self::MatrixKey { kind, key, problem } => {
                write!(f, "{}: {problem}", Place(kind, key, ""))
            }
        }
    }
}
