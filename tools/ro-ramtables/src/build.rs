//! The per-build data file (`builds/<build>.toml`). Everything that depends on the client build lives
//! here and not in code (K36): the module identity, the engine globals, the UE memory layout of this
//! engine version, and one entry per table with its container address, container kind and struct name.
//! Element strides are not configured: they are derived from the dump's own reflection data.

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

/// The parsed build file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildSpec {
    /// Client build identifier, for example `2026-12-04`.
    pub build: String,
    /// The game module the addresses belong to.
    pub module: ModuleSpec,
    /// Engine globals and memory layout.
    pub ue: UeLayout,
    /// The tables, in output order.
    #[serde(rename = "table", default)]
    pub tables: Vec<TableSpec>,
    /// Schema tables the client never loads, with the evidence.
    #[serde(default)]
    pub unloaded: Vec<Unloaded>,
    /// SQLite page-cache layout for the `pages` command.
    #[serde(default)]
    pub pages: Option<PagesSpec>,
}

/// Where the SQLite page cache keeps a page: each slot holds the page, followed (at `slot_header`) by
/// a header whose first two words are the slot address and the slot address plus the page size.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagesSpec {
    /// Database page size.
    pub page_size: u64,
    /// Offset of the page header from the slot start.
    pub slot_header: u64,
    /// Offset of the page number (u32) in that header.
    pub pgno_offset: u64,
}

/// A schema table without a loader.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unloaded {
    /// Schema table name.
    pub name: String,
    /// Why it is known not to be loaded.
    pub evidence: String,
}

/// Identity of the game module; extraction refuses a dump whose module differs.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleSpec {
    /// Module file name.
    pub name: String,
    /// PE TimeDateStamp.
    pub time_date_stamp: u32,
    /// PE SizeOfImage.
    pub size_of_image: u32,
    /// Executable section scanned for loader references.
    #[serde(default = "default_code_section")]
    pub code_section: String,
}

fn default_code_section() -> String {
    ".text".to_owned()
}

/// UE globals and the field offsets of the engine version built into the client.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UeLayout {
    /// Address of the FNamePool.
    pub names: u64,
    /// Offset of the block pointer array in the FNamePool.
    pub name_pool_blocks: u64,
    /// Address of the object array (chunk table pointer first).
    pub objects: u64,
    /// Offset of the element count in the object array.
    pub objects_num_elements: u64,
    /// Objects per chunk.
    pub objects_per_chunk: u64,
    /// Size of one FUObjectItem.
    pub object_item_size: u64,
    /// Offset of the object pointer in FUObjectItem.
    pub object_item_object: u64,
    /// UObject ClassPrivate.
    pub uobject_class: u64,
    /// UObject NamePrivate.
    pub uobject_name: u64,
    /// UObject OuterPrivate.
    pub uobject_outer: u64,
    /// UStruct SuperStruct.
    pub ustruct_super: u64,
    /// UStruct ChildProperties.
    pub ustruct_child_properties: u64,
    /// UStruct PropertiesSize.
    pub ustruct_properties_size: u64,
    /// UStruct MinAlignment.
    pub ustruct_min_alignment: u64,
    /// FField ClassPrivate.
    pub ffield_class: u64,
    /// FField Next.
    pub ffield_next: u64,
    /// FField NamePrivate.
    pub ffield_name: u64,
    /// FFieldClass Name.
    pub ffieldclass_name: u64,
    /// FProperty ArrayDim.
    pub property_array_dim: u64,
    /// FProperty ElementSize.
    pub property_element_size: u64,
    /// FProperty Offset_Internal.
    pub property_offset: u64,
    /// First subclass field (struct pointer, bool bytes, enum underlying property, object class).
    pub property_data: u64,
    /// Second subclass field (array inner, enum pointer, map value).
    pub property_data2: u64,
    /// Offset of the display FString in an ITextData object.
    pub text_data_display_string: u64,
    /// UDataTable RowStruct.
    pub datatable_row_struct: u64,
    /// UDataTable RowMap.
    pub datatable_row_map: u64,
    /// Size of one TSet/TMap.
    pub tset_size: u64,
    /// Number of maps in a sharded map.
    pub sharded_shards: u64,
    /// Offset of the loader's row counter after the shards.
    pub sharded_counter: u64,
}

/// How a table is held in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    /// `TMap<int32, Struct>`.
    Map,
    /// An array of `TMap<int32, Struct>` shards followed by a row counter.
    ShardedMap,
    /// `TArray<Struct>`.
    Array,
    /// A loaded `UDataTable` object (rows keyed by FName).
    Datatable,
    /// A `TArray<Struct>` property of UObjects.
    ObjectArray,
}

/// What the TMap key of a map container holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapKey {
    /// The value of the first key column.
    Column,
    /// The 0-based position of the row in the loader's result.
    LoadIndex,
}

/// One table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableSpec {
    /// Output name. For game-DB tables the schema table name; `{n}` is replaced in a series.
    pub name: String,
    /// True if `name` is a table of the client SQLite schema.
    #[serde(default = "yes")]
    pub sqlite: bool,
    /// Container kind.
    pub container: ContainerKind,
    /// Reflected element struct (for map, sharded_map, array).
    #[serde(default)]
    pub r#struct: Option<String>,
    /// Package that defines the struct.
    #[serde(default = "default_package")]
    pub package: String,
    /// Container addresses (map, sharded_map, array); rows of all containers form the table.
    #[serde(default)]
    pub addresses: Vec<u64>,
    /// Extra `TArray` containers of the same struct whose rows belong to the table (map containers only);
    /// rows found in several containers must be identical and are merged.
    #[serde(default)]
    pub arrays: Vec<u64>,
    /// Object path (datatable, object_array).
    #[serde(default)]
    pub object: Option<String>,
    /// Class whose instances hold the array (object_array, instead of `object`).
    #[serde(default)]
    pub class: Option<String>,
    /// Array property name (object_array).
    #[serde(default)]
    pub property: Option<String>,
    /// Replicates the entry: `{n}` runs from 0 to count-1 and the first address moves by `step`.
    #[serde(default)]
    pub series: Option<Series>,
    /// Text the loader function references (SQL or table name), used to verify the address.
    #[serde(default)]
    pub anchor: Option<String>,
    /// Address the anchor check looks for (set for series entries: the first table's address, from
    /// which the loader computes the others).
    #[serde(skip)]
    pub anchor_target: Option<u64>,
    /// The loader's query as far as known (documentation in the inventory).
    #[serde(default)]
    pub query: Option<String>,
    /// Key columns (unique after merging identical rows).
    #[serde(default)]
    pub key: Vec<String>,
    /// What the TMap key holds.
    #[serde(default = "default_map_key")]
    pub map_key: MapKey,
    /// Writes the TMap key as column `_load_index` (only for `load_index` maps whose key column is lost).
    #[serde(default)]
    pub emit_load_index: bool,
    /// Free text for the inventory.
    #[serde(default)]
    pub note: Option<String>,
    /// The table is legitimately empty in client memory (otherwise an empty table fails the check).
    #[serde(default)]
    pub expect_empty: bool,
    /// Exact number of rows the loader counter of each sharded container exceeds the rows read, with
    /// the reason (no tolerance: any other difference fails).
    #[serde(default)]
    pub loader_counter_excess: Option<CounterExcess>,
}

/// A declared difference between a sharded map's loader counter and its rows.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterExcess {
    /// Counter minus rows read.
    pub rows: u64,
    /// Why the counter is larger.
    pub reason: String,
}

/// A run of tables at a fixed stride.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    /// First `{n}` (default 0). The address is always `addresses[0] + n * step`, so a series can be
    /// split into runs with different settings (for example `expect_empty`).
    #[serde(default)]
    pub start: u32,
    /// Number of tables.
    pub count: u32,
    /// Address step between consecutive tables.
    pub step: u64,
}

fn yes() -> bool {
    true
}

fn default_package() -> String {
    "/Script/RiseOnline".to_owned()
}

fn default_map_key() -> MapKey {
    MapKey::Column
}

impl BuildSpec {
    /// Reads and validates a build file.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text)
    }

    /// Parses and validates build file text; series are expanded.
    pub fn parse(text: &str) -> Result<Self> {
        let mut spec: Self = toml::from_str(text).map_err(|e| Error::Build(e.to_string()))?;
        let mut expanded = Vec::new();
        for t in spec.tables.drain(..) {
            match t.series {
                None => expanded.push(t),
                Some(s) => {
                    let first = *t.addresses.first().ok_or_else(|| {
                        Error::Build(format!("{}: a series needs an address", t.name))
                    })?;
                    let end = s
                        .start
                        .checked_add(s.count)
                        .ok_or_else(|| Error::Build(format!("{}: series end", t.name)))?;
                    for n in s.start..end {
                        let mut one = t.clone();
                        one.series = None;
                        one.anchor_target = Some(first);
                        one.name = t.name.replace("{n}", &n.to_string());
                        let addr = u64::from(n)
                            .checked_mul(s.step)
                            .and_then(|o| first.checked_add(o));
                        one.addresses = vec![addr.ok_or_else(|| {
                            Error::Build(format!("{}: address overflow", t.name))
                        })?];
                        expanded.push(one);
                    }
                }
            }
        }
        spec.tables = expanded;
        spec.validate()?;
        Ok(spec)
    }

    fn validate(&self) -> Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        for t in &self.tables {
            let fail = |what: &str| Err(Error::Build(format!("{}: {what}", t.name)));
            if !seen.insert(t.name.clone()) {
                return fail("duplicate table name");
            }
            if t.name.contains(['/', '\\', '.']) || t.name.is_empty() {
                return fail("name must be a plain file stem");
            }
            match t.container {
                ContainerKind::Map | ContainerKind::ShardedMap | ContainerKind::Array => {
                    if t.addresses.is_empty() || t.r#struct.is_none() {
                        return fail("needs addresses and struct");
                    }
                }
                ContainerKind::Datatable => {
                    if t.object.is_none() {
                        return fail("datatable needs object");
                    }
                }
                ContainerKind::ObjectArray => {
                    if t.property.is_none() || t.object.is_none() == t.class.is_none() {
                        return fail(
                            "object_array needs property and exactly one of object or class",
                        );
                    }
                }
            }
            if t.emit_load_index && t.map_key != MapKey::LoadIndex {
                return fail("emit_load_index requires map_key = load_index");
            }
        }
        Ok(())
    }
}
