//! The registration page (K300 (4), K308 (8); `docs/phase-8/web-panel.md`, section 8): an account name, a
//! password and an e-mail address make a game account, with which the game's login then works. It is open
//! while the server's configuration says so (`[panel] registration`, on by default); the game's own
//! automatic registration (`auto_register`, K21) is switched apart from it.
//!
//! The same checks as the game's automatic registration, where they apply: the table's rule for names
//! ([`valid_login_name`]), the shared hasher, and the login's count of new accounts per address
//! (`[limits] new_accounts`), so an address makes no more accounts here and there together. An e-mail
//! address belongs to one account only (K309 (2)): the table refuses one in use, after the same steps as a
//! taken name, and the page says so. The password
//! follows the panel's own rule ([`super::MIN_PASSWORD_CHARS`]). The log names the account id only,
//! never the name, the password or the address.

use std::net::IpAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::{Extension, Form};
use ro_db::valid_login_name;
use serde::Deserialize;

use super::gateway::{PanelFailure, Registration};
use super::handlers::{Peer, Posted, Shared, hashed, is_good_password};
use super::lang::Lang;
use super::notice::Notice;
use super::pages::{document, password_field};
use super::paths;
use crate::places::count_refused;
use crate::throttle::Throttled;
use crate::webshop::page::escape;

/// The longest e-mail address: what SMTP carries (RFC 5321), as `game.account`'s check.
pub const MAX_EMAIL_BYTES: usize = 254;

/// An address the table takes (`account_email_check`: printable ASCII without blanks around one `@`,
/// at most [`MAX_EMAIL_BYTES`]), with a dot in its domain, so a mail can reach it.
pub(super) fn is_good_email(text: &str) -> bool {
    text.len() <= MAX_EMAIL_BYTES
        && text.bytes().all(|b| b.is_ascii_graphic())
        && text.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        })
}

/// The fields of the page. No `Debug`: it holds a password and personal data.
#[derive(Deserialize)]
pub(super) struct RegisterForm {
    name: String,
    email: String,
    password: String,
    again: String,
}

fn form_page(lang: Lang, status: StatusCode, refusal: Option<&str>) -> Response {
    let refused = refusal.map_or_else(String::new, |text| {
        format!(
            r#"<section class="bad" role="alert">{}</section>"#,
            escape(text)
        )
    });
    let main = format!(
        r#"{refused}<section><h2>{title}</h2><p class="note">{note}</p><form method="post" action="{action}">
<label>{name}<br><input name="name" required autocomplete="username" minlength="3" maxlength="32" pattern="[A-Za-z0-9_.\-]{{3,32}}"></label>
<label>{email}<br><input name="email" type="email" required autocomplete="email" maxlength="{MAX_EMAIL_BYTES}"></label>
{password}{again}<button>{button}</button></form></section>"#,
        title = lang.of("Create an account", "Hesap oluştur"),
        note = lang.of(
            "The account name has 3 to 32 letters, digits, dots, dashes or underscores. The e-mail address is the only way back to a forgotten password.",
            "Hesap adı 3 ile 32 arası harf, rakam, nokta, tire veya alt çizgiden oluşur. Unutulan bir şifreye tek dönüş yolu e-posta adresidir."
        ),
        action = paths::REGISTER,
        name = lang.of("Account name", "Hesap adı"),
        email = lang.of("E-mail address", "E-posta adresi"),
        password = password_field("password", lang.of("Password", "Şifre"), "new-password"),
        again = password_field(
            "again",
            lang.of("Password again", "Şifre (tekrar)"),
            "new-password"
        ),
        button = lang.of("Create the account", "Hesabı oluştur"),
    );
    let mut response = document(
        lang,
        lang.of("Create an account", "Hesap oluştur"),
        "",
        &main,
    );
    *response.status_mut() = status;
    response
}

fn closed(lang: Lang) -> Response {
    let main = format!(
        r#"<section class="bad" role="status"><p>{}</p><p><a href="{}">{}</a></p></section>"#,
        lang.of(
            "Registration is closed at the moment.",
            "Kayıt şu anda kapalı."
        ),
        paths::LOGIN,
        lang.of("To the login", "Girişe dön"),
    );
    let mut response = document(
        lang,
        lang.of("Create an account", "Hesap oluştur"),
        "",
        &main,
    );
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

pub(super) async fn register_page(State(state): Shared, headers: HeaderMap) -> Response {
    let lang = Lang::of_request(&headers);
    if !state.registration {
        return closed(lang);
    }
    form_page(lang, StatusCode::OK, None)
}

/// Why the fields are refused before anything is counted.
fn refusal(lang: Lang, name: &str, email: &str, form: &RegisterForm) -> Option<&'static str> {
    if !valid_login_name(name) {
        Some(lang.of(
            "The account name needs 3 to 32 letters, digits, dots, dashes or underscores.",
            "Hesap adı 3 ile 32 arası harf, rakam, nokta, tire veya alt çizgiden oluşmalı.",
        ))
    } else if !is_good_email(email) {
        Some(lang.of(
            "This is not an e-mail address.",
            "Bu bir e-posta adresi değil.",
        ))
    } else if form.password != form.again {
        Some(lang.of(
            "The two passwords are not the same.",
            "İki şifre aynı değil.",
        ))
    } else if !is_good_password(&form.password) {
        Some(lang.of(
            "The password needs 6 to 64 characters.",
            "Şifre 6 ile 64 karakter arasında olmalı.",
        ))
    } else {
        None
    }
}

pub(super) async fn register(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<RegisterForm>,
) -> Response {
    let lang = Lang::of_request(&headers);
    if !state.registration {
        return closed(lang);
    }
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("panel registration without the peer address");
        return failed(lang, PanelFailure::Unavailable);
    };
    let peer: IpAddr = peer.ip();
    let Ok(Form(form)) = form else {
        return form_page(
            lang,
            StatusCode::BAD_REQUEST,
            Some(lang.of("Fill in every field.", "Bütün alanları doldur.")),
        );
    };
    let (name, email) = (form.name.trim(), form.email.trim());
    if let Some(text) = refusal(lang, name, email, &form) {
        return form_page(lang, StatusCode::BAD_REQUEST, Some(text));
    }
    let inner = state.login.inner();
    let attempt = match inner.throttle.begin(name, peer, inner.clock.now()) {
        Ok(attempt) => attempt,
        Err(throttled) => {
            tracing::info!(reason = throttled.as_str(), "panel registration refused");
            let notice = match throttled {
                Throttled::NameWaits | Throttled::SourceWaits | Throttled::SlowedName => {
                    Notice::PasswordWait
                }
                Throttled::AtOnce => Notice::Busy,
            };
            return form_page(
                lang,
                StatusCode::TOO_MANY_REQUESTS,
                Some(&notice.text(lang)),
            );
        }
    };
    // Counted with the game's automatic registrations: one count of new accounts per address.
    if !attempt.may_create(inner.clock.now()) {
        tracing::info!(reason = "new_accounts", "panel registration refused");
        count_refused("new_accounts");
        return form_page(
            lang,
            StatusCode::TOO_MANY_REQUESTS,
            Some(lang.of(
                "Too many new accounts from your address. Try again in an hour.",
                "Adresinden çok fazla yeni hesap açıldı. Bir saat sonra tekrar dene.",
            )),
        );
    }
    let hash = match hashed(&state, &form.password).await {
        Ok(hash) => hash,
        Err(notice) => {
            return form_page(
                lang,
                StatusCode::SERVICE_UNAVAILABLE,
                Some(&notice.text(lang)),
            );
        }
    };
    let made = state
        .gateway
        .register(name.to_owned(), hash, email.to_owned())
        .await;
    match made {
        Ok(Registration::Created(id)) => {
            attempt.succeeded(inner.clock.now());
            tracing::info!(account_id = id.0, "account created in the panel");
            if let Err(error) = state.gateway.logged_in(id, peer).await {
                tracing::warn!(account_id = id.0, %error, "panel login missing in the account's history");
            }
            state
                .enter(
                    id,
                    name.to_owned(),
                    Some(Notice::Registered),
                    paths::OVERVIEW,
                )
                .1
        }
        Ok(Registration::NameTaken) => {
            tracing::info!(reason = "name_taken", "panel registration refused");
            form_page(
                lang,
                StatusCode::CONFLICT,
                Some(lang.of(
                    "This account name is taken. Choose another one.",
                    "Bu hesap adı alınmış. Başka bir ad seç.",
                )),
            )
        }
        Ok(Registration::EmailTaken) => {
            tracing::info!(reason = "email_taken", "panel registration refused");
            form_page(
                lang,
                StatusCode::CONFLICT,
                Some(lang.of(
                    "This e-mail address belongs to another account. Use another one, or reset the password of that account with it.",
                    "Bu e-posta adresi başka bir hesaba ait. Başka bir adres kullan ya da o hesabın şifresini bu adresle sıfırla.",
                )),
            )
        }
        Err(failure) => failed(lang, failure),
    }
}

fn failed(lang: Lang, failure: PanelFailure) -> Response {
    form_page(
        lang,
        StatusCode::SERVICE_UNAVAILABLE,
        Some(&Notice::Failed(failure).text(lang)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_one_the_table_and_a_mail_take() {
        let long = format!("{}@example.org", "a".repeat(MAX_EMAIL_BYTES - 12));
        assert_eq!(long.len(), MAX_EMAIL_BYTES, "vacuum guard");
        for good in ["ali@example.org", "a.b+c@mail.example.com", long.as_str()] {
            assert!(is_good_email(good), "{good}");
        }
        let too_long = format!("a{long}");
        for bad in [
            "",
            "ali",
            "@example.org",
            "ali@",
            "ali@example",
            "ali@@example.org",
            "a@b@example.org",
            "ali @example.org",
            "ali@example.org.",
            "ali@.org",
            "alı@example.org",
            too_long.as_str(),
        ] {
            assert!(!is_good_email(bad), "{bad}");
        }
    }
}
