//! What an extractor works with: its input files, its parameters and the rows it emits.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use super::document::Node;
use super::dropped::{DropList, DroppedPath, Segment};
use super::shared::Kept;
use crate::error::ImportError;
use crate::json::Field;
use crate::mapping::Param;
use crate::snapshot::{FileEntry, ManifestLines, Snapshot, read_whole};
use crate::source::SourceRow;
use crate::value::Scalar;

/// Where a row or value comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Path in the snapshot.
    pub file: Arc<str>,
    /// 1-based line of the row or of the document that contains it.
    pub line: usize,
    /// JSON path within the document, for rows of an extractor.
    pub path: Option<String>,
}

/// Receives the rows of a source block.
pub(crate) type RowSink<'a> = &'a mut dyn FnMut(SourceRow) -> Result<(), ImportError>;

/// The input and output of one extractor run.
///
/// Every input file must be read, and every value in it must be read through a [`Node`] or be dropped
/// with a reason; anything else fails the import.
pub struct ExtractContext<'a> {
    extractor: &'static str,
    snapshot: &'a Snapshot,
    files: &'a [FileEntry],
    params: &'a BTreeMap<String, Param>,
    sink: Sink<'a>,
    dropped: DropList,
    read: BTreeSet<String>,
    /// Single documents, checked for unused values at the end.
    documents: Vec<Rc<Node>>,
    /// The parameters of the waiting blocks of the run that the extractor may read in the same pass.
    siblings: Vec<BTreeMap<String, Param>>,
    /// What a shared pass read for those blocks ([`Self::keep_sibling`]).
    kept: Vec<(BTreeMap<String, Param>, Kept)>,
}

/// Where the emitted rows go.
enum Sink<'a> {
    /// To the reader of the table.
    Forward(RowSink<'a>),
    /// Kept for the turn of a sibling block ([`ExtractContext::sibling`]).
    Keep(Vec<SourceRow>),
}

impl<'a> ExtractContext<'a> {
    pub(super) fn new(
        extractor: &'static str,
        snapshot: &'a Snapshot,
        files: &'a [FileEntry],
        params: &'a BTreeMap<String, Param>,
        siblings: Vec<BTreeMap<String, Param>>,
        sink: RowSink<'a>,
    ) -> Self {
        Self {
            extractor,
            snapshot,
            files,
            params,
            sink: Sink::Forward(sink),
            dropped: DropList::default(),
            read: BTreeSet::new(),
            documents: Vec::new(),
            siblings,
            kept: Vec::new(),
        }
    }

    /// The parameters of the other source blocks of this run that name this extractor and the same
    /// input files and whose turn has not come yet. An extractor may read them in the same pass
    /// ([`Self::sibling`], [`Self::for_each_line_shared`], [`Self::keep_sibling`]); it need not.
    pub fn siblings(&self) -> &[BTreeMap<String, Param>] {
        &self.siblings
    }

    /// A context for the sibling block with `params` (one of [`Self::siblings`]): the same extractor and
    /// input files; its rows are kept for the block's turn.
    pub fn sibling<'b>(&self, params: &'b BTreeMap<String, Param>) -> ExtractContext<'b>
    where
        'a: 'b,
    {
        ExtractContext {
            extractor: self.extractor,
            snapshot: self.snapshot,
            files: self.files,
            params,
            sink: Sink::Keep(Vec::new()),
            dropped: DropList::default(),
            read: BTreeSet::new(),
            documents: Vec::new(),
            siblings: Vec::new(),
            kept: Vec::new(),
        }
    }

    /// Hands over what a shared pass read for a sibling block: its rows and, if `outcome` is `Ok`, the
    /// checks of its end ([`Self::finish`]) and its dropped list. The block gets them at its turn.
    /// `sibling` must come from [`Self::sibling`]; a context that forwarded its rows has none to hand
    /// over, so the block gets an internal error instead of an empty table.
    pub fn keep_sibling(
        &mut self,
        mut sibling: ExtractContext<'_>,
        outcome: Result<(), ImportError>,
    ) {
        let params = sibling.params.clone();
        let rows = match &mut sibling.sink {
            Sink::Keep(rows) => Some(std::mem::take(rows)),
            Sink::Forward(_) => None,
        };
        let kept = match rows {
            Some(rows) => Kept {
                rows,
                outcome: outcome.and_then(|()| sibling.finish()),
            },
            None => Kept {
                rows: Vec::new(),
                outcome: Err(ImportError::Internal(format!(
                    "{}: a context that forwarded its rows was handed over as a sibling; only a context from `ExtractContext::sibling` keeps them",
                    self.extractor
                ))),
            },
        };
        self.kept.push((params, kept));
    }

    /// The results kept for sibling blocks.
    pub(super) fn take_kept(&mut self) -> Vec<(BTreeMap<String, Param>, Kept)> {
        std::mem::take(&mut self.kept)
    }

    /// The value of a parameter. Names and required parameters were checked with the mapping.
    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params.get(name)
    }

    /// The value of a text parameter.
    pub fn text_param(&self, name: &str) -> Result<String, ImportError> {
        match self.params.get(name) {
            Some(Param::Text(text)) => Ok(text.clone()),
            _ => Err(self.fail(format!("parameter `{name}` must be a string"))),
        }
    }

    /// The input files in the byte order of their paths.
    pub fn files(&self) -> Vec<String> {
        self.files.iter().map(|f| f.path.clone()).collect()
    }

    /// Puts an input path on the dropped list: keys separated by `.`, `*` for any key, `[*]` for the
    /// members of a list (`Groups[*].Debug`). Everything below it is dropped too.
    pub fn drop_path(&mut self, pattern: &str, reason: &'static str) {
        self.dropped.add(pattern, reason);
    }

    /// Reads a file that is one JSON document.
    pub fn document(&mut self, file: &str) -> Result<Rc<Node>, ImportError> {
        let (name, entry) = self.open(file)?;
        let text = read_whole(self.snapshot, &entry)?;
        let node = Rc::new(Node::root(&name, 1, &text)?);
        self.documents.push(Rc::clone(&node));
        Ok(node)
    }

    /// Reads a file that is UTF-8 text but not JSON (an ini file). A leading byte order mark is removed.
    /// The framework cannot see which parts of it were used: the extractor emits or drops
    /// ([`Self::drop_text`]) every part itself.
    pub fn text(&mut self, file: &str) -> Result<(Arc<str>, String), ImportError> {
        let (name, entry) = self.open(file)?;
        let bytes = read_whole(self.snapshot, &entry)?;
        let text = String::from_utf8(bytes).map_err(|e| ImportError::Row {
            file: file.to_owned(),
            line: 1,
            location: None,
            path: ".".to_owned(),
            msg: format!("invalid UTF-8 at byte {}", e.utf8_error().valid_up_to()),
        })?;
        let text = text
            .strip_prefix('\u{feff}')
            .map(str::to_owned)
            .unwrap_or(text);
        Ok((name, text))
    }

    /// Counts one part of a text input ([`Self::text`]) that is deliberately not imported; it is
    /// printed with the dropped list under `part`.
    pub fn drop_text(&mut self, part: &str, reason: &'static str) {
        self.dropped
            .count_node(&[Segment::Key(part.to_owned())], reason);
    }

    /// Reads a JSONL file line by line. After each call the line is checked for unused values.
    pub fn for_each_line(
        &mut self,
        file: &str,
        each: &mut dyn FnMut(&mut Self, &Node) -> Result<(), ImportError>,
    ) -> Result<(), ImportError> {
        let (name, entry) = self.open(file)?;
        let mut lines = ManifestLines::open(self.snapshot, &entry)?;
        let mut text = Vec::new();
        for line in 1.. {
            if !lines.next_line(&mut text)? {
                break;
            }
            let node = Node::root(&name, line, &text)?;
            each(self, &node)?;
            self.check_used(&node, file)?;
        }
        Ok(())
    }

    /// Reads a JSONL file line by line like [`Self::for_each_line`] for this block and for `siblings`
    /// (contexts from [`Self::sibling`]) in one pass: every line is parsed once, then given to `each`
    /// with the number of the block (0 this block, `n` the sibling `n - 1`) and its context, and
    /// checked for unused values against that block alone. Before a sibling's turn every mark of
    /// what was read or dropped is cleared ([`Node::reset_marks`]), so a value one block reads or
    /// drops never counts for another block; what was parsed stays parsed.
    ///
    /// An error of this block ends the pass. An error of a sibling ends only that sibling's reading;
    /// the result has one outcome per sibling.
    pub fn for_each_line_shared(
        &mut self,
        siblings: &mut [ExtractContext<'_>],
        file: &str,
        each: &mut dyn FnMut(usize, &mut ExtractContext<'_>, &Node) -> Result<(), ImportError>,
    ) -> Result<Vec<Result<(), ImportError>>, ImportError> {
        let (name, entry) = self.open(file)?;
        for sibling in siblings.iter_mut() {
            sibling.read.insert(file.to_owned());
        }
        let mut failures: Vec<Option<ImportError>> = siblings.iter().map(|_| None).collect();
        let mut lines = ManifestLines::open(self.snapshot, &entry)?;
        let mut text = Vec::new();
        for line in 1.. {
            if !lines.next_line(&mut text)? {
                break;
            }
            let node = Node::root(&name, line, &text)?;
            each(0, self, &node)?;
            self.check_used(&node, file)?;
            for (number, (sibling, failure)) in
                (1..).zip(siblings.iter_mut().zip(failures.iter_mut()))
            {
                if failure.is_some() {
                    continue;
                }
                node.reset_marks();
                if let Err(error) =
                    each(number, sibling, &node).and_then(|()| sibling.check_used(&node, file))
                {
                    *failure = Some(error);
                }
            }
        }
        Ok(failures
            .into_iter()
            .map(|failure| failure.map_or(Ok(()), Err))
            .collect())
    }

    /// Reads a JSONL file line by line like [`Self::for_each_line`], but parses only the lines that
    /// `wanted` accepts on their raw bytes; every other line is dropped whole (dropped-list path `$`)
    /// with `reason`, unread. For files with large records of which a block needs a few: `wanted` must
    /// accept every line the block could need (a false acceptance only costs a parse).
    pub fn for_each_wanted_line(
        &mut self,
        file: &str,
        wanted: &dyn Fn(&[u8]) -> bool,
        reason: &'static str,
        each: &mut dyn FnMut(&mut Self, &Node) -> Result<(), ImportError>,
    ) -> Result<(), ImportError> {
        let (name, entry) = self.open(file)?;
        let mut lines = ManifestLines::open(self.snapshot, &entry)?;
        let mut text = Vec::new();
        for line in 1.. {
            if !lines.next_line(&mut text)? {
                break;
            }
            if !wanted(&text) {
                self.dropped.count_node(&[], reason);
                continue;
            }
            let node = Node::root(&name, line, &text)?;
            each(self, &node)?;
            self.check_used(&node, file)?;
        }
        Ok(())
    }

    /// Emits one row. Only the fields are source keys; `place` is used in messages.
    pub fn emit(&mut self, place: Place, fields: Vec<(&str, Scalar)>) -> Result<(), ImportError> {
        let mut seen = BTreeSet::new();
        if let Some((name, _)) = fields.iter().find(|(name, _)| !seen.insert(*name)) {
            return Err(self.fail(format!("a row has the field `{name}` twice")));
        }
        let row = SourceRow {
            place,
            fields: fields
                .into_iter()
                .map(|(name, value)| (name.to_owned(), Field::Scalar(value)))
                .collect(),
        };
        match &mut self.sink {
            Sink::Forward(sink) => (*sink)(row),
            Sink::Keep(rows) => {
                rows.push(row);
                Ok(())
            }
        }
    }

    /// An error of the extractor as a whole. For a bad value use [`Node::error`].
    pub fn fail(&self, problem: impl Into<String>) -> ImportError {
        ImportError::Extractor {
            extractor: self.extractor.to_owned(),
            problem: problem.into(),
        }
    }

    fn open(&mut self, file: &str) -> Result<(Arc<str>, FileEntry), ImportError> {
        let Some(entry) = self.files.iter().find(|f| f.path == file) else {
            return Err(self.fail(format!("needs the input file `{file}`")));
        };
        self.read.insert(file.to_owned());
        Ok((file.into(), entry.clone()))
    }

    fn check_used(&mut self, node: &Node, file: &str) -> Result<(), ImportError> {
        let mut paths = Vec::new();
        node.unused(&mut Vec::new(), &mut self.dropped, &mut paths)?;
        if paths.is_empty() {
            return Ok(());
        }
        Err(ImportError::UnknownInputPath {
            extractor: self.extractor.to_owned(),
            file: file.to_owned(),
            paths,
        })
    }

    /// The checks after the last row. Returns the dropped list.
    pub(super) fn finish(mut self) -> Result<Vec<DroppedPath>, ImportError> {
        for document in std::mem::take(&mut self.documents) {
            let file = document.place().file;
            self.check_used(&document, &file)?;
        }
        if let Some(file) = self.files.iter().find(|f| !self.read.contains(&f.path)) {
            return Err(self.fail(format!("did not read the input file `{}`", file.path)));
        }
        Ok(self.dropped.finish(self.extractor))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test setup")]
mod tests {
    use std::collections::BTreeMap;

    use ro_util::ClientBuild;

    use super::ExtractContext;
    use crate::error::ImportError;
    use crate::snapshot::Snapshot;

    /// A snapshot of a test build in `dir` with one small file.
    fn small_snapshot(dir: &std::path::Path) -> Snapshot {
        use sha2::{Digest, Sha256};
        let file = "data/levels/level-actors.jsonl";
        let content = b"{}
";
        std::fs::create_dir_all(dir.join("data/levels")).unwrap();
        std::fs::write(dir.join(file), content).unwrap();
        let sha = hex::encode(Sha256::digest(content));
        std::fs::write(
            dir.join("manifest.toml"),
            format!(
                "client_build = \"2026-12-04\"
created_at = \"2026-12-07T00:00:00Z\"
source_root = {{ test = \"unit\" }}
generated_by = \"test\"

[[file]]
path = \"{file}\"
origin = \"test\"
sha256 = \"{sha}\"
rows = 1
"
            ),
        )
        .unwrap();
        Snapshot::open(dir, &ClientBuild::new("2026-12-04").unwrap()).unwrap()
    }

    #[test]
    fn a_context_that_forwarded_its_rows_is_kept_as_an_internal_error_not_as_an_empty_table() {
        let dir = tempfile::tempdir().unwrap();
        let snapshot = small_snapshot(dir.path());
        let params = BTreeMap::new();
        let mut own_sink = |_| Ok(());
        let mut other_sink = |_| Ok(());
        let mut own = ExtractContext::new(
            "level_actor",
            &snapshot,
            &[],
            &params,
            Vec::new(),
            &mut own_sink,
        );
        let forwarding = ExtractContext::new(
            "level_actor",
            &snapshot,
            &[],
            &params,
            Vec::new(),
            &mut other_sink,
        );
        own.keep_sibling(forwarding, Ok(()));
        let kept = own.take_kept();
        assert_eq!(kept.len(), 1);
        let Some((_, kept)) = kept.first() else {
            return;
        };
        assert!(kept.rows.is_empty());
        assert!(
            matches!(&kept.outcome, Err(ImportError::Internal(msg)) if msg.contains("forwarded its rows")),
            "{:?}",
            kept.outcome
        );
        // a context from `sibling` keeps its rows and runs its end checks
        let sibling = own.sibling(&params);
        own.keep_sibling(sibling, Ok(()));
        let kept = own.take_kept();
        assert!(
            matches!(kept.first(), Some((_, k)) if k.outcome.is_ok()),
            "{kept:?}"
        );
    }
}
