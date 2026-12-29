//! The reset of a forgotten **account** password by e-mail (K300 (2), K308 (7);
//! `docs/phase-8/web-panel.md`, section 7). The owner names the account and its e-mail address; when both
//! fit, a mail carries a link that sets a new password **at once**: no wait, unlike the reset of the item
//! protection password (K233 (3), [`ro_db::seal_reset`]), which keeps its 72 hours.
//!
//! - **Nothing is told about accounts.** Every well-formed request gets the same page after the same
//!   lookup; the mail goes out in a task of its own, so its time never shows in the answer.
//! - **The links live in memory only** (K171): the hash of each one, never the link, for [`LINK_LIFETIME`];
//!   one per account, used once. A restart loses them, and the owner asks again.
//! - **A link is bound to the password it was asked under.** Any other change of the password first makes
//!   it worthless: the database stores the new one only in place of that one.
//! - **What the new password ends:** as a change on the security page, every session of the account, in the
//!   panel and in the game (K300 (2)).
//! - **Limits:** requests per address ([`ASKED_PER_SOURCE`]), mails per account ([`MAILS_PER_ACCOUNT`]),
//!   wrong links per address ([`WRONG_PER_SOURCE`]); the login's own count of wrong passwords is not
//!   touched. A GM's password is reset only from the GMs' networks (K234 (4)).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::rejection::QueryRejection;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::{Extension, Form};
use ro_db::{AccountRow, PasswordHash, valid_login_name};
use ro_util::AccountId;
use ro_util::source_limit::{SourceRate, Sources};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use super::gateway::PanelFailure;
use super::handlers::{Peer, Posted, Shared, hashed, is_good_password, replace_password};
use super::lang::Lang;
use super::mail::Mail;
use super::notice::Notice;
use super::pages::{document, password_field};
use super::register::is_good_email;
use super::{PanelState, paths};
use crate::gm_networks;
use crate::places::count_refused;
use crate::webshop::page::escape;

/// How long a link works (guessed).
pub const LINK_LIFETIME: Duration = Duration::from_secs(60 * 60);
/// Mails one account gets within [`MAIL_WINDOW`]; more requests send nothing, with the same answer
/// (guessed).
pub const MAILS_PER_ACCOUNT: u32 = 3;
/// The window of [`MAILS_PER_ACCOUNT`] (guessed).
pub const MAIL_WINDOW: Duration = Duration::from_secs(60 * 60);
/// Reset requests of one address within an hour (guessed).
pub const ASKED_PER_SOURCE: u32 = 10;
/// Unknown or used links one address may open or send within an hour (guessed). A link cannot be found by
/// trying (256 bits); this keeps the log quiet.
pub const WRONG_PER_SOURCE: u32 = 20;
/// Links kept at once; the oldest goes (guessed).
pub const MAX_LINKS: usize = 10_000;

const HOUR: Duration = Duration::from_secs(60 * 60);

/// A link that was mailed: whose, and the password it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OpenLink {
    pub(super) account: AccountId,
    pub(super) login_name: String,
    /// The account password when the link was asked for.
    pub(super) password: PasswordHash,
    issued: Instant,
}

impl OpenLink {
    pub(super) fn new(account: &AccountRow, issued: Instant) -> Self {
        Self {
            account: account.id,
            login_name: account.login_name.clone(),
            password: account.password_hash.clone(),
            issued,
        }
    }

    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.issued) >= LINK_LIFETIME
    }
}

/// The key a link is kept under: the SHA-256 of its token. 256 random bits need no slow hash; a look into
/// memory finds no usable link.
pub(super) fn key_of(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The open links and the limits of the reset.
pub(super) struct Recovery {
    links: HashMap<String, OpenLink>,
    mails: HashMap<AccountId, (u32, Instant)>,
    asked: SourceRate,
    wrong: SourceRate,
}

impl Recovery {
    /// Nothing asked yet; the addresses `sources` counts are limited.
    pub(super) fn new(sources: &Sources, now: Instant) -> Self {
        Self {
            links: HashMap::new(),
            mails: HashMap::new(),
            asked: SourceRate::new(ASKED_PER_SOURCE, HOUR, sources.clone(), now),
            wrong: SourceRate::new(WRONG_PER_SOURCE, HOUR, sources.clone(), now),
        }
    }

    /// Counts a request of `peer`; `false` when it asked too often.
    pub(super) fn may_ask(&mut self, peer: IpAddr, now: Instant) -> bool {
        self.asked.admit(peer, now)
    }

    /// Counts a mail to `account`; `false` when it had [`MAILS_PER_ACCOUNT`] within [`MAIL_WINDOW`].
    pub(super) fn may_mail(&mut self, account: AccountId, now: Instant) -> bool {
        self.mails
            .retain(|_, (_, since)| now.saturating_duration_since(*since) < MAIL_WINDOW);
        let (sent, _) = self.mails.entry(account).or_insert((0, now));
        if *sent >= MAILS_PER_ACCOUNT {
            return false;
        }
        *sent = sent.saturating_add(1);
        true
    }

    /// Keeps `link` under `key`. An older link of the account is worth nothing from now on.
    pub(super) fn issue(&mut self, key: String, link: OpenLink, now: Instant) {
        self.links
            .retain(|_, open| !open.is_over(now) && open.account != link.account);
        while self.links.len() >= MAX_LINKS {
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
        self.links.insert(key, link);
    }

    /// The live link under `key`; it stays.
    pub(super) fn find(&mut self, key: &str, now: Instant) -> Option<OpenLink> {
        self.links.retain(|_, open| !open.is_over(now));
        self.links.get(key).cloned()
    }

    /// The live link under `key`, which is used up by it.
    pub(super) fn take(&mut self, key: &str, now: Instant) -> Option<OpenLink> {
        self.links.retain(|_, open| !open.is_over(now));
        self.links.remove(key)
    }

    /// Every link of `account` is worth nothing: its password changed.
    pub(super) fn end_account(&mut self, account: AccountId) {
        self.links.retain(|_, open| open.account != account);
    }

    /// Whether `peer` opened too many wrong links, of a reset or of a confirmation (K309 (4)).
    pub(super) fn has_to_wait(&self, peer: IpAddr, now: Instant) -> bool {
        !self.wrong.is_within(peer, now)
    }

    /// `peer` opened a wrong link.
    pub(super) fn count_wrong(&mut self, peer: IpAddr, now: Instant) {
        let _ = self.wrong.admit(peer, now);
    }
}

// ---------------------------------------------------------------- pages

/// The page of one sentence, `good` or not, with a way back to the login.
pub(super) fn told(lang: Lang, status: StatusCode, good: bool, text: &str) -> Response {
    let class = if good { "good" } else { "bad" };
    let main = format!(
        r#"<section class="{class}" role="status"><p>{}</p><p><a href="{}">{}</a></p></section>"#,
        escape(text),
        paths::LOGIN,
        lang.of("To the login", "Girişe dön"),
    );
    let mut response = document(lang, lang.of("My account", "Hesabım"), "", &main);
    *response.status_mut() = status;
    response
}

fn forgot_page(lang: Lang, status: StatusCode, refusal: Option<&str>) -> Response {
    let refused = refusal.map_or_else(String::new, |text| {
        format!(
            r#"<section class="bad" role="alert">{}</section>"#,
            escape(text)
        )
    });
    let main = format!(
        r#"{refused}<section><h2>{title}</h2><p class="note">{note}</p><form method="post" action="{action}">
<label>{name}<br><input name="name" required autocomplete="username" maxlength="32"></label>
<label>{email}<br><input name="email" type="email" required autocomplete="email" maxlength="254"></label>
<button>{button}</button></form></section>"#,
        title = lang.of("Forgotten password", "Şifremi unuttum"),
        note = lang.of(
            "Name your account and its e-mail address. If both fit, a mail with a link comes; the link works once, for one hour.",
            "Hesap adını ve hesabın e-posta adresini yaz. İkisi uyuyorsa bir bağlantı içeren bir e-posta gelir; bağlantı bir saat boyunca, bir kez çalışır."
        ),
        action = paths::FORGOT,
        name = lang.of("Account name", "Hesap adı"),
        email = lang.of("E-mail address", "E-posta adresi"),
        button = lang.of("Send the link", "Bağlantıyı gönder"),
    );
    let mut response = document(
        lang,
        lang.of("Forgotten password", "Şifremi unuttum"),
        "",
        &main,
    );
    *response.status_mut() = status;
    response
}

fn new_password_page(lang: Lang, token: &str, refusal: Option<&str>) -> Response {
    let refused = refusal.map_or_else(String::new, |text| {
        format!(
            r#"<section class="bad" role="alert">{}</section>"#,
            escape(text)
        )
    });
    let main = format!(
        r#"{refused}<section><h2>{title}</h2><p class="note">{note}</p><form method="post" action="{action}">
<input type="hidden" name="token" value="{token}">{new}{again}<button>{button}</button></form></section>"#,
        title = lang.of("A new account password", "Yeni hesap şifresi"),
        note = lang.of(
            "Every login of the account ends with it, in the game too.",
            "Bununla hesabın oyundaki ve paneldeki bütün oturumları kapanır."
        ),
        action = paths::RESET,
        token = escape(token),
        new = password_field("new", lang.of("New password", "Yeni şifre"), "new-password"),
        again = password_field(
            "again",
            lang.of("New password again", "Yeni şifre (tekrar)"),
            "new-password"
        ),
        button = lang.of("Set the password", "Şifreyi belirle"),
    );
    document(
        lang,
        lang.of("A new account password", "Yeni hesap şifresi"),
        "",
        &main,
    )
}

fn wrong_link(lang: Lang) -> Response {
    told(
        lang,
        StatusCode::NOT_FOUND,
        false,
        lang.of(
            "This link is not valid: it is used, too old, replaced by a newer one, or the password was changed meanwhile. Ask for a new one if you need it.",
            "Bu bağlantı geçerli değil: kullanılmış, süresi geçmiş, yenisiyle değiştirilmiş veya şifre bu arada değişmiş. Gerekirse yenisini iste.",
        ),
    )
}

pub(super) fn too_many(lang: Lang) -> Response {
    told(
        lang,
        StatusCode::TOO_MANY_REQUESTS,
        false,
        lang.of(
            "Too many requests from your address. Try again in an hour.",
            "Adresinden çok fazla istek geldi. Bir saat sonra tekrar dene.",
        ),
    )
}

pub(super) fn unavailable(lang: Lang) -> Response {
    told(
        lang,
        StatusCode::SERVICE_UNAVAILABLE,
        false,
        &Notice::Failed(PanelFailure::Unavailable).text(lang),
    )
}

/// The reset mail in the language of the page it was asked on (our own text, `guessed`).
pub(super) fn reset_mail(lang: Lang, to: String, login_name: &str, link: &str) -> Mail {
    let text = match lang {
        Lang::En => format!(
            "Hello,\n\nsomebody asked to reset the password of the game account {login_name}. If it was you, open \
             this link within one hour and set a new password:\n\n{link}\n\nThe link works once. Every login \
             of the account ends with the new password, in the game too.\n\nIf you did not ask for it, ignore \
             this mail: your password stays as it is."
        ),
        Lang::Tr => format!(
            "Merhaba,\n\n{login_name} oyun hesabının şifresinin sıfırlanması istendi. Bunu sen istediysen bir \
             saat içinde bu bağlantıyı aç ve yeni bir şifre belirle:\n\n{link}\n\nBağlantı yalnızca bir kez \
             çalışır. Yeni şifreyle hesabın oyundaki ve paneldeki bütün oturumları kapanır.\n\nBunu sen \
             istemediysen bu e-postayı dikkate alma: şifren olduğu gibi kalır."
        ),
    };
    Mail {
        to,
        subject: lang
            .of(
                "Reset of your account password",
                "Hesap şifrenin sıfırlanması",
            )
            .to_owned(),
        text,
    }
}

/// The warning that a reset of the item protection password began (K395), in the language of the page it was asked
/// on (our own text, `guessed`). Plain text without a link: it sends the owner to the panel, where the reset is
/// stopped with one click.
pub(super) fn seal_reset_warning(lang: Lang, to: String, login_name: &str) -> Mail {
    let text = match lang {
        Lang::En => format!(
            "Hello,\n\na reset of the item protection password of the game account {login_name} was asked for on the \
             account panel. The new password can be set after 72 hours.\n\nIf it was you, nothing more is to be \
             done. If it was not you, log in to the account panel and stop the reset there, then change your \
             account password."
        ),
        Lang::Tr => format!(
            "Merhaba,\n\n{login_name} oyun hesabının eşya koruma şifresinin sıfırlanması hesap panelinde istendi. Yeni \
             şifre 72 saat sonra belirlenebilir.\n\nBunu sen istediysen başka bir şey yapman gerekmiyor. Sen \
             istemediysen hesap paneline gir ve sıfırlamayı orada durdur, sonra hesap şifreni değiştir."
        ),
    };
    Mail {
        to,
        subject: lang
            .of(
                "A reset of your item protection password began",
                "Eşya koruma şifrenin sıfırlanması başladı",
            )
            .to_owned(),
        text,
    }
}

/// K395: the owner of `account` is warned by mail that a reset of its item protection password began, when the
/// account has an e-mail address; the mail goes out in a task of its own. The notices in the game and on the panel
/// stay as they are.
pub(super) fn warn_of_seal_reset(state: &Arc<PanelState>, lang: Lang, account: &AccountRow) {
    let Some(to) = account.email.clone() else {
        return;
    };
    let mail = seal_reset_warning(lang, to, &account.login_name);
    let (sender, id) = (Arc::clone(&state.mail), account.id);
    tracing::info!(account_id = id.0, "panel seal reset warning asked for");
    tokio::spawn(async move {
        if sender.send(mail).await.is_err() {
            tracing::warn!(
                account_id = id.0,
                "panel seal reset warning not handed over"
            );
        }
    });
}

/// How the account password was changed, for its warning mail (K397 (5)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PasswordChange {
    /// On the account panel, with the present password.
    OnThePanel,
    /// With a link mailed to the account's address.
    ByMail,
}

/// The warning that the account password was changed (K397 (5), like K395), in the language of the page it was
/// changed on (our own text, `guessed`). Plain text without a link: it names what to do if it was not the owner.
pub(super) fn password_change_warning(
    lang: Lang,
    to: String,
    login_name: &str,
    how: PasswordChange,
) -> Mail {
    let text = match (lang, how) {
        (Lang::En, PasswordChange::OnThePanel) => format!(
            "Hello,\n\nthe account password of the game account {login_name} was changed on the account panel. \
             Every login of the account has ended, in the game too.\n\nIf it was you, nothing more is to be done. \
             If it was not you, ask for a new password with \"Forgot your password?\" on the account panel at once."
        ),
        (Lang::En, PasswordChange::ByMail) => format!(
            "Hello,\n\nthe account password of the game account {login_name} was reset with a link sent to this \
             address. Every login of the account has ended, in the game too.\n\nIf it was you, nothing more is to \
             be done. If it was not you, ask for a new password with \"Forgot your password?\" on the account panel \
             at once."
        ),
        (Lang::Tr, PasswordChange::OnThePanel) => format!(
            "Merhaba,\n\n{login_name} oyun hesabının hesap şifresi hesap panelinde değiştirildi. Hesabın oyundaki ve \
             paneldeki bütün oturumları kapatıldı.\n\nBunu sen yaptıysan başka bir şey yapman gerekmiyor. Sen \
             yapmadıysan hemen hesap panelinde \"Şifreni mi unuttun?\" ile yeni bir şifre iste."
        ),
        (Lang::Tr, PasswordChange::ByMail) => format!(
            "Merhaba,\n\n{login_name} oyun hesabının hesap şifresi bu adrese gönderilen bir bağlantıyla \
             sıfırlandı. Hesabın oyundaki ve paneldeki bütün oturumları kapatıldı.\n\nBunu sen yaptıysan başka bir \
             şey yapman gerekmiyor. Sen yapmadıysan hemen hesap panelinde \"Şifreni mi unuttun?\" ile yeni bir \
             şifre iste."
        ),
    };
    Mail {
        to,
        subject: lang
            .of(
                "Your account password was changed",
                "Hesap şifren değiştirildi",
            )
            .to_owned(),
        text,
    }
}

/// K397 (5): the owner of `account` is warned by mail that its account password was changed, when the account
/// has an e-mail address; the mail goes out in a task of its own.
pub(super) fn warn_of_password_change(
    state: &Arc<PanelState>,
    lang: Lang,
    account: AccountId,
    email: Option<String>,
    login_name: &str,
    how: PasswordChange,
) {
    let Some(to) = email else {
        return;
    };
    let mail = password_change_warning(lang, to, login_name, how);
    let sender = Arc::clone(&state.mail);
    tracing::info!(
        account_id = account.0,
        "panel password change warning asked for"
    );
    tokio::spawn(async move {
        if sender.send(mail).await.is_err() {
            tracing::warn!(
                account_id = account.0,
                "panel password change warning not handed over"
            );
        }
    });
}

// ---------------------------------------------------------------- handlers

/// The fields of a reset request. No `Debug`: personal data.
#[derive(Deserialize)]
pub(super) struct ForgotForm {
    name: String,
    email: String,
}

/// `?token=` of a link.
#[derive(Deserialize)]
pub(super) struct LinkQuery {
    token: String,
}

/// The new password, with the link's token. No `Debug`: it holds both.
#[derive(Deserialize)]
pub(super) struct ResetForm {
    token: String,
    new: String,
    again: String,
}

fn peer_of(peer: Peer) -> Option<IpAddr> {
    peer.map(|Extension(ConnectInfo(peer))| peer.ip())
}

pub(super) async fn forgot_page_get(headers: HeaderMap) -> Response {
    forgot_page(Lang::of_request(&headers), StatusCode::OK, None)
}

/// The same answer whether the account exists, has this address, or not.
pub(super) async fn forgot(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<ForgotForm>,
) -> Response {
    let lang = Lang::of_request(&headers);
    let Some(peer) = peer_of(peer) else {
        tracing::error!("panel reset request without the peer address");
        return unavailable(lang);
    };
    let Ok(Form(form)) = form else {
        return forgot_page(
            lang,
            StatusCode::BAD_REQUEST,
            Some(lang.of("Fill in both fields.", "İki alanı da doldur.")),
        );
    };
    let now = state.clock().now();
    if !state.recovery().may_ask(peer, now) {
        count_refused("panel_reset_requests");
        return too_many(lang);
    }
    let (name, email) = (form.name.trim(), form.email.trim());
    if valid_login_name(name) && is_good_email(email) {
        let inner = state.login.inner();
        match inner.accounts.find_by_login(name).await {
            Ok(Some(account))
                if account.status == super::auth::ACTIVE_STATUS
                    && account
                        .email
                        .as_deref()
                        .is_some_and(|own| own.eq_ignore_ascii_case(email))
                    && gm_networks::may_reset(inner, &account, peer) =>
            {
                send_link(&state, lang, account, now);
            }
            Ok(_) => tracing::info!(reason = "no_match", "panel reset mail not sent"),
            Err(error) => {
                tracing::error!(%error, "panel account lookup failed");
                return unavailable(lang);
            }
        }
    }
    told(
        lang,
        StatusCode::OK,
        true,
        lang.of(
            "If the account name and the e-mail address belong to one account, a mail with a link is on its way. The link works once, for one hour. Look in the spam folder too.",
            "Hesap adı ve e-posta adresi aynı hesaba aitse bağlantı içeren bir e-posta yola çıktı. Bağlantı bir saat boyunca, bir kez çalışır. İstenmeyen klasörüne de bak.",
        ),
    )
}

/// Keeps a new link of `account` and mails it in a task of its own.
fn send_link(state: &Arc<PanelState>, lang: Lang, account: AccountRow, now: Instant) {
    if !state.recovery().may_mail(account.id, now) {
        tracing::info!(
            account_id = account.id.0,
            "panel reset mail held back: too many for the account"
        );
        return;
    }
    let Some(to) = account.email.clone() else {
        return;
    };
    let token = state.draw();
    state
        .recovery()
        .issue(key_of(&token), OpenLink::new(&account, now), now);
    let link = format!("{}{}?token={token}", state.origin.as_str(), paths::RESET);
    let mail = reset_mail(lang, to, &account.login_name, &link);
    let (sender, id) = (Arc::clone(&state.mail), account.id);
    tracing::info!(account_id = id.0, "panel reset mail asked for");
    tokio::spawn(async move {
        if sender.send(mail).await.is_err() {
            tracing::warn!(account_id = id.0, "panel reset mail not handed over");
        }
    });
}

/// Opens the form of a mailed link.
pub(super) async fn reset_page(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    query: Result<Query<LinkQuery>, QueryRejection>,
) -> Response {
    let lang = Lang::of_request(&headers);
    let Some(peer) = peer_of(peer) else {
        tracing::error!("panel reset link without the peer address");
        return unavailable(lang);
    };
    let now = state.clock().now();
    let mut recovery = state.recovery();
    if recovery.has_to_wait(peer, now) {
        count_refused("panel_reset_links");
        return too_many(lang);
    }
    let Ok(Query(query)) = query else {
        recovery.count_wrong(peer, now);
        return wrong_link(lang);
    };
    if recovery.find(&key_of(&query.token), now).is_none() {
        recovery.count_wrong(peer, now);
        return wrong_link(lang);
    }
    drop(recovery);
    new_password_page(lang, &query.token, None)
}

/// Sets the new password of a mailed link.
pub(super) async fn reset(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<ResetForm>,
) -> Response {
    let lang = Lang::of_request(&headers);
    let Some(peer) = peer_of(peer) else {
        tracing::error!("panel reset without the peer address");
        return unavailable(lang);
    };
    let now = state.clock().now();
    if state.recovery().has_to_wait(peer, now) {
        count_refused("panel_reset_links");
        return too_many(lang);
    }
    let Ok(Form(form)) = form else {
        state.recovery().count_wrong(peer, now);
        return wrong_link(lang);
    };
    let key = key_of(&form.token);
    // Bound first: the lock must be free again in the `else`.
    let found = state.recovery().find(&key, now);
    let Some(link) = found else {
        state.recovery().count_wrong(peer, now);
        return wrong_link(lang);
    };
    let refused = if form.new != form.again {
        Some(Notice::NotTheSame)
    } else if !is_good_password(&form.new) {
        Some(Notice::BadPassword)
    } else {
        None
    };
    if let Some(notice) = refused {
        return new_password_page(lang, &form.token, Some(&notice.text(lang)));
    }
    // The account as it is now: closed, another password or a GM outside the GMs' networks, and the link
    // is worth nothing.
    let inner = state.login.inner();
    let account = match inner.accounts.find_by_login(&link.login_name).await {
        Ok(account) => account,
        Err(error) => {
            tracing::error!(%error, "panel account lookup failed");
            return unavailable(lang);
        }
    };
    let is_same = account.as_ref().is_some_and(|account| {
        account.id == link.account
            && account.status == super::auth::ACTIVE_STATUS
            && account.password_hash == link.password
            && gm_networks::may_reset(inner, account, peer)
    });
    if !is_same {
        state.recovery().end_account(link.account);
        tracing::info!(
            account_id = link.account.0,
            "panel reset link refused: the account changed"
        );
        return wrong_link(lang);
    }
    let new = match hashed(&state, &form.new).await {
        Ok(new) => new,
        Err(notice) => return new_password_page(lang, &form.token, Some(&notice.text(lang))),
    };
    // Used up before the change: a second sending of the form finds nothing.
    if state.recovery().take(&key, now).is_none() {
        return wrong_link(lang);
    }
    let id = link.account;
    let (email, login_name) = account
        .map(|owner| (owner.email, owner.login_name))
        .unwrap_or_default();
    match replace_password(&state, id, link.password, new).await {
        Ok(()) => {
            tracing::info!(account_id = id.0, "account password reset by e-mail");
            warn_of_password_change(&state, lang, id, email, &login_name, PasswordChange::ByMail);
            told(
                lang,
                StatusCode::OK,
                true,
                lang.of(
                    "Your account password was changed. Every login of this account has ended, in the game too. Log in with the new password.",
                    "Hesap şifren değiştirildi. Bu hesabın oyundaki ve paneldeki bütün oturumları kapatıldı. Yeni şifrenle giriş yap.",
                ),
            )
        }
        Err(PanelFailure::AccountGone) => wrong_link(lang),
        Err(PanelFailure::OutcomeUnknown) => told(
            lang,
            StatusCode::SERVICE_UNAVAILABLE,
            false,
            lang.of(
                "The change was not confirmed. Log in with the new password; if it is refused, the old one still holds.",
                "Değişiklik onaylanmadı. Yeni şifreyle giriş yap; kabul edilmezse eski şifre hâlâ geçerlidir.",
            ),
        ),
        Err(failure) => told(
            lang,
            StatusCode::SERVICE_UNAVAILABLE,
            false,
            &Notice::Failed(failure).text(lang),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: i64, at: Instant) -> OpenLink {
        OpenLink {
            account: AccountId(id),
            login_name: format!("name{id}"),
            password: PasswordHash::new(
                "$argon2id$v=19$m=19456,t=2,p=1$cGFuZWxwYW5lbA$Zmlyc3RmaXJzdGZpcnN0",
            )
            .unwrap(),
            issued: at,
        }
    }

    fn recovery(now: Instant) -> Recovery {
        Recovery::new(&Sources::default(), now)
    }

    #[test]
    fn a_link_lives_one_hour_and_once() {
        let start = Instant::now();
        let mut links = recovery(start);
        links.issue(key_of("a"), account(1, start), start);
        let almost = start + LINK_LIFETIME - Duration::from_secs(1);
        assert_eq!(links.find(&key_of("a"), almost), Some(account(1, start)));
        assert_eq!(links.take(&key_of("a"), almost), Some(account(1, start)));
        assert_eq!(links.take(&key_of("a"), almost), None, "used up");
        links.issue(key_of("b"), account(1, start), start);
        assert_eq!(
            links.find(&key_of("b"), start + LINK_LIFETIME),
            None,
            "too old"
        );
        assert!(links.links.is_empty(), "the old one is forgotten");
    }

    #[test]
    fn a_new_link_and_a_changed_password_end_the_old_ones() {
        let now = Instant::now();
        let mut links = recovery(now);
        links.issue(key_of("a"), account(1, now), now);
        links.issue(key_of("other"), account(2, now), now);
        links.issue(key_of("b"), account(1, now), now);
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
        let mut links = recovery(now);
        for n in 0..MAILS_PER_ACCOUNT {
            assert!(links.may_mail(AccountId(1), now), "mail {n}");
        }
        assert!(!links.may_mail(AccountId(1), now));
        assert!(links.may_mail(AccountId(2), now), "another account");
        assert!(links.may_mail(AccountId(1), now + MAIL_WINDOW));
    }

    #[test]
    fn the_key_is_the_sha256_of_the_token() {
        assert_eq!(
            key_of("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(key_of("abc").len(), 64, "vacuum guard");
    }
}
