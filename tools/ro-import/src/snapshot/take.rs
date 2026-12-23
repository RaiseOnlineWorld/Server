//! Taking a snapshot: list, guard, scan, copy into a partial directory, rename.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use ro_util::{ClientBuild, Clock};

use super::dumps::{check_name, check_same, dumps};
use super::facts::{Facts, describe};
use super::gamedb::{cross_check, export_tables};
use super::guard::snapshot_file_allowed;
use super::list::{GAMEDB_ORIGIN, LISTED, Listed, ORIGINS, RAMTABLES_ORIGIN};
use super::scan::Scanner;
use super::{FileEntry, Finding, Manifest, SnapshotError};
use crate::paths::{MANIFEST_FILE, matches_pattern};

/// What to copy and where.
#[derive(Debug, Clone)]
pub struct SnapshotOptions {
    /// Origin to root directory, for every origin of the fixed list.
    pub roots: BTreeMap<String, PathBuf>,
    /// Directory of all snapshots (`data/builds`).
    pub builds_dir: PathBuf,
    pub build: ClientBuild,
    /// Replace an existing snapshot, or a committed manifest that does not match.
    pub overwrite: bool,
}

/// What was copied.
#[derive(Debug)]
pub struct SnapshotSummary {
    pub dir: PathBuf,
    /// Number of files per entry of the fixed list.
    pub matched: Vec<(&'static str, usize)>,
    /// Findings that did not stop the snapshot.
    pub findings: Vec<Finding>,
    /// The committed manifest describes exactly these files and was kept.
    pub manifest_kept: bool,
    /// The tables the `gamedb` export and the `ramtables` dump both hold, found equal, with their rows.
    pub cross_checked: Vec<(String, usize)>,
}

/// A file to copy.
struct Planned {
    origin: &'static str,
    source: PathBuf,
    /// `source` below the root of its origin, with `/`.
    relative: String,
    target: String,
}

/// Copies the fixed list of files to `<builds_dir>/<build>/` and writes the manifest.
///
/// The files are scanned for credentials before anything is copied. They are then copied into a
/// partial directory that gets its final name only when it is complete, so an interrupted run never
/// leaves a directory that looks like a snapshot. If the directory holds only a committed manifest
/// (a fresh clone), the files must be exactly the ones it describes.
pub fn take_snapshot(
    options: &SnapshotOptions,
    clock: &dyn Clock,
) -> Result<SnapshotSummary, SnapshotError> {
    take_with(LISTED, options, clock, &mut copy)
}

type CopyFile<'a> = &'a mut dyn FnMut(&Path, &Path, &str) -> Result<Facts, SnapshotError>;

fn take_with(
    list: &[Listed],
    options: &SnapshotOptions,
    clock: &dyn Clock,
    copy: CopyFile<'_>,
) -> Result<SnapshotSummary, SnapshotError> {
    let dir = options.builds_dir.join(options.build.as_str());
    let committed = if options.overwrite {
        None
    } else {
        committed_manifest(&dir)?
    };

    let mut roots = real_roots(list, &options.roots)?;
    // The other dumps of the build; the taken one becomes the root of the origin.
    let mut other_dumps = Vec::new();
    if let Some(root) = roots.get_mut(RAMTABLES_ORIGIN) {
        let mut found = dumps(root, &options.build)?.into_iter();
        if let Some(taken) = found.next() {
            *root = taken;
        }
        other_dumps = found.collect();
    }
    // The database file against the RAM tables, before anything is read for the copy.
    let mut cross_checked = Vec::new();
    if let Some(gamedb) = roots.get(GAMEDB_ORIGIN) {
        let tables = export_tables(gamedb, &options.build)?;
        if let Some(ramtables) = roots.get(RAMTABLES_ORIGIN) {
            cross_checked = cross_check(gamedb, &tables, ramtables)?;
        }
    }
    let (planned, matched) = plan(list, &roots)?;
    let (entries, findings) = examine(&planned)?;
    if findings.iter().any(|f| f.kind.is_credential()) {
        return Err(SnapshotError::Credentials(findings));
    }
    for (file, entry) in planned.iter().zip(&entries) {
        if file.origin == RAMTABLES_ORIGIN {
            check_same(&other_dumps, &file.relative, &entry.sha256)?;
        }
    }

    let manifest_text = match committed {
        Some((manifest, text)) => {
            let differences = Manifest::differences(&manifest.files, &entries);
            if !differences.is_empty() {
                return Err(SnapshotError::DiffersFromManifest(differences));
            }
            (text, true)
        }
        None => {
            let manifest = Manifest {
                client_build: options.build.clone(),
                created_at: utc_seconds(clock)?,
                generated_by: command(&roots, &options.build),
                source_root: roots
                    .iter()
                    .map(|(origin, root)| (origin.clone(), root_label(root)))
                    .collect(),
                files: entries.clone(),
            };
            let text = manifest
                .render()
                .map_err(|e| SnapshotError::Manifest(e.to_string()))?;
            (text, false)
        }
    };

    let partial = Partial::create(&options.builds_dir, &options.build)?;
    for (file, entry) in planned.iter().zip(&entries) {
        let target = partial.dir.join(&file.target);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| SnapshotError::io(parent, e))?;
        }
        let copied = copy(&file.source, &target, &file.target)?;
        if copied.sha256 != entry.sha256 || copied.rows != entry.rows {
            return Err(SnapshotError::SourceChanged(file.target.clone()));
        }
    }
    // The manifest comes last: a directory without one is never a snapshot.
    let manifest_path = partial.dir.join(MANIFEST_FILE);
    fs::write(&manifest_path, &manifest_text.0)
        .map_err(|e| SnapshotError::io(&manifest_path, e))?;
    partial.publish(&dir)?;

    Ok(SnapshotSummary {
        dir,
        matched,
        findings,
        manifest_kept: manifest_text.1,
        cross_checked,
    })
}

/// The manifest of a directory that holds nothing else. `None` if there is no such directory or it is
/// empty; an error if it holds data.
fn committed_manifest(dir: &Path) -> Result<Option<(Manifest, String)>, SnapshotError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SnapshotError::io(dir, e)),
    };
    let mut has_manifest = false;
    for entry in entries {
        let entry = entry.map_err(|e| SnapshotError::io(dir, e))?;
        if entry.file_name() != MANIFEST_FILE {
            return Err(SnapshotError::AlreadyExists(dir.to_owned()));
        }
        has_manifest = true;
    }
    if !has_manifest {
        return Ok(None);
    }
    let path = dir.join(MANIFEST_FILE);
    let text = fs::read_to_string(&path).map_err(|e| SnapshotError::io(&path, e))?;
    let manifest = Manifest::parse(&text).map_err(SnapshotError::Manifest)?;
    Ok(Some((manifest, text)))
}

/// The real root directory of every origin of the list.
fn real_roots(
    list: &[Listed],
    given: &BTreeMap<String, PathBuf>,
) -> Result<BTreeMap<String, PathBuf>, SnapshotError> {
    if let Some(unlisted) = given
        .keys()
        .find(|name| !list.iter().any(|l| l.origin == name.as_str()))
    {
        return Err(if ORIGINS.contains(&unlisted.as_str()) {
            SnapshotError::NoFilesYet(unlisted.clone())
        } else {
            SnapshotError::UnknownOrigin(unlisted.clone())
        });
    }
    let mut roots = BTreeMap::new();
    for listed in list {
        let root = given
            .get(listed.origin)
            .ok_or_else(|| SnapshotError::MissingRoot(listed.origin.to_owned()))?;
        let real = root
            .canonicalize()
            .map_err(|e| SnapshotError::io(root, e))?;
        roots.insert(listed.origin.to_owned(), real);
    }
    Ok(roots)
}

/// The command for the manifest, with the origins in place of the real paths.
fn command(roots: &BTreeMap<String, PathBuf>, build: &ClientBuild) -> String {
    let from: String = roots
        .keys()
        .map(|origin| format!(" --from {origin}=<{origin}>"))
        .collect();
    format!("ro-import snapshot{from} --build {build}")
}

type Plan = (Vec<Planned>, Vec<(&'static str, usize)>);

/// Finds the listed files below their roots, sorted by their path in the snapshot.
fn plan(list: &[Listed], roots: &BTreeMap<String, PathBuf>) -> Result<Plan, SnapshotError> {
    let mut planned: Vec<Planned> = Vec::new();
    let mut matched = Vec::new();
    for listed in list {
        let root = roots
            .get(listed.origin)
            .ok_or_else(|| SnapshotError::MissingRoot(listed.origin.to_owned()))?;
        let (source_dir, _) = listed
            .source
            .rsplit_once('/')
            .unwrap_or(("", listed.source));
        let dir = root.join(source_dir);
        let before = planned.len();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(SnapshotError::NoMatch(listed.source.to_owned()));
            }
            Err(e) => return Err(SnapshotError::io(&dir, e)),
        };
        let relative = |name: &str| {
            if source_dir.is_empty() {
                name.to_owned()
            } else {
                format!("{source_dir}/{name}")
            }
        };
        let matches = |name: &str| matches_pattern(listed.source, &relative(name));
        for entry in entries {
            let entry = entry.map_err(|e| SnapshotError::io(&dir, e))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let taken = if listed.origin == RAMTABLES_ORIGIN {
                // a table whose check failed or a side file is refused, never skipped
                check_name(&name, matches)?
            } else {
                matches(&name)
            };
            if taken {
                planned.push(Planned {
                    origin: listed.origin,
                    source: allowed(root, &entry.path())?,
                    relative: relative(&name),
                    target: format!("{}{}{name}", listed.target_dir, listed.target_prefix),
                });
            }
        }
        if planned.len() == before {
            return Err(SnapshotError::NoMatch(listed.source.to_owned()));
        }
        matched.push((listed.source, planned.len() - before));
    }
    planned.sort_by(|a, b| a.target.cmp(&b.target));
    // Compared without case, like the file system of Windows.
    let mut targets = BTreeSet::new();
    if let Some(twice) = planned
        .iter()
        .find(|p| !targets.insert(p.target.to_lowercase()))
    {
        return Err(SnapshotError::SameTarget(twice.target.clone()));
    }
    Ok((planned, matched))
}

/// The real path of `path` if it passes the guard and lies below `root`.
pub(super) fn allowed(root: &Path, path: &Path) -> Result<PathBuf, SnapshotError> {
    snapshot_file_allowed(path)?;
    let real = path
        .canonicalize()
        .map_err(|e| SnapshotError::io(path, e))?;
    if !real.starts_with(root) {
        return Err(SnapshotError::Forbidden {
            path: path.to_owned(),
            reason: "it leads out of the source root",
        });
    }
    Ok(real)
}

/// Reads every file once: hash, rows and credentials.
fn examine(planned: &[Planned]) -> Result<(Vec<FileEntry>, Vec<Finding>), SnapshotError> {
    let mut entries = Vec::with_capacity(planned.len());
    let mut findings = Vec::new();
    for file in planned {
        let mut scanner = Scanner::default();
        let facts = describe(&file.source, &file.target, |line| {
            scanner.line(line);
            Ok(())
        })?;
        entries.push(FileEntry {
            path: file.target.clone(),
            origin: file.origin.to_owned(),
            sha256: facts.sha256,
            rows: facts.rows,
        });
        findings.extend(scanner.finish(&file.target));
    }
    Ok((entries, findings))
}

/// Copies a file and describes the bytes that were written.
fn copy(source: &Path, target: &Path, name: &str) -> Result<Facts, SnapshotError> {
    let io = |e| SnapshotError::io(target, e);
    let mut writer = BufWriter::new(File::create_new(target).map_err(io)?);
    let facts = describe(source, name, |line| writer.write_all(line))?;
    let file = writer.into_inner().map_err(|e| io(e.into_error()))?;
    file.sync_all().map_err(io)?;
    Ok(facts)
}

fn utc_seconds(clock: &dyn Clock) -> Result<String, SnapshotError> {
    jiff::Timestamp::from_second(clock.unix_millis().div_euclid(1_000))
        .map(|t| t.to_string())
        .map_err(|e| SnapshotError::Manifest(e.to_string()))
}

/// The name of the root directory alone. The manifest is committed, so it shows no path and no user name.
fn root_label(root: &Path) -> String {
    let user = ["USERNAME", "USER"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .collect::<Vec<_>>();
    label_without_user(root, &user)
}

fn label_without_user(root: &Path, users: &[String]) -> String {
    let is_home = root
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|p| p.eq_ignore_ascii_case("users") || p.eq_ignore_ascii_case("home"));
    match root.file_name().map(|name| name.to_string_lossy()) {
        Some(name)
            if !is_home
                && !users
                    .iter()
                    .any(|u| !u.is_empty() && contains_word(&name, u)) =>
        {
            name.into_owned()
        }
        _ => "source".to_owned(),
    }
}

/// A user name shorter than this only counts as a whole word of the directory name.
const SUBSTRING_MIN_CHARS: usize = 4;

fn contains_word(name: &str, user: &str) -> bool {
    let (name, user) = (name.to_lowercase(), user.to_lowercase());
    if user.chars().count() >= SUBSTRING_MIN_CHARS {
        return name.contains(&user);
    }
    name.split(|c: char| !c.is_alphanumeric())
        .any(|word| word == user)
}

/// The directory a snapshot is built in. Removed on drop unless it was published.
struct Partial {
    dir: PathBuf,
}

impl Partial {
    fn create(builds_dir: &Path, build: &ClientBuild) -> Result<Self, SnapshotError> {
        fs::create_dir_all(builds_dir).map_err(|e| SnapshotError::io(builds_dir, e))?;
        // The leading dot keeps it out of git, see .gitignore.
        let dir = builds_dir.join(format!(".{build}.partial-{}", std::process::id()));
        fs::create_dir(&dir).map_err(|e| SnapshotError::io(&dir, e))?;
        Ok(Self { dir })
    }

    /// Gives the directory its final name. An existing directory is moved away first and deleted
    /// afterwards; if the second rename fails it is moved back.
    fn publish(self, dir: &Path) -> Result<(), SnapshotError> {
        let io = |e| SnapshotError::io(dir, e);
        let old = self
            .dir
            .with_extension(format!("old-{}", std::process::id()));
        let replaces = dir.exists();
        if replaces {
            fs::rename(dir, &old).map_err(io)?;
        }
        if let Err(e) = fs::rename(&self.dir, dir) {
            if replaces {
                fs::rename(&old, dir).map_err(io)?;
            }
            return Err(io(e));
        }
        if replaces {
            // The snapshot is in place; a leftover is never read.
            let _ = fs::remove_dir_all(&old);
        }
        Ok(())
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        // Already renamed after a successful publish. A leftover is harmless: it is never read.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
#[path = "take_tests.rs"]
mod tests;
