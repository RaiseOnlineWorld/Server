//! The check of an account name and password: for the panel's login, and again before each change that
//! the session alone must not make. The same rules and counts as `/login` of the game
//! ([`crate::throttle`]), so attempts here and there add up; no account is ever created here.

use std::net::IpAddr;

use ro_db::{AccountRow, PasswordError, PasswordHasher, valid_login_name};
use tokio::sync::Semaphore;

use super::PanelState;
use crate::gm_networks::{self, Door};
use crate::places::count_refused;
use crate::state::LoginState;
use crate::throttle::{SLOWED_ANSWER, Throttled};

/// `game.account.status` of an account that may log in.
pub(super) const ACTIVE_STATUS: &str = "active";

/// Why a name and password were not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AuthFailure {
    /// An unknown name, a wrong password, a closed account, or a GM from a network that is not allowed: never
    /// told apart.
    Wrong,
    /// Too many wrong ones.
    Wait,
    /// Too many checks at once.
    Busy,
    /// The database or the hashing failed.
    Unavailable,
}

/// What a check needs, of the panel or of the editor beside it.
#[derive(Clone, Copy)]
pub(super) struct Desk<'a> {
    pub(super) login: &'a LoginState,
    pub(super) passwords: &'a PasswordHasher,
    pub(super) checks: &'a Semaphore,
    pub(super) door: Door,
}

/// The account of `name` if `password` is its password.
pub(super) async fn check(
    state: &PanelState,
    name: &str,
    password: &str,
    peer: IpAddr,
) -> Result<AccountRow, AuthFailure> {
    let desk = Desk {
        login: &state.login,
        passwords: &state.passwords,
        checks: &state.checks,
        door: Door::Panel,
    };
    check_at(desk, name, password, peer).await
}

/// [`check`] at `state`.
pub(super) async fn check_at(
    state: Desk<'_>,
    name: &str,
    password: &str,
    peer: IpAddr,
) -> Result<AccountRow, AuthFailure> {
    if !valid_login_name(name) {
        return Err(AuthFailure::Wrong);
    }
    let _running = state.checks.try_acquire().map_err(|_| {
        count_refused("panel_checks");
        AuthFailure::Busy
    })?;
    let inner = state.login.inner();
    let attempt = inner
        .throttle
        .begin(name, peer, inner.clock.now())
        .map_err(|throttled| {
            tracing::info!(reason = throttled.as_str(), "panel password check refused");
            match throttled {
                Throttled::NameWaits | Throttled::SourceWaits | Throttled::SlowedName => {
                    AuthFailure::Wait
                }
                Throttled::AtOnce => AuthFailure::Busy,
            }
        })?;
    let found = verify(state, name, password, peer).await;
    match &found {
        Ok(_) => attempt.succeeded(inner.clock.now()),
        Err(AuthFailure::Wrong) => attempt.failed(inner.clock.now()),
        Err(_) => {}
    }
    // Right or wrong: the wait must not tell which it was.
    if attempt.is_slowed(inner.clock.now()) {
        tokio::time::sleep(SLOWED_ANSWER).await;
    }
    found
}

/// One Argon2 run, whether the name exists or not.
async fn verify(
    state: Desk<'_>,
    name: &str,
    password: &str,
    peer: IpAddr,
) -> Result<AccountRow, AuthFailure> {
    let hashing = |error: PasswordError| {
        if error == PasswordError::Busy {
            return AuthFailure::Busy;
        }
        tracing::error!(%error, "panel password check failed");
        AuthFailure::Unavailable
    };
    let account = state
        .login
        .inner()
        .accounts
        .find_by_login(name)
        .await
        .map_err(|error| {
            tracing::error!(%error, "panel account lookup failed");
            AuthFailure::Unavailable
        })?;
    let Some(account) = account else {
        state.passwords.spend(password).await.map_err(hashing)?;
        tracing::info!(reason = "unknown_name", "panel password check failed");
        return Err(AuthFailure::Wrong);
    };
    let is_right = state
        .passwords
        .verify(password, &account.password_hash)
        .await
        .map_err(hashing)?;
    if !is_right || account.status != ACTIVE_STATUS {
        tracing::info!(
            account_id = account.id.0,
            reason = if is_right { "closed" } else { "password" },
            "panel password check failed"
        );
        return Err(AuthFailure::Wrong);
    }
    if !gm_networks::admits(state.login.inner(), &account, peer, state.door) {
        return Err(AuthFailure::Wrong);
    }
    Ok(account)
}
