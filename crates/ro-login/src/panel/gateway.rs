//! What the panel needs from the database, World and the game. `ro-login` does not import `ro-game`
//! (R-ARCH-5): the server wiring implements [`PanelGateway`]; the tests use a fake.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use ro_db::account_email::EmailAdding;
use ro_db::character_export::{ExportCode, ExportRefusal, OpenExport, OwnCharacter};
use ro_db::{AccountEventRow, PanelAccount, PanelOrder, PasswordHash, SealReset, TwoFactor};
use ro_util::{AccountId, CharacterId};

/// A boxed future of the gateway.
pub type PanelFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, PanelFailure>> + Send + 'a>>;

/// Why a request of the panel was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PanelFailure {
    /// The account is gone or closed, or its password is another one by now: the session is over.
    #[error("the account is not what it was")]
    AccountGone,
    /// The old protection password is wrong; the wait before the next attempt is judged.
    #[error("the protection password is wrong")]
    WrongSealPassword(Duration),
    /// Too many wrong protection passwords, here or in the game: the wait left.
    #[error("too many wrong protection passwords")]
    SealWait(Duration),
    /// The account has no protection password.
    #[error("the account has no protection password")]
    NoSealPassword,
    /// Another change of the protection password was written first, from another session; nothing of
    /// this one was. The session stays (K374 (3)).
    #[error("the protection password changed meanwhile")]
    SealChangedMeanwhile,
    /// The reset of the protection password stands elsewhere.
    #[error("the reset of the protection password is in another state")]
    Reset,
    /// The 2FA code is wrong or was used already; the wait before the next attempt is judged (K412 (2)).
    #[error("the 2fa code is wrong")]
    WrongTwoFactorCode(Duration),
    /// The 2FA is in another state than the form needs: switched on or off meanwhile, or another setup was
    /// started.
    #[error("the 2fa is in another state")]
    TwoFactorChanged,
    /// The order is no gift that waits for the account.
    #[error("the gift does not wait any more")]
    GiftGone,
    /// The character is not transferred, and why.
    #[error(transparent)]
    Transfer(ExportRefusal),
    /// The change may stand or not.
    #[error("the outcome of the change is not known")]
    OutcomeUnknown,
    /// The database, World or the game cannot answer.
    #[error("the panel is unavailable")]
    Unavailable,
}

impl PanelFailure {
    /// Whether a transfer code was worth nothing.
    pub const fn is_wrong_code(self) -> bool {
        matches!(self, Self::Transfer(ExportRefusal::NoSuchCode))
    }
}

/// What came of a registration (K308 (8)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    /// The account was made.
    Created(AccountId),
    /// Another account has the name, ignoring case.
    NameTaken,
    /// Another account has the e-mail address, ignoring case (K309 (2)).
    EmailTaken,
}

/// A page of orders, and whether another one follows.
pub type OrderPage = (Vec<PanelOrder>, bool);

/// The panel's view of the server. Every method acts on the account of a checked session.
pub trait PanelGateway: Send + Sync + 'static {
    /// What the overview shows. A closed account is [`PanelFailure::AccountGone`].
    fn account(&self, account: AccountId) -> PanelFuture<'_, PanelAccount>;

    /// Where the reset of the protection password stands.
    fn reset(&self, account: AccountId) -> PanelFuture<'_, SealReset>;

    /// Page `page` (from 0) of the account's orders.
    fn orders(&self, account: AccountId, page: u16) -> PanelFuture<'_, OrderPage>;

    /// The gifts that wait for the account.
    fn gifts(&self, account: AccountId) -> PanelFuture<'_, OrderPage>;

    /// The newest logins and changes of the account.
    fn history(&self, account: AccountId) -> PanelFuture<'_, Vec<AccountEventRow>>;

    /// The account logged in to the panel from `from`: one line of its history, with the shortened address
    /// (K300 (3)).
    fn logged_in(&self, account: AccountId, from: std::net::IpAddr) -> PanelFuture<'_, ()>;

    /// Makes the account `login_name` with the password `password` and the e-mail address `email`, all
    /// checked by the panel (K308 (8)).
    fn register(
        &self,
        login_name: String,
        password: PasswordHash,
        email: String,
    ) -> PanelFuture<'_, Registration>;

    /// Whether any account has the e-mail address `email`, ignoring case (K309 (2)).
    fn email_in_use(&self, email: String) -> PanelFuture<'_, bool>;

    /// Stores the confirmed address `email` on the account, which has none yet (K309 (4)). A closed or
    /// gone account is [`PanelFailure::AccountGone`].
    fn add_email(&self, account: AccountId, email: String) -> PanelFuture<'_, EmailAdding>;

    /// Stores the account password `new` if the stored one is still `old`.
    fn store_password(
        &self,
        account: AccountId,
        old: PasswordHash,
        new: PasswordHash,
    ) -> PanelFuture<'_, ()>;

    /// Ends the account's login session of the game and its player in the game.
    fn end_game_sessions(&self, account: AccountId) -> PanelFuture<'_, ()>;

    /// Stores the protection password `new` if `old` is the present one. `old` is judged by the game's
    /// own desk, so a wrong one counts there and here alike (K198 (1)).
    fn change_seal_password(
        &self,
        account: AccountId,
        old: String,
        new: PasswordHash,
    ) -> PanelFuture<'_, ()>;

    /// Asks for the reset of a forgotten protection password (K233 (3)).
    fn request_reset(&self, account: AccountId) -> PanelFuture<'_, ()>;

    /// Stops that reset.
    fn stop_reset(&self, account: AccountId) -> PanelFuture<'_, ()>;

    /// Ends that reset, once it is open, with the protection password `new`.
    fn finish_reset(&self, account: AccountId, new: PasswordHash) -> PanelFuture<'_, ()>;

    /// Refuses the gift `order` that waits for the account; its buyer gets the Cash back (K223 (2)).
    fn refuse_gift(&self, account: AccountId, order: i64) -> PanelFuture<'_, ()>;

    /// The account's characters that may be given to another account, and those on their way (K245 (1)).
    fn transfers(
        &self,
        account: AccountId,
    ) -> PanelFuture<'_, (Vec<OwnCharacter>, Vec<OpenExport>)>;

    /// Gives `character` away under `code` and ends the account's sessions of the game.
    fn give_character(
        &self,
        account: AccountId,
        character: CharacterId,
        code: ExportCode,
    ) -> PanelFuture<'_, ()>;

    /// Takes a character on its way back.
    fn take_back_character(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> PanelFuture<'_, ()>;

    /// Moves the character under `code` to the account.
    fn take_character(&self, account: AccountId, code: ExportCode) -> PanelFuture<'_, ()>;

    /// Where the account's two-factor authentication stands (K412 (2)): the sealed secret while a setup
    /// waits or while it is on.
    fn two_factor(&self, account: AccountId) -> PanelFuture<'_, TwoFactor>;

    /// Stores `sealed` as the pending secret of a new setup; refused ([`PanelFailure::TwoFactorChanged`])
    /// while 2FA is on.
    fn start_two_factor(&self, account: AccountId, sealed: Vec<u8>) -> PanelFuture<'_, ()>;

    /// Switches 2FA on with the pending secret `verified`, the one whose code the panel checked; refused
    /// ([`PanelFailure::TwoFactorChanged`]) unless it is still the pending one.
    fn enable_two_factor(&self, account: AccountId, verified: Vec<u8>) -> PanelFuture<'_, ()>;

    /// Switches 2FA off if `code` is its current code. The code is judged by the game's own desk, so a
    /// wrong one counts there and here alike (K198 (1)).
    fn disable_two_factor(&self, account: AccountId, code: String) -> PanelFuture<'_, ()>;
}
