//! What the GMs' 2FA page needs (K414 (3)): a full GM switches a player's two-factor authentication of the item
//! lock off, for example after a lost phone, with a recorded reason. The page is in the content editor
//! ([`crate::panel::editor`]), under its locks: a full GM checked at every request, a form's origin and token. The
//! server gives the desk over `ro_db::PgAccountPanel::gm_disable_two_factor` (the GM's rank asked again in the
//! write's own transaction, kind 25 with the GM and the reason in the player's history) and ends the player's
//! sessions of the game; the tests give a fake.

use std::future::Future;
use std::pin::Pin;

use ro_db::GmTwoFactorOff;
use ro_util::AccountId;

/// A boxed future of the desk: the player's account.
pub type GmTwoFactorFuture<'a> =
    Pin<Box<dyn Future<Output = Result<AccountId, GmTwoFactorFailure>> + Send + 'a>>;

/// Why a GM's switch-off was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GmTwoFactorFailure {
    /// The acting account is no full GM at this moment.
    #[error("the acting account is no full GM")]
    NotFullGm,
    /// No account has the name.
    #[error("no account has this name")]
    NoSuchAccount,
    /// The account has no 2FA on.
    #[error("the account has no 2FA on")]
    NotEnabled,
    /// The change may stand or not.
    #[error("the outcome is not known")]
    OutcomeUnknown,
    /// The database or the game cannot answer.
    #[error("not available")]
    Unavailable,
}

/// The GMs' switch-off of a player's 2FA.
pub trait GmTwoFactorDesk: Send + Sync + 'static {
    /// Switches the 2FA of the account `off.login_name` off if `off.gm` is a full GM at that moment, records the
    /// reason in the player's history and ends the player's sessions of the game; the player's account.
    fn switch_off(&self, off: GmTwoFactorOff) -> GmTwoFactorFuture<'_>;
}
