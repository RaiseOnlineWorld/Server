//! The protocol implementation matrix (user decision K112): every message record of the catalog
//! with the phase that owns it, how far the server implements it, its catalog status and whether a
//! test proves it.
//!
//! # Records
//!
//! The matrix holds every TCP message (opcode and sub-opcode, per direction and layout), every UDP
//! RPC, every NMT message, every login HTTP endpoint and every Socket.IO event. Each has a
//! **record id**, the name tests use for it:
//!
//! | Carrier | Id | Example |
//! | --- | --- | --- |
//! | TCP | `tcp:<opcode>:<message name>` | `tcp:0x01:login_request` |
//! | UDP RPC | `rpc:<class>.<name>` | `rpc:MMOPlayerController_C.AuthorizeEnterGame` |
//! | NMT | `nmt:<name>` | `nmt:Hello` |
//! | HTTP | `http:<endpoint name>` | `http:pre_login` |
//! | Socket.IO | `socketio:<service>.<direction>.<name>` | `socketio:clan.c2s.get_server` |
//!
//! # The `tested` column
//!
//! A record is **tested** when the source of a registered test binary carries a coverage marker
//! that names its id. A marker is a line comment whose text starts with `covers:`, followed by one or
//! more record ids, for example `// covers: tcp:0x80:ping_keepalive tcp:0x80:pong`. It sits directly
//! above the test that sends, decodes or answers the message (the test must exercise the record's
//! codec or handler): the next line that is neither blank nor a comment starts the attributes of
//! the test function, which include a test attribute (`#[test]`, `#[tokio::test]`, `#[sqlx::test]`,
//! …) and no `#[ignore]`. A marker elsewhere (an inner doc comment `//!`, above a helper or an
//! ignored test, in production code) is misplaced, and text inside string literals and block
//! comments is never a marker.
//!
//! The marker of a codec test ([`CODEC_CRATE`]) shows that a record reads and writes, not that the server
//! serves it: such a row counts as tested, but as `implemented + tested` only beside a marker of another
//! crate (Phase 4 Task 20, M-7).
//!
//! A test binary is registered when `.config/nextest.toml` names it with `binary_id(..)` in one of
//! its category profiles (every profile but `default`). The sources of a binary are
//! `<crate>/tests/<name>.rs` and the files below `<crate>/tests/<name>/` for `crate::name`, and
//! the files below `<crate>/src/` for the unit tests of a library (`binary_id(crate)`); `<crate>`
//! is `crates/<crate>` or `tools/<crate>`. Shared helpers (`tests/common/`) belong to no binary,
//! and binaries given by a pattern or a `bin/` target are not scanned. A marker that names no record
//! is an error of the gate test, so a renamed record cannot keep a stale proof; so is a misplaced
//! marker.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::generate::escape;
use crate::kind::{event_key, rpc_key};
use crate::model::{
    Catalog, CurrentClient, ImplState, MATRIX_PHASES, NmtDir, Status, UnnamedMessage, VerifiedHow,
    VerifiedMark,
};
use crate::validate::ValidationError;

/// The protocol a record belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Carrier {
    /// Zone TCP messages.
    Tcp,
    /// UDP remote procedure calls.
    Rpc,
    /// UDP control channel messages.
    Nmt,
    /// Login HTTP endpoints.
    Http,
    /// Socket.IO events of the side services.
    SocketIo,
}

impl Carrier {
    /// Every carrier, in the order of the document.
    pub const ALL: [Self; 5] = [Self::Tcp, Self::Rpc, Self::Nmt, Self::Http, Self::SocketIo];

    /// The prefix of the record ids.
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Rpc => "rpc",
            Self::Nmt => "nmt",
            Self::Http => "http",
            Self::SocketIo => "socketio",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Tcp => "TCP messages",
            Self::Rpc => "UDP RPCs",
            Self::Nmt => "NMT messages",
            Self::Http => "HTTP endpoints",
            Self::SocketIo => "Socket.IO events",
        }
    }
}

/// One record of the matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixRecord {
    /// The protocol.
    pub carrier: Carrier,
    /// Record kind as validation names it (`tcp_message`, `rpc`, `nmt`, `endpoint`,
    /// `socketio_event`).
    pub kind: &'static str,
    /// Record key as validation names it.
    pub key: String,
    /// The record id that coverage markers use.
    pub id: String,
    /// Who sends it: `c2s`, `s2c`, `both` or `-` (HTTP: request and response).
    pub direction: &'static str,
    /// The owning phase.
    pub phase: Option<u8>,
    /// The implementation state.
    pub impl_state: Option<ImplState>,
    /// The catalog status of the record.
    pub status: Status,
    /// Whether a field of the record, at any depth, is marked `secret` (K120: `sensitive` and
    /// unresolved fields are logged in the development wire log): the wire log (Task 41) never
    /// writes its raw bytes, only its decoded parameters through the redacting `Debug`. HTTP
    /// endpoints are always `true`: the wire log never writes them, and their objects are not walked.
    pub redacted: bool,
    /// Whether the record carries content the catalog does not model key by key: a Socket.IO event
    /// kept as any object (`raw_object`), with a `json` or `json_list` key, or that echoes a request
    /// (`echoes_request_of`). The wire log writes its JSON with the string values of
    /// secret-looking keys replaced (`ro_protocol::wire_dump::scrub_json`).
    pub unvetted: bool,
    /// Whether a record the server sends (`s2c` or `both`) may name other players: a field whose
    /// name has an identity word ([`IDENTITY_WORDS`], at any depth), or a `json` / `json_list` key
    /// of unknown content. The wire log writes no raw bytes or JSON of such a record while it is
    /// not `implemented` (only the connection's own data may be logged).
    pub others: bool,
}

/// Words of a field name that may name another player (Task 41 fix round 1, M4). Names are split
/// into words at `_` and at case changes (`CharacterName` = character, name).
pub const IDENTITY_WORDS: [&str; 17] = [
    "name",
    "names",
    "nick",
    "nickname",
    "character",
    "char",
    "member",
    "members",
    "player",
    "players",
    "user",
    "sender",
    "owner",
    "seller",
    "buyer",
    "account",
    "friend",
];

/// The words of a name, lower case: split at `_`, `-`, spaces and where the case changes.
fn name_words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut out = Vec::new();
    let mut word = String::new();
    for (i, c) in chars.iter().enumerate() {
        if matches!(c, '_' | '-' | ' ') {
            out.push(std::mem::take(&mut word));
            continue;
        }
        let prev = i.checked_sub(1).and_then(|p| chars.get(p));
        let next = chars.get(i + 1);
        let starts = c.is_ascii_uppercase()
            && prev.is_some_and(|p| {
                p.is_ascii_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_ascii_uppercase() && next.is_some_and(char::is_ascii_lowercase))
            });
        if starts {
            out.push(std::mem::take(&mut word));
        }
        word.push(c.to_ascii_lowercase());
    }
    out.push(word);
    out.retain(|w| !w.is_empty());
    out
}

/// Whether a field name has an identity word.
pub fn names_identity(name: &str) -> bool {
    name_words(name)
        .iter()
        .any(|w| IDENTITY_WORDS.contains(&w.as_str()))
}

/// Whether a direction is one the server sends.
fn server_sends(direction: &str) -> bool {
    matches!(direction, "s2c" | "both")
}

/// Every message record of the catalog, in the order of the catalog per carrier.
pub fn records(c: &Catalog) -> Vec<MatrixRecord> {
    let mut out = Vec::new();
    for opcode in &c.tcp {
        for m in &opcode.sub_opcodes {
            out.push(MatrixRecord {
                carrier: Carrier::Tcp,
                kind: "tcp_message",
                key: crate::generate::tcp_message_key(opcode, m),
                id: format!("tcp:{:#04x}:{}", opcode.id, m.name),
                direction: m.direction.as_str(),
                phase: m.phase.or(opcode.phase),
                impl_state: m.impl_state,
                status: m.meta.status,
                redacted: tcp_fields_redacted(&m.fields),
                unvetted: false,
                others: server_sends(m.direction.as_str()) && tcp_fields_identity(&m.fields),
            });
        }
    }
    for r in &c.rpcs {
        let key = rpc_key(&r.class, &r.name);
        out.push(MatrixRecord {
            carrier: Carrier::Rpc,
            kind: "rpc",
            id: format!("rpc:{key}"),
            key,
            direction: r.direction.as_str(),
            phase: r.phase,
            impl_state: r.impl_state,
            status: r.meta.status,
            redacted: r
                .params
                .iter()
                .any(|p| p.secret || rep_ty_redacted(c, &p.ty, 0)),
            unvetted: false,
            others: server_sends(r.direction.as_str())
                && r.params.iter().any(|p| {
                    names_identity(p.client_name.as_deref().unwrap_or(&p.name))
                        || rep_ty_identity(c, &p.ty, 0)
                }),
        });
    }
    for n in &c.nmt {
        out.push(MatrixRecord {
            carrier: Carrier::Nmt,
            kind: "nmt",
            key: n.name.clone(),
            id: format!("nmt:{}", n.name),
            direction: match n.direction {
                Some(NmtDir::S2C) => "s2c",
                Some(NmtDir::C2S) => "c2s",
                Some(NmtDir::Both) => "both",
                None => "-",
            },
            phase: n.phase,
            impl_state: n.impl_state,
            status: n.meta.status,
            redacted: n.params.iter().any(|p| p.secret),
            unvetted: false,
            others: n.direction.is_some_and(|d| !matches!(d, NmtDir::C2S))
                && n.params.iter().any(|p| names_identity(&p.name)),
        });
    }
    for e in &c.endpoints {
        out.push(MatrixRecord {
            carrier: Carrier::Http,
            kind: "endpoint",
            key: e.name.clone(),
            id: format!("http:{}", e.name),
            direction: "-",
            phase: e.phase,
            impl_state: e.impl_state,
            status: e.meta.status,
            redacted: true,
            unvetted: true,
            others: true,
        });
    }
    for e in &c.socketio_events {
        let key = event_key(e.service.as_str(), e.direction.as_str(), &e.name);
        out.push(MatrixRecord {
            carrier: Carrier::SocketIo,
            kind: "socketio_event",
            id: format!("socketio:{key}"),
            key,
            direction: e.direction.as_str(),
            phase: e.phase,
            impl_state: e.impl_state,
            status: e.meta.status,
            redacted: e.params.iter().any(|p| p.secret),
            unvetted: e.raw_object
                || e.echoes_request_of.is_some()
                || e.params.iter().any(sio_json),
            others: server_sends(e.direction.as_str())
                && e.params.iter().any(|p| {
                    sio_json(p)
                        || names_identity(&p.json_name)
                        || p.fields.iter().any(|f| names_identity(&f.json_name))
                }),
        });
    }
    out
}

/// Whether a Socket.IO key holds JSON of unknown content.
fn sio_json(p: &crate::model::SioParam) -> bool {
    matches!(
        p.ty,
        crate::model::SioTy::Json | crate::model::SioTy::JsonList
    )
}

/// Whether a TCP field list, at any depth, has a field with an identity word in its name.
fn tcp_fields_identity(fields: &[crate::model::TcpField]) -> bool {
    fields.iter().any(|f| {
        names_identity(f.client_name.as_deref().unwrap_or(&f.name))
            || names_identity(&f.name)
            || tcp_fields_identity(&f.fields)
    })
}

/// Whether a value of `ty` holds, at any depth, a struct member with an identity word in its name
/// (a struct missing from the catalog counts, failing closed).
fn rep_ty_identity(c: &Catalog, ty: &crate::model::RepTy, depth: usize) -> bool {
    use crate::model::RepTy;
    if depth > MAX_STRUCT_DEPTH {
        return true;
    }
    match ty {
        RepTy::Array(element) => rep_ty_identity(c, element, depth + 1),
        RepTy::Struct(name) => c.structs.iter().find(|s| s.name == *name).is_none_or(|s| {
            s.fields.iter().any(|f| {
                names_identity(f.client_name.as_deref().unwrap_or(&f.name))
                    || rep_ty_identity(c, &f.ty, depth + 1)
            })
        }),
        _ => false,
    }
}

/// Whether a TCP field list, at any depth, has a field marked `secret`.
fn tcp_fields_redacted(fields: &[crate::model::TcpField]) -> bool {
    fields
        .iter()
        .any(|f| f.secret || tcp_fields_redacted(&f.fields))
}

/// The deepest struct nesting [`rep_ty_redacted`] follows; deeper (or a struct that is not in the
/// catalog) counts as redacted, so the answer fails closed.
const MAX_STRUCT_DEPTH: usize = 32;

/// Whether a value of `ty` holds, at any depth, a struct member marked `secret` (fail closed for
/// a struct that is not in the catalog or nested too deep).
fn rep_ty_redacted(c: &Catalog, ty: &crate::model::RepTy, depth: usize) -> bool {
    use crate::model::RepTy;
    if depth > MAX_STRUCT_DEPTH {
        return true;
    }
    match ty {
        RepTy::Array(element) => rep_ty_redacted(c, element, depth + 1),
        RepTy::Struct(name) => c.structs.iter().find(|s| s.name == *name).is_none_or(|s| {
            s.fields
                .iter()
                .any(|f| f.secret || rep_ty_redacted(c, &f.ty, depth + 1))
        }),
        _ => false,
    }
}

/// The validation findings of the matrix keys: a `phase` outside 1..=11 ([`MATRIX_PHASES`]) always;
/// with matrix settings also a missing `phase` or `impl`, a `closed_phase` above 11 and two records
/// with one record id.
pub(crate) fn findings(c: &Catalog) -> Vec<ValidationError> {
    let mut out = Vec::new();
    let problem = |kind, key: &str, problem: String| ValidationError::MatrixKey {
        kind,
        key: key.to_owned(),
        problem,
    };
    if let Some(settings) = &c.matrix
        && settings.closed_phase > *MATRIX_PHASES.end()
    {
        out.push(problem(
            "implementation_matrix",
            "closed_phase",
            format!(
                "`closed_phase` {} is outside 0..={}",
                settings.closed_phase,
                MATRIX_PHASES.end()
            ),
        ));
    }
    let mut unnamed = BTreeSet::new();
    for message in c.matrix.iter().flat_map(|s| &s.unnamed) {
        let mut wrong = |text: String| {
            out.push(problem("implementation_matrix", &message.id, text));
        };
        if !MATRIX_PHASES.contains(&message.phase) {
            wrong(outside(message.phase));
        }
        if !matches!(message.direction.as_str(), "c2s" | "s2c") {
            wrong(format!(
                "`direction` `{}` is neither `c2s` nor `s2c`",
                message.direction
            ));
        }
        if message.evidence.trim().is_empty() || message.question.trim().is_empty() {
            wrong("an unnamed message needs `evidence` and `question`".to_owned());
        }
        if !unnamed.insert(message.id.as_str()) {
            wrong("listed twice under `unnamed`".to_owned());
        }
    }
    out.extend(mark_findings(c));
    for opcode in &c.tcp {
        if let Some(phase) = opcode.phase.filter(|p| !MATRIX_PHASES.contains(p)) {
            out.push(problem(
                "tcp_opcode",
                &format!("{:#04x}", opcode.id),
                outside(phase),
            ));
        }
    }
    let all = records(c);
    let mut seen = BTreeSet::new();
    for r in &all {
        // Without a matrix, a shared id is already a duplicate message name.
        if c.matrix.is_some() && !seen.insert(r.id.as_str()) {
            out.push(problem(
                r.kind,
                &r.key,
                format!("another record has the matrix id `{}`", r.id),
            ));
        }
    }
    for r in all {
        match r.phase {
            Some(phase) if !MATRIX_PHASES.contains(&phase) => {
                out.push(problem(r.kind, &r.key, outside(phase)));
            }
            None if c.matrix.is_some() => out.push(problem(
                r.kind,
                &r.key,
                "no `phase`: every message record has an owning phase (K112)".to_owned(),
            )),
            _ => {}
        }
        if r.impl_state.is_none() && c.matrix.is_some() {
            out.push(problem(
                r.kind,
                &r.key,
                "no `impl` (`none`, `stub` or `implemented`, K112)".to_owned(),
            ));
        }
    }
    out
}

/// The findings of the client version and of the marks of the verified file (K254): a version that is
/// no `<number>.<number>.<number>`, a mark for no record, without evidence or given twice.
fn mark_findings(c: &Catalog) -> Vec<ValidationError> {
    let Some(settings) = &c.matrix else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut wrong = |key: &str, problem: String| {
        out.push(ValidationError::MatrixKey {
            kind: "verified_on",
            key: key.to_owned(),
            problem,
        });
    };
    if let Some(current) = &settings.current {
        for version in std::iter::once(&current.version).chain(&current.previous_version) {
            if !is_version(version) {
                wrong("current", not_a_version(version));
            }
        }
    }
    let ids: BTreeSet<String> = records(c).into_iter().map(|r| r.id).collect();
    let mut seen = BTreeSet::new();
    for mark in &settings.verified {
        if !ids.contains(&mark.id) {
            wrong(&mark.id, "a mark for no record of the matrix".to_owned());
        }
        if !is_version(&mark.version) {
            wrong(&mark.id, not_a_version(&mark.version));
        }
        if mark.evidence.trim().is_empty() {
            wrong(&mark.id, "a mark without `evidence`".to_owned());
        }
        if !seen.insert((&mark.id, &mark.version, mark.how)) {
            wrong(
                &mark.id,
                format!("marked twice: {} by {}", mark.version, mark.how.as_str()),
            );
        }
    }
    out
}

fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn not_a_version(text: &str) -> String {
    format!("`{text}` is no client version such as `17.0.0`")
}

fn outside(phase: u8) -> String {
    format!(
        "`phase` {phase} is outside {}..={}",
        MATRIX_PHASES.start(),
        MATRIX_PHASES.end()
    )
}

/// One coverage marker found in a test source.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Marker {
    /// The record id it names.
    pub id: String,
    /// The test binary, as nextest names it (`ro-game::tcp_session`).
    pub binary: String,
    /// The file, relative to the repository root with `/` separators, and the line.
    pub at: String,
}

/// The coverage markers of the registered test binaries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestEvidence {
    /// Every well-placed marker, sorted.
    pub markers: Vec<Marker>,
    /// Markers that do not sit directly above a test that runs: `<file>:<line>: <why>`, sorted.
    pub misplaced: Vec<String>,
    /// The registered binaries whose sources were scanned.
    pub binaries: BTreeSet<String>,
}

/// Why the test sources could not be read.
#[derive(Debug, thiserror::Error)]
pub enum EvidenceError {
    /// A file could not be read.
    #[error("{path}: {source}", path = .path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// `.config/nextest.toml` is not what it should be.
    #[error(".config/nextest.toml: {0}")]
    Registry(String),
}

/// The file that registers the test binaries, relative to the repository root.
pub const REGISTRY_FILE: &str = ".config/nextest.toml";

impl TestEvidence {
    /// Scans the test binaries registered in `root/.config/nextest.toml`. A root without that file
    /// has no evidence (a test catalog in a temporary directory).
    pub fn scan(root: &Path) -> Result<Self, EvidenceError> {
        Self::scan_tag(root, COVERS)
    }

    /// [`Self::scan`] for the markers that start with `tag` instead of `covers:` (the skill matrix, K224,
    /// uses `covers-skill:`).
    pub fn scan_tag(root: &Path, tag: &str) -> Result<Self, EvidenceError> {
        let registry = root.join(REGISTRY_FILE);
        let text = match std::fs::read_to_string(&registry) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => {
                return Err(EvidenceError::Io {
                    path: registry,
                    source,
                });
            }
        };
        let mut evidence = Self::default();
        for binary in registered_binaries(&text)? {
            let Some(files) = binary_sources(root, &binary)? else {
                continue;
            };
            for file in files {
                let content =
                    std::fs::read_to_string(&file).map_err(|source| EvidenceError::Io {
                        path: file.clone(),
                        source,
                    })?;
                let rel = relative(root, &file);
                evidence.add_tagged(tag, &binary, &rel, &content);
            }
            evidence.binaries.insert(binary);
        }
        evidence.markers.sort();
        evidence.markers.dedup();
        evidence.misplaced.sort();
        evidence.misplaced.dedup();
        Ok(evidence)
    }

    /// Adds the markers of one source file of `binary`. A marker counts only when it is a line
    /// comment outside string literals and block comments, not an inner doc comment (`//!`), and
    /// the next line that is neither blank nor a comment starts the attributes of a test function
    /// (`#[test]`, `#[tokio::test]`, `#[sqlx::test]`, … any attribute whose path ends in `test`)
    /// without `#[ignore]`. Any other marker is recorded in [`Self::misplaced`].
    pub fn add_markers(&mut self, binary: &str, file: &str, content: &str) {
        self.add_tagged(COVERS, binary, file, content);
    }

    /// [`Self::add_markers`] for the markers that start with `tag`.
    fn add_tagged(&mut self, tag: &str, binary: &str, file: &str, content: &str) {
        let lines: Vec<&str> = content.lines().collect();
        let in_code = line_starts_in_code(content);
        for (index, line) in lines.iter().enumerate() {
            if !in_code.get(index).copied().unwrap_or(true) {
                continue;
            }
            let ids = tagged_ids(line, tag);
            if ids.is_empty() {
                continue;
            }
            let at = format!("{file}:{}", index + 1);
            let placed = if line.trim_start().starts_with("//!") {
                Err("an inner doc comment marks no test")
            } else {
                placement(lines.get(index + 1..).unwrap_or_default())
            };
            match placed {
                Ok(()) => self.markers.extend(ids.into_iter().map(|id| Marker {
                    id: id.to_owned(),
                    binary: binary.to_owned(),
                    at: at.clone(),
                })),
                Err(why) => self.misplaced.push(format!("{at}: {why}")),
            }
        }
    }

    /// The binaries whose markers name `id`.
    pub fn binaries_of(&self, id: &str) -> BTreeSet<&str> {
        self.markers
            .iter()
            .filter(|m| m.id == id)
            .map(|m| m.binary.as_str())
            .collect()
    }
}

/// The record ids of a coverage marker line, or none.
pub fn marker_ids(line: &str) -> Vec<&str> {
    tagged_ids(line, COVERS)
}

/// The start of a coverage marker of the protocol matrix.
const COVERS: &str = "covers:";

/// The ids of a marker line that starts with `tag`, or none.
fn tagged_ids<'a>(line: &'a str, tag: &str) -> Vec<&'a str> {
    let Some(comment) = line.trim_start().strip_prefix("//") else {
        return Vec::new();
    };
    let comment = comment
        .strip_prefix('/')
        .or_else(|| comment.strip_prefix('!'))
        .unwrap_or(comment);
    let Some(ids) = comment.trim_start().strip_prefix(tag) else {
        return Vec::new();
    };
    ids.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .collect()
}

/// Whether the lines that follow a marker start a test that runs: the next line that is neither
/// blank nor a comment is an attribute, the attributes up to the `fn` line include a test
/// attribute and no `#[ignore` or `#[cfg_attr(…, ignore…)]`. An attribute may span several lines
/// (`#[sqlx::test(` … `)]`).
fn placement(after: &[&str]) -> Result<(), &'static str> {
    let mut rest = after
        .iter()
        .map(|l| l.trim())
        .skip_while(|l| l.is_empty() || l.starts_with("//"));
    let mut is_test = false;
    while let Some(line) = rest.next() {
        let Some(first) = line.strip_prefix("#[") else {
            return if !is_test {
                Err("not above a test function")
            } else if line.contains("fn ") {
                Ok(())
            } else {
                Err("the attributes are not followed by a function")
            };
        };
        let mut attribute = first.to_owned();
        let mut depth = bracket_depth(line);
        while depth > 0 {
            let Some(next) = rest.next() else {
                return Err("the attributes are not followed by a function");
            };
            attribute.push(' ');
            attribute.push_str(next);
            depth = depth.saturating_add(bracket_depth(next));
        }
        if attribute.starts_with("ignore") || conditionally_ignored(&attribute) {
            return Err("above an ignored test");
        }
        let path_end = attribute.find(['(', ']', ' ']).unwrap_or(attribute.len());
        let path = attribute.get(..path_end).unwrap_or_default();
        if path.rsplit("::").next() == Some("test") {
            is_test = true;
        }
    }
    Err("not above a test function")
}

/// The opening minus the closing square brackets of a line, outside string literals.
fn bracket_depth(line: &str) -> isize {
    let mut depth: isize = 0;
    let (mut in_string, mut escaped) = (false, false);
    for c in line.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' => depth = depth.saturating_add(1),
            ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

/// Whether an attribute (without its `#[`) is `cfg_attr(<condition>, …)` with `ignore` among the
/// attributes it applies: the test does not run under that condition.
fn conditionally_ignored(attribute: &str) -> bool {
    attribute.strip_prefix("cfg_attr(").is_some_and(|inner| {
        inner.split(',').skip(1).any(|part| {
            part.trim_start()
                .strip_prefix("ignore")
                .is_some_and(|after| {
                    !after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                })
        })
    })
}

/// Where the scanner of [`line_starts_in_code`] is.
#[derive(Clone, Copy, PartialEq)]
enum Lex {
    Code,
    LineComment,
    Str,
    RawStr(usize),
    Block(usize),
}

/// For every line of `content`: whether it starts in code, not inside a string literal or a block
/// comment, so that text inside literals is never read as a marker.
fn line_starts_in_code(content: &str) -> Vec<bool> {
    use Lex as State;
    let chars: Vec<char> = content.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let mut out = vec![true];
    let mut state = State::Code;
    let mut i = 0;
    while let Some(c) = at(i) {
        let next = at(i + 1);
        match state {
            State::Code => match (c, next) {
                ('/', Some('/')) => state = State::LineComment,
                ('/', Some('*')) => {
                    state = State::Block(1);
                    i += 1;
                }
                ('"', _) => state = string_start(&chars, i),
                ('\'', Some('\\')) => {
                    // An escaped char literal: the backslash, the escaped char, then up to and
                    // past its closing quote.
                    i += 3;
                    while at(i).is_some_and(|c| c != '\'' && c != '\n') {
                        i += 1;
                    }
                    if at(i) == Some('\'') {
                        i += 1;
                    }
                    continue;
                }
                ('\'', Some(_)) if at(i + 2) == Some('\'') => {
                    i += 3;
                    continue;
                }
                _ => {}
            },
            State::LineComment => {}
            State::Str => match c {
                '\\' if next != Some('\n') => {
                    i += 2;
                    continue;
                }
                '"' => state = State::Code,
                _ => {}
            },
            State::RawStr(hashes) => {
                if c == '"' && (1..=hashes).all(|k| at(i + k) == Some('#')) {
                    state = State::Code;
                    i += hashes;
                }
            }
            State::Block(depth) => match (c, next) {
                ('/', Some('*')) => {
                    state = State::Block(depth + 1);
                    i += 1;
                }
                ('*', Some('/')) => {
                    state = if depth <= 1 {
                        State::Code
                    } else {
                        State::Block(depth - 1)
                    };
                    i += 1;
                }
                _ => {}
            },
        }
        if c == '\n' {
            if state == State::LineComment {
                state = State::Code;
            }
            out.push(state == State::Code);
        }
        i += 1;
    }
    out
}

/// The string state that the quote at `quote` opens: a raw string when `r` and hashes precede it.
fn string_start(chars: &[char], quote: usize) -> Lex {
    let mut k = quote;
    let mut hashes = 0;
    while k > 0 && chars.get(k - 1) == Some(&'#') {
        k -= 1;
        hashes += 1;
    }
    let ident = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let raw = k > 0
        && chars.get(k - 1) == Some(&'r')
        && (k < 2
            || !ident(chars.get(k - 2))
            || (chars.get(k - 2) == Some(&'b') && (k < 3 || !ident(chars.get(k - 3)))));
    if raw { Lex::RawStr(hashes) } else { Lex::Str }
}

/// The binary ids named in the category profiles of the registry, sorted.
fn registered_binaries(text: &str) -> Result<BTreeSet<String>, EvidenceError> {
    let registry: toml::Table =
        toml::from_str(text).map_err(|e| EvidenceError::Registry(e.message().to_owned()))?;
    let profiles = registry
        .get("profile")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| EvidenceError::Registry("no [profile.*] tables".to_owned()))?;
    let mut out = BTreeSet::new();
    for (name, profile) in profiles {
        if name == "default" {
            continue;
        }
        let Some(filter) = profile.get("default-filter").and_then(toml::Value::as_str) else {
            continue;
        };
        let mut rest = filter;
        while let Some(start) = rest.find("binary_id(") {
            let after = rest.get(start + "binary_id(".len()..).unwrap_or_default();
            let Some(end) = after.find(')') else {
                return Err(EvidenceError::Registry(format!(
                    "profile `{name}`: unclosed binary_id("
                )));
            };
            let id = after.get(..end).unwrap_or_default().trim();
            // Patterns (`/regex/`) and binary targets name no test source of their own.
            if !id.starts_with('/') && !id.contains("::bin/") {
                out.insert(id.to_owned());
            }
            rest = after.get(end..).unwrap_or_default();
        }
    }
    Ok(out)
}

/// The source files of a registered binary, or `None` when its crate is not in `crates/` or
/// `tools/`.
fn binary_sources(root: &Path, binary: &str) -> Result<Option<Vec<PathBuf>>, EvidenceError> {
    let (krate, test) = match binary.split_once("::") {
        Some((krate, test)) => (krate, Some(test)),
        None => (binary, None),
    };
    let Some(dir) = ["crates", "tools"]
        .iter()
        .map(|d| root.join(d).join(krate))
        .find(|d| d.join("Cargo.toml").is_file())
    else {
        return Ok(None);
    };
    let mut files = Vec::new();
    match test {
        Some(test) => {
            let main = dir.join("tests").join(format!("{test}.rs"));
            if main.is_file() {
                files.push(main);
            }
            rust_files(&dir.join("tests").join(test), &mut files)?;
        }
        None => rust_files(&dir.join("src"), &mut files)?,
    }
    files.sort();
    Ok(Some(files))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), EvidenceError> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries {
        let path = entry
            .map_err(|source| EvidenceError::Io {
                path: dir.to_owned(),
                source,
            })?
            .path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn relative(root: &Path, path: &Path) -> String {
    let parts: Vec<_> = path
        .strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// The crate whose tests exercise the codecs alone.
const CODEC_CRATE: &str = "ro-protocol";

/// How far a record is checked on a client version (K256).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VersionCheck {
    /// Tried on this version, or verified on the previous one and unchanged since.
    Verified,
    /// Its layout holds on this version; its working or its meaning is not proven.
    LayoutChecked,
    /// Nothing shows that it holds on this version.
    ToCheckAgain,
    /// This version no longer has it.
    Gone,
}

/// A row of the matrix: the record and the binaries that test it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixRow {
    /// The record.
    pub record: MatrixRecord,
    /// The registered binaries whose markers name it.
    pub tested_by: Vec<String>,
    /// Its marks of every client version.
    pub marks: Vec<VerifiedMark>,
}

impl MatrixRow {
    /// Whether a mark proves the record on `version`.
    pub fn is_checked_on(&self, version: &str) -> bool {
        self.marks.iter().any(|m| m.version == version)
    }

    /// How far the record is checked on `version` (K256).
    pub fn check_on(&self, version: &str) -> VersionCheck {
        let mut check = VersionCheck::ToCheckAgain;
        for mark in self.marks.iter().filter(|m| m.version == version) {
            if mark.how == VerifiedHow::Removed {
                return VersionCheck::Gone;
            }
            // Reading a layout says nothing of a meaning the catalog only guesses.
            let verified = mark.how.verifies() && self.record.status == Status::Verified;
            if verified {
                check = VersionCheck::Verified;
            } else if check == VersionCheck::ToCheckAgain {
                check = VersionCheck::LayoutChecked;
            }
        }
        check
    }

    /// The status with the client version (K254, K256): `verified (17.0.0)`, `layout checked (17.0.0)`,
    /// `to check again (17.0.0)` or `not in 17.0.0`, with the catalog status when that is not `verified`;
    /// the catalog status alone when no version is named.
    pub fn status_text(&self, current: Option<&CurrentClient>) -> String {
        let status = self.record.status.as_str();
        let Some(CurrentClient { version, .. }) = current else {
            return status.to_owned();
        };
        let text = match self.check_on(version) {
            VersionCheck::Verified => return format!("verified ({version})"),
            VersionCheck::Gone => return format!("not in {version}"),
            VersionCheck::LayoutChecked => format!("layout checked ({version})"),
            VersionCheck::ToCheckAgain => format!("to check again ({version})"),
        };
        if self.record.status == Status::Verified {
            text
        } else {
            format!("{text}, {status}")
        }
    }

    /// What proves the record: the kinds of proof on the current version, else those of the older
    /// versions with their version.
    fn proof_text(&self, current: &CurrentClient) -> String {
        let checked = self.is_checked_on(&current.version);
        let mut proofs: Vec<String> = self
            .marks
            .iter()
            .filter(|m| !checked || m.version == current.version)
            .map(|m| {
                if checked && m.how == VerifiedHow::Unchanged {
                    format!("unchanged since {}", current.previous_build)
                } else if checked {
                    m.how.as_str().to_owned()
                } else {
                    format!("{} on {}", m.how.as_str(), m.version)
                }
            })
            .collect();
        proofs.sort();
        if proofs.is_empty() {
            "-".to_owned()
        } else {
            proofs.join(", ")
        }
    }

    /// Implemented and tested, or gone from the served client: a record the served build removed
    /// (`how = "removed"` on `current`'s version) needs no code (ruling on K368: `multiCastRunMontage`,
    /// removed from the client in build 2026-12-17, closes without a made-up `never_sent`).
    pub fn is_done(&self, current: Option<&CurrentClient>) -> bool {
        if current.is_some_and(|c| self.check_on(&c.version) == VersionCheck::Gone) {
            return true;
        }
        self.record.impl_state == Some(ImplState::Implemented) && self.is_handler_tested()
    }

    /// Whether a marker of another crate than the codecs' names the record.
    pub fn is_handler_tested(&self) -> bool {
        self.tested_by
            .iter()
            .any(|binary| binary.split("::").next() != Some(CODEC_CRATE))
    }
}

/// Totals of one phase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PhaseTotals {
    /// Rows owned by the phase.
    pub total: usize,
    /// Rows with `impl = "none"`.
    pub none: usize,
    /// Rows with `impl = "stub"`.
    pub stub: usize,
    /// Rows with `impl = "implemented"`.
    pub implemented: usize,
    /// Rows with at least one test.
    pub tested: usize,
    /// Rows that are implemented and tested.
    pub done: usize,
    /// Rows verified on the current client version; without a version the next four stay 0.
    pub verified: usize,
    /// Rows whose layout alone is checked on it.
    pub layout_checked: usize,
    /// Rows to check again on it.
    pub to_check: usize,
    /// Rows it no longer has.
    pub gone: usize,
}

/// The matrix of a catalog with the evidence of its tests, and what its gate finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matrix {
    /// Every row, in the order of [`records`].
    pub rows: Vec<MatrixRow>,
    /// The last closed phase (0 without matrix settings).
    pub closed_phase: u8,
    /// Messages of a recording that have no name yet; they are in no total.
    pub unnamed: Vec<UnnamedMessage>,
    /// The client version the rows are checked against (K254), if the settings name one.
    pub current: Option<CurrentClient>,
    /// Markers that name no record: `<id> (<file>:<line>)`.
    pub unknown_markers: Vec<String>,
    /// Markers that do not sit directly above a test that runs (see
    /// [`TestEvidence::add_markers`]): `<file>:<line>: <why>`.
    pub misplaced_markers: Vec<String>,
    /// Record ids that more than one record has; their rows would share one proof.
    pub duplicate_ids: Vec<String>,
}

impl Matrix {
    /// Joins the records of `c` with `evidence`.
    pub fn new(c: &Catalog, evidence: &TestEvidence) -> Self {
        let mut marks: BTreeMap<&str, Vec<VerifiedMark>> = BTreeMap::new();
        for mark in c.matrix.iter().flat_map(|s| &s.verified) {
            marks
                .entry(mark.id.as_str())
                .or_default()
                .push(mark.clone());
        }
        let rows: Vec<MatrixRow> = records(c)
            .into_iter()
            .map(|record| {
                let tested_by = evidence
                    .binaries_of(&record.id)
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
                let marks = marks.get(record.id.as_str()).cloned().unwrap_or_default();
                MatrixRow {
                    record,
                    tested_by,
                    marks,
                }
            })
            .collect();
        let ids: BTreeSet<&str> = rows.iter().map(|r| r.record.id.as_str()).collect();
        let unknown_markers = evidence
            .markers
            .iter()
            .filter(|m| !ids.contains(m.id.as_str()))
            .map(|m| format!("{} ({})", m.id, m.at))
            .collect();
        let mut seen = BTreeSet::new();
        let mut duplicate_ids: Vec<String> = rows
            .iter()
            .filter(|r| !seen.insert(r.record.id.as_str()))
            .map(|r| r.record.id.clone())
            .collect();
        duplicate_ids.sort();
        duplicate_ids.dedup();
        Self {
            closed_phase: c.matrix.as_ref().map_or(0, |s| s.closed_phase),
            current: c.matrix.as_ref().and_then(|s| s.current.clone()),
            unnamed: c
                .matrix
                .as_ref()
                .map_or_else(Vec::new, |s| s.unnamed.clone()),
            rows,
            unknown_markers,
            misplaced_markers: evidence.misplaced.clone(),
            duplicate_ids,
        }
    }

    /// Rows without a phase or without an implementation state: `<id>: no phase` / `no impl`.
    pub fn unassigned(&self) -> Vec<String> {
        let mut out = Vec::new();
        for row in &self.rows {
            let r = &row.record;
            if r.phase.is_none() {
                out.push(format!("{}: no phase", r.id));
            }
            if r.impl_state.is_none() {
                out.push(format!("{}: no impl", r.id));
            }
        }
        out
    }

    /// Rows of a closed phase that are not implemented and tested, with what they lack:
    /// `<id> (phase 1): impl stub, not tested`; an unnamed message of a closed phase lacks its name.
    pub fn open_in_closed_phases(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|row| row.record.phase.is_some_and(|p| p <= self.closed_phase))
            .filter(|row| !row.is_done(self.current.as_ref()))
            .map(|row| {
                let r = &row.record;
                let mut lacks = Vec::new();
                if r.impl_state != Some(ImplState::Implemented) {
                    lacks.push(format!("impl {}", impl_text(r.impl_state)));
                }
                if row.tested_by.is_empty() {
                    lacks.push("not tested".to_owned());
                } else if !row.is_handler_tested() {
                    lacks.push("only its codec tested".to_owned());
                }
                format!(
                    "{} (phase {}): {}",
                    r.id,
                    r.phase.unwrap_or_default(),
                    lacks.join(", ")
                )
            })
            .chain(
                self.unnamed
                    .iter()
                    .filter(|u| u.phase <= self.closed_phase)
                    .map(|u| format!("{} (phase {}): no name", u.id, u.phase)),
            )
            .collect()
    }

    /// Rows of the current client version that need a trial (K256): the layout alone is checked, or
    /// nothing is. Empty when no version is named.
    pub fn need_a_trial(&self) -> Vec<&MatrixRow> {
        let Some(current) = &self.current else {
            return Vec::new();
        };
        self.rows
            .iter()
            .filter(|row| {
                matches!(
                    row.check_on(&current.version),
                    VersionCheck::LayoutChecked | VersionCheck::ToCheckAgain
                )
            })
            .collect()
    }

    /// Totals per phase; rows without a phase are under 0.
    pub fn totals(&self) -> BTreeMap<u8, PhaseTotals> {
        let mut out: BTreeMap<u8, PhaseTotals> = BTreeMap::new();
        for row in &self.rows {
            let t = out.entry(row.record.phase.unwrap_or(0)).or_default();
            t.total += 1;
            match row.record.impl_state {
                Some(ImplState::None) => t.none += 1,
                Some(ImplState::Stub) => t.stub += 1,
                Some(ImplState::Implemented) => t.implemented += 1,
                None => {}
            }
            if !row.tested_by.is_empty() {
                t.tested += 1;
            }
            if row.is_done(self.current.as_ref()) {
                t.done += 1;
            }
            if let Some(current) = &self.current {
                match row.check_on(&current.version) {
                    VersionCheck::Verified => t.verified += 1,
                    VersionCheck::LayoutChecked => t.layout_checked += 1,
                    VersionCheck::ToCheckAgain => t.to_check += 1,
                    VersionCheck::Gone => t.gone += 1,
                }
            }
        }
        out
    }

    /// One line per phase: `phase 2: 40 of 52 rows not implemented+tested`.
    pub fn report_lines(&self) -> Vec<String> {
        self.totals()
            .into_iter()
            .map(|(phase, t)| {
                let closed = if phase != 0 && phase <= self.closed_phase {
                    " (closed)"
                } else {
                    ""
                };
                format!(
                    "phase {phase}{closed}: {} of {} rows not implemented+tested",
                    t.total.saturating_sub(t.done),
                    t.total
                )
            })
            .collect()
    }
}

fn impl_text(state: Option<ImplState>) -> &'static str {
    state.map_or("-", ImplState::as_str)
}

/// The document `implementation-matrix.md`.
pub(crate) fn document(matrix: &Matrix) -> String {
    let mut out = String::from(
        "# Protocol implementation matrix\n\nUser decision K112: every message record of the catalog has an owning phase and an \
         implementation state; every phase gate checks that the records it owns are implemented and tested. \
         Generated from `catalog/` (keys `phase` and `impl`, settings `catalog/implementation-matrix.toml`) and \
         from the coverage markers of the registered test binaries by `ro-codegen generate`. Do not edit.\n\n\
         - `impl`: `none` (no code), `stub` (received or sent without the official behaviour: decoded and logged, \
         ignored on purpose, or a placeholder), `implemented` (what the owning phase requires).\n\
         - `status`: the catalog status of the record (`verified`, `observed`, `guessed`).\n\
         - `tested`: the registered test binaries with a coverage marker `// covers: <record id>` \
         (rule in `tools/ro-codegen/src/matrix.rs`).\n\n",
    );
    let _ = writeln!(
        out,
        "Closed phases: {}.\n",
        closed_text(matrix.closed_phase)
    );
    if let Some(CurrentClient { version, build, .. }) = &matrix.current {
        let _ = writeln!(
            out,
            "Client version: {version} (build {build}). `verified ({version})`: tried on this version, or \
             verified on the previous one and unchanged since (K254, K256). `layout checked`: the layout holds on \
             this version, the rest needs a trial (a recording of the official server or a test in the game). `to \
             check again`: nothing shows yet that it holds. `not in {version}`: the client's files no longer have \
             it. A catalog status other than `verified` stands behind. The column `checked by`: `recording` \
             (every message of it in an official recording reads to its end), `test`, `unchanged since` a build, \
             `client files` (declared there as in the catalog, but not verified before). Marks: \
             `catalog/verified-on.toml`; what to do at a patch: `docs/tools/capture-inventory.md`.\n"
        );
    }
    out.push_str("## Totals per phase\n\n");
    let (extra, line) = matrix.current.as_ref().map_or_else(
        || (String::new(), ""),
        |c| {
            (
                format!(
                    " verified ({0}) | layout checked ({0}) | to check again ({0}) | not in {0} |",
                    c.version
                ),
                " --- | --- | --- | --- |",
            )
        },
    );
    let _ = writeln!(
        out,
        "| Phase | Rows | none | stub | implemented | tested | implemented + tested |{extra}\n| --- | --- | --- | --- | --- | --- | --- |{line}",
    );
    let versions = |t: &PhaseTotals| {
        if matrix.current.is_some() {
            format!(
                " {} | {} | {} | {} |",
                t.verified, t.layout_checked, t.to_check, t.gone
            )
        } else {
            String::new()
        }
    };
    let totals = matrix.totals();
    let mut sum = PhaseTotals::default();
    for (phase, t) in &totals {
        let name = if *phase == 0 {
            "none".to_owned()
        } else if *phase <= matrix.closed_phase {
            format!("{phase} (closed)")
        } else {
            phase.to_string()
        };
        let _ = writeln!(
            out,
            "| {name} | {} | {} | {} | {} | {} | {} |{}",
            t.total,
            t.none,
            t.stub,
            t.implemented,
            t.tested,
            t.done,
            versions(t)
        );
        sum.total += t.total;
        sum.none += t.none;
        sum.stub += t.stub;
        sum.implemented += t.implemented;
        sum.tested += t.tested;
        sum.done += t.done;
        sum.verified += t.verified;
        sum.layout_checked += t.layout_checked;
        sum.to_check += t.to_check;
        sum.gone += t.gone;
    }
    let _ = writeln!(
        out,
        "| all | {} | {} | {} | {} | {} | {} |{}\n",
        sum.total,
        sum.none,
        sum.stub,
        sum.implemented,
        sum.tested,
        sum.done,
        versions(&sum)
    );
    for carrier in Carrier::ALL {
        let rows: Vec<&MatrixRow> = matrix
            .rows
            .iter()
            .filter(|r| r.record.carrier == carrier)
            .collect();
        let _ = writeln!(out, "## {} ({})\n", carrier.title(), rows.len());
        if rows.is_empty() {
            out.push_str("None.\n\n");
            continue;
        }
        out.push_str(if matrix.current.is_some() {
            "| Record | Direction | Phase | impl | status | checked by | tested |\n| --- | --- | --- | --- | --- | --- | --- |\n"
        } else {
            "| Record | Direction | Phase | impl | status | tested |\n| --- | --- | --- | --- | --- | --- |\n"
        });
        for row in rows {
            let r = &row.record;
            let tested = if row.tested_by.is_empty() {
                "no".to_owned()
            } else {
                row.tested_by.join(", ")
            };
            let mut status = row.status_text(matrix.current.as_ref());
            if let Some(current) = &matrix.current {
                let _ = write!(status, " | {}", row.proof_text(current));
            }
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {status} | {tested} |",
                r.id,
                r.direction,
                r.phase.map_or("-".to_owned(), |p| p.to_string()),
                impl_text(r.impl_state),
            );
        }
        out.push('\n');
    }
    if !matrix.unnamed.is_empty() {
        let _ = writeln!(
            out,
            "## Seen in a recording, no name yet ({})\n\nMessages the client or the official server sends and \
             no source names. They have no record, no field and no code (R-PROTO-1) and are in no total; when \
             the name is found the record replaces the row. Listed under `unnamed` in \
             `catalog/implementation-matrix.toml`, found with `tools/capture-inventory`.\n\n\
             | Message | Direction | Phase | Evidence | Open question |\n| --- | --- | --- | --- | --- |",
            matrix.unnamed.len()
        );
        for u in &matrix.unnamed {
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} |",
                u.id,
                u.direction,
                u.phase,
                escape(&u.evidence),
                escape(&u.question)
            );
        }
        out.push('\n');
    }
    out
}

fn closed_text(closed_phase: u8) -> String {
    match closed_phase {
        0 => "none".to_owned(),
        1 => "1".to_owned(),
        n => format!("1 to {n}"),
    }
}

#[cfg(test)]
mod identity_tests {
    use super::names_identity;

    /// Task 41 fix round 1 (M4): field names that may name another player.
    #[test]
    fn identity_words_are_matched_as_words() {
        for name in [
            "CharacterName",
            "character_name",
            "members",
            "SellerID",
            "nick",
            "PlayerList",
            "user_id",
        ] {
            assert!(names_identity(name), "{name}");
        }
        for name in [
            "yaw_degrees",
            "actor_id",
            "zone_name_suffix_count",
            "Charge",
            "username_len",
            "server",
        ] {
            let expected = name == "zone_name_suffix_count";
            assert_eq!(names_identity(name), expected, "{name}");
        }
    }
}
