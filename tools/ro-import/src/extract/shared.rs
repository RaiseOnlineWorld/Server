//! One pass over an input file for several source blocks of a run (task level-read-once, K86).
//!
//! An import or a report reads its tables one after the other, each through its source blocks. Several
//! blocks of a run can name the same extractor and the same input files with other parameters (the
//! parts of `level_actor` all read `data/levels/level-actors.jsonl`). An extractor that can serve such
//! blocks in one pass learns them from [`super::ExtractContext::siblings`] when the first of them is
//! read, reads them together, and hands over what it read for each of the others; that is kept here
//! until the other block's turn and then given to it unchanged: the same rows in the same order, the
//! same dropped list, the same error. A block whose turn comes without a kept result is read as if it
//! were alone.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use super::DroppedPath;
use crate::error::ImportError;
use crate::mapping::{Mapping, Param};
use crate::source::SourceRow;

/// The source blocks of one run that an extractor could read in a shared pass, and what such a pass
/// read for the blocks whose turn has not come yet. One per import or report run.
#[derive(Debug, Default)]
pub struct SharedPasses {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Blocks whose turn has not come yet, in the order of the run (a block may occur twice).
    waiting: Vec<BlockKey>,
    /// What a shared pass read for waiting blocks.
    kept: Vec<(BlockKey, Kept)>,
}

/// A source block as an extractor sees it: two blocks with the same key read the same rows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BlockKey {
    pub extractor: String,
    /// The file patterns of the block.
    pub files: Vec<String>,
    pub params: BTreeMap<String, Param>,
}

impl BlockKey {
    /// `true` if `other` reads the same files with the same extractor and other parameters.
    fn is_sibling_of(&self, other: &Self) -> bool {
        self.extractor == other.extractor
            && self.files == other.files
            && self.params != other.params
    }
}

/// What a shared pass read for one block: the rows it emitted (all of them, also those before an
/// error) and its dropped list or its error.
#[derive(Debug)]
pub(crate) struct Kept {
    pub rows: Vec<SourceRow>,
    pub outcome: Result<Vec<DroppedPath>, ImportError>,
}

/// How a block is read when its turn comes.
#[derive(Debug)]
pub(crate) enum Turn {
    /// A shared pass already read it.
    Kept(Kept),
    /// It is read now; the extractor may read these other blocks (their parameters) in the same pass.
    Read {
        siblings: Vec<BTreeMap<String, Param>>,
    },
}

impl SharedPasses {
    /// The source blocks with an extractor of the tables of a run.
    pub fn new<'m>(mappings: impl IntoIterator<Item = &'m Mapping>) -> Self {
        let waiting = mappings
            .into_iter()
            .flat_map(|mapping| &mapping.sources)
            .filter_map(|source| {
                source.extractor.as_ref().map(|extractor| BlockKey {
                    extractor: extractor.clone(),
                    files: source.files.clone(),
                    params: source.params.clone(),
                })
            })
            .collect();
        Self {
            state: Mutex::new(State {
                waiting,
                kept: Vec::new(),
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        // The state stays consistent after a panic elsewhere: every change is one push or remove.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The turn of `key`: its kept result, or the waiting blocks the extractor may read with it.
    pub(crate) fn begin(&self, key: &BlockKey) -> Turn {
        let mut state = self.state();
        if let Some(at) = state.waiting.iter().position(|k| k == key) {
            state.waiting.remove(at);
        }
        if let Some(at) = state.kept.iter().position(|(k, _)| k == key) {
            let (_, kept) = state.kept.remove(at);
            return Turn::Kept(kept);
        }
        let mut siblings: Vec<BTreeMap<String, Param>> = Vec::new();
        for waiting in &state.waiting {
            if key.is_sibling_of(waiting)
                && !siblings.contains(&waiting.params)
                && !state.kept.iter().any(|(k, _)| k == waiting)
            {
                siblings.push(waiting.params.clone());
            }
        }
        Turn::Read { siblings }
    }

    /// How many blocks have a kept result waiting for their turn (for tests and diagnostics).
    pub fn kept(&self) -> usize {
        self.state().kept.len()
    }

    /// Keeps what a shared pass read for `key` until its turn. Ignored for a block that is no longer
    /// waiting or already has a kept result.
    pub(crate) fn keep(&self, key: BlockKey, kept: Kept) {
        let mut state = self.state();
        if state.waiting.contains(&key) && !state.kept.iter().any(|(k, _)| *k == key) {
            state.kept.push((key, kept));
        }
    }
}
