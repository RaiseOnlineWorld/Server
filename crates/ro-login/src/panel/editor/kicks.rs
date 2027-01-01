//! The GMs' list of kicks (G-P8-53, `docs/phase-8/violation-policy.md`): every kick the rules gave in the review
//! window, by account, the accounts with enough kicks to be reviewed first; and the clearing of an account's kicks
//! that were our fault, with a reason. A cleared kick stays on the list, marked, and no longer counts at a start
//! (`ro_db::PgAccountEvents::kicks_since`). The server never bans: a GM decides (K240 (3)).
//!
//! Every request is a [`Visit`]: a live session of somebody who is a full GM at that moment, asked of the
//! database again (K240 (5)); a form also carries its origin and its token. Only ids are logged, never the reason.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use ro_db::{KickEntry, KickToClear};
use ro_protocol::enums::AccountViolationKind;
use ro_util::AccountId;

use super::EditorState;
use super::gateway::EditorFailure;
use super::handlers::{Away, Posted, Shared, Visit, field, see};
use super::pages::{self, Frame, hidden, token};
use super::paths;
use crate::kicks::{KickReview, KickStore};
use crate::webshop::page::escape;

/// The longest reason of a clearing (`account_event.detail`).
pub(super) const REASON_MAX_CHARS: usize = 200;

fn desk(state: &EditorState) -> Result<(&dyn KickStore, KickReview), Away> {
    state
        .kicks
        .as_ref()
        .map(|(store, review)| (store.as_ref(), *review))
        .ok_or(Away::Unclear("The list of kicks is not served here."))
}

pub(super) fn now(state: &EditorState) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(state.clock().unix_millis())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

fn failed(error: &ro_db::DbError) -> Away {
    tracing::warn!(%error, "kick list request of a GM failed");
    Away::Failed(EditorFailure::Unavailable)
}

/// A reason of 1 to [`REASON_MAX_CHARS`] characters without a control character.
pub(super) fn reason_of(text: &str) -> Option<String> {
    let text = text.trim();
    let count = text.chars().count();
    ((1..=REASON_MAX_CHARS).contains(&count) && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

pub(super) async fn list(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    let (store, review) = desk(&state)?;
    let window =
        jiff::SignedDuration::try_from(review.window).unwrap_or(jiff::SignedDuration::ZERO);
    let since = now(&state)
        .checked_sub(window)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    let kicks = store.list(since).await.map_err(|error| failed(&error))?;
    Ok(list_page(&visit.frame(), &kicks, review))
}

pub(super) async fn clear(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, fields) = Visit::posted(&state, &headers, form).await?;
    let (store, _) = desk(&state)?;
    let account = field(&fields, "account")
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .map(AccountId)
        .ok_or(Away::Unclear("The number of the account is missing."))?;
    let detail = reason_of(field(&fields, "reason")).ok_or(Away::Unclear(
        "A reason has 1 to 200 characters and no control character. Nothing was written.",
    ))?;
    let gm = visit.session.account;
    store
        .clear(KickToClear {
            account,
            gm,
            detail,
            at: now(&state),
        })
        .await
        .map_err(|error| failed(&error))?;
    tracing::info!(
        account_id = gm.0,
        kicked_account = account.0,
        "a GM cleared the kicks of an account"
    );
    Ok(see(paths::KICKS))
}

/// The name of a stored violation kind, or its number.
fn violation(code: i16) -> String {
    u8::try_from(code)
        .ok()
        .and_then(|code| AccountViolationKind::try_from(code).ok())
        .map_or_else(|| code.to_string(), |kind| format!("{kind:?}"))
}

/// The accounts of `kicks` with their kicks, those with at least `review.kicks` kicks that still count first.
fn by_account(kicks: &[KickEntry], review: KickReview) -> Vec<(AccountId, Vec<&KickEntry>, bool)> {
    let mut accounts: BTreeMap<AccountId, Vec<&KickEntry>> = BTreeMap::new();
    for kick in kicks {
        accounts.entry(kick.account).or_default().push(kick);
    }
    let mut out: Vec<(AccountId, Vec<&KickEntry>, bool)> = accounts
        .into_iter()
        .map(|(account, kicks)| {
            let counting = kicks.iter().filter(|kick| !kick.is_cleared).count();
            (account, kicks, counting >= review.kicks)
        })
        .collect();
    out.sort_by_key(|(account, _, is_listed)| (!*is_listed, *account));
    out
}

fn list_page(frame: &Frame<'_>, kicks: &[KickEntry], review: KickReview) -> Response {
    let mut main = format!(
        "<section><h2>Kicks of the rules</h2><p class=\"note\">The kicks of the last {} hours. An account with {} kicks that count is to be reviewed; the server never bans (a GM decides). A kick that was our fault is cleared with a reason: it stays here, marked, and no longer counts.</p>",
        review.window.as_secs() / 3_600,
        review.kicks,
    );
    let accounts = by_account(kicks, review);
    if accounts.is_empty() {
        main.push_str("<p>No kick.</p>");
    }
    for (account, kicks, is_listed) in accounts {
        let mark = if is_listed { " <b>to review</b>" } else { "" };
        let _ = write!(
            main,
            "<h3>Account {}{mark}</h3><table><tr><th>When</th><th>Character</th><th>Violation</th><th>Count</th><th>Reason</th><th>State</th></tr>",
            account.0
        );
        for kick in &kicks {
            let _ = write!(
                main,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                kick.at.strftime("%Y-%m-%d %H:%M UTC"),
                kick.character
                    .map_or_else(String::new, |character| character.0.to_string()),
                violation(kick.violation_kind),
                kick.count
                    .map_or_else(String::new, |count| count.to_string()),
                escape(kick.detail.as_deref().unwrap_or_default()),
                if kick.is_cleared { "cleared" } else { "counts" },
            );
        }
        main.push_str("</table>");
        if kicks.iter().any(|kick| !kick.is_cleared) {
            let _ = write!(
                main,
                r#"<form method="post" action="{}">{}{}<label>Our fault: why (it stays in the account's history)<br><input name="reason" required maxlength="{REASON_MAX_CHARS}" autocomplete="off"></label><button>Clear these kicks</button></form>"#,
                paths::KICKS_CLEAR,
                token(frame),
                hidden("account", &account.0.to_string()),
            );
        }
    }
    main.push_str("</section>");
    pages::page(frame, "Kicks", &main)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn kick(account: i64, second: i64, is_cleared: bool) -> KickEntry {
        KickEntry {
            account: AccountId(account),
            character: None,
            violation_kind: 1,
            count: Some(20),
            detail: None,
            at: jiff::Timestamp::from_second(second).unwrap_or(jiff::Timestamp::UNIX_EPOCH),
            is_cleared,
        }
    }

    /// G-P8-53: an account with three kicks that count comes first and is to be reviewed; cleared kicks do not
    /// count towards it.
    #[test]
    fn an_account_with_enough_kicks_is_listed_first() {
        let review = KickReview {
            window: Duration::from_secs(86_400),
            kicks: 3,
        };
        let kicks = [
            kick(1, 10, false),
            kick(1, 20, true),
            kick(1, 30, false),
            kick(2, 10, false),
            kick(2, 20, false),
            kick(2, 30, false),
        ];
        let listed: Vec<(i64, usize, bool)> = by_account(&kicks, review)
            .iter()
            .map(|(account, kicks, is_listed)| (account.0, kicks.len(), *is_listed))
            .collect();
        assert_eq!(listed, [(2, 3, true), (1, 3, false)]);
    }

    #[test]
    fn a_reason_has_one_to_two_hundred_characters_without_control_characters() {
        assert_eq!(
            reason_of("  our speed check  "),
            Some("our speed check".to_owned())
        );
        assert_eq!(reason_of(""), None);
        assert_eq!(reason_of("   "), None);
        assert_eq!(reason_of("a\u{7}b"), None);
        assert!(reason_of(&"x".repeat(200)).is_some());
        assert_eq!(reason_of(&"x".repeat(201)), None);
    }
}
