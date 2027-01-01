//! The page of the Export Character Scroll (K245 (1), Phase 8): the owner of a character gets a single-use code for
//! it, and the owner of another account enters that code. No window of the client is known for it
//! (`CreateNftCharter` and its fields are not resolved), so this page is the only way; the code is shown on it once,
//! and its owner hands it on by himself.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use ro_db::character_export::{CODE_HOURS, CODE_LETTERS, ExportCode, OpenExport, OwnCharacter};
use ro_util::{AccountId, CharacterId};
use serde::Deserialize;

use super::handlers::{Away, Peer, Posted, SessionForm, Shared, Visit, posted, proven, to_its_end};
use super::notice::Notice;
use super::pages::{Frame, form, page, password_field};
use super::{PanelState, paths};
use crate::webshop::page::escape;

/// Wrong codes of an account within [`WRONG_FOR`] before it has to wait. Guessed. The code itself cannot be found by
/// trying; this keeps the log and the database quiet.
const MOST_WRONG: u32 = 5;
/// How long a wrong code counts. Guessed.
const WRONG_FOR: Duration = Duration::from_secs(3_600);

/// The wrong codes of the last hour, by account.
#[derive(Debug, Default)]
pub(super) struct WrongCodes(HashMap<AccountId, (u32, Instant)>);

impl WrongCodes {
    /// Whether `account` has to wait at `now`.
    pub(super) fn has_to_wait(&mut self, account: AccountId, now: Instant) -> bool {
        self.0
            .retain(|_, (_, since)| now.saturating_duration_since(*since) < WRONG_FOR);
        self.0
            .get(&account)
            .is_some_and(|(wrong, _)| *wrong >= MOST_WRONG)
    }

    /// `account` entered a wrong code at `now`: the hour begins with its first one.
    pub(super) fn count(&mut self, account: AccountId, now: Instant) {
        let entry = self.0.entry(account).or_insert((0, now));
        entry.0 = entry.0.saturating_add(1);
    }
}

/// The form that gives a character away.
#[derive(Deserialize)]
pub(super) struct GiveForm {
    csrf: String,
    character: i64,
    present: String,
    #[serde(default)]
    sure: String,
}

/// The form that takes one back.
#[derive(Deserialize)]
pub(super) struct TakeBackForm {
    csrf: String,
    character: i64,
}

/// The form with a code.
#[derive(Deserialize)]
pub(super) struct TakeForm {
    csrf: String,
    code: String,
}

impl SessionForm for GiveForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

impl SessionForm for TakeBackForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

impl SessionForm for TakeForm {
    fn csrf(&self) -> &str {
        &self.csrf
    }
}

pub(super) async fn show(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers)?;
    let (own, open) = state
        .gateway
        .transfers(visit.session.account)
        .await
        .map_err(|failure| visit.failed(&state, failure))?;
    visit
        .show(&state, |frame| transfers(frame, &own, &open))
        .await
}

pub(super) async fn give(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<GiveForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let back = |notice| Ok(visit.back(&state, paths::TRANSFER, notice));
    if form.sure != "1" {
        return back(Notice::NotConfirmed);
    }
    // Whoever found an open browser must not give the characters away.
    if let Err(notice) = proven(&state, &visit, peer, &form.present).await {
        return back(notice);
    }
    let code = ExportCode::of_random(random_letters(&state));
    let (account, character) = (visit.session.account, CharacterId(form.character));
    let (giving, given) = (Arc::clone(&state), code.clone());
    let done = to_its_end(async move {
        giving
            .gateway
            .give_character(account, character, given)
            .await
    })
    .await;
    match done {
        Ok(()) => {
            tracing::info!(
                account_id = account.0,
                character_id = character.0,
                "a character was given away under a code"
            );
            visit
                .show(&state, |frame| code_page(frame, &code.shown()))
                .await
        }
        Err(failure) => back(Notice::Failed(failure)),
    }
}

pub(super) async fn take_back(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted<TakeBackForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let (account, character) = (visit.session.account, CharacterId(form.character));
    let taking = Arc::clone(&state);
    let done =
        to_its_end(async move { taking.gateway.take_back_character(account, character).await })
            .await;
    let notice = done.map_or_else(Notice::Failed, |()| Notice::CharacterBack);
    Ok(visit.back(&state, paths::TRANSFER, notice))
}

pub(super) async fn take(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted<TakeForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let account = visit.session.account;
    let now = state.clock().now();
    let codes = || state.codes.lock().unwrap_or_else(PoisonError::into_inner);
    if codes().has_to_wait(account, now) {
        return Ok(visit.back(&state, paths::TRANSFER, Notice::CodeWait));
    }
    let notice = match ExportCode::read(&form.code) {
        None => Notice::WrongCode,
        Some(code) => {
            let taking = Arc::clone(&state);
            let done =
                to_its_end(async move { taking.gateway.take_character(account, code).await }).await;
            match done {
                Ok(()) => {
                    tracing::info!(account_id = account.0, "a character came to the account");
                    Notice::CharacterCame
                }
                Err(failure) if failure.is_wrong_code() => Notice::WrongCode,
                Err(failure) => Notice::Failed(failure),
            }
        }
    };
    if notice == Notice::WrongCode {
        codes().count(account, now);
        // Never what was typed: it may be somebody's code with one wrong letter.
        tracing::warn!(account_id = account.0, "wrong transfer code");
    }
    Ok(visit.back(&state, paths::TRANSFER, notice))
}

fn random_letters(state: &PanelState) -> [u8; CODE_LETTERS] {
    let mut bytes = [0_u8; CODE_LETTERS];
    state
        .rng
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .fill_bytes(&mut bytes);
    bytes
}

/// What goes along and what does not.
fn rules(frame: &Frame<'_>) -> &'static str {
    frame.lang.of(
        "The character needs an Export Character Scroll in its bag; the scroll is used up when the other account takes the character. Its items, gold and skills go along. The bank, premium and Rise Cash stay with this account. It cannot leave while it is in a clan, has goods or money on the market, has rewards or gifts waiting, holds a locked or rented item or more than one soulbound item, or is punished. After a transfer a character has to wait before the next one. Log out of the game first.",
        "Karakterin çantasında Export Character Scroll olmalı; diğer hesap karakteri alınca scroll harcanır. Eşyaları, altını ve skilleri onunla gider. Banka, premium ve Rise Cash bu hesapta kalır. Klandaysa, pazarda malı veya parası varsa, bekleyen ödülü veya hediyesi varsa, kilitli ya da kiralık eşyası veya birden fazla soulbound eşyası varsa ya da cezalıysa ayrılamaz. Aktarılan bir karakter yeniden aktarılmadan önce beklemek zorundadır. Önce oyundan çık.",
    )
}

fn transfers(frame: &Frame<'_>, own: &[OwnCharacter], open: &[OpenExport]) -> Response {
    let lang = frame.lang;
    let mut main = String::new();
    if !open.is_empty() {
        let mut rows = String::new();
        for export in open {
            let field = format!(
                r#"<input type="hidden" name="character" value="{}">"#,
                export.character.character.0
            );
            let _ = write!(
                rows,
                "<tr><td>{}</td><td>{} {}</td><td>{}</td></tr>",
                escape(&export.character.name),
                lang.of("The code is valid until", "Kodun son geçerlilik zamanı:"),
                lang.time(export.expires_at),
                form(
                    frame,
                    paths::TRANSFER_BACK,
                    &field,
                    lang.of("Take back", "Geri al")
                ),
            );
        }
        let _ = write!(
            main,
            r#"<section><h2>{}</h2><p class="note">{}</p><table><tbody>{rows}</tbody></table></section>"#,
            lang.of("On their way", "Yolda olanlar"),
            lang.of(
                "These characters cannot be played. An expired code moves nothing: take the character back.",
                "Bu karakterlerle oynanamaz. Süresi geçen kod bir işe yaramaz: karakteri geri al."
            ),
        );
    }
    let mut choices = String::new();
    let mut is_one_free = false;
    for character in own {
        let (state, wait) = match character.free_from {
            None => {
                is_one_free = true;
                ("required", String::new())
            }
            Some(free) => (
                "disabled",
                format!(
                    " — {} {}",
                    lang.of(
                        "can be transferred again from",
                        "yeniden aktarılabileceği zaman:"
                    ),
                    lang.time(free)
                ),
            ),
        };
        let _ = write!(
            choices,
            r#"<label><input type="radio" name="character" value="{}" {state}> {} ({} {}){wait}</label>"#,
            character.character.0,
            escape(&character.name),
            lang.of("level", "seviye"),
            character.level,
        );
    }
    let give = if !is_one_free && !own.is_empty() {
        choices
    } else if own.is_empty() {
        format!(
            "<p>{}</p>",
            lang.of(
                "This account has no character to give.",
                "Bu hesapta verilecek karakter yok."
            )
        )
    } else {
        let fields = format!(
            r#"{choices}{}<label><input type="checkbox" name="sure" value="1" required> {}</label>"#,
            password_field(
                "present",
                lang.of("Account password", "Hesap şifresi"),
                "current-password"
            ),
            lang.of(
                "I give this character away. Once the other account has taken it, it cannot be undone.",
                "Bu karakteri veriyorum. Diğer hesap aldıktan sonra bu geri alınamaz."
            ),
        );
        form(
            frame,
            paths::TRANSFER_GIVE,
            &fields,
            lang.of("Create the code", "Kodu oluştur"),
        )
    };
    let _ = write!(
        main,
        r#"<section><h2>{}</h2><p class="note">{}</p>{give}</section>"#,
        lang.of(
            "Give a character to another account",
            "Bir karakteri başka hesaba ver"
        ),
        rules(frame),
    );
    let code = format!(
        r#"<label>{}<br><input name="code" required autocomplete="off" maxlength="40"></label>"#,
        lang.of("Code", "Kod")
    );
    let _ = write!(
        main,
        r#"<section><h2>{}</h2><p class="note">{}</p>{}</section>"#,
        lang.of("Take a character", "Bir karakter al"),
        lang.of(
            "You need a free place, and a character of the same nation on this account.",
            "Bu hesapta boş yer ve aynı ırktan bir karakter olmalı."
        ),
        form(
            frame,
            paths::TRANSFER_TAKE,
            &code,
            lang.of("Take the character", "Karakteri al")
        ),
    );
    page(frame, paths::TRANSFER, &main)
}

/// The one page that shows a code.
fn code_page(frame: &Frame<'_>, code: &str) -> Response {
    let lang = frame.lang;
    let hours = match lang.code() {
        "tr" => format!("{CODE_HOURS} saat geçerlidir."),
        _ => format!("It is valid for {CODE_HOURS} hours."),
    };
    let main = format!(
        r#"<section class="alarm"><h2>{}</h2><p><strong>{code}</strong></p><p>{} {hours}</p></section>"#,
        lang.of("The code", "Kod"),
        lang.of(
            "Write it down now: it is shown only once, and nobody of ours will ask you for it. Whoever has it can take the character. The other owner enters it on this page of the own account.",
            "Şimdi not al: yalnız bir kez gösterilir ve bizden hiç kimse onu sormaz. Bu koda sahip olan karakteri alabilir. Diğer kişi onu kendi hesabının bu sayfasına yazar."
        ),
    );
    page(frame, paths::TRANSFER, &main)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_wrong_codes_wait_an_hour_from_the_first() {
        let start = Instant::now();
        let at = |minutes: u64| start + Duration::from_secs(minutes * 60);
        let (ali, kaan) = (AccountId(1), AccountId(2));
        let mut codes = WrongCodes::default();
        for wrong in 0..5 {
            assert!(!codes.has_to_wait(ali, at(wrong)), "{wrong}");
            codes.count(ali, at(wrong));
        }
        assert!(codes.has_to_wait(ali, at(5)));
        assert!(!codes.has_to_wait(kaan, at(5)), "each for itself");
        assert!(codes.has_to_wait(ali, at(59)));
        assert!(!codes.has_to_wait(ali, at(60)));
        assert!(codes.0.is_empty(), "nothing is kept longer");
    }
}
