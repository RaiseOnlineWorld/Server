//! Which client directory a check of one client build reads (K337).
//!
//! The installed client follows the official patches, so a test that compares the client with the data of one
//! build reads a kept copy of that build: `RO_CLIENT_PAKS_DIR_<build>` (the build name upper-cased, every
//! character other than a letter or digit as `_`, e.g. `RO_CLIENT_PAKS_DIR_2026_12_17`). Without it the
//! general `RO_CLIENT_PAKS_DIR` is taken only when its client is verified to be that build: the size of the
//! program `RiseOnline-Win64-Shipping.exe` two levels above the pak directory (`Binaries/Win64`) names the build
//! ([`EXE_SIZES`]). Anything else is an error that names the variables, never their values (the paths are the
//! user's own). docs/tools/ro-gamedb.md section 6, docs/tools/ci.md (`full`).

use std::path::{Path, PathBuf};

/// The general client pak directory (environment or `.env`).
pub const PAKS_DIR_VARIABLE: &str = "RO_CLIENT_PAKS_DIR";

/// The client program, seen from the pak directory (`Content/Paks` to `Binaries/Win64`).
pub const SHIPPING_EXE: &[&str] = &[
    "..",
    "..",
    "Binaries",
    "Win64",
    "RiseOnline-Win64-Shipping.exe",
];

/// The size in bytes of the official client program of each build, as the launcher installed it
/// (docs/tools/build-diff.md: the file lists of the patches 17.0.0 and 17.0.1). The three sizes differ, so the
/// size alone names the build.
pub const EXE_SIZES: &[(&str, u64)] = &[
    ("2026-12-04", 96_514_976),
    ("2026-12-17", 99_312_032),
    ("2026-12-23", 96_463_264),
];

/// The per-build form of `variable`: `RO_CLIENT_PAKS_DIR` and `2026-12-17` give `RO_CLIENT_PAKS_DIR_2026_12_17`.
pub fn per_build_variable(variable: &str, build: &str) -> String {
    let suffix: String = build
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{variable}_{suffix}")
}

/// The build whose official program has `size` bytes ([`EXE_SIZES`]).
pub fn build_of_exe_size(size: u64) -> Option<&'static str> {
    EXE_SIZES
        .iter()
        .find(|(_, s)| *s == size)
        .map(|(build, _)| *build)
}

/// The client program of the pak directory `paks`.
pub fn shipping_exe(paks: &Path) -> PathBuf {
    SHIPPING_EXE
        .iter()
        .fold(paks.to_path_buf(), |p, part| p.join(part))
}

/// The chosen pak directory and the variable it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub paks_dir: PathBuf,
    pub variable: String,
}

/// Chooses the pak directory for a check of client build `build`. `per_build` and `general` are the values of
/// [`per_build_variable`] and [`PAKS_DIR_VARIABLE`] (empty or blank counts as not set); `general_exe_size` is the
/// size of [`shipping_exe`] of `general`, `None` when that file is missing. The per-build directory is taken as
/// it is; the general one only when its program names `build`. The error text names variables and sizes only.
pub fn choose_paks_dir(
    build: &str,
    per_build: Option<&str>,
    general: Option<&str>,
    general_exe_size: Option<u64>,
) -> Result<Choice, String> {
    let pinned = per_build_variable(PAKS_DIR_VARIABLE, build);
    if let Some(dir) = set(per_build) {
        return Ok(Choice {
            paks_dir: PathBuf::from(dir),
            variable: pinned,
        });
    }
    let Some(dir) = set(general) else {
        return Err(format!(
            "neither {pinned} nor {PAKS_DIR_VARIABLE} is set (environment or .env): set {pinned} to a kept copy \
             of the client of build {build}"
        ));
    };
    let exe = SHIPPING_EXE.join("/");
    match general_exe_size {
        None => Err(format!(
            "{pinned} is not set, and the build of {PAKS_DIR_VARIABLE} cannot be verified: it has no {exe}. \
             Set {pinned} to a kept copy of the client of build {build}"
        )),
        Some(size) => match build_of_exe_size(size) {
            Some(found) if found == build => Ok(Choice {
                paks_dir: PathBuf::from(dir),
                variable: PAKS_DIR_VARIABLE.to_owned(),
            }),
            Some(found) => Err(format!(
                "{pinned} is not set, and {PAKS_DIR_VARIABLE} holds client build {found} ({exe} of {size} bytes), \
                 not {build}: set {pinned} to a kept copy of the client of build {build}"
            )),
            None => Err(format!(
                "{pinned} is not set, and {PAKS_DIR_VARIABLE} holds an unknown client ({exe} of {size} bytes, no \
                 build of docs/tools/ro-gamedb.md section 6 has it): set {pinned} to a kept copy of the client of \
                 build {build}"
            )),
        },
    }
}

/// A value that is set: trimmed, and not empty.
fn set(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// [`choose_paks_dir`] over the process environment (read `.env` into it first), with the program size read
/// from the disk.
pub fn paks_dir_from_env(build: &str) -> Result<Choice, String> {
    let get = |name: &str| std::env::var(name).ok();
    let per_build = get(&per_build_variable(PAKS_DIR_VARIABLE, build));
    let general = get(PAKS_DIR_VARIABLE);
    let size = set(general.as_deref())
        .and_then(|dir| std::fs::metadata(shipping_exe(Path::new(dir))).ok())
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len());
    choose_paks_dir(build, per_build.as_deref(), general.as_deref(), size)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use super::*;

    const B: &str = "2026-12-17";
    const PINNED: &str = "RO_CLIENT_PAKS_DIR_2026_12_17";

    fn chosen(dir: &str, variable: &str) -> Result<Choice, String> {
        Ok(Choice {
            paks_dir: PathBuf::from(dir),
            variable: variable.to_owned(),
        })
    }

    #[test]
    fn the_per_build_name_upper_cases_and_replaces_separators() {
        assert_eq!(per_build_variable(PAKS_DIR_VARIABLE, B), PINNED);
        assert_eq!(
            per_build_variable("RO_USMAP_PATH", "2026-12-23"),
            "RO_USMAP_PATH_2026_12_23"
        );
        assert_eq!(per_build_variable("X", "17.0.1-trial"), "X_17_0_1_TRIAL");
    }

    #[test]
    fn the_program_size_names_the_build() {
        assert_eq!(build_of_exe_size(96_514_976), Some("2026-12-04"));
        assert_eq!(build_of_exe_size(99_312_032), Some("2026-12-17"));
        assert_eq!(build_of_exe_size(96_463_264), Some("2026-12-23"));
        assert_eq!(build_of_exe_size(334_750_208), None);
        assert_eq!(build_of_exe_size(0), None);
    }

    #[test]
    fn the_program_lies_two_levels_above_the_paks() {
        let exe = shipping_exe(Path::new("G/RiseOnline/Content/Paks"));
        assert_eq!(
            exe,
            Path::new(
                "G/RiseOnline/Content/Paks/../../Binaries/Win64/RiseOnline-Win64-Shipping.exe"
            )
        );
    }

    #[test]
    fn the_per_build_directory_wins_whatever_the_general_one_holds() {
        assert_eq!(
            choose_paks_dir(B, Some("old"), Some("new"), Some(96_463_264)),
            chosen("old", PINNED)
        );
        assert_eq!(
            choose_paks_dir(B, Some(" old "), None, None),
            chosen("old", PINNED)
        );
    }

    #[test]
    fn the_general_directory_counts_only_when_its_program_is_of_the_build() {
        assert_eq!(
            choose_paks_dir(B, None, Some("inst"), Some(99_312_032)),
            chosen("inst", PAKS_DIR_VARIABLE)
        );
        // a blank per-build value counts as not set
        assert_eq!(
            choose_paks_dir(B, Some("  "), Some("inst"), Some(99_312_032)),
            chosen("inst", PAKS_DIR_VARIABLE)
        );
    }

    #[test]
    fn another_build_in_the_general_directory_is_an_error_naming_both_variables() {
        let e = choose_paks_dir(B, None, Some("inst"), Some(96_463_264)).unwrap_err();
        assert_eq!(
            e,
            "RO_CLIENT_PAKS_DIR_2026_12_17 is not set, and RO_CLIENT_PAKS_DIR holds client build 2026-12-23 \
             (../../Binaries/Win64/RiseOnline-Win64-Shipping.exe of 96463264 bytes), not 2026-12-17: set \
             RO_CLIENT_PAKS_DIR_2026_12_17 to a kept copy of the client of build 2026-12-17"
        );
        assert!(!e.contains("inst"), "no value in the message");
    }

    #[test]
    fn an_unknown_or_missing_program_is_an_error() {
        let unknown = choose_paks_dir(B, None, Some("inst"), Some(334_750_208)).unwrap_err();
        assert!(
            unknown.contains("an unknown client") && unknown.contains("334750208 bytes"),
            "{unknown}"
        );
        assert!(unknown.contains(PINNED), "{unknown}");
        let missing = choose_paks_dir(B, None, Some("inst"), None).unwrap_err();
        assert!(missing.contains("cannot be verified"), "{missing}");
        assert!(missing.contains(PINNED), "{missing}");
    }

    #[test]
    fn nothing_set_is_an_error() {
        let expected = "neither RO_CLIENT_PAKS_DIR_2026_12_17 nor RO_CLIENT_PAKS_DIR is set (environment or .env): \
                        set RO_CLIENT_PAKS_DIR_2026_12_17 to a kept copy of the client of build 2026-12-17";
        assert_eq!(choose_paks_dir(B, None, None, None).unwrap_err(), expected);
        assert_eq!(
            choose_paks_dir(B, Some(""), Some(" "), Some(99_312_032)).unwrap_err(),
            expected
        );
    }
}
