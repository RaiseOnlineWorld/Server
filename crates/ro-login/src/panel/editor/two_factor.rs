//! The GMs' 2FA page (K414 (3)): a full GM switches a player's two-factor authentication of the item lock off,
//! for example after a lost phone, with the player's account name and a reason that stays in the player's
//! history (kind 25 from the GM). The player's sessions of the game end with it.
//!
//! Every request is a [`Visit`]: a live session of somebody who is a full GM at that moment, asked of the
//! database again; the write asks the rank once more in its own transaction
//! ([`crate::gm_two_factor::GmTwoFactorDesk`]). A form also carries its origin and its token. Only ids are
//! logged, never the reason or the name.

use std::fmt::Write as _;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use ro_db::GmTwoFactorOff;

use super::EditorState;
use super::gateway::EditorFailure;
use super::handlers::{Away, Posted, Shared, Visit, field};
use super::kicks::{REASON_MAX_CHARS, now, reason_of};
use super::pages::{self, Frame, token};
use super::paths;
use crate::gm_two_factor::{GmTwoFactorDesk, GmTwoFactorFailure};
use crate::webshop::page::escape;

/// The longest account name (`account_login_name_check`).
const NAME_MAX_CHARS: usize = 32;

fn desk(state: &EditorState) -> Result<&dyn GmTwoFactorDesk, Away> {
    state
        .two_factor
        .as_deref()
        .ok_or(Away::Unclear("The 2FA page is not served here."))
}

/// The page with `message` above the form.
fn two_factor_page(frame: &Frame<'_>, message: Option<&str>) -> Response {
    let mut main = String::from(
        "<section><h2>Switch a player's 2FA off</h2><p class=\"note\">For a player who lost the phone of the authenticator app (K414 (3)). Ask for proof that the account is theirs first. The reason stays in the player's history; the player's sessions of the game end. The item protection password stays as it is.</p>",
    );
    if let Some(message) = message {
        let _ = write!(main, "<p><b>{}</b></p>", escape(message));
    }
    let _ = write!(
        main,
        r#"<form method="post" action="{}">{}<label>Account name<br><input name="account" required maxlength="{NAME_MAX_CHARS}" autocomplete="off"></label><label>Why (it stays in the player's history)<br><input name="reason" required maxlength="{REASON_MAX_CHARS}" autocomplete="off"></label><button>Switch 2FA off</button></form></section>"#,
        paths::TWO_FACTOR_OFF,
        token(frame),
    );
    pages::page(frame, "2FA", &main)
}

pub(super) async fn show(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    desk(&state)?;
    Ok(two_factor_page(&visit.frame(), None))
}

pub(super) async fn switch_off(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, fields) = Visit::posted(&state, &headers, form).await?;
    let desk = desk(&state)?;
    let login_name = field(&fields, "account");
    if login_name.is_empty() || login_name.chars().count() > NAME_MAX_CHARS {
        return Err(Away::Unclear("The account name is missing."));
    }
    let reason = reason_of(field(&fields, "reason")).ok_or(Away::Unclear(
        "A reason has 1 to 200 characters and no control character. Nothing was changed.",
    ))?;
    let gm = visit.session.account;
    let off = GmTwoFactorOff {
        login_name: login_name.to_owned(),
        gm,
        reason,
        at: now(&state),
    };
    let message = match desk.switch_off(off).await {
        Ok(account) => {
            tracing::info!(
                account_id = gm.0,
                player_account = account.0,
                "a GM switched the 2fa of an account off"
            );
            format!(
                "The 2FA of account {login_name} (number {}) is off. Its sessions of the game were ended.",
                account.0
            )
        }
        // The rank was lost after the page's check: whoever is here has to log in again.
        Err(GmTwoFactorFailure::NotFullGm) => return Err(Away::Login),
        Err(GmTwoFactorFailure::NoSuchAccount) => {
            format!("No account is named {login_name}. Nothing was changed.")
        }
        Err(GmTwoFactorFailure::NotEnabled) => {
            format!("Account {login_name} has no 2FA on. Nothing was changed.")
        }
        Err(GmTwoFactorFailure::OutcomeUnknown) => {
            "The change was not confirmed. Look at the player's history before you try again."
                .to_owned()
        }
        Err(GmTwoFactorFailure::Unavailable) => {
            return Err(Away::Failed(EditorFailure::Unavailable));
        }
    };
    Ok(two_factor_page(&visit.frame(), Some(&message)))
}
