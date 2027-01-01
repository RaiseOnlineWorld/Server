//! The account's two-factor authentication on the panel's server side (K412 (2)): the panel's changes go to
//! [`ro_db::PgAccountPanel`], and the code that switches 2FA off is judged by the game's own desk
//! (`SealPurpose::TwoFactorCode`), so its wrong ones count with the game's (K198 (1)) and a code is taken
//! once. The game's desk reads the state itself at every lock, so no word has to reach it after a change.
//!
//! **A full GM's switch-off** (K414 (3), a lost phone): [`GmTwoFactorBridge`] serves the content editor's 2FA
//! page; the GM's rank is asked again in the write's transaction, the reason goes into the player's history,
//! and the player's sessions of the game end.

use std::time::Duration;

use ro_db::{DbError, GmTwoFactorError, GmTwoFactorOff, PgAccountPanel, PgPool, TwoFactor};
use ro_game::item::service::{SealCheck, SealDesk, SealPassword, SealPurpose, SealVerdict};
use ro_game::world::WorldHandle;
use ro_login::gm_two_factor::{GmTwoFactorDesk, GmTwoFactorFailure, GmTwoFactorFuture};
use ro_login::panel::PanelFailure;
use ro_login::two_factor::{CodeVerdict, LoginTwoFactor, LoginTwoFactorFuture};
use ro_util::AccountId;
use tokio::sync::oneshot;

use super::{PanelBridge, finished, unavailable};
use crate::logging::subsystem;

impl PanelBridge {
    /// Where the 2FA of `account` stands.
    pub(super) async fn two_factor_of(
        &self,
        account: AccountId,
    ) -> Result<TwoFactor, PanelFailure> {
        self.panel
            .two_factor(account)
            .await
            .map_err(|error| unavailable(account, "the 2fa", &error))
    }

    /// Stores a pending secret.
    pub(super) async fn start_two_factor_of(
        &self,
        account: AccountId,
        sealed: &[u8],
    ) -> Result<(), PanelFailure> {
        let written = self
            .panel
            .start_two_factor(account, sealed, self.now())
            .await;
        finished(account, "the setup of the 2fa", written)
    }

    /// Switches 2FA on with the verified pending secret.
    pub(super) async fn enable_two_factor_of(
        &self,
        account: AccountId,
        verified: &[u8],
    ) -> Result<(), PanelFailure> {
        let written = self
            .panel
            .enable_two_factor(account, verified, self.now())
            .await;
        finished(account, "switching the 2fa on", written)
    }

    /// Switches 2FA off once the desk took `typed` as its current code.
    pub(super) async fn disable_two_factor_of(
        &self,
        account: AccountId,
        typed: &str,
    ) -> Result<(), PanelFailure> {
        self.judge_code(account, typed).await?;
        let written = self.panel.disable_two_factor(account, self.now()).await;
        finished(account, "switching the 2fa off", written)
    }

    /// The desk's word on the 2FA code `typed`.
    async fn judge_code(&self, account: AccountId, typed: &str) -> Result<(), PanelFailure> {
        // The page checked the six digits: anything else cannot be the code.
        let password = SealPassword::from_text(typed)
            .ok_or(PanelFailure::WrongTwoFactorCode(Duration::ZERO))?;
        let (reply, answer) = oneshot::channel();
        let check = SealCheck {
            account,
            password,
            stored: None,
            purpose: SealPurpose::TwoFactorCode,
            reply,
        };
        self.desk.try_send(check).map_err(|error| {
            tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "2fa code check of the panel not queued");
            PanelFailure::Unavailable
        })?;
        match answer.await {
            Ok(SealVerdict::CodeCorrect) => Ok(()),
            Ok(SealVerdict::WrongCode(wait)) => Err(PanelFailure::WrongTwoFactorCode(wait)),
            Ok(SealVerdict::Wait(left)) => Err(PanelFailure::SealWait(left)),
            // The account has no 2FA on by now.
            Ok(SealVerdict::NoPassword) => Err(PanelFailure::TwoFactorChanged),
            Ok(
                SealVerdict::Correct
                | SealVerdict::New(_)
                | SealVerdict::Wrong(_)
                | SealVerdict::Unavailable,
            )
            | Err(_) => Err(PanelFailure::Unavailable),
        }
    }
}

/// The content editor's switch-off of a player's 2FA by a full GM (K414 (3)).
pub struct GmTwoFactorBridge {
    panel: PgAccountPanel,
    world: WorldHandle,
}

impl GmTwoFactorBridge {
    /// The bridge over the database `pool` and World.
    pub fn new(pool: &PgPool, world: WorldHandle) -> Self {
        Self {
            panel: PgAccountPanel::new(pool.clone()),
            world,
        }
    }

    async fn switch(&self, off: GmTwoFactorOff) -> Result<AccountId, GmTwoFactorFailure> {
        let written = self.panel.gm_disable_two_factor(&off).await;
        let account = match written {
            Ok(account) => account,
            Err(GmTwoFactorError::NotFullGm) => return Err(GmTwoFactorFailure::NotFullGm),
            Err(GmTwoFactorError::NoSuchAccount) => {
                return Err(GmTwoFactorFailure::NoSuchAccount);
            }
            Err(GmTwoFactorError::NotEnabled) => return Err(GmTwoFactorFailure::NotEnabled),
            Err(GmTwoFactorError::Db(DbError::CommitUnknown(error))) => {
                tracing::error!(target: subsystem::LOGIN, account_id = off.gm.0, %error, "a GM's 2fa switch-off not confirmed, it may have been carried out");
                return Err(GmTwoFactorFailure::OutcomeUnknown);
            }
            Err(GmTwoFactorError::Db(error)) => {
                tracing::warn!(target: subsystem::LOGIN, account_id = off.gm.0, %error, "a GM's 2fa switch-off failed");
                return Err(GmTwoFactorFailure::Unavailable);
            }
        };
        // The player plays on with nothing of the old state; the next entry and every lock read the new one.
        if let Err(error) = self
            .world
            .end_account_because(account, "a GM switched its 2fa off")
            .await
        {
            tracing::error!(target: subsystem::LOGIN, account_id = account.0, %error, "the account's sessions of the game were not ended after a GM switched its 2fa off");
        }
        Ok(account)
    }
}

impl GmTwoFactorDesk for GmTwoFactorBridge {
    fn switch_off(&self, off: GmTwoFactorOff) -> GmTwoFactorFuture<'_> {
        Box::pin(self.switch(off))
    }
}

/// The game login's 2FA (K414 (4)): whether an account has it on, read from the database at each login, and the
/// code judged by the game's desk (`SealPurpose::TwoFactorCode`: each code once, one count with the item lock).
pub struct LoginTwoFactorBridge {
    panel: PgAccountPanel,
    desk: SealDesk,
}

impl LoginTwoFactorBridge {
    /// The bridge over the database `pool` and the game's desk.
    pub fn new(pool: &PgPool, desk: SealDesk) -> Self {
        Self {
            panel: PgAccountPanel::new(pool.clone()),
            desk,
        }
    }

    async fn judge(&self, account: AccountId, code: String) -> CodeVerdict {
        // The login checked the six digits.
        let Some(password) = SealPassword::from_text(&code) else {
            return CodeVerdict::Wrong(Duration::ZERO);
        };
        let (reply, answer) = oneshot::channel();
        let check = SealCheck {
            account,
            password,
            stored: None,
            purpose: SealPurpose::TwoFactorCode,
            reply,
        };
        if let Err(error) = self.desk.try_send(check) {
            tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "2fa code check of the login not queued");
            return CodeVerdict::Unavailable;
        }
        match answer.await {
            Ok(SealVerdict::CodeCorrect) => CodeVerdict::Correct,
            Ok(SealVerdict::WrongCode(wait)) => CodeVerdict::Wrong(wait),
            Ok(SealVerdict::Wait(left)) => CodeVerdict::Wait(left),
            Ok(SealVerdict::NoPassword) => CodeVerdict::NotOn,
            Ok(
                SealVerdict::Correct
                | SealVerdict::New(_)
                | SealVerdict::Wrong(_)
                | SealVerdict::Unavailable,
            )
            | Err(_) => CodeVerdict::Unavailable,
        }
    }
}

impl LoginTwoFactor for LoginTwoFactorBridge {
    fn is_on(&self, account: AccountId) -> LoginTwoFactorFuture<'_, Option<bool>> {
        Box::pin(async move {
            match self.panel.two_factor(account).await {
                Ok(state) => Some(state.is_enabled()),
                Err(error) => {
                    tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "2fa state of a login not read");
                    None
                }
            }
        })
    }

    fn check(&self, account: AccountId, code: String) -> LoginTwoFactorFuture<'_, CodeVerdict> {
        Box::pin(self.judge(account, code))
    }
}
