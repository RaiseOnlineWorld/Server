//! The dropped list of an extractor: input paths that are deliberately not imported, with a reason.

use std::collections::BTreeMap;

/// An input path that is deliberately not imported, printed by `ro-import report`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DroppedPath {
    pub extractor: &'static str,
    /// `Groups[*].Debug`; `$` is a whole document.
    pub path: String,
    pub reason: &'static str,
    /// How many values were dropped.
    pub count: u64,
}

/// One step of a path. List positions are not distinguished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Segment {
    Key(String),
    AnyKey,
    Index,
}

/// A path as text.
pub(super) fn show_path(path: &[Segment]) -> String {
    let mut text = String::new();
    for segment in path {
        let key = match segment {
            Segment::Index => {
                text.push_str("[*]");
                continue;
            }
            Segment::AnyKey => "*",
            Segment::Key(key) => key,
        };
        if !text.is_empty() {
            text.push('.');
        }
        text.push_str(key);
    }
    if text.is_empty() {
        "$".to_owned()
    } else {
        text
    }
}

/// Patterns and counts of one extractor run.
#[derive(Debug, Default)]
pub(super) struct DropList {
    patterns: Vec<(Vec<Segment>, &'static str)>,
    counts: BTreeMap<(String, &'static str), u64>,
}

impl DropList {
    /// Adds a pattern: keys separated by `.`, `*` for any key, `[*]` after a key for the members of a
    /// list. Everything below a matching value is dropped with it.
    pub fn add(&mut self, pattern: &str, reason: &'static str) {
        let mut segments = Vec::new();
        for part in pattern.split('.') {
            let key = part.trim_end_matches("[*]");
            match key {
                "" => {}
                "*" => segments.push(Segment::AnyKey),
                _ => segments.push(Segment::Key(key.to_owned())),
            }
            let lists = (part.len() - key.len()) / "[*]".len();
            segments.extend(std::iter::repeat_n(Segment::Index, lists));
        }
        self.patterns.push((segments, reason));
    }

    /// `true`, and counted, if a pattern matches exactly this path.
    pub fn count_pattern(&mut self, path: &[Segment]) -> bool {
        let matches = |pattern: &[Segment]| {
            pattern.len() == path.len()
                && pattern
                    .iter()
                    .zip(path)
                    .all(|(p, s)| p == s || (*p == Segment::AnyKey && matches!(s, Segment::Key(_))))
        };
        let Some((pattern, reason)) = self.patterns.iter().find(|(p, _)| matches(p)) else {
            return false;
        };
        *self.counts.entry((show_path(pattern), reason)).or_default() += 1;
        true
    }

    /// Counts a value the extractor dropped by itself.
    pub fn count_node(&mut self, path: &[Segment], reason: &'static str) {
        *self.counts.entry((show_path(path), reason)).or_default() += 1;
    }

    /// The list for the report, sorted by path.
    pub fn finish(self, extractor: &'static str) -> Vec<DroppedPath> {
        self.counts
            .into_iter()
            .map(|((path, reason), count)| DroppedPath {
                extractor,
                path,
                reason,
                count,
            })
            .collect()
    }
}
