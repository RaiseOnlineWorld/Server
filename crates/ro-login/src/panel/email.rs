//! The "add e-mail" form of the security page (K309 (4); `docs/phase-8/web-panel.md`, section 9). An account
//! made by the game's automatic registration has no address, so it cannot reset a forgotten password by
//! mail. Here its owner gives one, with the account password; a mail with a link goes to the address, and
//! the account keeps the address only when that link is used: the address is proven to be read by whoever
//! asked.
//!
//! - **One account per address** (K309 (2)): an address of another account is refused when it is asked for
//!   and again, by the table itself, when it is confirmed.
//! - **The links live in memory only** (K171), as the reset links ([`super::recovery`]): the hash of each
//!   one, for [`CONFIRM_LIFETIME`], one per account, used once. A restart loses them; the owner asks again.
//!   A newer link and a changed account password make a link worthless.
//! - **The link needs no session**: the mail may be opened in another browser. Opening it shows a button;
//!   only the form of that button stores the address, so a mail scanner that opens links stores nothing.
//! - **Changing an address** that an account has is not offered (out of scope of K309 (4)).
//! - The log names the account id only, never the address or the link (R-SEC-1).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::{Extension, Form};
use ro_db::account_email::EmailAdding;
use ro_util::AccountId;
use serde::Deserialize;

use super::gateway::PanelFailure;
use super::handlers::{Away, Peer, Posted, SessionForm, Shared, posted, proven};
use super::lang::Lang;
use super::mail::Mail;
use super::notice::Notice;
use super::pages::{Frame, document, form, password_field};
use super::recovery::{key_of, told, too_many, unavailable};
use super::register::{MAX_EMAIL_BYTES, is_good_email};
use super::{PanelState, paths};
use crate::places::count_refused;
use crate::webshop::page::escape;

/// How long a confirmation link works (guessed).
pub const CONFIRM_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
/// Confirmation mails one account gets within [`CONFIRM_MAIL_WINDOW`] (guessed).
pub const CONFIRM_MAILS_PER_ACCOUNT: u32 = 3;
/// The window of [`CONFIRM_MAILS_PER_ACCOUNT`] (guessed).
pub const CONFIRM_MAIL_WINDOW: Duration = Duration::from_secs(60 * 60);
/// Links kept at once; the oldest goes (guessed).
pub const MAX_CONFIRMATIONS: usize = 10_000;

/// An address that waits for its link.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct PendingEmail {
    account: AccountId,
    /// Personal data: never logged, not in `Debug`.
    email: String,
    issued: Instant,
}

impl std::fmt::Debug for PendingEmail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingEmail")
            .field("account", &self.account)
            .field("email", &"<redacted>")
            .field("issued", &self.issued)
            .finish()
    }
}

impl PendingEmail {
    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.issued) >= CONFIRM_LIFETIME
    }
}

/// The mailed confirmation links and the count of their mails.
#[derive(Default)]
pub(super) struct Confirmations {
    links: HashMap<String, PendingEmail>,
    mails: HashMap<AccountId, (u32, Instant)>,
}

impl Confirmations {
    /// Counts a mail to `account`; `false` when it had [`CONFIRM_MAILS_PER_ACCOUNT`] within the window.
    fn may_mail(&mut self, account: AccountId, now: Instant) -> bool {
        self.mails
            .retain(|_, (_, since)| now.saturating_duration_since(*since) < CONFIRM_MAIL_WINDOW);
        let (sent, _) = self.mails.entry(account).or_insert((0, now));
        if *sent >= CONFIRM_MAILS_PER_ACCOUNT {
            return false;
        }
        *sent = sent.saturating_add(1);
        true
    }

    /// Keeps `pending` under `key`. An older link of the account is worth nothing from now on.
    fn issue(&mut self, key: String, pending: PendingEmail, now: Instant) {
        self.links
            .retain(|_, open| !open.is_over(now) && open.account != pending.account);
        while self.links.len() >= MAX_CONFIRMATIONS {
            let Some(oldest) = self
                .links
                .iter()
                .min_by_key(|(_, open)| open.issued)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.links.remove(&oldest);
        }
        self.links.insert(key, pending);
    }

    /// The live link under `key`; it stays.
    fn find(&mut self, key: &str, now: Instant) -> Option<PendingEmail> {
        self.links.retain(|_, open| !open.is_over(now));
        self.links.get(key).cloned()
    }

    /// The live link under `key`, which is used up by it.
    fn take(&mut self, key: &str, now: Instant) -> Option<PendingEmail> {
        self.links.retain(|_, open| !open.is_over(now));
        self.links.remove(key)
    }

    /// Every link of `account` is worth nothing: its password changed.
    pub(super) fn end_account(&mut self, account: AccountId) {
        self.links.retain(|_, open| open.account != account);
    }
}

// ---------------------------------------------------------------- the security page's section

/// The section of the security page: the form while the account has no address.
pub(super) fn section(frame: &Frame<'_>, has_email: bool) -> String {
    let lang = frame.lang;
    let title = lang.of("E-mail address", "E-posta adresi");
    if has_email {
        return format!(
            "<section><h2>{title}</h2><p>{}</p></section>",
            lang.of(
                "This account has an e-mail address. It is the way back to a forgotten account password.",
                "Bu hesabın bir e-posta adresi var. Unutulan bir hesap şifresine dönüş yolu odur."
            )
        );
    }
    let fields = [
        format!(
            r#"<label>{}<br><input name="email" type="email" required autocomplete="email" maxlength="{MAX_EMAIL_BYTES}"></label>"#,
            lang.of("E-mail address", "E-posta adresi")
        ),
        password_field(
            "present",
            lang.of("Present account password", "Şu anki hesap şifresi"),
            "current-password",
        ),
    ]
    .concat();
    format!(
        r#"<section><h2>{title}</h2><p class="note">{note}</p>{form}</section>"#,
        note = lang.of(
            "This account has no e-mail address, so a forgotten password cannot be reset. Give an address only you read: a mail with a link goes to it, and the account keeps the address once the link is opened within 24 hours. An address belongs to one account only.",
            "Bu hesabın e-posta adresi yok, bu yüzden unutulan şifre sıfırlanamaz. Yalnızca senin okuduğun bir adres ver: bu adrese bağlantı içeren bir e-posta gider, bağlantı 24 saat içinde açılınca adres hesaba kaydedilir. Bir adres yalnızca bir hesaba ait olabilir."
        ),
        form = form(
            frame,
            paths::EMAIL_ADD,
            &fields,
            lang.of("Send the confirmation mail", "Onay e-postasını gönder")
        ),
    )
}

// ---------------------------------------------------------------- pages without a session

fn wrong_link(lang: Lang) -> Response {
    told(
        lang,
        StatusCode::NOT_FOUND,
        false,
        lang.of(
            "This link is not valid: it is used, too old, replaced by a newer one, or the account password was changed meanwhile. Ask for a new one on the security page if you need it.",
            "Bu bağlantı geçerli değil: kullanılmış, süresi geçmiş, yenisiyle değiştirilmiş veya hesap şifresi bu arada değişmiş. Gerekirse güvenlik sayfasından yenisini iste.",
        ),
    )
}

fn confirm_form(lang: Lang, token: &str) -> Response {
    let main = format!(
        r#"<section><h2>{title}</h2><p class="note">{note}</p><form method="post" action="{action}">
<input type="hidden" name="token" value="{token}"><button>{button}</button></form></section>"#,
        title = lang.of("Confirm the e-mail address", "E-posta adresini onayla"),
        note = lang.of(
            "With this button the address that got this link becomes the account's way back to a forgotten password.",
            "Bu düğmeyle bu bağlantıyı alan adres, unutulan bir şifreye hesabın dönüş yolu olur."
        ),
        action = paths::EMAIL_CONFIRM,
        token = escape(token),
        button = lang.of("Confirm the address", "Adresi onayla"),
    );
    document(
        lang,
        lang.of("Confirm the e-mail address", "E-posta adresini onayla"),
        "",
        &main,
    )
}

/// The confirmation mail in the language of the page it was asked on (our own text, `guessed`). It names
/// no account: a mistyped address reaches a stranger.
pub(super) fn confirm_mail(lang: Lang, to: String, link: &str) -> Mail {
    let text = match lang {
        Lang::En => format!(
            "Hello,\n\nsomebody asked to add this e-mail address to a game account, as its way back to a \
             forgotten password. If it was you, open this link within 24 hours and confirm:\n\n{link}\n\n\
             The link works once. If you did not ask for it, ignore this mail: the address is not added."
        ),
        Lang::Tr => format!(
            "Merhaba,\n\nbu e-posta adresinin bir oyun hesabına, unutulan şifreye dönüş yolu olarak eklenmesi \
             istendi. Bunu sen istediysen 24 saat içinde bu bağlantıyı aç ve onayla:\n\n{link}\n\n\
             Bağlantı yalnızca bir kez çalışır. Bunu sen istemediysen bu e-postayı dikkate alma: adres \
             eklenmez."
        ),
    };
    Mail {
        to,
        subject: lang
            .of("Confirm your e-mail address", "E-posta adresini onayla")
            .to_owned(),
        text,
    }
}

/// The note to an address that already belongs to an account, sent instead of the confirmation (K404 (7),
/// P9-617): the page answers as for a free address, so it tells nobody that the address is taken. Plain text
/// without a link (our own text, `guessed`).
pub(super) fn taken_mail(lang: Lang, to: String) -> Mail {
    let text = match lang {
        Lang::En => "Hello,\n\nsomebody asked on the account panel to add this e-mail address to a game account, \
                     but it already belongs to a game account; an address belongs to one account only. If it was \
                     you, log in to the account this address belongs to; \"Forgot your password?\" on the account \
                     panel sends a new one here. If it was not you, nothing is to be done: nothing was changed."
            .to_owned(),
        Lang::Tr => "Merhaba,\n\nhesap panelinde bu e-posta adresinin bir oyun hesabına eklenmesi istendi, ama \
                     adres zaten bir oyun hesabına ait; bir adres yalnız bir hesaba ait olabilir. Bunu sen \
                     istediysen bu adresin ait olduğu hesaba gir; hesap panelindeki \"Şifreni mi unuttun?\" \
                     buraya yeni bir şifre gönderir. Sen istemediysen bir şey yapman gerekmiyor: hiçbir şey \
                     değişmedi."
            .to_owned(),
    };
    Mail {
        to,
        subject: lang
            .of(
                "This e-mail address already belongs to a game account",
                "Bu e-posta adresi zaten bir oyun hesabına ait",
            )
            .to_owned(),
        text,
    }
}

// ---------------------------------------------------------------- handlers

/// The address and the present account password. No `Debug`: it holds both.
#[derive(Deserialize)]
pub(super) struct AddEmailForm {
    csrf: String,
    email: String,
    present: String,
}

impl SessionForm for AddEmailForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

/// `?token=` of a link.
#[derive(Deserialize)]
pub(super) struct LinkQuery {
    token: String,
}

/// The token of a link, as its button sends it. No `Debug`.
#[derive(Deserialize)]
pub(super) struct ConfirmForm {
    token: String,
}

/// Asks for an address: checks it and the account password, then mails the link.
pub(super) async fn add(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<AddEmailForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let email = form.email.trim();
    if !is_good_email(email) {
        return Ok(visit.back(&state, paths::SECURITY, Notice::BadEmail));
    }
    let account = match proven(&state, &visit, peer, &form.present).await {
        Ok(account) => account,
        Err(notice) => return Ok(visit.back(&state, paths::SECURITY, notice)),
    };
    if account.email.is_some() {
        return Ok(visit.back(&state, paths::SECURITY, Notice::HasEmail));
    }
    let is_taken = match state.gateway.email_in_use(email.to_owned()).await {
        Ok(is_taken) => is_taken,
        Err(failure) => return Ok(visit.back(&state, paths::SECURITY, Notice::Failed(failure))),
    };
    let now = state.clock().now();
    if !state.emails().may_mail(account.id, now) {
        tracing::info!(
            account_id = account.id.0,
            "panel confirmation mail held back: too many for the account"
        );
        return Ok(visit.back(&state, paths::SECURITY, Notice::EmailMailsWait));
    }
    if is_taken {
        // K404 (7): the same answer as for a free address; the address gets a note, never a link.
        let mail = taken_mail(visit.lang, email.to_owned());
        let (sender, id) = (Arc::clone(&state.mail), account.id);
        tracing::info!(
            account_id = id.0,
            "panel e-mail address in use: a note instead of the link"
        );
        tokio::spawn(async move {
            if sender.send(mail).await.is_err() {
                tracing::warn!(account_id = id.0, "panel in-use note not handed over");
            }
        });
        return Ok(visit.back(&state, paths::SECURITY, Notice::EmailMailed));
    }
    let token = state.draw();
    let pending = PendingEmail {
        account: account.id,
        email: email.to_owned(),
        issued: now,
    };
    state.emails().issue(key_of(&token), pending, now);
    let link = format!(
        "{}{}?token={token}",
        state.origin.as_str(),
        paths::EMAIL_CONFIRM
    );
    let mail = confirm_mail(visit.lang, email.to_owned(), &link);
    let (sender, id) = (Arc::clone(&state.mail), account.id);
    tracing::info!(account_id = id.0, "panel confirmation mail asked for");
    tokio::spawn(async move {
        if sender.send(mail).await.is_err() {
            tracing::warn!(account_id = id.0, "panel confirmation mail not handed over");
        }
    });
    Ok(visit.back(&state, paths::SECURITY, Notice::EmailMailed))
}

fn peer_of(peer: Peer) -> Option<std::net::IpAddr> {
    peer.map(|Extension(axum::extract::ConnectInfo(peer))| peer.ip())
}

/// Opens the button of a mailed link.
pub(super) async fn confirm_page(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    query: Result<Query<LinkQuery>, QueryRejection>,
) -> Response {
    let lang = Lang::of_request(&headers);
    let Some(peer) = peer_of(peer) else {
        tracing::error!("panel confirmation link without the peer address");
        return unavailable(lang);
    };
    let now = state.clock().now();
    if state.recovery().has_to_wait(peer, now) {
        count_refused("panel_reset_links");
        return too_many(lang);
    }
    let found = match &query {
        Ok(Query(query)) => state.emails().find(&key_of(&query.token), now),
        Err(_) => None,
    };
    match (query, found) {
        (Ok(Query(query)), Some(_)) => confirm_form(lang, &query.token),
        _ => {
            state.recovery().count_wrong(peer, now);
            wrong_link(lang)
        }
    }
}

/// Stores the address of a mailed link.
pub(super) async fn confirm(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<ConfirmForm>,
) -> Response {
    let lang = Lang::of_request(&headers);
    let Some(peer) = peer_of(peer) else {
        tracing::error!("panel confirmation without the peer address");
        return unavailable(lang);
    };
    let now = state.clock().now();
    if state.recovery().has_to_wait(peer, now) {
        count_refused("panel_reset_links");
        return too_many(lang);
    }
    // Used up before the change: a second sending of the form finds nothing.
    let taken = match form {
        Ok(Form(form)) => state.emails().take(&key_of(&form.token), now),
        Err(_) => None,
    };
    let Some(pending) = taken else {
        state.recovery().count_wrong(peer, now);
        return wrong_link(lang);
    };
    let PendingEmail { account, email, .. } = pending;
    match add_to_its_end(&state, account, email).await {
        Ok(EmailAdding::Added) => told(
            lang,
            StatusCode::OK,
            true,
            lang.of(
                "Your e-mail address was confirmed. A forgotten account password can be reset with it now.",
                "E-posta adresin onaylandı. Unutulan bir hesap şifresi artık bu adresle sıfırlanabilir.",
            ),
        ),
        Ok(EmailAdding::Taken) => told(
            lang,
            StatusCode::CONFLICT,
            false,
            lang.of(
                "This e-mail address belongs to another account by now. Nothing was changed.",
                "Bu e-posta adresi artık başka bir hesaba ait. Hiçbir şey değiştirilmedi.",
            ),
        ),
        Ok(EmailAdding::HasOne) => told(
            lang,
            StatusCode::CONFLICT,
            false,
            lang.of(
                "This account has an e-mail address already. Nothing was changed.",
                "Bu hesabın zaten bir e-posta adresi var. Hiçbir şey değiştirilmedi.",
            ),
        ),
        Err(PanelFailure::AccountGone) => wrong_link(lang),
        Err(failure) => told(
            lang,
            StatusCode::SERVICE_UNAVAILABLE,
            false,
            &Notice::Failed(failure).text(lang),
        ),
    }
}

/// Stores the address in a task of its own: a browser that goes away cannot stop it halfway.
async fn add_to_its_end(
    state: &Arc<PanelState>,
    account: AccountId,
    email: String,
) -> Result<EmailAdding, PanelFailure> {
    let changing = Arc::clone(state);
    tokio::spawn(async move { changing.gateway.add_email(account, email).await })
        .await
        .unwrap_or_else(|error| {
            tracing::error!(%error, "a change of the panel did not end");
            Err(PanelFailure::OutcomeUnknown)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(account: i64, at: Instant) -> PendingEmail {
        PendingEmail {
            account: AccountId(account),
            email: format!("a{account}@example.org"),
            issued: at,
        }
    }

    #[test]
    fn a_link_lives_a_day_and_once() {
        let start = Instant::now();
        let mut links = Confirmations::default();
        links.issue(key_of("a"), pending(1, start), start);
        let almost = start + CONFIRM_LIFETIME - Duration::from_secs(1);
        assert_eq!(links.find(&key_of("a"), almost), Some(pending(1, start)));
        assert_eq!(links.take(&key_of("a"), almost), Some(pending(1, start)));
        assert_eq!(links.take(&key_of("a"), almost), None, "used up");
        links.issue(key_of("b"), pending(1, start), start);
        assert_eq!(links.find(&key_of("b"), start + CONFIRM_LIFETIME), None);
        assert!(links.links.is_empty(), "the old one is forgotten");
    }

    #[test]
    fn a_new_link_and_a_new_password_end_the_old_ones() {
        let now = Instant::now();
        let mut links = Confirmations::default();
        links.issue(key_of("a"), pending(1, now), now);
        links.issue(key_of("other"), pending(2, now), now);
        links.issue(key_of("b"), pending(1, now), now);
        assert_eq!(links.find(&key_of("a"), now), None, "replaced");
        assert!(links.find(&key_of("b"), now).is_some());
        links.end_account(AccountId(1));
        assert_eq!(links.find(&key_of("b"), now), None);
        assert!(
            links.find(&key_of("other"), now).is_some(),
            "another account's"
        );
    }

    #[test]
    fn an_account_gets_a_few_mails_an_hour() {
        let now = Instant::now();
        let mut links = Confirmations::default();
        for n in 0..CONFIRM_MAILS_PER_ACCOUNT {
            assert!(links.may_mail(AccountId(1), now), "mail {n}");
        }
        assert!(!links.may_mail(AccountId(1), now));
        assert!(links.may_mail(AccountId(2), now), "another account");
        assert!(links.may_mail(AccountId(1), now + CONFIRM_MAIL_WINDOW));
    }

    #[test]
    fn the_address_is_not_in_debug() {
        let shown = format!("{:?}", pending(7, Instant::now()));
        assert!(!shown.contains("a7@example.org"), "{shown}");
        assert!(shown.contains("redacted"), "vacuum guard: {shown}");
    }
}
