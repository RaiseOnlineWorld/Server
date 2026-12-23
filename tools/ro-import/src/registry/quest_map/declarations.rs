//! The operator's declarations for one build: `data/quest-map/<build>.toml`, committed to git
//! (`quest_map.md` section 4, "Input"). A missing file means no declarations.

use std::path::Path;

use serde::Deserialize;

use crate::error::ImportError;

/// The declarations of one build.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declarations {
    /// The quest of `from` now lives at `to` and keeps its id.
    #[serde(default, rename = "move")]
    pub moves: Vec<Move>,
    /// A missing path is removed although rows still refer to it.
    #[serde(default, rename = "remove")]
    pub removes: Vec<Remove>,
    /// A former path that comes back gets a new id.
    #[serde(default, rename = "new")]
    pub news: Vec<New>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Move {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Remove {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct New {
    pub path: String,
}

/// The declaration file of `build` below `repository_root`.
pub(crate) fn file_of(repository_root: &Path, build: &str) -> std::path::PathBuf {
    repository_root
        .join("data/quest-map")
        .join(format!("{build}.toml"))
}

/// Reads the declarations of `build`; none if the file does not exist.
pub(crate) fn read(repository_root: &Path, build: &str) -> Result<Declarations, ImportError> {
    let path = file_of(repository_root, build);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Declarations::default()),
        Err(error) => return Err(ImportError::Io { path, error }),
    };
    parse(&text).map_err(|problem| ImportError::Registry {
        table: super::TABLE.to_owned(),
        problem: format!("{}: {problem}", path.display()),
    })
}

/// Parses a declaration file.
pub(crate) fn parse(text: &str) -> Result<Declarations, String> {
    let declarations: Declarations = toml::from_str(text).map_err(|e| e.to_string())?;
    if let Some(remove) = declarations
        .removes
        .iter()
        .find(|r| r.reason.trim().is_empty())
    {
        return Err(format!("[[remove]] of `{}` has no reason", remove.path));
    }
    Ok(declarations)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use super::parse;

    #[test]
    fn the_three_kinds_of_declaration_are_read() {
        let declarations = parse(
            r#"
            [[move]]
            from = "/Game/A.A"
            to = "/Game/B.B"

            [[remove]]
            path = "/Game/C.C"
            reason = "removed by the patch of 2027-01-01"

            [[new]]
            path = "/Game/D.D"
            "#,
        )
        .unwrap();
        assert_eq!(declarations.moves[0].to, "/Game/B.B");
        assert_eq!(declarations.removes[0].path, "/Game/C.C");
        assert_eq!(declarations.news[0].path, "/Game/D.D");
        assert_eq!(parse("").unwrap(), super::Declarations::default());
    }

    #[test]
    fn unknown_keys_and_a_removal_without_reason_are_refused() {
        assert!(parse("[[move]]\nfrom = \"a\"\nto = \"b\"\nwhy = \"c\"\n").is_err());
        assert!(parse("[[rename]]\npath = \"a\"\n").is_err());
        let error = parse("[[remove]]\npath = \"a\"\nreason = \" \"\n").unwrap_err();
        assert!(error.contains("no reason"), "{error}");
    }
}
