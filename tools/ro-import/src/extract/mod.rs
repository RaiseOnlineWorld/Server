//! Extractors: named functions that turn source files into flat rows (`_format.md` section 4).

use std::collections::BTreeMap;

use crate::error::ImportError;
use crate::mapping::Param;
use crate::snapshot::{FileEntry, Snapshot};
use shared::{BlockKey, Turn};

mod catalog_enum;
mod class_start;
mod context;
mod document;
mod dropped;
mod ini_struct_list;
mod level_actor;
mod monster_info;
mod pak_data_asset;
mod pak_datatable;
mod planned;
mod quest_asset;
mod shared;
mod title_bonus_effect;
mod worldmap_maps;
mod worldmap_pois;

pub(crate) use catalog_enum::EnumCatalog;
pub(crate) use context::RowSink;
pub use context::{ExtractContext, Place};
pub use document::Node;
pub use dropped::DroppedPath;
pub use planned::PLANNED_EXTRACTORS;
pub use shared::SharedPasses;

/// A parameter an extractor accepts.
#[derive(Debug, Clone, Copy)]
pub struct ParamSpec {
    pub name: &'static str,
    pub required: bool,
}

/// A registered extractor.
#[derive(Debug, Clone, Copy)]
pub struct Extractor {
    /// The name used by `extractor = "..."` in a mapping.
    pub name: &'static str,
    /// Every accepted parameter; any other one is an error.
    pub params: &'static [ParamSpec],
    /// Reads the input and emits the rows. Must be deterministic.
    pub run: fn(&mut ExtractContext<'_>) -> Result<(), ImportError>,
}

impl Extractor {
    /// Runs the extractor and checks its contract. Returns its dropped list.
    pub(crate) fn extract(
        &self,
        snapshot: &Snapshot,
        files: &[FileEntry],
        params: &BTreeMap<String, Param>,
        sink: RowSink<'_>,
    ) -> Result<Vec<DroppedPath>, ImportError> {
        let mut context = ExtractContext::new(self.name, snapshot, files, params, Vec::new(), sink);
        (self.run)(&mut context)?;
        context.finish()
    }

    /// Runs the extractor for the source block with the file patterns `patterns` within a run whose
    /// blocks `shared` knows: a block that a shared pass already read gets the kept rows and dropped
    /// list (or error); otherwise the extractor runs and may read the waiting blocks with the same
    /// files in the same pass ([`ExtractContext::siblings`]). The result equals [`Self::extract`].
    pub(crate) fn extract_shared(
        &self,
        snapshot: &Snapshot,
        files: &[FileEntry],
        patterns: &[String],
        params: &BTreeMap<String, Param>,
        shared: &SharedPasses,
        sink: RowSink<'_>,
    ) -> Result<Vec<DroppedPath>, ImportError> {
        let key = |params: BTreeMap<String, Param>| BlockKey {
            extractor: self.name.to_owned(),
            files: patterns.to_vec(),
            params,
        };
        let siblings = match shared.begin(&key(params.clone())) {
            Turn::Kept(kept) => {
                for row in kept.rows {
                    sink(row)?;
                }
                return kept.outcome;
            }
            Turn::Read { siblings } => siblings,
        };
        let mut context = ExtractContext::new(self.name, snapshot, files, params, siblings, sink);
        (self.run)(&mut context)?;
        for (params, kept) in context.take_kept() {
            shared.keep(key(params), kept);
        }
        context.finish()
    }
}

/// The extractors a mapping can name.
#[derive(Debug, Clone, Default)]
pub struct ExtractorRegistry {
    extractors: BTreeMap<&'static str, Extractor>,
    /// Name to group of extractors that are accepted without being registered (check only).
    planned: BTreeMap<&'static str, &'static str>,
}

impl ExtractorRegistry {
    /// The extractors of this tool. Tasks 14a to 14g add theirs here, one line each.
    pub fn builtin() -> Self {
        Self::default()
            .with(class_start::EXTRACTOR)
            .with(quest_asset::EXTRACTOR)
            .with(monster_info::EXTRACTOR)
            .with(worldmap_maps::EXTRACTOR)
            .with(worldmap_pois::EXTRACTOR)
            .with(ini_struct_list::EXTRACTOR)
            .with(level_actor::EXTRACTOR)
            .with(title_bonus_effect::EXTRACTOR)
            .with(pak_data_asset::EXTRACTOR)
            .with(pak_datatable::EXTRACTOR)
    }

    /// Adds an extractor. A second one with the same name replaces the first.
    #[must_use]
    pub fn with(mut self, extractor: Extractor) -> Self {
        self.extractors.insert(extractor.name, extractor);
        self
    }

    /// The extractor called `name`.
    pub fn get(&self, name: &str) -> Option<&Extractor> {
        self.extractors.get(name)
    }

    /// Accepts the [`PLANNED_EXTRACTORS`] in mappings without running them: for checking the mapping
    /// files only (`ro-import check-mappings`), never for an import.
    #[must_use]
    pub fn with_planned(mut self) -> Self {
        self.planned.extend(PLANNED_EXTRACTORS.iter().copied());
        self
    }

    /// Accepts one more planned extractor `name` of `group` (check only, like [`Self::with_planned`]).
    #[must_use]
    pub fn with_planned_extractor(mut self, name: &'static str, group: &'static str) -> Self {
        self.planned.insert(name, group);
        self
    }

    /// The group of `name` if it is a planned extractor that is not registered.
    pub fn planned_group(&self, name: &str) -> Option<&'static str> {
        if self.extractors.contains_key(name) {
            return None;
        }
        self.planned.get(name).copied()
    }
}
