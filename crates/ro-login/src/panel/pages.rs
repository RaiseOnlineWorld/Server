//! The panel's pages: our own plain design, server-written HTML without any script. Every text that
//! comes from outside the code (names, messages, products) goes through [`escape`]; the tests hold that
//! with a hostile name in every place.

use std::fmt::Write as _;

use axum::response::{Html, IntoResponse as _, Response};
use jiff::Timestamp;
use ro_db::{
    AccountEventKind, AccountEventRow, AccountPremium, OrderState, PanelAccount, PanelOrder,
    SealReset,
};
use ro_protocol::enums::{CashShopCurrency, EPremiumType};

use super::lang::Lang;
use super::notice::Notice;
use super::{MAX_PASSWORD_BYTES, MIN_PASSWORD_CHARS, STYLES_PATH, paths};
use crate::webshop::page::escape;

/// The panel's styles, a file of their own: the pages allow no style and no script inside them.
pub(super) const STYLES: &str = "\
:root{color-scheme:light dark}\
*{box-sizing:border-box}\
body{margin:0;font:16px/1.5 system-ui,sans-serif;background:#f4f5f7;color:#1c2330}\
header,main,footer{max-width:60rem;margin:0 auto;padding:1rem}\
header{display:flex;flex-wrap:wrap;gap:1rem;align-items:center;justify-content:space-between}\
h1{font-size:1.3rem;margin:0}h2{font-size:1.1rem;margin:0 0 .75rem}\
nav{display:flex;flex-wrap:wrap;gap:.25rem 1rem;align-items:center}\
nav a[aria-current]{font-weight:700;text-decoration:none}\
section{background:#fff;border:1px solid #d5d9e0;border-radius:.5rem;padding:1rem;margin:0 0 1rem;overflow-x:auto}\
table{border-collapse:collapse;width:100%}th,td{text-align:left;padding:.4rem .6rem;border-bottom:1px solid #d5d9e0;vertical-align:top}\
label{display:block;margin:.6rem 0 .2rem}\
input:not([type=checkbox]){width:100%;max-width:22rem;padding:.5rem;font:inherit;border:1px solid #8a93a3;border-radius:.3rem}\
button{font:inherit;padding:.5rem 1rem;margin-top:.8rem;border:1px solid #274b8f;border-radius:.3rem;background:#274b8f;color:#fff;cursor:pointer}\
button.plain{background:none;color:inherit;border-color:#8a93a3;margin:0;padding:.2rem .6rem}\
a{color:#274b8f}.note{color:#5a6474}.good,.bad,.alarm{border-left:.4rem solid}\
.good{border-left-color:#22794a}.bad{border-left-color:#b3261e}.alarm{border-left-color:#c77700}\
blockquote{margin:.3rem 0 0;padding-left:.6rem;border-left:2px solid #8a93a3;overflow-wrap:anywhere}\
@media(prefers-color-scheme:dark){body{background:#14171c;color:#e4e7ec}section{background:#1d2127;border-color:#3a414c}\
th,td{border-color:#3a414c}a{color:#9dbcf5}.note{color:#a3acba}input:not([type=checkbox]){background:#14171c;color:inherit}}";

/// What every page of a session carries.
pub(super) struct Frame<'a> {
    pub(super) lang: Lang,
    pub(super) login_name: &'a str,
    /// The token of the session's forms.
    pub(super) csrf: &'a str,
    pub(super) reset: SealReset,
    pub(super) notice: Option<Notice>,
}

/// The pages of the menu: path, English and Turkish name.
const MENU: [(&str, &str, &str); 6] = [
    (paths::OVERVIEW, "Overview", "Genel bakış"),
    (paths::ORDERS, "Orders", "Siparişler"),
    (paths::GIFTS, "Gifts", "Hediyeler"),
    (paths::TRANSFER, "Transfer", "Aktarım"),
    (paths::SECURITY, "Passwords", "Şifreler"),
    (paths::HISTORY, "History", "Geçmiş"),
];

pub(super) fn document(lang: Lang, title: &str, header: &str, main: &str) -> Response {
    let (other, other_name) = match lang {
        Lang::En => ("tr", "Türkçe"),
        Lang::Tr => ("en", "English"),
    };
    Html(format!(
        r#"<!DOCTYPE html>
<html lang="{code}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title><link rel="stylesheet" href="{STYLES_PATH}"></head><body>
<header><h1>{name}</h1>{header}</header>
<main>{main}</main>
<footer class="note"><a href="{language}/{other}" lang="{other}">{other_name}</a></footer>
</body></html>"#,
        code = lang.code(),
        title = escape(title),
        name = lang.of("My account", "Hesabım"),
        language = paths::LANGUAGE,
    ))
    .into_response()
}

fn notice_box(lang: Lang, notice: Notice) -> String {
    let class = if notice.is_good() { "good" } else { "bad" };
    format!(
        r#"<section class="{class}" role="status">{}</section>"#,
        escape(&notice.text(lang))
    )
}

/// A form of a session: `inner` between its token and its button.
pub(super) fn form(frame: &Frame<'_>, action: &str, inner: &str, button: &str) -> String {
    format!(
        r#"<form method="post" action="{action}"><input type="hidden" name="csrf" value="{csrf}">{inner}<button>{button}</button></form>"#,
        csrf = escape(frame.csrf),
    )
}

/// A password field; `kind` is its `autocomplete`.
pub(super) fn password_field(name: &str, label: &str, kind: &str) -> String {
    format!(
        r#"<label>{label}<br><input name="{name}" type="password" required autocomplete="{kind}" maxlength="{MAX_PASSWORD_BYTES}"></label>"#
    )
}

/// A field for the item protection password.
fn seal_field(name: &str, label: &str, digits: u8) -> String {
    format!(
        r#"<label>{label}<br><input name="{name}" type="password" required autocomplete="off" inputmode="numeric" pattern="[0-9]{{4,{digits}}}" maxlength="{digits}"></label>"#
    )
}

/// The page of a session, with the warning about a running reset above everything.
pub(super) fn page(frame: &Frame<'_>, path: &str, main: &str) -> Response {
    let lang = frame.lang;
    let mut nav = String::from("<nav>");
    let mut title = "";
    for (to, en, tr) in MENU {
        let name = lang.of(en, tr);
        let current = if to == path {
            title = name;
            r#" aria-current="page""#
        } else {
            ""
        };
        let _ = write!(nav, r#"<a href="{to}"{current}>{name}</a>"#);
    }
    let _ = write!(
        nav,
        r#"<form method="post" action="{}"><input type="hidden" name="csrf" value="{}"><button class="plain">{} ({})</button></form></nav>"#,
        paths::LOGOUT,
        escape(frame.csrf),
        lang.of("Log out", "Çıkış yap"),
        escape(frame.login_name),
    );
    let mut body = String::new();
    if let Some(notice) = frame.notice {
        body.push_str(&notice_box(lang, notice));
    }
    body.push_str(&reset_alarm(frame));
    body.push_str(main);
    document(lang, title, &nav, &body)
}

/// The warning every page shows while a reset of the protection password runs, with its one click.
fn reset_alarm(frame: &Frame<'_>) -> String {
    let lang = frame.lang;
    let when = match frame.reset {
        SealReset::Waits(opens) => format!(
            "{} {}.",
            lang.of(
                "A new one can be set from",
                "Yeni şifre şu andan itibaren belirlenebilir:"
            ),
            lang.time(opens)
        ),
        SealReset::Open(until) => format!(
            "{} {}.",
            lang.of(
                "A new one can be set now, until",
                "Yeni şifre şimdi belirlenebilir, son zaman:"
            ),
            lang.time(until)
        ),
        SealReset::None | SealReset::Barred(_) => return String::new(),
    };
    format!(
        r#"<section class="alarm" role="alert"><h2>{title}</h2><p>{when}</p><p>{warning}</p>{stop}</section>"#,
        title = lang.of(
            "Somebody asked to reset the item protection password of this account",
            "Bu hesabın eşya koruma şifresinin sıfırlanması istendi"
        ),
        warning = lang.of(
            "If it was not you, stop it and change your account password at once: somebody knows it.",
            "Bunu sen istemediysen durdur ve hesap şifreni hemen değiştir: birisi onu biliyor."
        ),
        stop = form(
            frame,
            paths::RESET_STOP,
            "",
            lang.of("Stop the reset", "Sıfırlamayı durdur")
        ),
    )
}

/// The login page.
pub(super) fn login(lang: Lang, notice: Option<&str>) -> Response {
    let told = notice.map_or_else(String::new, |text| {
        format!(
            r#"<section class="bad" role="alert">{}</section>"#,
            escape(text)
        )
    });
    let main = format!(
        r#"{told}<section><h2>{title}</h2><p class="note">{note}</p><form method="post" action="{action}">
<label>{name}<br><input name="name" required autocomplete="username" maxlength="32"></label>
{password}<button>{button}</button></form>
<p><a href="{forgot}">{forgot_text}</a> · <a href="{register}">{register_text}</a></p></section>"#,
        title = lang.of("Log in", "Giriş yap"),
        note = lang.of(
            "Use the account name and password you use in the game.",
            "Oyunda kullandığın hesap adını ve şifreyi kullan."
        ),
        action = paths::LOGIN,
        name = lang.of("Account name", "Hesap adı"),
        password = password_field("password", lang.of("Password", "Şifre"), "current-password"),
        button = lang.of("Log in", "Giriş yap"),
        forgot = paths::FORGOT,
        forgot_text = lang.of("Forgot your password?", "Şifreni mi unuttun?"),
        register = paths::REGISTER,
        register_text = lang.of("Create an account", "Hesap oluştur"),
    );
    document(lang, lang.of("Log in", "Giriş yap"), "", &main)
}

/// A page of one sentence for a request that gets no other answer.
pub(super) fn plain(lang: Lang, text: &str) -> Response {
    let main = format!(
        r#"<section class="bad" role="alert"><p>{}</p><p><a href="{}">{}</a></p></section>"#,
        escape(text),
        paths::OVERVIEW,
        lang.of("Back", "Geri")
    );
    document(lang, lang.of("My account", "Hesabım"), "", &main)
}

/// `number` with a thin space between the thousands.
fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = String::new();
    if number < 0 {
        text.push('-');
    }
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && digits.len().saturating_sub(at).is_multiple_of(3) {
            text.push('\u{202f}');
        }
        text.push(digit);
    }
    text
}

fn premium_name(kind: i16) -> &'static str {
    match u8::try_from(kind)
        .ok()
        .and_then(|k| EPremiumType::try_from(k).ok())
    {
        Some(EPremiumType::ElitePremium) => "Elite Premium",
        Some(EPremiumType::RoyalPremium) => "Royal Premium",
        Some(EPremiumType::FarmPremium) => "Farm Premium",
        Some(EPremiumType::XpPremium) => "XP Premium",
        Some(EPremiumType::BattlePremium) => "Battle Premium",
        Some(EPremiumType::CraftPremium) => "Craft Premium",
        Some(EPremiumType::None) | None => "Premium",
    }
}

fn premium_rows(lang: Lang, premiums: &[AccountPremium], now: Timestamp) -> String {
    let mut rows = String::new();
    for premium in premiums.iter().filter(|p| p.expires_at > now) {
        let _ = write!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            premium_name(premium.premium_type),
            lang.time(premium.expires_at),
            if premium.is_active {
                lang.of("in use", "kullanımda")
            } else {
                ""
            }
        );
    }
    rows
}

/// The overview: Rise Cash, characters, premiums.
pub(super) fn overview(frame: &Frame<'_>, account: &PanelAccount, now: Timestamp) -> Response {
    let lang = frame.lang;
    let mut characters = String::new();
    for c in &account.characters {
        let _ = write!(
            characters,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape(&c.name),
            c.level,
            grouped(c.gold),
            grouped(i64::from(c.action_points)),
        );
    }
    let premiums = premium_rows(lang, &account.premiums, now);
    let none = |rows: String, columns: u8, text: &str| {
        if rows.is_empty() {
            format!(r#"<tr><td colspan="{columns}">{text}</td></tr>"#)
        } else {
            rows
        }
    };
    let main = format!(
        r"<section><h2>Rise Cash</h2><p>{cash}</p></section>
<section><h2>{characters_title}</h2><table><thead><tr><th>{name}</th><th>{level}</th><th>{gold}</th><th>{points}</th></tr></thead><tbody>{characters}</tbody></table>
<p class=note>{saved}</p></section>
<section><h2>Premium</h2><table><thead><tr><th>{kind}</th><th>{ends}</th><th></th></tr></thead><tbody>{premiums}</tbody></table></section>",
        cash = grouped(account.cash),
        characters_title = lang.of("Characters", "Karakterler"),
        name = lang.of("Name", "Ad"),
        level = lang.of("Level", "Seviye"),
        gold = lang.of("Gold", "Altın"),
        points = "Action Points",
        characters = none(
            characters,
            4,
            lang.of("No character yet.", "Henüz karakter yok.")
        ),
        saved = lang.of(
            "As last saved. A character in the game is saved about once a minute.",
            "Son kaydedilen değerler. Oyundaki karakter yaklaşık dakikada bir kaydedilir."
        ),
        kind = lang.of("Kind", "Tür"),
        ends = lang.of("Ends", "Bitiş"),
        premiums = none(
            premiums,
            3,
            lang.of("No premium runs.", "Aktif premium yok.")
        ),
    );
    page(frame, paths::OVERVIEW, &main)
}

fn currency_name(currency: i16) -> &'static str {
    match u8::try_from(currency)
        .ok()
        .and_then(|c| CashShopCurrency::try_from(c).ok())
    {
        Some(CashShopCurrency::RiseCash) => "Rise Cash",
        Some(CashShopCurrency::ActionPoint) => "Action Points",
        Some(CashShopCurrency::Coin) => "Gold",
        None => "",
    }
}

/// Who gave or got a gift, and its message in an element of its own.
fn gift_note(lang: Lang, order: &PanelOrder) -> String {
    let Some(gift) = &order.gift else {
        return String::new();
    };
    let mut note = format!(
        r#"<div class="note">{} {}</div>"#,
        if gift.sent {
            lang.of("Gift to", "Hediye, alan:")
        } else {
            lang.of("Gift from", "Hediye, gönderen:")
        },
        escape(&gift.character)
    );
    if let Some(message) = &gift.message {
        let _ = write!(note, "<blockquote>{}</blockquote>", escape(message));
    }
    note
}

/// Where the order stands, as this account may know it: the giver is not told whether a gift was
/// taken, only that it came back.
fn order_state(lang: Lang, order: &PanelOrder) -> &'static str {
    let is_given = order.gift.as_ref().is_some_and(|gift| gift.sent);
    match order.state {
        OrderState::Refused if is_given => lang.of(
            "Refused, Rise Cash returned",
            "Reddedildi, Rise Cash geri verildi",
        ),
        OrderState::Refused => lang.of("Refused", "Reddedildi"),
        _ if is_given => lang.of("Given", "Gönderildi"),
        OrderState::Waiting => lang.of("Waits in the orders box", "Sipariş kutusunda bekliyor"),
        OrderState::Delivered => lang.of("Sent into the game", "Oyuna gönderildi"),
    }
}

/// Page `number` (from 0) of the orders.
pub(super) fn orders(
    frame: &Frame<'_>,
    orders: &[PanelOrder],
    number: u16,
    is_more: bool,
) -> Response {
    let lang = frame.lang;
    let mut rows = String::new();
    for order in orders {
        // The recipient of a gift is not told what it cost.
        let is_received = order.gift.as_ref().is_some_and(|gift| !gift.sent);
        let price = if is_received {
            String::new()
        } else {
            format!("{} {}", grouped(order.price), currency_name(order.currency))
        };
        let _ = write!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}{}</td><td>{price}</td><td>{}</td></tr>",
            order.order,
            lang.time(order.ordered_at),
            escape(&order.product),
            gift_note(lang, order),
            order_state(lang, order),
        );
    }
    if rows.is_empty() {
        rows = format!(
            r#"<tr><td colspan="5">{}</td></tr>"#,
            lang.of("No orders here.", "Burada sipariş yok.")
        );
    }
    let mut turn = String::new();
    if let Some(newer) = number.checked_sub(1) {
        let _ = write!(
            turn,
            r#"<a href="{}?page={newer}">{}</a> "#,
            paths::ORDERS,
            lang.of("Newer", "Daha yeni")
        );
    }
    if is_more && let Some(older) = number.checked_add(1) {
        let _ = write!(
            turn,
            r#"<a href="{}?page={older}">{}</a>"#,
            paths::ORDERS,
            lang.of("Older", "Daha eski")
        );
    }
    let main = format!(
        "<section><h2>{title}</h2><table><thead><tr><th>{number}</th><th>{bought}</th><th>{product}</th><th>{price}</th><th>{state}</th></tr></thead><tbody>{rows}</tbody></table><p>{turn}</p></section>",
        title = lang.of("Web shop orders", "Web mağaza siparişleri"),
        number = lang.of("Number", "Numara"),
        bought = lang.of("Bought", "Tarih"),
        product = lang.of("Product", "Ürün"),
        price = lang.of("Price", "Fiyat"),
        state = lang.of("State", "Durum"),
    );
    page(frame, paths::ORDERS, &main)
}

/// The gifts that wait, each with its refusal.
pub(super) fn gifts(frame: &Frame<'_>, gifts: &[PanelOrder], is_more: bool) -> Response {
    let lang = frame.lang;
    let mut rows = String::new();
    for order in gifts {
        let sure = format!(
            r#"<input type="hidden" name="order" value="{order}"><label><input type="checkbox" name="sure" value="1" required> {sure}</label>"#,
            order = order.order,
            sure = lang.of(
                "I do not want this gift. This cannot be undone.",
                "Bu hediyeyi istemiyorum. Bu geri alınamaz."
            ),
        );
        let _ = write!(
            rows,
            "<tr><td>{}</td><td>{}{}</td><td>{}</td></tr>",
            lang.time(order.ordered_at),
            escape(&order.product),
            gift_note(lang, order),
            form(
                frame,
                paths::GIFT_REFUSE,
                &sure,
                lang.of("Refuse", "Reddet")
            ),
        );
    }
    if rows.is_empty() {
        rows = format!(
            r#"<tr><td colspan="3">{}</td></tr>"#,
            lang.of("No gift waits for you.", "Bekleyen hediye yok.")
        );
    }
    let more = if is_more {
        lang.of(
            "There are more. They appear here once these are taken or refused.",
            "Başka hediyeler de var. Bunlar alınınca veya reddedilince burada görünür.",
        )
    } else {
        ""
    };
    let main = format!(
        r#"<section><h2>{title}</h2><p class="note">{note}</p><table><tbody>{rows}</tbody></table><p>{more}</p></section>"#,
        title = lang.of("Gifts that wait for you", "Seni bekleyen hediyeler"),
        note = lang.of(
            "Take a gift in the game: open the shop, then Orders. If you refuse it, the giver gets the Rise Cash back.",
            "Hediyeyi oyunda al: mağazayı aç, sonra Orders. Reddedersen Rise Cash gönderene geri verilir."
        ),
    );
    page(frame, paths::GIFTS, &main)
}

/// The three fields of a changed account password.
fn account_password_section(frame: &Frame<'_>) -> String {
    let lang = frame.lang;
    let fields = [
        password_field(
            "present",
            lang.of("Present password", "Şu anki şifre"),
            "current-password",
        ),
        password_field("new", lang.of("New password", "Yeni şifre"), "new-password"),
        password_field(
            "again",
            lang.of("New password again", "Yeni şifre tekrar"),
            "new-password",
        ),
    ]
    .concat();
    format!(
        r#"<section><h2>{title}</h2><p class="note">{MIN_PASSWORD_CHARS}–{MAX_PASSWORD_BYTES} {characters}. {ends}</p>{form}</section>"#,
        title = lang.of("Account password", "Hesap şifresi"),
        characters = lang.of("characters", "karakter"),
        ends = lang.of(
            "Every other login of this account ends, and a character in the game is disconnected.",
            "Bu hesabın diğer bütün oturumları kapanır, oyundaki karakterin bağlantısı kesilir."
        ),
        form = form(
            frame,
            paths::PASSWORD,
            &fields,
            lang.of("Change the account password", "Hesap şifresini değiştir")
        ),
    )
}

/// The two fields of a new protection password.
fn new_seal_fields(lang: Lang) -> String {
    [
        seal_field(
            "new",
            lang.of("New protection password", "Yeni koruma şifresi"),
            9,
        ),
        seal_field(
            "again",
            lang.of(
                "New protection password again",
                "Yeni koruma şifresi tekrar",
            ),
            9,
        ),
    ]
    .concat()
}

/// The part for a forgotten protection password, as its reset stands.
fn reset_section(frame: &Frame<'_>) -> String {
    let lang = frame.lang;
    let present = password_field(
        "present",
        lang.of("Account password", "Hesap şifresi"),
        "current-password",
    );
    let inner = match frame.reset {
        SealReset::None => format!(
            "<p>{}</p>{}",
            lang.of(
                "You can ask for a reset. After 72 hours you set a new one here, within seven days. Until then every login of this account, in the game and here, is told about it and can stop it.",
                "Sıfırlama isteyebilirsin. 72 saat sonra yedi gün içinde burada yeni şifre belirlersin. O zamana kadar bu hesaba her girişte, oyunda ve burada, bu istek bildirilir ve durdurulabilir."
            ),
            form(
                frame,
                paths::RESET_REQUEST,
                &present,
                lang.of("Ask for the reset", "Sıfırlama iste")
            )
        ),
        SealReset::Waits(opens) => format!(
            "<p>{} {}.</p>",
            lang.of("The reset runs. Come back after", "Sıfırlama sürüyor. Şu zamandan sonra tekrar gel:"),
            lang.time(opens)
        ),
        SealReset::Barred(until) => format!(
            "<p>{} {}.</p>",
            lang.of(
                "The account password was changed a short time ago. To protect the account, a reset can be asked for only from",
                "Hesap şifresi kısa süre önce değiştirildi. Hesabı korumak için sıfırlama ancak şu zamandan sonra istenebilir:"
            ),
            lang.time(until)
        ),
        SealReset::Open(until) => format!(
            "<p>{} {}.</p>{}",
            lang.of("Set the new one now, until", "Yeni şifreyi şimdi belirle, son zaman:"),
            lang.time(until),
            form(
                frame,
                paths::RESET_FINISH,
                &[present, new_seal_fields(lang)].concat(),
                lang.of("Set the new protection password", "Yeni koruma şifresini belirle")
            )
        ),
    };
    format!(
        "<section><h2>{}</h2>{inner}</section>",
        lang.of(
            "Forgotten item protection password",
            "Unutulan eşya koruma şifresi"
        )
    )
}

/// The passwords, and the e-mail address while the account has none (K309 (4)).
pub(super) fn security(
    frame: &Frame<'_>,
    has_seal_password: bool,
    has_email: bool,
    two_factor: &super::two_factor::Shown,
) -> Response {
    let lang = frame.lang;
    let title = lang.of("Item protection password", "Eşya koruma şifresi");
    let mut main = account_password_section(frame);
    main.push_str(&super::email::section(frame, has_email));
    if has_seal_password {
        let fields = [
            // The old one may be typed with the extra digit of the game's window (K194).
            seal_field(
                "old",
                lang.of("Old protection password", "Eski koruma şifresi"),
                10,
            ),
            new_seal_fields(lang),
        ]
        .concat();
        let _ = write!(
            main,
            r#"<section><h2>{title}</h2><p class="note">{}</p>{}</section>"#,
            lang.of(
                "4 to 9 digits. It locks and unlocks your items in the game. Wrong attempts here and in the game count together.",
                "4 ile 9 rakam. Oyunda eşyalarını kilitler ve açar. Buradaki ve oyundaki yanlış denemeler birlikte sayılır."
            ),
            form(
                frame,
                paths::SEAL_PASSWORD,
                &fields,
                lang.of("Change the protection password", "Koruma şifresini değiştir")
            )
        );
        main.push_str(&reset_section(frame));
    } else {
        let _ = write!(
            main,
            "<section><h2>{title}</h2><p>{}</p></section>",
            lang.of(
                "This account has none yet. It is created in the game when you protect your first item.",
                "Bu hesabın henüz koruma şifresi yok. Oyunda ilk eşyanı koruduğunda oluşturulur."
            )
        );
    }
    main.push_str(&super::two_factor::section(frame, two_factor));
    page(frame, paths::SECURITY, &main)
}

fn event_text(lang: Lang, kind: AccountEventKind) -> &'static str {
    match kind {
        AccountEventKind::GameLogin => lang.of("Login in the game", "Oyuna giriş"),
        AccountEventKind::PanelLogin => lang.of("Login on this page", "Bu sayfaya giriş"),
        AccountEventKind::PasswordChanged => {
            lang.of("Account password changed", "Hesap şifresi değiştirildi")
        }
        AccountEventKind::SealPasswordChanged => lang.of(
            "Item protection password changed",
            "Eşya koruma şifresi değiştirildi",
        ),
        AccountEventKind::SealResetRequested => lang.of(
            "Reset of the item protection password requested",
            "Eşya koruma şifresinin sıfırlanması istendi",
        ),
        AccountEventKind::SealResetStopped => lang.of("Reset stopped", "Sıfırlama durduruldu"),
        AccountEventKind::SealResetDone => lang.of(
            "New item protection password set after a reset",
            "Sıfırlamadan sonra yeni eşya koruma şifresi belirlendi",
        ),
        AccountEventKind::GiftRefused => lang.of("Gift refused", "Hediye reddedildi"),
        AccountEventKind::CharacterGiven => lang.of(
            "Transfer code created for a character",
            "Bir karakter için aktarım kodu oluşturuldu",
        ),
        AccountEventKind::CharacterTakenBack => {
            lang.of("Character taken back", "Karakter geri alındı")
        }
        AccountEventKind::CharacterLeft => lang.of(
            "Character went to another account",
            "Karakter başka bir hesaba geçti",
        ),
        AccountEventKind::CharacterCame => lang.of(
            "Character came from another account",
            "Başka bir hesaptan karakter geldi",
        ),
        AccountEventKind::TwoFactorSetupStarted => lang.of(
            "Setup of two-factor authentication started",
            "İki aşamalı doğrulama kurulumu başlatıldı",
        ),
        AccountEventKind::TwoFactorEnabled => lang.of(
            "Two-factor authentication switched on",
            "İki aşamalı doğrulama açıldı",
        ),
        AccountEventKind::TwoFactorDisabled => lang.of(
            "Two-factor authentication switched off",
            "İki aşamalı doğrulama kapatıldı",
        ),
        // The query leaves the others out (`AccountEventKind::FOR_OWNER`).
        _ => "",
    }
}

/// The logins and changes of the account.
pub(super) fn history(frame: &Frame<'_>, events: &[AccountEventRow]) -> Response {
    let lang = frame.lang;
    let mut rows = String::new();
    for event in events {
        // A login with the first two parts of its address (K300 (3)).
        let from = event
            .from
            .map(|prefix| format!(" ({prefix})"))
            .unwrap_or_default();
        let _ = write!(
            rows,
            "<tr><td>{}</td><td>{}{from}</td></tr>",
            lang.time(event.at),
            event_text(lang, event.kind)
        );
    }
    let main = format!(
        r#"<section><h2>{}</h2><p class="note">{}</p><table><tbody>{rows}</tbody></table></section>"#,
        lang.of("Logins and changes", "Girişler ve değişiklikler"),
        lang.of(
            "The newest 100. If a login was not yours, change your account password.",
            "En yeni 100 kayıt. Sana ait olmayan bir giriş varsa hesap şifreni değiştir."
        ),
    );
    page(frame, paths::HISTORY, &main)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_by_thousands() {
        for (number, text) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1\u{202f}000"),
            (-1_234_567, "-1\u{202f}234\u{202f}567"),
        ] {
            assert_eq!(grouped(number), text);
        }
    }

    #[test]
    fn every_event_of_the_owner_has_a_text_in_both_languages() {
        for kind in AccountEventKind::FOR_OWNER {
            assert!(!event_text(Lang::En, kind).is_empty(), "{kind:?}");
            assert!(!event_text(Lang::Tr, kind).is_empty(), "{kind:?}");
        }
    }
}
