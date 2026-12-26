//! Reads, compiles and checks the script files, off the tick: at the boot and at a reload.
//!
//! The result, a [`ScriptSet`], is immutable and shared by all instances. It holds the bytecode and
//! what the files registered; an instance's VM holds no script.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use mlua::chunk::Compiler;
use ro_game::quest::script::QuestNeeds;
use ro_util::{Clock, QuestId};

use crate::error::{RegistrationProblems, ScriptError, compile_error};
use crate::index::QuestIndex;
use crate::limits::ScriptLimits;
use crate::stage::{Definition, HookSet, Registration, Stage, StageCell};
use crate::vm::{RunBudget, Vm};

/// The extension of a script file.
const EXTENSION: &str = "luau";
/// The largest script file, in bytes. `guessed`: ours.
const MOST_FILE_BYTES: u64 = 256 * 1024;
/// The most script files. `guessed`: ours; guards against a wrong folder.
const MOST_FILES: usize = 2_000;

/// The text of every script file, read once: a reload that fails changes nothing.
#[derive(Debug, Clone, Default)]
pub struct ScriptSources {
    /// Path below the script folder, with `/`, to text; in path order.
    files: BTreeMap<String, String>,
}

impl ScriptSources {
    /// Reads every `*.luau` below `folder` (`scripts/lua/quests`). Names starting with a dot are left
    /// out; anything else that is not a script is an error, so that a misnamed file is noticed.
    ///
    /// # Errors
    /// [`ScriptError::BadFile`].
    pub fn read(folder: &Path) -> Result<Self, ScriptError> {
        let mut files = BTreeMap::new();
        let mut open = vec![(folder.to_path_buf(), String::new())];
        while let Some((folder, prefix)) = open.pop() {
            let entries = fs::read_dir(&folder).map_err(|error| bad(&prefix, &error))?;
            for entry in entries {
                let entry = entry.map_err(|error| bad(&prefix, &error))?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    return Err(bad(&prefix, &"a file name is not valid text"));
                };
                if name.starts_with('.') {
                    continue;
                }
                let path = format!("{prefix}{name}");
                let kind = entry.file_type().map_err(|error| bad(&path, &error))?;
                if kind.is_dir() {
                    check_name(&path, name)?;
                    open.push((entry.path(), format!("{path}/")));
                    continue;
                }
                let stem = name
                    .strip_suffix(EXTENSION)
                    .and_then(|stem| stem.strip_suffix('.'));
                let (true, Some(stem)) = (kind.is_file(), stem) else {
                    return Err(bad(&path, &"only .luau files and folders belong here"));
                };
                check_name(&path, stem)?;
                let size = entry.metadata().map_err(|error| bad(&path, &error))?.len();
                if size > MOST_FILE_BYTES {
                    return Err(bad(&path, &"the file is larger than 256 KiB"));
                }
                if files.len() >= MOST_FILES {
                    return Err(bad(&path, &"too many script files"));
                }
                let text = fs::read_to_string(entry.path()).map_err(|error| bad(&path, &error))?;
                files.insert(path, text);
            }
        }
        Ok(Self { files })
    }

    /// Sources from texts, `(path, text)`.
    pub fn from_texts<P: Into<String>, T: Into<String>>(
        texts: impl IntoIterator<Item = (P, T)>,
    ) -> Self {
        Self {
            files: texts
                .into_iter()
                .map(|(path, text)| (path.into(), text.into()))
                .collect(),
        }
    }

    /// The number of files.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether there is no file.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

fn bad(path: &str, reason: &dyn std::fmt::Display) -> ScriptError {
    ScriptError::BadFile {
        file: if path.is_empty() { "." } else { path }.to_owned(),
        reason: reason.to_string(),
    }
}

fn check_name(path: &str, name: &str) -> Result<(), ScriptError> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !name.is_empty() && name.chars().all(plain) {
        Ok(())
    } else {
        Err(bad(path, &"names hold only A-Z a-z 0-9 _ -"))
    }
}

/// A compiled file.
#[derive(Debug)]
pub(crate) struct ScriptFile {
    pub(crate) path: String,
    pub(crate) bytecode: Vec<u8>,
}

/// The entry of a quest.
#[derive(Debug)]
pub(crate) struct QuestEntry {
    pub(crate) key: String,
    /// Its place in [`ScriptSet::files`].
    pub(crate) file: usize,
    /// `None` for a plain quest.
    pub(crate) special: Option<Special>,
}

/// What a quest with hooks declared.
#[derive(Debug)]
pub(crate) struct Special {
    pub(crate) hooks: HookSet,
    pub(crate) needs: QuestNeeds,
}

/// Every script, compiled and checked against the catalog. Immutable; the instances share one.
#[derive(Debug)]
pub struct ScriptSet {
    pub(crate) files: Vec<ScriptFile>,
    pub(crate) entries: HashMap<QuestId, QuestEntry>,
    pub(crate) index: Arc<QuestIndex>,
    pub(crate) limits: ScriptLimits,
}

impl ScriptSet {
    /// Compiles every file, runs it once to collect its registrations, and checks them: every quest of
    /// `index` is registered exactly once. Blocking work of some milliseconds: never in a tick.
    ///
    /// # Errors
    /// The first broken file with its line, or every registration problem at once.
    pub fn compile(
        sources: &ScriptSources,
        index: QuestIndex,
        limits: ScriptLimits,
        clock: Arc<dyn Clock>,
    ) -> Result<Arc<Self>, ScriptError> {
        limits.validate()?;
        let stage = Arc::new(StageCell::default());
        let vm = Vm::new(limits.vm_bytes, clock, &stage)
            .map_err(|error| ScriptError::Host(error.to_string()))?;
        let (files, found) = run_files(
            sources,
            &limits,
            &vm,
            || {
                stage.replace(Stage::Registering(Vec::new()));
            },
            || match stage.replace(Stage::Idle) {
                Stage::Registering(registrations) => registrations,
                _ => Vec::new(),
            },
        )?;
        let entries = entries(&files, found, &index)?;
        Ok(Arc::new(Self {
            files,
            entries,
            index: Arc::new(index),
            limits,
        }))
    }

    /// The number of files.
    pub fn files(&self) -> usize {
        self.files.len()
    }

    /// The number of registered quests.
    pub fn quests(&self) -> usize {
        self.entries.len()
    }

    /// The number of quests with hooks.
    pub fn special_quests(&self) -> usize {
        self.entries
            .values()
            .filter(|entry| entry.special.is_some())
            .count()
    }
}

/// The compiled files, and each registration with its file's place.
type Registered<R> = (Vec<ScriptFile>, Vec<(usize, R)>);

/// Compiles every file and runs it once in `vm`: `begin` before each run, `registered` after it takes what
/// the file registered. Each registration comes with its file's place.
///
/// # Errors
/// The first broken file with its line.
pub(crate) fn run_files<R>(
    sources: &ScriptSources,
    limits: &ScriptLimits,
    vm: &Vm,
    mut begin: impl FnMut(),
    mut registered: impl FnMut() -> Vec<R>,
) -> Result<Registered<R>, ScriptError> {
    let compiler = Compiler::new();
    let budget = RunBudget {
        steps: limits.load_steps,
        backstop: limits.load_backstop,
        // A file must also run inside an instance.
        bytes: limits.call_bytes,
    };
    let mut files = Vec::with_capacity(sources.files.len());
    let mut found = Vec::new();
    for (path, text) in &sources.files {
        let bytecode = compiler
            .compile(text)
            .map_err(|error| compile_error(&error, path))?;
        begin();
        let (used, result) = vm.run(path, budget, |vm| vm.execute(path, &bytecode));
        let registrations = registered();
        result.map_err(|failure| failure.into_error(path))?;
        // The file runs again at every accept and turn-in of its quests and at every hook of its events.
        if used.steps > limits.call_steps / 2 {
            return Err(bad(
                path,
                &"the file does too much at its top: split it, or move the work into a hook",
            ));
        }
        let file = files.len();
        found.extend(registrations.into_iter().map(|one| (file, one)));
        files.push(ScriptFile {
            path: path.clone(),
            bytecode,
        });
    }
    Ok((files, found))
}

/// Checks that every key of `wanted` is registered exactly once and nothing else is.
///
/// # Errors
/// [`ScriptError::Registrations`] with every problem at once.
pub(crate) fn check_registrations<'a>(
    files: &[ScriptFile],
    found: impl Iterator<Item = (usize, &'a str)>,
    wanted: &BTreeSet<&str>,
) -> Result<(), ScriptError> {
    let path = |file: usize| files.get(file).map_or("", |file| file.path.as_str());
    let mut places: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (file, key) in found {
        places.entry(key).or_default().push(file);
    }
    let mut problems = RegistrationProblems::default();
    for (key, at) in &places {
        if at.len() > 1 {
            let at = at.iter().map(|file| path(*file).to_owned()).collect();
            problems.duplicate.push(((*key).to_owned(), at));
        }
        if !wanted.contains(key) {
            let first = at.first().map_or("", |file| path(*file));
            problems.unknown.push(((*key).to_owned(), first.to_owned()));
        }
    }
    problems.missing = wanted
        .iter()
        .filter(|key| !places.contains_key(*key))
        .map(|key| (*key).to_owned())
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(ScriptError::Registrations(problems))
    }
}

/// Matches the registrations with the catalog.
fn entries(
    files: &[ScriptFile],
    found: Vec<(usize, Registration)>,
    index: &QuestIndex,
) -> Result<HashMap<QuestId, QuestEntry>, ScriptError> {
    let path = |file: usize| files.get(file).map_or("", |file| file.path.as_str());

    let registered = found
        .iter()
        .map(|(file, registration)| (*file, registration.key.as_str()));
    check_registrations(files, registered, &index.keys().collect())?;

    let mut entries = HashMap::with_capacity(found.len());
    for (file, Registration { key, special }) in found {
        let special = special
            .map(|definition| resolve(definition, &key, path(file), index))
            .transpose()?;
        // Every key was found in the index above.
        if let Some(quest) = index.quest(&key) {
            entries.insert(quest, QuestEntry { key, file, special });
        }
    }
    Ok(entries)
}

/// Checks the `needs` of a definition against the catalog.
fn resolve(
    definition: Definition,
    key: &str,
    file: &str,
    index: &QuestIndex,
) -> Result<Special, ScriptError> {
    let missing = |what: String| ScriptError::Needs {
        file: file.to_owned(),
        key: key.to_owned(),
        what,
    };
    if let Some(item) = definition.items.iter().find(|item| !index.has_item(**item)) {
        return Err(missing(format!("item {}", item.0)));
    }
    let quests = definition
        .quests
        .iter()
        .map(|other| {
            index
                .quest(other)
                .ok_or_else(|| missing(format!("quest {other}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Special {
        hooks: definition.hooks,
        needs: QuestNeeds {
            items: definition.items,
            quests,
        },
    })
}
