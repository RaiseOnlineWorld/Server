//! Reading the catalog files and building the [`Catalog`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ro_util::ClientBuild;
use serde::de::DeserializeOwned;
use toml::{Spanned, Table};

use crate::kind::{Kind, message_key, opcode_key};
use crate::layer::{Entry, Layer, build_values, collect, merge};
use crate::model::{
    Catalog, CatalogFile, Constant, Endpoint, EnumDef, Fact, HttpObject, Location, MATRIX_FILE,
    MatrixSettings, Meta, NmtMessage, PacketRecord, Rpc, SioEvent, SioService, StructDef,
    TcpOpcode, UdpClass, VERIFIED_FILE, VerifiedOn,
};
use crate::validate::ValidationError;

/// Directory below the catalog root that holds one layer per build.
const BUILDS_DIR: &str = "builds";

/// Why a catalog could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// A file or directory could not be read.
    #[error("{path}: {source}", path = .path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// A file is not valid TOML or does not match the record types.
    #[error("{file}:{line}: {message}", line = .line.map_or_else(|| "?".to_owned(), |l| l.to_string()))]
    Parse {
        /// Path relative to the catalog root, with `/` separators.
        file: String,
        /// Line of the problem. For an unknown key, for `source` and `status` and for everything in
        /// a build layer it is the first line of the record.
        line: Option<usize>,
        /// What is wrong.
        message: String,
    },
}

impl LoadError {
    pub(crate) fn at(location: &Location, message: String) -> Self {
        Self::Parse {
            file: location.file.clone(),
            line: Some(location.line),
            message,
        }
    }

    fn toml(file: &str, text: &str, error: &toml::de::Error) -> Self {
        Self::Parse {
            file: file.to_owned(),
            line: error.span().map(|span| Lines::new(text).at(span.start)),
            message: error.message().to_owned(),
        }
    }
}

/// Loads the base layer of the catalog at `root` and merges the layer `builds/<build>/` into it.
///
/// Every `*.toml` file is read, in subdirectories too; the place of a file has no meaning apart from
/// the layer it belongs to. The result does not depend on the order in which the file system lists
/// the files. Duplicate keys and overrides without a counterpart do not fail here:
/// [`validate`](crate::validate()) reports them.
pub fn load(root: &Path, build: &ClientBuild) -> Result<Catalog, LoadError> {
    let mut findings = Vec::new();

    let mut files = read_files(root, root, Some(BUILDS_DIR))?;
    // The matrix settings are no records (K112); a catalog without the file has no matrix.
    let mut matrix = match files.remove(MATRIX_FILE) {
        Some(text) => Some(
            toml::from_str::<MatrixSettings>(&text)
                .map_err(|e| LoadError::toml(MATRIX_FILE, &text, &e))?,
        ),
        None => None,
    };
    if let Some(text) = files.remove(VERIFIED_FILE) {
        let marks = toml::from_str::<VerifiedOn>(&text)
            .map_err(|e| LoadError::toml(VERIFIED_FILE, &text, &e))?;
        if let Some(settings) = &mut matrix {
            settings.verified = marks.verified;
        }
    }
    let mut entries = Vec::new();
    for (file, text) in files {
        // The typed pass gives exact lines; a base record is always complete.
        toml::from_str::<CatalogFile>(&text).map_err(|e| LoadError::toml(&file, &text, &e))?;
        entries.extend(parse_entries(&file, &text)?);
    }
    for entry in &entries {
        let values = build_values(entry.kind, &entry.table);
        if !values.is_empty() {
            findings.push(ValidationError::BuildValueInBase {
                kind: entry.kind.name(),
                key: entry.key.clone(),
                values,
                location: entry.at.clone(),
            });
        }
    }
    let mut records = collect(entries, &mut findings)?;

    let builds_dir = root.join(BUILDS_DIR);
    findings.extend(stray_files(root, &builds_dir)?);
    let layer_dir = builds_dir.join(build.as_str());
    if layer_dir.is_dir() {
        let mut entries = Vec::new();
        for (file, text) in read_files(root, &layer_dir, None)? {
            entries.extend(parse_entries(&file, &text)?);
        }
        let layer = collect(entries, &mut findings)?;
        merge(&mut records, layer, &mut findings)?;
    } else {
        findings.push(ValidationError::NoBuildLayer {
            build: build.to_string(),
        });
    }

    let mut catalog = build_catalog(build, records, findings)?;
    catalog.matrix = matrix;
    Ok(catalog)
}

/// Content of all TOML files below `dir` except for the subdirectory `skip`, sorted by their path
/// relative to `root`.
fn read_files(
    root: &Path,
    dir: &Path,
    skip: Option<&str>,
) -> Result<BTreeMap<String, String>, LoadError> {
    let mut files = BTreeMap::new();
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| LoadError::Io { path, source }
    };
    for item in fs::read_dir(dir).map_err(io(dir))? {
        let path = item.map_err(io(dir))?.path();
        if path.is_dir() {
            if skip.is_none_or(|skip| path.file_name() != Some(skip.as_ref())) {
                files.extend(read_files(root, &path, None)?);
            }
        } else if path.extension() == Some("toml".as_ref()) {
            let text = fs::read_to_string(&path).map_err(io(&path))?;
            files.insert(relative(root, &path), text);
        }
    }
    Ok(files)
}

/// TOML files directly in `builds/`, which belong to no build.
fn stray_files(root: &Path, builds_dir: &Path) -> Result<Vec<ValidationError>, LoadError> {
    if !builds_dir.is_dir() {
        return Ok(Vec::new());
    }
    let io = |source| LoadError::Io {
        path: builds_dir.to_owned(),
        source,
    };
    let mut files = Vec::new();
    for item in fs::read_dir(builds_dir).map_err(io)? {
        let path = item.map_err(io)?.path();
        if path.extension() == Some("toml".as_ref()) && !path.is_dir() {
            files.push(relative(root, &path));
        }
    }
    files.sort();
    let finding = |file| ValidationError::FileOutsideLayer { file };
    Ok(files.into_iter().map(finding).collect())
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

/// The records of one file as tables, with their keys and lines.
fn parse_entries(file: &str, text: &str) -> Result<Vec<Entry>, LoadError> {
    let content: BTreeMap<String, Vec<Spanned<Table>>> =
        toml::from_str(text).map_err(|e| LoadError::toml(file, text, &e))?;
    let lines = Lines::new(text);
    let mut entries = Vec::new();
    for (name, records) in content {
        for record in records {
            let at = Location {
                file: file.to_owned(),
                line: lines.at(record.span().start),
            };
            let kind = Kind::of_table(&name)
                .ok_or_else(|| LoadError::at(&at, format!("unknown table `{name}`")))?;
            let table = record.into_inner();
            let key = kind
                .key(&table)
                .map_err(|reason| LoadError::at(&at, format!("{}: {reason}", kind.name())))?;
            entries.push(Entry {
                kind,
                key,
                table,
                at,
                overridden_at: None,
                merged: BTreeMap::new(),
            });
        }
    }
    Ok(entries)
}

/// Offsets of the line breaks of a file. Files have thousands of records, so counting the breaks
/// from the start for each of them would be quadratic.
struct Lines(Vec<usize>);

impl Lines {
    fn new(text: &str) -> Self {
        Self(text.match_indices('\n').map(|(i, _)| i).collect())
    }

    /// The line that contains the byte at `offset`, counted from 1.
    fn at(&self, offset: usize) -> usize {
        1 + self.0.partition_point(|line_break| *line_break < offset)
    }
}

fn build_catalog(
    build: &ClientBuild,
    records: Layer,
    load_findings: Vec<ValidationError>,
) -> Result<Catalog, LoadError> {
    let mut c = Catalog {
        build: build.clone(),
        enums: Vec::new(),
        structs: Vec::new(),
        tcp: Vec::new(),
        udp_classes: Vec::new(),
        rpcs: Vec::new(),
        nmt: Vec::new(),
        socketio_services: Vec::new(),
        socketio_events: Vec::new(),
        packets: Vec::new(),
        constants: Vec::new(),
        facts: Vec::new(),
        endpoints: Vec::new(),
        http_objects: Vec::new(),
        matrix: None,
        load_findings,
        origins: records
            .values()
            .map(|e| {
                let places = std::iter::once(&e.at).chain(&e.overridden_at);
                ((e.kind.name(), e.key.clone()), places.cloned().collect())
            })
            .collect(),
    };
    for entry in records.into_values() {
        match entry.kind {
            Kind::Enum => c.enums.push(typed(entry)?),
            Kind::Struct => c.structs.push(typed(entry)?),
            Kind::TcpOpcode => c.tcp.push(typed_opcode(entry)?),
            Kind::UdpClass => c.udp_classes.push(typed(entry)?),
            Kind::Rpc => c.rpcs.push(typed(entry)?),
            Kind::Nmt => c.nmt.push(typed(entry)?),
            Kind::SocketService => c.socketio_services.push(typed(entry)?),
            Kind::SocketEvent => c.socketio_events.push(typed(entry)?),
            Kind::Packet => c.packets.push(typed(entry)?),
            Kind::Constant => c.constants.push(typed(entry)?),
            Kind::Fact => c.facts.push(typed(entry)?),
            Kind::Endpoint => c.endpoints.push(typed(entry)?),
            Kind::HttpObject => c.http_objects.push(typed(entry)?),
            // Only entries of lists; `Kind::of_table` never returns them.
            Kind::EnumValue
            | Kind::StructField
            | Kind::TcpMessage
            | Kind::TcpField
            | Kind::RepField
            | Kind::RpcParam
            | Kind::NmtParam
            | Kind::PacketField
            | Kind::SocketQuery
            | Kind::SocketParam
            | Kind::HttpField => {}
        }
    }
    // The remaining collections already have the order of their string keys.
    c.tcp.sort_by_key(|o| o.id);
    c.nmt.sort_by_key(|n| n.id);
    c.socketio_services.sort_by_key(|s| s.name);
    c.socketio_events
        .sort_by(|a, b| (a.service, a.direction, &a.name).cmp(&(b.service, b.direction, &b.name)));
    c.rpcs
        .sort_by(|a, b| (&a.class, &a.name).cmp(&(&b.class, &b.name)));
    for opcode in &mut c.tcp {
        opcode.sub_opcodes.sort_by_cached_key(|m| {
            let when = m.when.as_ref().map(ToString::to_string);
            (m.sub_id, m.direction, when)
        });
    }
    Ok(c)
}

/// A top-level record type.
trait Record: DeserializeOwned {
    fn meta_mut(&mut self) -> &mut Meta;
}

macro_rules! records {
    ($($ty:ty),*) => {
        $(impl Record for $ty {
            fn meta_mut(&mut self) -> &mut Meta {
                &mut self.meta
            }
        })*
    };
}
records!(
    EnumDef,
    StructDef,
    TcpOpcode,
    UdpClass,
    Rpc,
    NmtMessage,
    PacketRecord,
    SioService,
    SioEvent,
    Constant,
    Fact,
    Endpoint,
    HttpObject
);

fn typed<T: Record>(entry: Entry) -> Result<T, LoadError> {
    let mut record: T = entry.table.try_into().map_err(|e: toml::de::Error| {
        let record = format!("{} `{}`", entry.kind.name(), entry.key);
        // A base record was already checked on its own, so the problem comes from the layer.
        let at = entry.overridden_at.as_ref().unwrap_or(&entry.at);
        LoadError::at(at, format!("{record}: {}", e.message()))
    })?;
    record.meta_mut().merged = entry.merged.get(&entry.key).cloned().map(Box::new);
    Ok(record)
}

/// An opcode, whose messages are records too.
fn typed_opcode(entry: Entry) -> Result<TcpOpcode, LoadError> {
    let merged = entry.merged.clone();
    let mut opcode: TcpOpcode = typed(entry)?;
    for m in &mut opcode.sub_opcodes {
        let own = message_key(
            m.sub_id.map(i64::from),
            m.direction.as_str(),
            m.when.as_ref(),
        );
        let path = format!("{}/{own}", opcode_key(i64::from(opcode.id)));
        m.meta.merged = merged.get(&path).cloned().map(Box::new);
    }
    Ok(opcode)
}
