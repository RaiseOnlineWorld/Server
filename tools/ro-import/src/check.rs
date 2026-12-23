//! `ro-import check-mappings`: every mapping file with the real parser and its rules, without a
//! database, and optionally its source files against the committed manifest of a build.

use std::fmt;
use std::path::Path;

use crate::error::ImportError;
use crate::extract::ExtractorRegistry;
use crate::mapping::{MappingProblem, load_mappings_with_problems, reference_targets};
use crate::paths::matches_pattern;
use crate::snapshot::{Manifest, UEXPORT_ORIGIN, UEXPORT_PLANNED};

/// The result of checking a mapping directory.
#[derive(Debug, Default)]
pub struct MappingCheck {
    /// Files that parsed without a broken rule of their own.
    pub mappings: usize,
    /// Reference blocks of those files (`_format.md` section 5a).
    pub references: usize,
    /// Range blocks of those files (`_format.md` section 5b).
    pub ranges: usize,
    /// Broken rules (`_format.md` section 8), by file.
    pub problems: Vec<MappingProblem>,
    /// Source blocks that name an extractor its group has not written yet. Not a failure.
    pub planned: Vec<PlannedExtractor>,
    /// File patterns of source blocks that the manifest cannot serve. Only with a manifest.
    pub missing: Vec<MissingFile>,
    /// File patterns of source blocks that an origin without files yet will produce. Not a failure.
    pub pending: Vec<PendingFile>,
    /// Mappings whose `first_build` is later than the manifest's build: their files are not looked for.
    /// Not a failure.
    pub later_builds: Vec<LaterBuild>,
}

/// A mapping whose sources come with a later build than the checked manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaterBuild {
    pub file: String,
    pub first_build: String,
}

impl fmt::Display for LaterBuild {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: sources from build {} on, not in this manifest",
            self.file, self.first_build
        )
    }
}

impl MappingCheck {
    /// No broken rule and no missing file.
    pub fn passed(&self) -> bool {
        self.problems.is_empty() && self.missing.is_empty()
    }
}

/// A source block that names a planned extractor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedExtractor {
    /// Mapping file name.
    pub file: String,
    /// 1-based source block.
    pub block: usize,
    pub extractor: String,
    /// The Task 14 group(s) that write it.
    pub group: &'static str,
}

/// A file pattern the manifest does not serve as `_format.md` section 3 requires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFile {
    pub file: String,
    pub block: usize,
    pub pattern: String,
    pub reason: &'static str,
}

/// A file pattern that names a planned output of an origin whose list is still empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFile {
    pub file: String,
    pub block: usize,
    pub pattern: String,
    pub origin: &'static str,
}

impl fmt::Display for PlannedExtractor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: source block {}: extractor `{}` is planned (group {})",
            self.file, self.block, self.extractor, self.group
        )
    }
}

impl fmt::Display for MissingFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: source block {}: file `{}`: {}",
            self.file, self.block, self.pattern, self.reason
        )
    }
}

impl fmt::Display for PendingFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: source block {}: file `{}` is pending (origin {})",
            self.file, self.block, self.pattern, self.origin
        )
    }
}

/// Checks every mapping file of `dir` (`*.toml` not starting with `_`) with the parser of the import,
/// accepting the planned extractors, and every reference target against the mappings of the directory.
/// With `manifest`, every file pattern of every source block must
/// match a file of it, and no file may match two patterns of one block; a pattern of a planned
/// `uexport` output is reported as pending instead. Only an unreadable file is an error.
pub fn check_mappings(
    dir: &Path,
    manifest: Option<&Manifest>,
) -> Result<MappingCheck, ImportError> {
    check_mappings_with(dir, manifest, &ExtractorRegistry::builtin().with_planned())
}

/// [`check_mappings`] with the extractors of `registry` (registered and planned).
pub fn check_mappings_with(
    dir: &Path,
    manifest: Option<&Manifest>,
    registry: &ExtractorRegistry,
) -> Result<MappingCheck, ImportError> {
    let (mappings, mut problems) = load_mappings_with_problems(dir, registry)?;
    problems.extend(reference_targets(&mappings));
    let mut check = MappingCheck {
        mappings: mappings.len(),
        references: mappings.iter().map(|m| m.references.len()).sum(),
        ranges: mappings.iter().map(|m| m.ranges.len()).sum(),
        problems,
        ..MappingCheck::default()
    };
    for mapping in &mappings {
        let file = format!("{}.toml", mapping.target.table());
        let manifest = match manifest {
            Some(m) if !mapping.in_build(&m.client_build) => {
                check.later_builds.push(LaterBuild {
                    file: file.clone(),
                    first_build: mapping
                        .first_build
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                });
                None
            }
            other => other,
        };
        for (index, source) in mapping.sources.iter().enumerate() {
            let block = index + 1;
            if let Some(name) = &source.extractor
                && let Some(group) = registry.planned_group(name)
            {
                check.planned.push(PlannedExtractor {
                    file: file.clone(),
                    block,
                    extractor: name.clone(),
                    group,
                });
            }
            if let Some(manifest) = manifest {
                check_files(&mut check, &file, block, &source.files, manifest);
            }
        }
    }
    Ok(check)
}

/// The rules of `Snapshot::resolve`, on the committed manifest alone.
fn check_files(
    check: &mut MappingCheck,
    file: &str,
    block: usize,
    patterns: &[String],
    manifest: &Manifest,
) {
    let mut taken: Vec<&str> = Vec::new();
    for pattern in patterns {
        let matched: Vec<&str> = manifest
            .files
            .iter()
            .map(|f| f.path.as_str())
            .filter(|path| matches_pattern(pattern, path))
            .collect();
        let missing = |reason| MissingFile {
            file: file.to_owned(),
            block,
            pattern: pattern.clone(),
            reason,
        };
        if matched.is_empty() {
            if UEXPORT_PLANNED.iter().any(|p| matches_pattern(pattern, p)) {
                check.pending.push(PendingFile {
                    file: file.to_owned(),
                    block,
                    pattern: pattern.clone(),
                    origin: UEXPORT_ORIGIN,
                });
            } else {
                check
                    .missing
                    .push(missing("no file of the snapshot manifest matches it"));
            }
        } else if matched.iter().any(|path| taken.contains(path)) {
            check.missing.push(missing(
                "a file it matches is matched by another pattern of the block",
            ));
        }
        taken.extend(matched);
    }
}
