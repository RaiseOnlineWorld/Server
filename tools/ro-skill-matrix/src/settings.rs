//! The committed files of `data/skill-matrix/` that people write.
//!
//! - `kinds.toml`: the zones that are open, and per kind of effect the source its rule comes from, the
//!   phase that owns what is missing, and the question it leaves for the RE session or for online
//!   research. A kind of the matrix without an entry, and an entry without a kind, are errors.
//! - `observed-users.toml`: the monsters seen to use a skill no table names for them.
//! - `reviews/<package>.toml`: what people checked, fixed, verified and played, by skill id. One file per package, so
//!   that several people check at the same time without touching the same file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use crate::MatrixError;

/// Where the rule of an effect comes from (K224, K138), best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// The client's code.
    Re,
    /// A recording of the official server.
    Capture,
    /// A public page.
    Online,
    /// HDKO: its values stay guessed.
    Hdko,
    /// Our own guess.
    Guessed,
}

impl Origin {
    /// The name in the matrix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Re => "RE",
            Self::Capture => "capture",
            Self::Online => "online",
            Self::Hdko => "HDKO",
            Self::Guessed => "guessed",
        }
    }
}

/// One kind of effect.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindEntry {
    /// What it is, in words.
    pub what: String,
    /// The source of its rule as built, or of what is known when it is not.
    pub source: Origin,
    /// The phase that owns what is missing.
    pub phase: u8,
    /// What to do about it.
    #[serde(default)]
    pub proposal: Option<String>,
    /// The question for the RE session.
    #[serde(default)]
    pub ask_re: Option<String>,
    /// The question for online research.
    #[serde(default)]
    pub ask_online: Option<String>,
    /// When the user confirmed the kind in the game, where the record names no skill.
    #[serde(default)]
    pub played: Option<String>,
}

/// A use of a skill that was observed and that no table holds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedUser {
    /// The skill.
    pub skill: i32,
    /// The monsters.
    pub npcs: Vec<i32>,
    /// When it happens.
    pub how: String,
    /// Where the observation is written down.
    pub evidence: String,
}

/// `observed-users.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    /// The uses.
    #[serde(default)]
    pub user: Vec<ObservedUser>,
}

/// `kinds.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kinds {
    /// The zones players can enter today, in the order the findings name them.
    pub open_zones: Vec<i32>,
    /// Questions for the RE session that belong to no kind.
    #[serde(default)]
    pub ask_re: Vec<String>,
    /// Questions for online research that belong to no kind.
    #[serde(default)]
    pub ask_online: Vec<String>,
    /// The client version that counts today (K254). A check on another one is to be done again.
    pub client: String,
    /// The reasons a skill is never cast, by the text of the engine, where no kind explains them.
    pub refusals: BTreeMap<String, KindEntry>,
    /// The kinds, by the id of `ro_game::audit::PartKind`.
    pub kinds: BTreeMap<String, KindEntry>,
}

/// What a check of a skill against its text found (Task 38b), best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Finding {
    /// Text, data and engine agree.
    Correct,
    /// They agree on a branch that is not merged.
    CorrectOnBranch,
    /// Nobody can tell yet.
    CannotJudge,
    /// The text and the data differ, and the engine follows the data (K241 (2)).
    TextAgainstData,
    /// A part is missing.
    Missing,
    /// The engine does something wrong.
    Wrong,
}

impl Finding {
    /// Every finding, best first.
    pub const ALL: [Self; 6] = [
        Self::Correct,
        Self::CorrectOnBranch,
        Self::CannotJudge,
        Self::TextAgainstData,
        Self::Missing,
        Self::Wrong,
    ];

    /// The name in the matrix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Correct => "correct",
            Self::CorrectOnBranch => "correct on a branch",
            Self::CannotJudge => "cannot be judged",
            Self::TextAgainstData => "text against data",
            Self::Missing => "missing",
            Self::Wrong => "wrong",
        }
    }

    /// Whether something has to be built or corrected.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Missing | Self::Wrong)
    }
}

/// One check of some skills.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The skills.
    pub ids: Vec<i32>,
    /// What it found.
    pub finding: Finding,
    /// What exactly, for everything but a plain `correct`.
    #[serde(default)]
    pub what: String,
    /// The place in the code or data.
    #[serde(default, rename = "where")]
    pub place: String,
    /// The client version whose texts and data were read (K254).
    pub client: String,
    /// The date, `YYYY-MM-DD`.
    pub date: String,
    /// Who: a role, never a person's name.
    pub by: String,
}

/// The findings of a check that are repaired: the check has to be done again.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixed {
    /// The skills.
    pub ids: Vec<i32>,
    /// The date, `YYYY-MM-DD`.
    pub date: String,
    /// The change and its test.
    pub evidence: String,
}

/// What somebody verified: the skill compared with its text and the official source.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verified {
    /// The skills.
    pub ids: Vec<i32>,
    /// The date, `YYYY-MM-DD`.
    pub date: String,
    /// Who: a role, never a person's name.
    pub by: String,
    /// The evidence: a recording, the client's files or a test, all of `client`.
    pub evidence: String,
    /// The client version it was verified on (K254).
    pub client: String,
}

/// What the user confirmed in the game.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Played {
    /// The skills.
    pub ids: Vec<i32>,
    /// The date, `YYYY-MM-DD`.
    pub date: String,
    /// The record it stands in.
    pub record: String,
}

/// `reviews/<package>.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reviews {
    /// The checks.
    #[serde(default)]
    pub check: Vec<Check>,
    /// The repaired findings.
    #[serde(default)]
    pub fixed: Vec<Fixed>,
    /// What was verified.
    #[serde(default)]
    pub verified: Vec<Verified>,
    /// What was played.
    #[serde(default)]
    pub played: Vec<Played>,
}

/// Every committed file, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// `kinds.toml`.
    pub kinds: Kinds,
    /// `observed-users.toml`.
    pub observed: Vec<ObservedUser>,
    /// The review files by package.
    pub reviews: BTreeMap<String, Reviews>,
}

/// The folder of the files, below the repository root.
pub const FOLDER: &str = "data/skill-matrix";

fn file_error(path: &Path, message: impl ToString) -> MatrixError {
    MatrixError::File {
        path: path.display().to_string(),
        message: message.to_string(),
    }
}

/// Reads one TOML file.
fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, MatrixError> {
    let text = std::fs::read_to_string(path).map_err(|e| file_error(path, e))?;
    toml::from_str(&text).map_err(|e| file_error(path, e))
}

impl Settings {
    /// Reads the files below `root`.
    ///
    /// # Errors
    /// [`MatrixError::File`] for a file that cannot be read or holds an unknown key.
    pub fn load(root: &Path) -> Result<Self, MatrixError> {
        let folder = root.join(FOLDER);
        let kinds = read(&folder.join("kinds.toml"))?;
        let observed: Observed = read(&folder.join("observed-users.toml"))?;
        let mut reviews = BTreeMap::new();
        let dir = folder.join("reviews");
        for entry in std::fs::read_dir(&dir).map_err(|e| file_error(&dir, e))? {
            let path = entry.map_err(|e| file_error(&dir, e))?.path();
            if path.extension().is_some_and(|e| e == "toml")
                && let Some(package) = path.file_stem().and_then(|s| s.to_str())
            {
                reviews.insert(package.to_owned(), read(&path)?);
            }
        }
        Ok(Self {
            kinds,
            observed: observed.user,
            reviews,
        })
    }

    /// The problems of the review files against the skills `package_of` knows: an unknown id, an id in
    /// the file of another package, a date that is none, evidence or a person that is missing.
    pub fn problems(&self, package_of: &BTreeMap<i32, &'static str>) -> Vec<String> {
        let packages: BTreeSet<&str> = package_of.values().copied().collect();
        let mut out: Vec<String> = self
            .observed
            .iter()
            .filter(|o| !package_of.contains_key(&o.skill))
            .map(|o| format!("observed-users.toml: unknown skill {}", o.skill))
            .collect();
        for (package, reviews) in &self.reviews {
            if !packages.contains(package.as_str()) {
                out.push(format!("reviews/{package}.toml: no such package"));
            }
            let verified = reviews
                .verified
                .iter()
                .map(|v| (&v.ids, &v.date, &v.evidence, &v.by));
            let played = reviews
                .played
                .iter()
                .map(|p| (&p.ids, &p.date, &p.record, &p.record));
            let checked = reviews
                .check
                .iter()
                .map(|c| (&c.ids, &c.date, &c.client, &c.by));
            let fixed = reviews
                .fixed
                .iter()
                .map(|f| (&f.ids, &f.date, &f.evidence, &f.evidence));
            for check in &reviews.check {
                if check.finding != Finding::Correct && check.what.trim().is_empty() {
                    out.push(format!(
                        "reviews/{package}.toml: a check of {:?} does not say what it found",
                        check.ids
                    ));
                }
            }
            for (ids, date, evidence, by) in verified.chain(played).chain(checked).chain(fixed) {
                if !is_date(date) {
                    out.push(format!("reviews/{package}.toml: `{date}` is no date"));
                }
                if evidence.trim().is_empty() || by.trim().is_empty() || ids.is_empty() {
                    out.push(format!(
                        "reviews/{package}.toml: the entry of {date} lacks ids, a source or who"
                    ));
                }
                for id in ids {
                    match package_of.get(id) {
                        None => out.push(format!("reviews/{package}.toml: unknown skill {id}")),
                        Some(own) if own != package => out.push(format!(
                            "reviews/{package}.toml: skill {id} belongs to reviews/{own}.toml"
                        )),
                        Some(_) => {}
                    }
                }
            }
        }
        out
    }
}

/// Whether `text` is `YYYY-MM-DD`.
fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.char_indices().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(reviews: &str) -> Settings {
        Settings {
            kinds: Kinds {
                open_zones: vec![2000],
                ask_re: Vec::new(),
                ask_online: Vec::new(),
                client: "17.0.0".to_owned(),
                refusals: BTreeMap::new(),
                kinds: BTreeMap::new(),
            },
            observed: Vec::new(),
            reviews: BTreeMap::from([("rogue".to_owned(), toml::from_str(reviews).unwrap())]),
        }
    }

    #[test]
    fn a_review_names_known_skills_of_its_own_package() {
        let packages = BTreeMap::from([(1, "rogue"), (2, "warrior")]);
        let good = settings(
            "[[verified]]\nids = [1]\ndate = \"2026-12-22\"\nby = \"controller\"\nevidence = \"capture\"\nclient = \"17.0.0\"\n",
        );
        assert_eq!(good.problems(&packages), Vec::<String>::new());
        let bad = settings("[[played]]\nids = [2, 3]\ndate = \"today\"\nrecord = \"\"\n");
        let problems = bad.problems(&packages);
        assert_eq!(problems.len(), 4, "{problems:#?}");
        assert!(problems.iter().any(|p| p.contains("unknown skill 3")));
        assert!(problems.iter().any(|p| p.contains("reviews/warrior.toml")));
    }

    #[test]
    fn a_check_says_what_it_found_and_on_which_client() {
        let packages = BTreeMap::from([(1, "rogue")]);
        let silent = settings(
            "[[check]]\nids = [1]\nfinding = \"wrong\"\nclient = \"17.0.0\"\ndate = \"2026-12-22\"\nby = \"38b\"\n",
        );
        assert_eq!(silent.problems(&packages).len(), 1);
        let without_client =
            "[[check]]\nids = [1]\nfinding = \"correct\"\ndate = \"2026-12-22\"\nby = \"38b\"\n";
        assert!(toml::from_str::<Reviews>(without_client).is_err());
    }

    #[test]
    fn a_state_is_no_key_of_a_review() {
        assert!(toml::from_str::<Reviews>("[[tested]]\nids = [1]\n").is_err());
    }
}
