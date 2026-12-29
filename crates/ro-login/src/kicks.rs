//! What the GMs' list of kicks needs of the database (G-P8-53, `docs/phase-8/violation-policy.md`): the kicks the
//! rules gave in the review window, and the clearing of an account's kicks that were our fault. The pages are in the
//! content editor ([`crate::panel::editor`]), under its locks: a full GM checked at every request, a form's origin
//! and token. The server gives them [`ro_db::PgAccountEvents`]; the tests a fake.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use jiff::Timestamp;
use ro_db::{DbError, KickEntry, KickToClear, PgAccountEvents};

/// A boxed future of the store.
pub type KickFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, DbError>> + Send + 'a>>;

/// The kicks as the GMs' pages see them.
pub trait KickStore: Send + Sync + 'static {
    /// The kicks of the rules since `since`, the newest first, each marked when a GM cleared it.
    fn list(&self, since: Timestamp) -> KickFuture<'_, Vec<KickEntry>>;

    /// A GM clears an account's kicks up to `clear.at`.
    fn clear(&self, clear: KickToClear) -> KickFuture<'_, ()>;
}

impl KickStore for PgAccountEvents {
    fn list(&self, since: Timestamp) -> KickFuture<'_, Vec<KickEntry>> {
        Box::pin(async move { self.kick_list(since).await })
    }

    fn clear(&self, clear: KickToClear) -> KickFuture<'_, ()> {
        Box::pin(async move { self.clear_kicks(&clear).await })
    }
}

/// How the rules review kicks (`violation_policy::Rules`, given by the server: this crate does not know the game).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickReview {
    /// How far back the kicks count.
    pub window: Duration,
    /// From how many kicks in the window an account is on the GMs' list.
    pub kicks: usize,
}
