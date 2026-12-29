//! Extractor `level_actor`: actors placed in the client levels, from `data/levels/level-actors.jsonl`
//! (`docs/data/level-export.md`, `docs/tools/ro-uexport.md` section 4d, `map_start_point.md` section 7).
//!
//! Parameter `part` names one entry of [`PARTS`]; each part owns some actor classes and emits the rows
//! of one table. The parts of group 14f are in `world.rs`; group 14i adds its parts in its own file
//! with one line each in [`PARTS`]; group 14j (Dorion seed) has its part in `replicated.rs`, the
//! upgrade anvils (Phase 4 Task 26) theirs in `anvil.rs`.
//!
//! This module reads every level line, builds the export tree (an actor and the components below it)
//! and drops everything that belongs to actors of other parts. A part reads the actors it owns
//! through [`Actor`], which records what was read; whatever an owned actor holds that is neither read
//! nor dropped with a reason fails the import. The property values are already resolved by the export
//! (`level-export.md` section 4); a mapped value that is still absent is an error ([`Actor::required`]),
//! never a default.
//!
//! In an import or report run, the first part to be read also reads the run's other parts in the same
//! pass ([`ExtractContext::for_each_line_shared`]): each line is parsed once and given to every part in
//! turn, with the read and dropped marks cleared before each part, so each part keeps its own rows,
//! dropped list and error (`_format.md` section 4 rule 8).

mod anvil;
mod npc_presentation;
mod profession;
mod replicated;
mod world;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::catalog_enum::enum_scalar;
use super::{ExtractContext, Extractor, Node, ParamSpec};
use crate::error::ImportError;
use crate::mapping::Param;
use crate::value::Scalar;

/// The registered extractor.
pub(super) const EXTRACTOR: Extractor = Extractor {
    name: "level_actor",
    params: &[ParamSpec {
        name: "part",
        required: true,
    }],
    run,
};

const INPUT: &str = "data/levels/level-actors.jsonl";

/// One part: the actors it owns and the function that emits its rows for one level.
pub(super) struct Part {
    pub name: &'static str,
    /// `true` for the class of a top-level actor the part reads.
    pub owns: fn(&str) -> bool,
    pub run: fn(&mut ExtractContext<'_>, &Level<'_>) -> Result<(), ImportError>,
}

/// The parts. One line per part; group 14i adds its own.
const PARTS: &[Part] = &[
    world::START_POINT,
    world::GATE,
    world::GATE_DESTINATION,
    world::REGION,
    world::REGION_POINT,
    world::REGION_SKILL_RULE,
    profession::GATHERING_NODE,
    profession::GATHERING_NODE_TOOL,
    profession::GATHERING_NODE_DROP,
    profession::GATHERING_POINT,
    profession::GATHERING_SPAWNER,
    profession::FISHING_AREA,
    profession::FISHING_AREA_FISH,
    profession::FISHING_AREA_ROD,
    profession::FISHING_AREA_SPLINE_POINT,
    replicated::REPLICATED_ACTOR,
    anvil::ANVIL,
    npc_presentation::NPC_PRESENTATION,
];

/// The part of the start actors, for the extractor `class_start`, which reads the two of the start zone.
pub(super) const START_POINT: &Part = &world::START_POINT;

/// Prefix of the package paths in the export (`RiseOnline/Content/Maps/Dorion/L_Dorion.umap`).
const PACKAGE_PREFIX: &str = "RiseOnline/Content/";
const LEVEL_EXTENSION: &str = ".umap";
/// The outer class of a top-level actor.
const LEVEL_CLASS: &str = "Level";
/// The folder of a level's World Partition cells under the level's package (`docs/tools/ro-uexport.md`
/// section 4d): `/Game/Maps/Dorion/L_Dorion/_Generated_/<cell>`.
const CELL_FOLDER: &str = "/_Generated_/";

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let part = part_of(ctx)?;
    // The other parts of the run read the same file: they are read in the same pass, so the file is
    // parsed once (task level-read-once, K86). Each part keeps its own rows, dropped list and error.
    let sibling_params: Vec<BTreeMap<String, Param>> = ctx.siblings().to_vec();
    let mut parts = vec![part];
    let mut siblings = Vec::with_capacity(sibling_params.len());
    for params in &sibling_params {
        let sibling = ctx.sibling(params);
        // A block whose part is unknown is not read here: its own turn reports that.
        if let Ok(sibling_part) = part_of(&sibling) {
            parts.push(sibling_part);
            siblings.push(sibling);
        }
    }
    drop_traces(ctx);
    siblings.iter_mut().for_each(drop_traces);
    let outcomes = ctx.for_each_line_shared(&mut siblings, INPUT, &mut |number, ctx, line| {
        let part = parts.get(number).ok_or_else(|| {
            ImportError::Internal(format!("level_actor: no part for block {number}"))
        })?;
        read_line(ctx, line, part)
    })?;
    for (sibling, outcome) in siblings.into_iter().zip(outcomes) {
        ctx.keep_sibling(sibling, outcome);
    }
    Ok(())
}

/// The part that the parameter `part` of a block names.
fn part_of(ctx: &ExtractContext<'_>) -> Result<&'static Part, ImportError> {
    let name = ctx.text_param("part")?;
    PARTS
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| ctx.fail(format!("unknown part `{name}`")))
}

/// Where an export is stored, by its `package` (export v7).
enum Stored {
    /// An export before v7 names no package; its builds have no cells.
    Unnamed,
    /// The level's own package.
    Level,
    /// A World Partition cell of the level, by its name under `<level>/_Generated_/`.
    Cell(String),
}

/// Where the export `node` of `level` is stored. A package that is neither the level nor one of its
/// cells is an error: an export of a level line is stored in the level or in one of its cells.
fn cell_of(node: &Node, level: &str) -> Result<Stored, ImportError> {
    let Some(field) = node.get("package")? else {
        return Ok(Stored::Unnamed);
    };
    let Scalar::Text(package) = field.scalar()? else {
        return Err(field.error("expected a string"));
    };
    if package == level {
        return Ok(Stored::Level);
    }
    package
        .strip_prefix(level)
        .and_then(|rest| rest.strip_prefix(CELL_FOLDER))
        .filter(|cell| !cell.is_empty() && !cell.contains('/'))
        .map(|cell| Stored::Cell(cell.to_owned()))
        .ok_or_else(|| {
            field.error(format!(
                "`{package}` is neither the level `{level}` nor one of its cells"
            ))
        })
}

/// The export metadata no part reads.
pub(super) fn drop_traces(ctx: &mut ExtractContext<'_>) {
    ctx.drop_path(
        "exports[*].classChain",
        "class chain of the export: trace of the resolution (the class is read)",
    );
    ctx.drop_path(
        "exports[*].outer",
        "name of the outer object; the export tree is built from outerIndex",
    );
    ctx.drop_path(
        "exports[*].template",
        "archetype of the export: trace of the resolution",
    );
    ctx.drop_path(
        "exports[*].origins",
        "the layers that gave each resolved value: trace for reviewers",
    );
}

/// One line of the level file for one part: a class-defaults line is dropped, a level line read.
fn read_line(ctx: &mut ExtractContext<'_>, line: &Node, part: &Part) -> Result<(), ImportError> {
    if line.get("classDefaults")?.is_some() {
        line.drop_with(
            "class default objects used by the resolution: trace for reviewers, already applied to the level lines",
        );
        return Ok(());
    }
    let level = Level::read(line, part)?;
    (part.run)(ctx, &level)
}

/// One export of a level line.
pub(super) struct Export<'a> {
    pub index: i64,
    pub class: String,
    pub name: String,
    pub node: &'a Node,
    /// The `properties` object.
    pub properties: &'a Node,
    /// The World Partition cell of the level the export is stored in (`package` of export v7, K297);
    /// `None` in the level's own package and in an export before v7, whose builds have no cells.
    pub cell: Option<String>,
    /// Position in [`Level::exports`] of the top-level actor this export belongs to.
    top: usize,
}

impl Export<'_> {
    /// The package the export is stored in: `level` itself, or its cell `<level>/_Generated_/<cell>`.
    pub fn package(&self, level: &str) -> String {
        match &self.cell {
            Some(cell) => format!("{level}{CELL_FOLDER}{cell}"),
            None => level.to_owned(),
        }
    }
}

/// A level line: the level path and its exports in export order.
pub(super) struct Level<'a> {
    /// `/Game/Maps/Dorion/L_Dorion`
    pub path: String,
    pub exports: Vec<Export<'a>>,
    by_index: HashMap<i64, usize>,
}

impl<'a> Level<'a> {
    /// Reads the export tree of a level line and drops the exports of actors the part does not own.
    pub fn read(line: &'a Node, part: &Part) -> Result<Self, ImportError> {
        let path_node = line.field("path")?;
        let Scalar::Text(package) = path_node.scalar()? else {
            return Err(path_node.error("the level path is not a string"));
        };
        let path = package
            .strip_prefix(PACKAGE_PREFIX)
            .and_then(|p| p.strip_suffix(LEVEL_EXTENSION))
            .map(|p| format!("/Game/{p}"))
            .ok_or_else(|| path_node.error(format!("`{package}` is no level package path")))?;
        let mut heads = Vec::new();
        for node in line.field("exports")?.items()? {
            let int = |key: &str| -> Result<i64, ImportError> {
                let field = node.field(key)?;
                match field.scalar()? {
                    Scalar::Number(n) => n.parse().map_err(|_| field.error("expected an integer")),
                    _ => Err(field.error("expected an integer")),
                }
            };
            let text = |key: &str| -> Result<String, ImportError> {
                let field = node.field(key)?;
                match field.scalar()? {
                    Scalar::Text(t) => Ok(t),
                    _ => Err(field.error("expected a string")),
                }
            };
            heads.push((
                int("index")?,
                text("class")?,
                text("name")?,
                int("outerIndex")?,
                text("outerClass")? == LEVEL_CLASS,
                node,
                cell_of(node, &path)?,
            ));
        }
        // Export v7 names the package of every export, an older export of none.
        let named = heads
            .iter()
            .filter(|head| !matches!(head.6, Stored::Unnamed))
            .count();
        if named != 0 && named != heads.len() {
            return Err(line.error(format!(
                "{named} of {} exports name their package: an export names all or none",
                heads.len()
            )));
        }
        let mut by_index = HashMap::new();
        for (position, head) in heads.iter().enumerate() {
            if by_index.insert(head.0, position).is_some() {
                return Err(head
                    .5
                    .error(format!("export index {} occurs twice", head.0)));
            }
        }
        let mut exports = Vec::with_capacity(heads.len());
        for (position, (index, class, name, _, _, node, package)) in heads.iter().enumerate() {
            // follow the outers up to the actor whose outer is the level
            let mut top = position;
            let mut steps = 0;
            while let Some(head) = heads.get(top)
                && !head.4
            {
                top = *by_index.get(&head.3).ok_or_else(|| {
                    node.error(format!("outer export {} is not in the level line", head.3))
                })?;
                steps += 1;
                if steps > heads.len() {
                    return Err(node.error("the outer chain is a cycle"));
                }
            }
            exports.push(Export {
                index: *index,
                class: class.clone(),
                name: name.clone(),
                node,
                properties: node.field("properties")?,
                cell: match package {
                    Stored::Cell(cell) => Some(cell.clone()),
                    Stored::Unnamed | Stored::Level => None,
                },
                top,
            });
        }
        for export in &exports {
            let owner = exports.get(export.top).map_or("", |e| e.class.as_str());
            if !(part.owns)(owner) {
                export
                    .node
                    .drop_with("export of an actor that another part or table reads");
            }
        }
        Ok(Self {
            path,
            exports,
            by_index,
        })
    }

    /// The top-level actors the part owns, in export order.
    pub fn actors(&self, part: &Part) -> impl Iterator<Item = &Export<'a>> {
        self.exports
            .iter()
            .enumerate()
            .filter(move |(position, e)| e.top == *position && (part.owns)(&e.class))
            .map(|(_, e)| e)
    }

    /// The export an object reference (`{ObjectName, ObjectPath}`) points to; it must be in this level.
    pub fn resolve(&self, reference: &Node) -> Result<&Export<'a>, ImportError> {
        let object_path = reference.field("ObjectPath")?;
        reference.field("ObjectName")?.drop_with(
            "display form of the object reference; the export is found through ObjectPath",
        );
        let Scalar::Text(target) = object_path.scalar()? else {
            return Err(object_path.error("expected an object path"));
        };
        let index = target
            .strip_prefix(self.path.as_str())
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|i| i.parse::<i64>().ok())
            .ok_or_else(|| {
                object_path.error(format!("`{target}` is not an export of {}", self.path))
            })?;
        self.by_index
            .get(&index)
            .and_then(|p| self.exports.get(*p))
            .ok_or_else(|| object_path.error(format!("export {index} is not in the level line")))
    }

    /// The exports below an actor (its components and their subobjects).
    fn children<'s>(&'s self, actor: &'s Export<'a>) -> impl Iterator<Item = &'s Export<'a>> {
        let top = self.by_index.get(&actor.index).copied();
        self.exports
            .iter()
            .filter(move |e| Some(e.top) == top && e.index != actor.index)
    }
}

/// Reads one owned actor and its components, and records what was read, so that [`Actor::finish`]
/// can drop the rest with reasons.
pub(super) struct Actor<'l, 'a> {
    pub level: &'l Level<'a>,
    pub export: &'l Export<'a>,
    read: BTreeMap<i64, BTreeSet<String>>,
}

impl<'l, 'a> Actor<'l, 'a> {
    pub fn new(level: &'l Level<'a>, export: &'l Export<'a>) -> Self {
        Self {
            level,
            export,
            read: BTreeMap::new(),
        }
    }

    /// `level:actor`, for messages.
    pub fn at(&self) -> String {
        format!("{}:{}", self.level.path, self.export.name)
    }

    fn mark(&mut self, export: &Export<'_>, key: &str) {
        self.read
            .entry(export.index)
            .or_default()
            .insert(key.to_owned());
    }

    /// A property of `export` (the actor or one of its components), if present.
    pub fn property(
        &mut self,
        export: &'l Export<'a>,
        key: &str,
    ) -> Result<Option<&'l Node>, ImportError> {
        self.mark(export, key);
        export.properties.get(key)
    }

    /// A property that must be present after the resolution of the export (`level-export.md`
    /// section 4 step 5): absent is an error naming the level, actor and property.
    pub fn required(&mut self, export: &'l Export<'a>, key: &str) -> Result<&'l Node, ImportError> {
        let at = self.at();
        self.property(export, key)?.ok_or_else(|| {
            export.properties.error(format!(
                "{at}: `{}.{key}` is unresolved: absent after the resolution of the export (level-export.md section 4)",
                export.class
            ))
        })
    }

    /// The scalar of a required property of the actor.
    pub fn scalar(&mut self, key: &str) -> Result<Scalar, ImportError> {
        self.required(self.export, key)?.scalar()
    }

    /// The catalog enum value of a required property of the actor.
    pub fn enum_value(&mut self, key: &str, enum_name: &str) -> Result<Scalar, ImportError> {
        enum_scalar(self.required(self.export, key)?, enum_name)
    }

    /// The component a required object reference of `export` points to.
    pub fn component(
        &mut self,
        export: &'l Export<'a>,
        key: &str,
    ) -> Result<&'l Export<'a>, ImportError> {
        let reference = self.required(export, key)?;
        let level = self.level;
        let component = level.resolve(reference)?;
        if level.by_index.get(&self.export.index).copied() != Some(component.top) {
            return Err(reference.error(format!(
                "{}: `{key}` points to an export of another actor",
                self.at()
            )));
        }
        Ok(component)
    }

    /// The name of the level actor a required object reference of the actor points to.
    pub fn actor_name(&mut self, key: &str) -> Result<Scalar, ImportError> {
        let reference = self.required(self.export, key)?;
        if matches!(reference.scalar(), Ok(Scalar::Null)) {
            return Err(reference.error(format!("{}: `{key}` is a null reference", self.at())));
        }
        Ok(Scalar::Text(self.level.resolve(reference)?.name.clone()))
    }

    /// Members of a required struct property of `export`, in the given order.
    pub fn members(
        &mut self,
        export: &'l Export<'a>,
        key: &str,
        members: &[&str],
    ) -> Result<Vec<Scalar>, ImportError> {
        let node = self.required(export, key)?;
        members.iter().map(|m| node.field(m)?.scalar()).collect()
    }

    /// `Location.*`, `Rotation.*` and `Scale3D.*` of the actor: the relative transform of its
    /// RootComponent, which is its place in the level only while the root is not attached to another
    /// component; an attached root is refused (as `level_spawner` does), never stored as a relative
    /// position (the part `replicated_actor` composes attached roots, `map_replicated_actor.md` 2c).
    pub fn transform(&mut self) -> Result<Vec<(&'static str, Scalar)>, ImportError> {
        let root = self.component(self.export, "RootComponent")?;
        if let Some(parent) = self.property(root, "AttachParent")?
            && !matches!(parent.scalar(), Ok(Scalar::Null))
        {
            return Err(parent.error(format!(
                "{}: the root component is attached to another component",
                self.at()
            )));
        }
        let location = self.members(root, "RelativeLocation", &["X", "Y", "Z"])?;
        let rotation = self.members(root, "RelativeRotation", &["Pitch", "Yaw", "Roll"])?;
        let scale = self.members(root, "RelativeScale3D", &["X", "Y", "Z"])?;
        let names = [
            "Location.X",
            "Location.Y",
            "Location.Z",
            "Rotation.Pitch",
            "Rotation.Yaw",
            "Rotation.Roll",
            "Scale3D.X",
            "Scale3D.Y",
            "Scale3D.Z",
        ];
        Ok(names
            .into_iter()
            .zip(location.into_iter().chain(rotation).chain(scale))
            .collect())
    }

    /// Drops what was not read: the actor properties named in `actor_drops` (any other property of
    /// the actor stays unread and fails the import), and every unread property of the components,
    /// with `component_reason`. Export metadata that is not read is dropped by patterns ([`run`]).
    pub fn finish(self, actor_drops: &[(&str, &'static str)], component_reason: &'static str) {
        let read =
            |index: i64, key: &str| self.read.get(&index).is_some_and(|keys| keys.contains(key));
        if let Ok(entries) = self.export.properties.entries() {
            for (key, node) in entries {
                if read(self.export.index, key) {
                    continue;
                }
                if let Some((_, reason)) = actor_drops.iter().find(|(k, _)| k == key) {
                    node.drop_with(reason);
                }
            }
        }
        for child in self.level.children(self.export) {
            if let Ok(entries) = child.properties.entries() {
                for (key, node) in entries {
                    if !read(child.index, key) {
                        node.drop_with(component_reason);
                    }
                }
            }
        }
    }

    /// Drops every property of the actor and its components that was not read, with one reason: for
    /// parts that read a few values of an actor whose other values another part maps and checks.
    pub fn finish_all(self, reason: &'static str) {
        let index = self.export.index;
        let read: BTreeSet<String> = self.read.get(&index).cloned().unwrap_or_default();
        if let Ok(entries) = self.export.properties.entries() {
            for (key, node) in entries {
                if !read.contains(key) {
                    node.drop_with(reason);
                }
            }
        }
        self.finish(&[], reason);
    }
}

/// The text of an FText property: CultureInvariantString, else SourceString (`map_start_point.md`
/// section 7). A localized string that differs from the source string is an error.
pub(super) fn text_value(node: &Node) -> Result<Scalar, ImportError> {
    if let Ok(scalar @ Scalar::Text(_)) = node.scalar() {
        return Ok(scalar);
    }
    for (key, value) in node.entries()? {
        match key.as_str() {
            "Namespace" | "Key" => value.drop_with("localization namespace and key of the text"),
            "SourceString" | "LocalizedString" | "CultureInvariantString" => {}
            other => return Err(node.error(format!("unknown text member `{other}`"))),
        }
    }
    if let Some(invariant) = node.get("CultureInvariantString")? {
        return invariant.scalar();
    }
    let source = node.field("SourceString")?.scalar()?;
    if let Some(localized) = node.get("LocalizedString")?
        && localized.scalar()? != source
    {
        return Err(localized.error("the localized string differs from the source string"));
    }
    Ok(source)
}
