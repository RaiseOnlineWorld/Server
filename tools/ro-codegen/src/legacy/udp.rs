//! `ro-codegen import-legacy udp`: replicated classes and the structs of the UDP protocol.
//!
//! - Base layer (`catalog/udp/classes/*.toml`, `catalog/udp/structs.toml`): class name and object
//!   path from the dump, the replicated fields (the flattened RepLayout commands of
//!   `replayout-cmd-tables.json`) with name and type, meanings from `handle-value-matrix.json`, and
//!   every struct that a field, an RPC parameter or another struct uses, member by member from the
//!   dump with array elements and byte enums from the SDK header.
//! - Build layer (`catalog/builds/<build>/udp/classes.toml`, R-PROTO-11): the RepLayout handles,
//!   the size of the class net cache (`class-net-field-tables.json`) and the class network
//!   checksum: from the archetype exports of the channel map and from `static-actor-classes.json`.
//! - Phase 1: the class of every actor channel opened in the Dorion login capture up to the
//!   boundary of `legacy/udp-fixes.toml`.
//!
//! A type the sources do not establish becomes `unresolved:<property class>` or keeps its raw width
//! with `status = "guessed"` and the reason in `note` (K69, gap list).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::channels::{CHANNEL_MAP, ChannelMap};
use super::sources::{CLASS_NET, ClassNet, Dump, Sdk, json};
use super::text::guard_hits;
use super::udp_fixes::{self, UDP_FIXES_NAME, UdpFixes};
use super::ue::{EnumEntry, EnumIndex};
mod checksum;
mod classes;
mod import;
mod structs;

pub use import::{UdpPaths, import_udp, import_udp_with};

use self::classes::{CmdTables, HandleValues, class, plans};
use self::structs::{direct_structs, structs};

use super::LegacyError;
use crate::model::{Meta, StructDef, UdpClass};

const CMD: &str = "replayout-cmd-tables.json";
const HANDLE_VALUES: &str = "handle-value-matrix.json";
const STATIC: &str = "static-actor-classes.json";

/// The texts of the sources.
#[derive(Debug, Clone, Copy)]
pub struct UdpSources<'a> {
    /// `class-net-field-tables.json`.
    pub class_net: &'a str,
    /// `replayout-cmd-tables.json`.
    pub cmd: &'a str,
    /// `handle-value-matrix.json`, for meanings; optional.
    pub handle_values: Option<&'a str>,
    /// `static-actor-classes.json`.
    pub static_classes: &'a str,
    /// The UE5CEDumper dump (JSONL).
    pub dump: &'a str,
    /// The SDK header of the same dump.
    pub sdk: &'a str,
    /// `udp-channel-map.json`, for checksums and Phase 1; optional.
    pub channel_map: Option<&'a str>,
}

/// The build layer of a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassLayer {
    /// Class name.
    pub name: String,
    /// Class network checksum, where a source gives it.
    pub checksum: Option<u32>,
    /// Entries of the class net cache.
    pub net_field_count: u16,
    /// Provenance of these values.
    pub meta: Meta,
    /// (field name, RepLayout handle).
    pub handles: Vec<(String, u16)>,
}

/// The result of a conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct UdpImport {
    /// Base records of the classes, by name.
    pub classes: Vec<UdpClass>,
    /// Their build layer, by name.
    pub layer: Vec<ClassLayer>,
    /// Structs, by name.
    pub structs: Vec<StructDef>,
    /// Things that do not stop the import.
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct StaticClasses {
    #[serde(rename = "byChecksum")]
    pub by_checksum: BTreeMap<String, StaticEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StaticEntry {
    pub class_name: String,
    pub kind: String,
}

fn convert(what: &str, message: &str) -> LegacyError {
    LegacyError::Convert(format!("{what}: {message}"))
}

/// Checks an imported text with the secret guard.
pub(crate) fn guarded(text: String, what: &str) -> Result<String, LegacyError> {
    let hits = guard_hits(&text);
    if hits.is_empty() {
        Ok(text)
    } else {
        Err(convert(
            what,
            &format!("text matches the secret guard ({})", hits.join(", ")),
        ))
    }
}

/// Converts the sources. `enums` are the catalog enums.
pub fn convert_udp(src: &UdpSources<'_>, enums: &[EnumEntry]) -> Result<UdpImport, LegacyError> {
    let fixes = udp_fixes::load()?;
    let net: ClassNet = json(src.class_net, CLASS_NET)?;
    let cmd: CmdTables = json(src.cmd, CMD)?;
    let values: Option<HandleValues> = src
        .handle_values
        .map(|t| json(t, HANDLE_VALUES))
        .transpose()?;
    let statics: StaticClasses = json(src.static_classes, STATIC)?;
    let map = src.channel_map.map(ChannelMap::parse).transpose()?;
    let dump = Dump::parse(src.dump)?;
    let sdk = Sdk::parse(src.sdk);
    let index = EnumIndex::new(enums);
    let mut warnings = Vec::new();

    let structs = structs(direct_structs(&net, &cmd), &dump, &sdk, &index, &fixes)?;

    let phase1 = phase1_classes(map.as_ref(), &fixes)?;
    let mut classes = Vec::new();
    let mut layer = Vec::new();
    for plan in plans(&net, &fixes, &dump, &mut warnings)? {
        let (class, class_layer) = class(
            &plan,
            &cmd,
            values.as_ref(),
            &statics,
            map.as_ref(),
            &dump,
            &index,
            &fixes,
            &phase1,
        )?;
        if class_layer.checksum.is_none() {
            warnings.push(format!(
                "{}: no source gives the class network checksum (gap list)",
                plan.name
            ));
        }
        classes.push(class);
        layer.push(class_layer);
    }
    if let Some(phase1) = &phase1 {
        for name in phase1 {
            if !classes.iter().any(|c| c.name == *name) {
                return Err(convert(
                    &format!("Phase 1 class {name}"),
                    "opened in the capture before the boundary, but not in the sources",
                ));
            }
        }
    }
    warnings.extend(fixes.unused(&["rename", "secret", "sensitive"], false));
    for name in cmd.classes.keys() {
        if !classes.iter().any(|c| c.name == *name) {
            warnings.push(format!(
                "{CMD}: the table of {name} belongs to no class of {CLASS_NET}; not imported"
            ));
        }
    }
    Ok(UdpImport {
        classes,
        layer,
        structs,
        warnings,
    })
}

fn phase1_classes(
    map: Option<&ChannelMap>,
    fixes: &UdpFixes,
) -> Result<Option<BTreeSet<String>>, LegacyError> {
    let Some(map) = map else { return Ok(None) };
    let rule = &fixes.phase1;
    if !map.is_capture(&rule.capture) {
        return Err(convert(
            CHANNEL_MAP,
            &format!(
                "the map is not of capture {} ({UDP_FIXES_NAME})",
                rule.capture
            ),
        ));
    }
    let set: BTreeSet<String> = map
        .classes_until(rule.boundary_frame)
        .into_iter()
        .map(str::to_owned)
        .collect();
    for required in &rule.required_classes {
        if !set.contains(required) {
            return Err(convert(
                CHANNEL_MAP,
                &format!(
                    "Phase 1 class {required} is not opened up to frame {}",
                    rule.boundary_frame
                ),
            ));
        }
    }
    Ok(Some(set))
}
