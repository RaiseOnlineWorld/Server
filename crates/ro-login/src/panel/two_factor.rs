//! The 2FA section of the security page (K412 (2), K411 (5); `docs/phase-8/web-panel.md`, section 10). Once
//! the owner switches it on, locking and unlocking items in the game asks the account's current 6-digit TOTP
//! code instead of the item protection password (official: F 17945, 2025-04-01), and the game login asks it too
//! (K414 (4), `crate::two_factor`).
//!
//! - **Setup** (with the account password): a new random secret is sealed with the server's key
//!   ([`ro_db::totp`]) and stored as pending, in place of any pending one; the page shows it as base32 text and
//!   as an `otpauth://` link for an authenticator app, while it is pending, to the panel session that started
//!   it alone ([`Setups`], r2-gm-auth-2). That session may start again with a new key. Any other session of the
//!   account (somebody else who knows the password, or the owner after a password change ended that session) is
//!   offered a new setup and never sees the pending key. No QR code: the panel has no script and drawing one
//!   would need a new dependency.
//! - **Switching on** (with the account password again, K423 (2)): the first right code of the pending secret,
//!   typed in the session that started it, enables exactly that secret, and the account's sessions of the game
//!   end, so every later lock asks the code. A password change deletes the pending secret in the database
//!   (K423 (2), [`ro_db::PgAccountPanel::change_password`]).
//!   Wrong codes here count in the panel's own limit (the transfer codes' [`super::transfer::WrongCodes`]: 5 an
//!   hour, guessed): the pending secret protects nothing yet, so they need not slow the game's desk.
//! - **Switching off** (with the account password and the current code): the code is judged by the game's
//!   desk through the gateway, so its wrong ones count with the game's (K198 (1)), and a code is taken once.
//! - **No key** (`RO_TOTP_KEY` not set): the section says 2FA is not available and every form refuses.
//!
//! No secret, code or key reaches a log line (R-SEC-1); the log names the account id only.

use std::collections::HashMap;
use std::sync::{Arc, MutexGuard, PoisonError};

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use ro_db::TwoFactor;
use ro_db::totp::{self, CODE_DIGITS, TotpSecret};
use ro_util::AccountId;
use serde::Deserialize;
use zeroize::Zeroizing;

use super::handlers::{Away, Peer, Posted, SessionForm, Shared, Visit, posted, proven, to_its_end};
use super::lang::Lang;
use super::notice::Notice;
use super::pages::{Frame, form, password_field};
use super::{PanelState, paths, transfer};
use crate::webshop::page::escape;

/// What the section shows.
pub(super) enum Shown {
    /// The server has no TOTP key.
    Unavailable,
    /// 2FA is off: the setup form.
    Off,
    /// A setup that another panel session started waits for its code: its key is not shown; the setup form
    /// starts again with a new key.
    PendingElsewhere,
    /// A setup of this session waits for its first code: the key to add, the code form, and a new start.
    Pending {
        /// The secret as base32, for typing by hand.
        manual: Zeroizing<String>,
        /// The `otpauth://` URI.
        uri: Zeroizing<String>,
    },
    /// 2FA is on: the form that switches it off.
    On,
}

/// The setup form: the account password.
#[derive(Deserialize)]
pub(super) struct SetupForm {
    csrf: String,
    present: String,
}

/// The form that switches the pending secret on: the account password again (K423 (2)) and its code.
#[derive(Deserialize)]
pub(super) struct CodeForm {
    csrf: String,
    present: String,
    code: String,
}

/// The form that switches 2FA off: the account password and the current code.
#[derive(Deserialize)]
pub(super) struct OffForm {
    csrf: String,
    present: String,
    code: String,
}

impl SessionForm for SetupForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

impl SessionForm for CodeForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

impl SessionForm for OffForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

/// The panel session that started each account's pending setup, by the session's form token (r2-gm-auth-2):
/// only that session sees the pending key and switches it on. It lives as long as that session; another session,
/// or the same after a restart of the server (memory only), starts again with a new key. No `Debug`: the tokens are
/// the sessions'.
#[derive(Default)]
pub(super) struct Setups(HashMap<AccountId, Zeroizing<String>>);

impl Setups {
    /// The session with the form token `token` started the setup of `account` that is now pending.
    fn started(&mut self, account: AccountId, token: &str) {
        self.0.insert(account, Zeroizing::new(token.to_owned()));
    }

    /// Whether the pending setup of `account` is the one the session with the form token `token` started.
    fn is_of(&self, account: AccountId, token: &str) -> bool {
        self.0
            .get(&account)
            .is_some_and(|started| started.as_str() == token)
    }

    /// The setup of `account` is done.
    fn done(&mut self, account: AccountId) {
        self.0.remove(&account);
    }
}

impl PanelState {
    fn totp_codes(&self) -> MutexGuard<'_, transfer::WrongCodes> {
        self.totp_codes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn totp_setups(&self) -> MutexGuard<'_, Setups> {
        self.totp_setups
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn unix_seconds(&self) -> i64 {
        self.clock().unix_millis().div_euclid(1000)
    }
}

/// Exactly six ASCII digits.
fn is_code(typed: &str) -> bool {
    typed.len() == CODE_DIGITS && typed.bytes().all(|b| b.is_ascii_digit())
}

/// What the section of `visit`'s account shows.
pub(super) async fn shown(state: &PanelState, visit: &Visit) -> Result<Shown, Away> {
    let Some(key) = state.totp.as_ref() else {
        return Ok(Shown::Unavailable);
    };
    let account = visit.session.account;
    let stored = state
        .gateway
        .two_factor(account)
        .await
        .map_err(|failure| visit.failed(state, failure))?;
    let is_mine = state.totp_setups().is_of(account, &visit.session.csrf);
    Ok(match stored {
        TwoFactor::Off => Shown::Off,
        TwoFactor::Enabled(_) => Shown::On,
        // r2-gm-auth-2: the key is the starting session's secret.
        TwoFactor::Pending(_) if !is_mine => Shown::PendingElsewhere,
        TwoFactor::Pending(sealed) => match totp::open(key, &sealed) {
            Some(secret) => Shown::Pending {
                manual: Zeroizing::new(secret.base32()),
                uri: Zeroizing::new(
                    secret.otpauth_uri(state.origin.host(), &visit.session.login_name),
                ),
            },
            None => {
                // Another key since the setup: a new setup replaces it.
                tracing::warn!(
                    account_id = account.0,
                    "pending 2fa secret does not open with the panel's key"
                );
                Shown::Off
            }
        },
    })
}

/// A field for a 2FA code.
fn code_field(lang: Lang) -> String {
    format!(
        r#"<label>{}<br><input name="code" required autocomplete="one-time-code" inputmode="numeric" pattern="[0-9]{{{CODE_DIGITS}}}" maxlength="{CODE_DIGITS}"></label>"#,
        lang.of("6-digit code of the app", "Uygulamadaki 6 haneli kod"),
    )
}

/// The section of the security page.
pub(super) fn section(frame: &Frame<'_>, shown: &Shown) -> String {
    let lang = frame.lang;
    let title = lang.of(
        "Two-factor authentication (2FA)",
        "İki aşamalı doğrulama (2FA)",
    );
    let present = || {
        password_field(
            "present",
            lang.of("Present account password", "Şu anki hesap şifresi"),
            "current-password",
        )
    };
    let setup = |label: &str| form(frame, paths::TWO_FACTOR_SETUP, &present(), label);
    let body = match shown {
        Shown::Unavailable => format!(
            "<p>{}</p>",
            lang.of(
                "Two-factor authentication is not available on this server.",
                "İki aşamalı doğrulama bu sunucuda kullanılamıyor.",
            )
        ),
        Shown::Off => format!(
            r#"<p class="note">{}</p>{}"#,
            lang.of(
                "With 2FA, locking and unlocking items in the game asks the 6-digit code of an authenticator app on your phone instead of the item protection password. The game login asks it too.",
                "2FA ile oyunda eşya kilitleme ve kilit açma, eşya koruma şifresi yerine telefonundaki doğrulama uygulamasının 6 haneli kodunu ister. Oyuna girişte de istenir.",
            ),
            setup(lang.of("Set up 2FA", "2FA'yı kur")),
        ),
        Shown::PendingElsewhere => format!(
            r#"<p class="note">{}</p>{}"#,
            lang.of(
                "A 2FA setup was started in another panel session and not finished; its key is shown there alone. 2FA stays off. A new setup here makes a new key, and the other one no longer works.",
                "Başka bir panel oturumunda bir 2FA kurulumu başlatıldı ve bitirilmedi; anahtarı yalnızca orada görünür. 2FA kapalı kalır. Burada yeni bir kurulum yeni bir anahtar oluşturur ve diğeri artık çalışmaz.",
            ),
            setup(lang.of("Set up 2FA", "2FA'yı kur")),
        ),
        Shown::Pending { manual, uri } => format!(
            r#"<p class="note">{}</p><p>{} <code>{}</code></p><p><a href="{uri}">{uri}</a></p>{}<p class="note">{}</p>{}"#,
            lang.of(
                "Add this key to your authenticator app: open the link on your phone, or type the key by hand (time-based, 6 digits, 30 seconds). Then type your account password and the code the app shows. Until then 2FA stays off.",
                "Bu anahtarı doğrulama uygulamana ekle: bağlantıyı telefonunda aç ya da anahtarı elle yaz (zamana dayalı, 6 hane, 30 saniye). Sonra hesap şifreni ve uygulamanın gösterdiği kodu yaz. O zamana kadar 2FA kapalı kalır.",
            ),
            lang.of("Key:", "Anahtar:"),
            escape(manual),
            form(
                frame,
                paths::TWO_FACTOR_VERIFY,
                &[present(), code_field(lang)].concat(),
                lang.of("Switch 2FA on", "2FA'yı aç"),
            ),
            lang.of(
                "Not your key, or lost it? Start again: a new key replaces this one.",
                "Anahtar senin değil mi, ya da kaybettin mi? Yeniden başla: yeni bir anahtar bunun yerine geçer.",
            ),
            setup(lang.of("Start again with a new key", "Yeni bir anahtarla yeniden başla")),
            uri = escape(uri),
        ),
        Shown::On => format!(
            r#"<p>{}</p><p class="note">{}</p>{}"#,
            lang.of(
                "2FA is on: locking and unlocking items in the game asks its code.",
                "2FA açık: oyunda eşya kilitleme ve kilit açma onun kodunu ister.",
            ),
            lang.of(
                "To switch it off, type your account password and the current code. Wrong codes here and in the game count together.",
                "Kapatmak için hesap şifreni ve şu anki kodu yaz. Buradaki ve oyundaki yanlış denemeler birlikte sayılır.",
            ),
            form(
                frame,
                paths::TWO_FACTOR_OFF,
                &[present(), code_field(lang)].concat(),
                lang.of("Switch 2FA off", "2FA'yı kapat"),
            )
        ),
    };
    format!("<section><h2>{title}</h2>{body}</section>")
}

/// The setup: a new secret, pending until its first code.
pub(super) async fn start(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<SetupForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let Some(key) = state.totp.clone() else {
        return Ok(visit.back(&state, paths::SECURITY, Notice::TwoFactorUnavailable));
    };
    if let Err(notice) = proven(&state, &visit, peer, &form.present).await {
        return Ok(visit.back(&state, paths::SECURITY, notice));
    }
    let sealed = {
        let mut rng = state.rng.lock().unwrap_or_else(PoisonError::into_inner);
        let secret = TotpSecret::generate(&mut **rng);
        totp::seal_new(&key, &secret, &mut **rng)
    };
    let account = visit.session.account;
    let changing = Arc::clone(&state);
    let started =
        to_its_end(async move { changing.gateway.start_two_factor(account, sealed).await }).await;
    if started.is_ok() {
        state.totp_setups().started(account, &visit.session.csrf);
        tracing::info!(account_id = account.0, "2fa setup started in the panel");
    }
    let notice = started.map_or_else(Notice::Failed, |()| Notice::TwoFactorStarted);
    Ok(visit.back(&state, paths::SECURITY, notice))
}

/// The account password again (K423 (2)) and the first code of the pending secret: 2FA on, and the account's
/// game sessions end.
pub(super) async fn verify(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<CodeForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let back = |notice| Ok(visit.back(&state, paths::SECURITY, notice));
    let Some(key) = state.totp.clone() else {
        return back(Notice::TwoFactorUnavailable);
    };
    let code = Zeroizing::new(form.code);
    if !is_code(&code) {
        return back(Notice::BadTwoFactorCode);
    }
    let account = visit.session.account;
    let now = state.clock().now();
    if state.totp_codes().has_to_wait(account, now) {
        return back(Notice::TwoFactorCodeWait);
    }
    // K423 (2): switching on asks the account password again.
    if let Err(notice) = proven(&state, &visit, peer, &form.present).await {
        return back(notice);
    }
    let pending = match state.gateway.two_factor(account).await {
        Ok(TwoFactor::Pending(pending)) => pending,
        Ok(TwoFactor::Off | TwoFactor::Enabled(_)) => {
            return back(Notice::Failed(super::PanelFailure::TwoFactorChanged));
        }
        Err(failure) => return back(Notice::Failed(failure)),
    };
    // r2-gm-auth-2: only the session that started the setup switches its key on.
    let is_mine = state.totp_setups().is_of(account, &visit.session.csrf);
    if !is_mine {
        return back(Notice::Failed(super::PanelFailure::TwoFactorChanged));
    }
    let Some(secret) = totp::open(&key, &pending) else {
        return back(Notice::Failed(super::PanelFailure::TwoFactorChanged));
    };
    if !totp::verify(&secret, &code, state.unix_seconds()) {
        state.totp_codes().count(account, now);
        return back(Notice::WrongTwoFactorCode);
    }
    let changing = Arc::clone(&state);
    let enabled = to_its_end(async move {
        let stored = changing.gateway.enable_two_factor(account, pending).await;
        // An unconfirmed change may stand: then the sessions of the game must end as well.
        if matches!(stored, Ok(()) | Err(super::PanelFailure::OutcomeUnknown))
            && let Err(error) = changing.gateway.end_game_sessions(account).await
        {
            tracing::error!(account_id = account.0, %error, "the account's sessions of the game were not ended with its 2fa");
        }
        stored
    })
    .await;
    if enabled.is_ok() {
        state.totp_setups().done(account);
        tracing::info!(account_id = account.0, "2fa switched on in the panel");
    }
    back(enabled.map_or_else(Notice::Failed, |()| Notice::TwoFactorEnabled))
}

/// Switching off: the account password, then the code, judged by the game's desk.
pub(super) async fn switch_off(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<OffForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let back = |notice| Ok(visit.back(&state, paths::SECURITY, notice));
    if state.totp.is_none() {
        return back(Notice::TwoFactorUnavailable);
    }
    let code = Zeroizing::new(form.code);
    if !is_code(&code) {
        return back(Notice::BadTwoFactorCode);
    }
    if let Err(notice) = proven(&state, &visit, peer, &form.present).await {
        return back(notice);
    }
    let account = visit.session.account;
    let changing = Arc::clone(&state);
    let typed = code.as_str().to_owned();
    let switched =
        to_its_end(async move { changing.gateway.disable_two_factor(account, typed).await }).await;
    if switched.is_ok() {
        tracing::info!(account_id = account.0, "2fa switched off in the panel");
    }
    back(switched.map_or_else(Notice::Failed, |()| Notice::TwoFactorDisabled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_exactly_six_ascii_digits() {
        assert!(is_code("012345"));
        for bad in ["12345", "1234567", "12345a", " 12345", "١٢٣٤٥٦", ""] {
            assert!(!is_code(bad), "{bad:?}");
        }
    }
}
