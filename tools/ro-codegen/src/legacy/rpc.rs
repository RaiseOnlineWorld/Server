//! `ro-codegen import-legacy rpc`: every RPC of the replicated classes.
//!
//! - Base layer (`catalog/udp/rpcs/<class>.toml`): name, direction, kind and reliability from the
//!   net flags of the class net cache (`class-net-field-tables.json`, from the dump), the parameters
//!   with their types (enums and array elements completed with `rpc-param-types-live.json`), and the
//!   meanings and value sources of `rpc-value-matrix.json`. The c2s RPCs are checked against
//!   `c2s-rpc-registry.json`, which also says which ones the Node server implements
//!   (`implemented_in_node`).
//! - Build layer (`catalog/builds/<build>/udp/rpcs.toml`, R-PROTO-11): the field index.
//! - Phase 1: every RPC of the pawn/PlayerController sequence in `docs/pc-rpc-sequence.md`; the
//!   channel of a row gives the class (channel map), a field index in the row must match.
//!
//! Parameters whose type the sources do not establish stay `guessed` with the raw property class
//! (`unresolved:<class>`, or `u8` for a byte whose enum the dump leaves out) and go to the gap list.

mod phase1;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use super::channels::{CHANNEL_MAP, ChannelMap};
use super::sources::{CLASS_NET, ClassNet, NetField, json};
use super::text::{scrub_observations, scrub_value_source};
use super::udp::guarded;
use super::udp_fixes::{self, UdpFixes};
use super::ue::{EnumEntry, EnumIndex, enums_in, name_for, type_of};
use super::{ImportSummary, LegacyError, emit, read, write_files};
use crate::model::{Dir, Meta, Rpc, RpcKind, RpcParam, Status};

const REGISTRY: &str = "c2s-rpc-registry.json";
const VALUES: &str = "rpc-value-matrix.json";
const TYPES: &str = "rpc-param-types-live.json";
const SEQUENCE: &str = "pc-rpc-sequence.md";

/// The texts of the sources.
#[derive(Debug, Clone, Copy)]
pub struct RpcSources<'a> {
    /// `c2s-rpc-registry.json`.
    pub registry: &'a str,
    /// `rpc-value-matrix.json`.
    pub values: &'a str,
    /// `class-net-field-tables.json`.
    pub class_net: &'a str,
    /// `rpc-param-types-live.json`.
    pub rpc_types: &'a str,
    /// `docs/pc-rpc-sequence.md`, for Phase 1; optional.
    pub sequence: Option<&'a str>,
    /// `udp-channel-map.json`, which the sequence needs for the class of a channel.
    pub channel_map: Option<&'a str>,
}

/// The build layer of an RPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcLayer {
    /// Class.
    pub class: String,
    /// Function.
    pub name: String,
    /// Field index in the class net cache.
    pub index: u16,
    /// Provenance.
    pub meta: Meta,
}

/// The result of a conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct RpcImport {
    /// RPCs by class and name.
    pub rpcs: Vec<Rpc>,
    /// Their build layer, in the same order.
    pub layer: Vec<RpcLayer>,
    /// Things that do not stop the import.
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct Registry {
    rpcs: Vec<RegRpc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegRpc {
    class: String,
    name: String,
    field_index: u16,
    reliable: bool,
    #[serde(default)]
    semantic: Option<String>,
    status: String,
}

#[derive(Deserialize)]
struct Values {
    #[serde(default)]
    rpcs: BTreeMap<String, BTreeMap<String, Resolver>>,
    catalog: ValueCatalog,
}

#[derive(Deserialize)]
struct Resolver {
    #[serde(default)]
    semantic: Option<String>,
    #[serde(default)]
    source: Option<String>,
}

#[derive(Deserialize)]
struct ValueCatalog {
    rpcs: BTreeMap<String, ValueRpc>,
}

#[derive(Deserialize)]
struct ValueRpc {
    #[serde(default)]
    semantic: Option<String>,
    #[serde(default)]
    params: Vec<ValueParam>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ValueParam {
    name: String,
    #[serde(default)]
    semantic: Option<String>,
    #[serde(default)]
    value_source: Option<String>,
}

#[derive(Deserialize)]
struct TypeOverlay {
    #[serde(rename = "enum", default)]
    enum_name: Option<String>,
    #[serde(rename = "enumMax", default)]
    enum_max: Option<i64>,
    #[serde(default)]
    inner_type: Option<String>,
    #[serde(default)]
    inner_struct: Option<String>,
}

fn convert(what: &str, message: &str) -> LegacyError {
    LegacyError::Convert(format!("{what}: {message}"))
}

/// The classes whose RPCs are written: those of the class net cache and the aliases of the fix
/// table, with the class whose cache they use.
fn classes<'a>(
    net: &'a ClassNet,
    fixes: &'a UdpFixes,
    warnings: &mut Vec<String>,
) -> Result<Vec<(&'a str, &'a str)>, LegacyError> {
    let mut out: Vec<(&str, &str)> = net
        .classes
        .keys()
        .map(|k| (k.as_str(), k.as_str()))
        .collect();
    for a in &fixes.alias {
        if net.classes.contains_key(&a.table) {
            out.push((&a.class, &a.table));
        } else {
            warnings.push(format!(
                "{}: alias {} not imported, {} is not in {CLASS_NET}",
                udp_fixes::UDP_FIXES_NAME,
                a.class,
                a.table
            ));
        }
    }
    out.sort_unstable();
    Ok(out)
}

fn kind(field: &NetField, key: &str) -> Result<RpcKind, LegacyError> {
    let has = |flag: &str| field.net.iter().any(|n| n == flag);
    match (has("NetServer"), has("NetClient"), has("NetMulticast")) {
        (true, false, false) => Ok(RpcKind::Server),
        (false, true, false) => Ok(RpcKind::Client),
        (false, false, true) => Ok(RpcKind::Multicast),
        _ => Err(convert(
            key,
            &format!("{CLASS_NET}: net flags {:?} name no single kind", field.net),
        )),
    }
}

/// Converts the sources. `enums` are the catalog enums.
pub fn convert_rpc(src: &RpcSources<'_>, enums: &[EnumEntry]) -> Result<RpcImport, LegacyError> {
    let fixes = udp_fixes::load()?;
    let net: ClassNet = json(src.class_net, CLASS_NET)?;
    let registry: Registry = json(src.registry, REGISTRY)?;
    let values: Values = json(src.values, VALUES)?;
    let types: BTreeMap<String, TypeOverlay> = json(src.rpc_types, TYPES)?;
    let index = EnumIndex::new(enums);
    let registry: BTreeMap<String, &RegRpc> = registry
        .rpcs
        .iter()
        .map(|r| (format!("{}.{}", r.class, r.name), r))
        .collect();
    let mut warnings = Vec::new();
    let mut rpcs = Vec::new();
    let mut layer = Vec::new();
    let mut used_registry = BTreeSet::new();
    let mut used_types = BTreeSet::new();

    for (class, table) in classes(&net, &fixes, &mut warnings)? {
        let Some(cache) = net.classes.get(table) else {
            continue;
        };
        for f in cache.fields.iter().filter(|f| f.kind == "rpc") {
            let key = format!("{class}.{}", f.name);
            let kind = kind(f, &key)?;
            let reliable = f.net.iter().any(|n| n == "NetReliable");
            let native = !f.class.ends_with("_C");
            let owner = format!("{}.{}", f.class, f.name);
            let value = values.catalog.rpcs.get(&key);
            let resolver = values.rpcs.get(&key);
            let mut params = Vec::new();
            for p in &f.params {
                let mut prop = p.prop();
                let overlay_key = format!("{owner}.{}", p.name);
                if let Some(o) = types.get(&overlay_key) {
                    used_types.insert(overlay_key);
                    if o.enum_name.is_some() {
                        prop.enum_name.clone_from(&o.enum_name);
                        prop.enum_max = o.enum_max;
                    }
                    if let Some(inner) = o.inner_type.as_deref() {
                        prop.inner = (inner != "?").then(|| {
                            Box::new(super::ue::Prop {
                                ty: inner.to_owned(),
                                struct_type: o.inner_struct.clone(),
                                ..super::ue::Prop::default()
                            })
                        });
                    }
                }
                let mut type_note = None;
                if prop.ty == "ByteProperty"
                    && prop.enum_name.is_none()
                    && let Some(row) = fixes.param_type(&owner, &p.name)
                {
                    prop.enum_name.clone_from(&row.enum_name);
                    prop.byte_enum_known = true;
                    type_note = Some(format!(
                        "Type from {}: {}",
                        udp_fixes::UDP_FIXES_NAME,
                        row.basis
                    ));
                }
                let typed = type_of(&prop, &index, native);
                let named = name_for(&p.name, &owner, &typed.ty, &fixes);
                let vp = value.and_then(|v| v.params.iter().find(|x| x.name == p.name));
                let rp = resolver.and_then(|r| r.get(&p.name));
                let what = format!("{key} {}", p.name);
                let meaning = vp
                    .and_then(|v| v.semantic.as_deref())
                    .or_else(|| rp.and_then(|r| r.semantic.as_deref()))
                    .map(scrub_observations)
                    .map(|t| guarded(t, &what))
                    .transpose()?
                    .unwrap_or_default();
                let value_source = vp
                    .and_then(|v| v.value_source.as_deref())
                    .or_else(|| rp.and_then(|r| r.source.as_deref()))
                    .map(scrub_value_source)
                    .filter(|t| !t.is_empty())
                    .map(|t| guarded(t, &what))
                    .transpose()?;
                params.push(RpcParam {
                    name: named.name,
                    client_name: named.client_name,
                    ty: typed.ty,
                    bits: typed.bits,
                    meaning,
                    secret: fixes.is_secret(&owner, &p.name),
                    sensitive: fixes.is_sensitive(&owner, &p.name),
                    unit: None,
                    range: None,
                    value_source,
                    status: (typed.guessed.is_some() || named.guessed).then_some(Status::Guessed),
                    note: super::ue::join_notes(
                        typed.guessed,
                        super::ue::join_notes(type_note, named.basis),
                    ),
                });
            }

            let mut source = format!(
                "{CLASS_NET}: {owner}, flags {}, net {}",
                f.flags.as_deref().unwrap_or("?"),
                f.net.join("|")
            );
            let mut implemented = false;
            if let Some(r) = registry.get(&key) {
                used_registry.insert(key.clone());
                if kind != RpcKind::Server || r.field_index != f.index || r.reliable != reliable {
                    return Err(convert(
                        &key,
                        &format!(
                            "{REGISTRY} disagrees with {CLASS_NET} on kind, index or reliability"
                        ),
                    ));
                }
                implemented = match r.status.as_str() {
                    "implemented" => true,
                    "stub" => false,
                    other => return Err(convert(&key, &format!("{REGISTRY}: status {other}"))),
                };
                if let Some(s) = r.semantic.as_deref() {
                    source.push_str(&format!("; {REGISTRY}: {}", scrub_observations(s)));
                }
            } else if kind == RpcKind::Server {
                warnings.push(format!("{key}: c2s RPC not in {REGISTRY}"));
            }
            if let Some(s) = value.and_then(|v| v.semantic.as_deref()) {
                source.push_str(&format!("; {VALUES}: {}", scrub_observations(s)));
            }
            let source = guarded(source, &key)?;
            let rename = fixes.rpc_renamed(class, &f.name);
            let mut source = source;
            if let Some(r) = rename {
                source = guarded(
                    format!(
                        "{source}; renamed ({}): {}",
                        udp_fixes::UDP_FIXES_NAME,
                        r.basis
                    ),
                    &key,
                )?;
            }
            rpcs.push(Rpc {
                class: class.to_owned(),
                name: rename.map_or_else(|| f.name.clone(), |r| r.new.clone()),
                client_name: rename.map(|_| f.name.clone()),
                index: None,
                direction: kind.direction(),
                kind: Some(kind),
                reliable: Some(reliable),
                implemented_in_node: implemented,
                phase: None,
                impl_state: None,
                refusal: None,
                never_sent: None,
                meta: Meta {
                    source,
                    status: Status::Verified,
                    decision: None,
                    decision_reason: None,
                    merged: None,
                },
                params,
            });
            layer.push(RpcLayer {
                class: class.to_owned(),
                name: rename.map_or_else(|| f.name.clone(), |r| r.new.clone()),
                index: f.index,
                meta: Meta {
                    source: format!(
                        "{CLASS_NET}: field index of {owner} in the class net cache of {class}"
                    ),
                    status: Status::Verified,
                    decision: None,
                    decision_reason: None,
                    merged: None,
                },
            });
        }
    }
    for key in registry.keys() {
        if !used_registry.contains(key) {
            return Err(convert(key, &format!("in {REGISTRY}, not in {CLASS_NET}")));
        }
    }
    for key in types.keys() {
        if !used_types.contains(key) {
            warnings.push(format!("{TYPES}: {key} matches no parameter"));
        }
    }
    warnings.extend(fixes.unused(
        &["rename", "rpc_rename", "param_type", "secret", "sensitive"],
        true,
    ));
    if let Some(sequence) = src.sequence {
        let map = src
            .channel_map
            .map(ChannelMap::parse)
            .transpose()?
            .ok_or_else(|| {
                convert(
                    SEQUENCE,
                    &format!("Phase 1 needs {CHANNEL_MAP} for the class of a channel"),
                )
            })?;
        phase1::mark_phase1(&mut rpcs, &layer, sequence, &map, &fixes)?;
    }
    Ok(RpcImport {
        rpcs,
        layer,
        warnings,
    })
}

fn snake_file(name: &str) -> Result<String, LegacyError> {
    crate::ident::snake(name).map_err(|e| convert(name, &format!("file name {e}")))
}

/// Converts and writes `rpcs/<class>.toml` below `out` and `rpcs.toml` below `build_out`.
pub fn import_rpc_with(
    src: &RpcSources<'_>,
    enums_dir: &Path,
    out: &Path,
    build_out: &Path,
) -> Result<ImportSummary, LegacyError> {
    let enums = enums_in(enums_dir)?;
    let import = convert_rpc(src, &enums)?;
    let header = "Generated by `ro-codegen import-legacy rpc` from the prototype's class net cache, \
                  c2s RPC registry and RPC value matrix, with udp-fixes.toml; Phase 1 from \
                  docs/pc-rpc-sequence.md.\nMay be maintained by hand; a rerun overwrites the file.";
    let mut by_class: BTreeMap<&str, Vec<Rpc>> = BTreeMap::new();
    for r in &import.rpcs {
        by_class.entry(&r.class).or_default().push(r.clone());
    }
    let mut texts = BTreeMap::new();
    for (class, rpcs) in &mut by_class {
        rpcs.sort_by(|a, b| a.name.cmp(&b.name));
        texts.insert(
            format!("rpcs/{}.toml", snake_file(class)?),
            emit::rpc_file(header, rpcs),
        );
    }
    let mut written = write_files(out, &texts)?;
    let mut layer = import.layer.clone();
    layer.sort_by(|a, b| (&a.class, &a.name).cmp(&(&b.class, &b.name)));
    let layer_header = "Build layer (R-PROTO-11): field indices of the RPCs in the class net caches \
                        of this client build.\nGenerated by `ro-codegen import-legacy rpc`; a rerun \
                        overwrites the file.";
    let layer_written = write_files(
        build_out,
        &BTreeMap::from([(
            "rpcs.toml".to_owned(),
            emit::rpc_layer_file(layer_header, &layer),
        )]),
    )?;
    let mut warnings = import.warnings;
    warnings.extend(super::stale_files_in(out, &written, &["rpcs/"])?);
    written.extend(layer_written.iter().map(|f| format!("(build) {f}")));
    let c2s = import
        .rpcs
        .iter()
        .filter(|r| r.direction == Dir::C2S)
        .count();
    let node = import.rpcs.iter().filter(|r| r.implemented_in_node).count();
    let phase1 = import.rpcs.iter().filter(|r| r.phase == Some(1)).count();
    Ok(ImportSummary {
        files: written,
        records: import.rpcs.len(),
        warnings,
        notes: vec![
            format!("{c2s} c2s RPCs, {node} implemented in Node"),
            format!("Phase 1: {phase1} RPCs"),
        ],
    })
}

/// Paths of the sources.
#[derive(Debug, Clone)]
pub struct RpcPaths<'a> {
    pub registry: &'a Path,
    pub values: &'a Path,
    pub class_net: &'a Path,
    pub rpc_types: &'a Path,
    /// `pc-rpc-sequence.md`; mandatory, because the Phase 1 marker is.
    pub sequence: &'a Path,
    /// The channel map the sequence needs.
    pub channel_map: &'a Path,
}

/// [`import_rpc_with`] with the sources read from files.
pub fn import_rpc(
    paths: &RpcPaths<'_>,
    enums_dir: &Path,
    out: &Path,
    build_out: &Path,
) -> Result<ImportSummary, LegacyError> {
    let registry = read(paths.registry)?;
    let values = read(paths.values)?;
    let class_net = read(paths.class_net)?;
    let rpc_types = read(paths.rpc_types)?;
    let sequence = read(paths.sequence)?;
    let channel_map = read(paths.channel_map)?;
    let src = RpcSources {
        registry: &registry,
        values: &values,
        class_net: &class_net,
        rpc_types: &rpc_types,
        sequence: Some(&sequence),
        channel_map: Some(&channel_map),
    };
    import_rpc_with(&src, enums_dir, out, build_out)
}
