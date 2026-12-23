//! Read-only sharing of the content with reload (R-ARCH-3, spec section 10).

use std::fmt;
use std::sync::Arc;

use arc_swap::ArcSwap;

use crate::Content;

/// The current content. A tick takes one [`ContentHandle::snapshot`] at its start and uses only that;
/// a reload stores new content with [`ContentHandle::replace`]. Snapshots taken before a replace keep
/// the content they were taken from for as long as they are held.
pub struct ContentHandle(ArcSwap<Content>);

impl ContentHandle {
    /// Shares `content` as the current content.
    pub fn new(content: Content) -> Self {
        Self(ArcSwap::from_pointee(content))
    }

    /// The current content. Lock-free; take it once per tick, not per lookup.
    pub fn snapshot(&self) -> Arc<Content> {
        self.0.load_full()
    }

    /// Makes `new` the current content. Holders of earlier snapshots are not affected.
    pub fn replace(&self, new: Content) {
        self.0.store(Arc::new(new));
    }
}

impl fmt::Debug for ContentHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContentHandle")
            .field("build", &self.0.load().build)
            .finish_non_exhaustive()
    }
}
