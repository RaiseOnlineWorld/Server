//! Loading the committed golden fixtures and the vacuum guard (R-TEST-3).

use std::path::{Path, PathBuf};

/// A golden fixture: the records and the lower bound a test must reach.
#[derive(Debug, Clone)]
pub struct Fixture {
    /// One JSON value per line of `<name>.jsonl`.
    pub records: Vec<serde_json::Value>,
    /// Fewest samples a test must compare (`min_samples` of `fixtures.toml`, never zero).
    pub min_samples: usize,
}

/// Why a fixture could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum FixtureError {
    /// The build or fixture name is empty or could leave the golden directory.
    #[error("invalid {what} name")]
    BadName {
        /// Which argument.
        what: &'static str,
    },
    /// `fixtures.toml` or the data file is missing or unreadable.
    #[error("cannot read {what}")]
    MissingFile {
        /// Which file.
        what: &'static str,
        /// Cause.
        #[source]
        source: std::io::Error,
    },
    /// `fixtures.toml` is not valid TOML.
    #[error("fixtures.toml is not valid TOML")]
    BadToml,
    /// The name has no table in `fixtures.toml`.
    #[error("fixtures.toml has no entry for this fixture")]
    UnknownName,
    /// The entry has no usable `min_samples` (missing, not an integer, or zero).
    #[error("fixtures.toml has no positive min_samples for this fixture")]
    MissingMinSamples,
    /// A data line is not valid JSON.
    #[error("line {line} of the fixture is not valid JSON")]
    BadJson {
        /// 1-based line number.
        line: usize,
    },
    /// Fewer records than `min_samples`.
    #[error("fixture holds {records} records, fewer than min_samples {min_samples}")]
    TooFewRecords {
        /// Records found.
        records: usize,
        /// Required minimum.
        min_samples: usize,
    },
}

fn golden_root() -> PathBuf {
    // Resolved at compile time from this crate's location: independent of the current
    // directory and of the crate that calls `load_fixture`.
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

pub(crate) fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && !s.contains("..")
}

/// Loads `<golden root>/<build>/<name>.jsonl` and its `min_samples` from `fixtures.toml`.
///
/// # Errors
/// Any [`FixtureError`]: bad names, missing files, unknown name, missing or zero `min_samples`,
/// bad JSON, or fewer records than `min_samples`.
pub fn load_fixture_from(root: &Path, build: &str, name: &str) -> Result<Fixture, FixtureError> {
    if !valid_name(build) {
        return Err(FixtureError::BadName { what: "build" });
    }
    if !valid_name(name) {
        return Err(FixtureError::BadName { what: "fixture" });
    }
    let dir = root.join(build);
    let meta = std::fs::read_to_string(dir.join("fixtures.toml")).map_err(|source| {
        FixtureError::MissingFile {
            what: "fixtures.toml",
            source,
        }
    })?;
    let table: toml::Table = meta.parse().map_err(|_| FixtureError::BadToml)?;
    let entry = table
        .get(name)
        .and_then(toml::Value::as_table)
        .ok_or(FixtureError::UnknownName)?;
    let min_samples = entry
        .get("min_samples")
        .and_then(toml::Value::as_integer)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(FixtureError::MissingMinSamples)?;
    let text = std::fs::read_to_string(dir.join(format!("{name}.jsonl"))).map_err(|source| {
        FixtureError::MissingFile {
            what: "fixture data",
            source,
        }
    })?;
    let mut records = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value = serde_json::from_str(line).map_err(|_| FixtureError::BadJson {
            line: i.saturating_add(1),
        })?;
        records.push(value);
    }
    if records.len() < min_samples {
        return Err(FixtureError::TooFewRecords {
            records: records.len(),
            min_samples,
        });
    }
    Ok(Fixture {
        records,
        min_samples,
    })
}

/// Test support: loads a committed fixture of the repository's `tests/golden/<build>/`.
///
/// # Panics
/// Loudly, on any [`FixtureError`] (missing file, unknown name, fewer records than
/// `min_samples`, missing `min_samples`). A test that cannot load its corpus must fail, never
/// skip (R-TEST-2).
#[must_use]
#[expect(
    clippy::panic,
    reason = "test support: a corpus that cannot be loaded must fail the test loudly"
)]
pub fn load_fixture(build: &str, name: &str) -> Fixture {
    match load_fixture_from(&golden_root(), build, name) {
        Ok(fixture) => fixture,
        Err(e) => panic!("load_fixture({build}, {name}): {e}"),
    }
}

/// Vacuum guard (R-TEST-3): call it with the number of samples a golden test really compared.
///
/// # Panics
/// With `"vacuum: {compared} < {min}"` if `compared < fx.min_samples`, and if `min_samples` is
/// zero (a zero bound guards nothing).
#[expect(
    clippy::panic,
    reason = "test support: a vacuous test must fail loudly"
)]
pub fn assert_non_vacuous(compared: usize, fx: &Fixture) {
    assert!(
        fx.min_samples > 0,
        "vacuum: min_samples is 0, the guard would pass an empty comparison"
    );
    if compared < fx.min_samples {
        panic!("vacuum: {compared} < {}", fx.min_samples);
    }
    // The compared count of every golden comparison, for the acceptance reports
    // (scripts/phase1-acceptance.ps1 step 3 reads this line from the test's captured stderr).
    eprintln!(
        "golden compared: {compared} samples, lower bound {}",
        fx.min_samples
    );
}
