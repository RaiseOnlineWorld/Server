//! The ticket window's pages: server-written HTML without any script, in Turkish (the default, as the shop's)
//! or English. Whatever does not come from this code (a message, a character's name) goes through
//! [`escape`]; the page token and the language are carried in every link and form.

use std::fmt::Write as _;

use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse as _, Response};
use ro_db::support_ticket::{
    BODY_MAX_CHARS, MESSAGES_PER_HOUR, OPEN_TICKETS_PER_ACCOUNT, TicketCategory, TicketError,
    TicketStatus, TicketSummary, TicketView,
};

use super::TicketPlace;
use crate::webshop::page::escape;
use crate::webshop::texts::Lang;

/// The pages' style file, under the place.
pub(super) const STYLES: &str = "style.css";

const STYLE_SHEET: &str = "body{font-family:sans-serif;background:#16181d;color:#e8e6e1;margin:0;padding:16px}\
a{color:#e0b85c}h1{font-size:20px;margin:0 0 12px}nav{margin-bottom:12px}nav a{margin-right:16px}\
table{border-collapse:collapse;width:100%}td,th{border-bottom:1px solid #333;padding:6px;text-align:left}\
.new{color:#7fd17f;font-weight:bold}.bad{background:#5a2020;padding:8px;margin-bottom:12px}\
.message{border:1px solid #333;padding:8px;margin-bottom:8px;white-space:pre-wrap}\
.gm{border-color:#e0b85c}.meta{color:#9a968e;font-size:12px}\
textarea{width:100%;min-height:120px;background:#0f1014;color:#e8e6e1}button,select{margin:6px 0}";

/// The style file.
pub(super) async fn styles() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "max-age=3600"),
        ],
        STYLE_SHEET,
    )
        .into_response()
}

/// `english` or `turkish`, after the page's language.
pub(super) fn say(lang: Lang, english: &'static str, turkish: &'static str) -> &'static str {
    match lang {
        Lang::English => english,
        Lang::Turkish => turkish,
    }
}

/// What a page of a session carries.
pub(super) struct Frame<'a> {
    lang: Lang,
    place: &'a TicketPlace,
    token: &'a str,
}

impl<'a> Frame<'a> {
    pub(super) fn new(lang: Lang, place: &'a TicketPlace, token: &'a str) -> Self {
        Self { lang, place, token }
    }

    fn say(&self, english: &'static str, turkish: &'static str) -> &'static str {
        say(self.lang, english, turkish)
    }

    /// A link to the page `page` of the place.
    fn link(&self, page: &str, id: Option<i64>) -> String {
        let id = id.map_or_else(String::new, |id| format!("&amp;id={id}"));
        format!(
            "{}?token={}&amp;lang={}{id}",
            escape(&self.place.path(page)),
            escape(self.token),
            self.lang.code()
        )
    }

    /// The hidden fields of every form.
    fn hidden(&self) -> String {
        format!(
            r#"<input type="hidden" name="token" value="{}"><input type="hidden" name="lang" value="{}">"#,
            escape(self.token),
            self.lang.code()
        )
    }
}

fn document(lang: Lang, styles: &str, main: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html lang="{}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{}</title><link rel="stylesheet" href="{}"></head><body>{main}</body></html>"#,
        lang.code(),
        say(lang, "Support", "Destek"),
        escape(styles),
    )
}

fn page(frame: &Frame<'_>, main: &str) -> Response {
    let nav = format!(
        r#"<nav><a href="{}">{}</a><a href="{}">{}</a></nav>"#,
        frame.link("", None),
        frame.say("My tickets", "Taleplerim"),
        frame.link("new", None),
        frame.say("New ticket", "Yeni talep"),
    );
    Html(document(
        frame.lang,
        &frame.place.path(STYLES),
        &format!("<h1>{}</h1>{nav}{main}", frame.say("Support", "Destek")),
    ))
    .into_response()
}

/// A page with only `text` and the status `status`.
pub(super) fn refusal(lang: Lang, status: StatusCode, text: &str) -> Response {
    let mut response = Html(document(
        lang,
        STYLES,
        &format!(r#"<p class="bad" role="alert">{}</p>"#, escape(text)),
    ))
    .into_response();
    *response.status_mut() = status;
    response
}

/// The text of a refusal by a limit or of a closed ticket.
pub(super) fn limit_text(lang: Lang, error: &TicketError) -> &'static str {
    match error {
        TicketError::TooManyOpen => say(
            lang,
            "You have 3 tickets that are not closed. Close one before you open another.",
            "Kapanmamış 3 talebin var. Yenisini açmadan önce birini kapat.",
        ),
        TicketError::TooManyMessages => say(
            lang,
            "You wrote 10 messages in the last hour. Try again later.",
            "Son bir saatte 10 mesaj yazdın. Daha sonra tekrar dene.",
        ),
        TicketError::Closed => say(
            lang,
            "This ticket is closed. Open a new one.",
            "Bu talep kapandı. Yeni bir talep aç.",
        ),
        TicketError::NotFound | TicketError::Db(_) => {
            say(lang, "That was not possible.", "Bu mümkün olmadı.")
        }
    }
}

/// The text of a message that is empty, too long or holds a control character.
pub(super) fn body_text(lang: Lang) -> &'static str {
    say(
        lang,
        "Write 1 to 2000 characters and choose a subject.",
        "1 ile 2000 karakter arası yaz ve bir konu seç.",
    )
}

fn category_name(lang: Lang, category: TicketCategory) -> &'static str {
    match category {
        TicketCategory::Account => say(lang, "Account", "Hesap"),
        TicketCategory::Items => say(lang, "Items and gold", "Eşya ve altın"),
        TicketCategory::Bug => say(lang, "Bug", "Hata"),
        TicketCategory::Player => say(lang, "Report a player", "Oyuncu şikâyeti"),
        TicketCategory::Other => say(lang, "Other", "Diğer"),
    }
}

fn status_name(lang: Lang, status: TicketStatus) -> &'static str {
    match status {
        TicketStatus::Open => say(lang, "Waiting for a GM", "GM bekleniyor"),
        TicketStatus::Answered => say(lang, "Answered", "Cevaplandı"),
        TicketStatus::Closed => say(lang, "Closed", "Kapandı"),
    }
}

fn when(at: jiff::Timestamp) -> String {
    format!("{} UTC", at.strftime("%Y-%m-%d %H:%M"))
}

/// The account's tickets.
pub(super) fn list(frame: &Frame<'_>, tickets: &[TicketSummary]) -> Response {
    if tickets.is_empty() {
        let main = format!(
            "<p>{}</p>",
            frame.say("You have no ticket.", "Hiç destek talebin yok.")
        );
        return page(frame, &main);
    }
    let mut rows = String::new();
    for ticket in tickets {
        let new = if ticket.player_unread {
            format!(r#" <span class="new">{}</span>"#, frame.say("New", "Yeni"))
        } else {
            String::new()
        };
        let _ = write!(
            rows,
            r#"<tr><td><a href="{}">#{}</a>{new}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            frame.link("view", Some(ticket.id)),
            ticket.id,
            category_name(frame.lang, ticket.category),
            status_name(frame.lang, ticket.status),
            when(ticket.updated_at),
        );
    }
    let main = format!(
        "<table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>{rows}</table>",
        frame.say("Ticket", "Talep"),
        frame.say("Subject", "Konu"),
        frame.say("State", "Durum"),
        frame.say("Last change", "Son değişiklik"),
    );
    page(frame, &main)
}

fn refused(text: Option<&str>) -> String {
    text.map_or_else(String::new, |text| {
        format!(r#"<p class="bad" role="alert">{}</p>"#, escape(text))
    })
}

/// The form of a new ticket, with a refusal and what was typed when it comes back.
pub(super) fn new_form(frame: &Frame<'_>, refusal: Option<&str>, typed: &str) -> Response {
    let mut options = String::new();
    for category in TicketCategory::ALL {
        let _ = write!(
            options,
            r#"<option value="{}">{}</option>"#,
            category.code(),
            category_name(frame.lang, category)
        );
    }
    let main = format!(
        r#"{}<form method="post" action="{}">{}<label>{}<br><select name="category" required>{options}</select></label><br><label>{}<br><textarea name="body" required maxlength="{BODY_MAX_CHARS}">{}</textarea></label><p class="meta">{}</p><button>{}</button></form>"#,
        refused(refusal),
        escape(&frame.place.path("new")),
        frame.hidden(),
        frame.say("Subject", "Konu"),
        frame.say("Your message", "Mesajın"),
        escape(typed),
        limits_note(frame.lang),
        frame.say("Send", "Gönder"),
    );
    page(frame, &main)
}

fn limits_note(lang: Lang) -> String {
    match lang {
        Lang::English => format!(
            "At most {OPEN_TICKETS_PER_ACCOUNT} tickets open at once and {MESSAGES_PER_HOUR} messages an hour. Never write a password."
        ),
        Lang::Turkish => format!(
            "Aynı anda en fazla {OPEN_TICKETS_PER_ACCOUNT} açık talep ve saatte {MESSAGES_PER_HOUR} mesaj. Asla şifre yazma."
        ),
    }
}

/// One ticket with its messages, the form of an answer and the close button; with a refusal and what was
/// typed when an answer comes back.
pub(super) fn view(
    frame: &Frame<'_>,
    ticket: &TicketView,
    refusal: Option<(&str, &str)>,
) -> Response {
    let summary = &ticket.summary;
    let mut main = format!(
        r#"<h2>#{} · {} · {}</h2>"#,
        summary.id,
        category_name(frame.lang, summary.category),
        status_name(frame.lang, summary.status),
    );
    for message in &ticket.messages {
        let (class, who) = if message.from_gm {
            (" gm", frame.say("GM", "GM"))
        } else {
            ("", frame.say("You", "Sen"))
        };
        let _ = write!(
            main,
            r#"<div class="message{class}"><div class="meta">{who} · {}</div>{}</div>"#,
            when(message.written_at),
            escape(&message.body),
        );
    }
    let (refusal, typed) = refusal.unwrap_or_default();
    main.push_str(&refused((!refusal.is_empty()).then_some(refusal)));
    if summary.status != TicketStatus::Closed {
        let id = format!(r#"<input type="hidden" name="id" value="{}">"#, summary.id);
        let _ = write!(
            main,
            r#"<form method="post" action="{}">{}{id}<label>{}<br><textarea name="body" required maxlength="{BODY_MAX_CHARS}">{}</textarea></label><button>{}</button></form><form method="post" action="{}">{}{id}<button>{}</button></form>"#,
            escape(&frame.place.path("reply")),
            frame.hidden(),
            frame.say("Write again", "Tekrar yaz"),
            escape(typed),
            frame.say("Send", "Gönder"),
            escape(&frame.place.path("close")),
            frame.hidden(),
            frame.say("Close the ticket", "Talebi kapat"),
        );
    }
    page(frame, &main)
}
