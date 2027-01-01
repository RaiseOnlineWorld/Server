//! The castle tax window on the clan socket (P11-104; RE ed81c7d1b, `docs/phase-11/re-p11-tranche-091-093-104-105-111.md`
//! on phase-4-item): `CDW_MainTaxMenu` emits `cdw` with `action` `stats` (`self` `stats`), `history` (`self` `history`)
//! or `manage` with `q` `withdraw` and `value` (the take button). Catalog `castle_tax_window`.
//!
//! **The answer** (`castle_tax_window_reply`) is the clan socket's own `cdw` event, not a `message` wrapper (RE
//! 67fa7689b, `docs/phase-11/re-p11-116-cdw-tax-history.md` on phase-4-item): `{type, action, message, balance, clan,
//! results}`, `type` `success` or `error` (the window shows `message` then). `balance` as a number and `clan` as the
//! owner's name are `guessed`. `results` is the castle's tax history on the `history` page and empty on the others
//! (K418 (1)): one object per movement with `value`, `created_at`, `clan_name`, `character_name` and `type`, every one a
//! text (the window reads each with GetStringField and shows it as it is, RE 8d7a520c7): `value` the gold's decimal
//! text, `created_at` the server's local minute, `type` [`WITHDRAWAL`] or [`COLLECTION`]. The window never branches on
//! `type`, so its values are ours (`guessed`).
//!
//! **Who may take gold** is judged behind [`CastleTaxDesk`] on what the clans say of the socket's character: only the
//! leader of the clan that owns the castle. Before a withdrawal the character's session is asked again
//! ([`ClanSeat::playing`]); `stats` and `history` are answered for the verified character.

use futures::future::BoxFuture;
use ro_protocol::socketio::{CastleTaxWindow, CastleTaxWindowReply};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::seat::ClanSeat;
use super::{DIRECTORY_TIMEOUT, SERVICE};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The event of the window.
pub const EVENT: &str = CastleTaxWindow::EVENT;
/// `action` and `self` of the balance page (SendStats).
const STATS: &str = "stats";
/// `action` and `self` of the history page (SendHistory).
const HISTORY: &str = "history";
/// `action` of the take button (SendGold).
const MANAGE: &str = "manage";
/// `q` of the take button.
const WITHDRAW: &str = "withdraw";
/// `type` of an answer that carries out the request.
const SUCCESS: &str = "success";
/// `type` of a refusal.
const ERROR: &str = "error";
/// A history row's `type` of a withdrawal (`guessed`: server-defined, the window shows it and branches on nothing,
/// RE 8d7a520c7).
pub const WITHDRAWAL: &str = "1";
/// A history row's `type` of a collection (`guessed`, as [`WITHDRAWAL`]).
pub const COLLECTION: &str = "2";

/// What the window asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastleTaxRequest {
    /// `stats`.
    Stats,
    /// `history`.
    History,
    /// `manage` `withdraw`: this gold, as the client sent it (the server refuses 0 and less).
    Withdraw(i64),
}

/// What moved a castle's tax balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastleTaxMove {
    /// The owner clan's leader took gold.
    Withdrawal,
    /// The owner's share of the market tax reached the balance.
    Collection,
}

/// One row of the window's history page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastleTaxRow {
    /// What moved the balance.
    pub kind: CastleTaxMove,
    /// The gold moved.
    pub value: i64,
    /// When, as the text the window shows (the server's local minute, `2026-12-31 11:40`, `guessed`).
    pub created_at: String,
    /// The clan that owned the castle then.
    pub clan_name: String,
    /// Who withdrew; empty for a collection.
    pub character_name: String,
}

/// What the window shows after a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastleTaxShown {
    /// The gold the owner may take now.
    pub balance: i64,
    /// The name of the clan that owns the castle; empty for none.
    pub clan: String,
    /// The text of a refusal; `None` = the request was carried out.
    pub refusal: Option<String>,
    /// The castle's tax history, the newest first; empty but for the `history` page.
    pub history: Vec<CastleTaxRow>,
}

/// Who knows the castle's tax: the server. Everything is asked for the character of a verified socket.
pub trait CastleTaxDesk: Send + Sync + 'static {
    /// Answers or carries out `request` of `by`; `None` = nobody answers now.
    fn castle_tax(
        &self,
        by: i64,
        request: CastleTaxRequest,
    ) -> BoxFuture<'static, Option<CastleTaxShown>>;
}

/// The request of `payload`; `None` = malformed (an action the window does not send, a `manage` without `withdraw` or
/// without a whole `value`).
fn request_of(payload: &CastleTaxWindow) -> Option<CastleTaxRequest> {
    match payload.action.as_str() {
        STATS => Some(CastleTaxRequest::Stats),
        HISTORY => Some(CastleTaxRequest::History),
        MANAGE if payload.operation.as_deref() == Some(WITHDRAW) => payload
            .value
            .as_ref()
            .and_then(ro_protocol::sio::StringOrNumber::as_i64)
            .map(CastleTaxRequest::Withdraw),
        _ => None,
    }
}

/// The action the answer repeats.
const fn action_of(request: CastleTaxRequest) -> &'static str {
    match request {
        CastleTaxRequest::Stats => STATS,
        CastleTaxRequest::History => HISTORY,
        CastleTaxRequest::Withdraw(_) => MANAGE,
    }
}

/// A history row on the wire.
fn row(entry: &CastleTaxRow) -> Value {
    let kind = match entry.kind {
        CastleTaxMove::Withdrawal => WITHDRAWAL,
        CastleTaxMove::Collection => COLLECTION,
    };
    json!({
        "value": entry.value.to_string(),
        "created_at": entry.created_at,
        "clan_name": entry.clan_name,
        "character_name": entry.character_name,
        "type": kind,
    })
}

/// The answer on the wire.
fn reply(request: CastleTaxRequest, shown: CastleTaxShown) -> CastleTaxWindowReply {
    let (kind, message) = match shown.refusal {
        Some(text) => (ERROR, text),
        None => (SUCCESS, String::new()),
    };
    CastleTaxWindowReply::new(
        kind.to_owned(),
        action_of(request).to_owned(),
        message,
        shown.balance,
        shown.clan,
        shown.history.iter().map(row).collect(),
    )
}

/// Carries out and answers one event of the window.
pub(super) async fn on_event(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, payload: Value) {
    let Some(decoded) = sio::decode::<CastleTaxWindow>(tap, SERVICE, EVENT, payload) else {
        return;
    };
    let Some(request) = request_of(&decoded) else {
        SocialViolation::Malformed.record(SERVICE, &socket.id, "castle tax request");
        return;
    };
    let Some(desk) = seat.castle_tax() else {
        return;
    };
    let shown = match request {
        // A withdrawal waits for its answer: once it is asked, it is written or not, whatever the time.
        CastleTaxRequest::Withdraw(_) => {
            let Some(by) = seat.playing(socket).await else {
                return;
            };
            desk.castle_tax(by, request).await
        }
        CastleTaxRequest::Stats | CastleTaxRequest::History => {
            let Some(by) = seat.character() else {
                return;
            };
            let asked = tokio::time::timeout(DIRECTORY_TIMEOUT, desk.castle_tax(by, request)).await;
            asked.ok().flatten()
        }
    };
    if let Some(shown) = shown {
        let answer = reply(request, shown);
        sio::emit(tap, socket, SERVICE, CastleTaxWindowReply::EVENT, &answer);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "tests")]

    use super::*;

    fn decoded(payload: Value) -> CastleTaxWindow {
        serde_json::from_value(payload).unwrap()
    }

    /// RE ed81c7d1b: the three requests of `CDW_MainTaxMenu` as it sends them; anything else is malformed.
    #[test]
    fn the_windows_requests_are_read_as_it_sends_them() {
        for (payload, expected) in [
            (
                json!({"action": "stats", "self": "stats"}),
                Some(CastleTaxRequest::Stats),
            ),
            (
                json!({"action": "history", "self": "history"}),
                Some(CastleTaxRequest::History),
            ),
            (
                json!({"action": "manage", "q": "withdraw", "value": 2500}),
                Some(CastleTaxRequest::Withdraw(2_500)),
            ),
            (
                json!({"action": "manage", "q": "withdraw", "value": "2500"}),
                Some(CastleTaxRequest::Withdraw(2_500)),
            ),
            // The server refuses it with a text, not as malformed.
            (
                json!({"action": "manage", "q": "withdraw", "value": 0}),
                Some(CastleTaxRequest::Withdraw(0)),
            ),
            (json!({"action": "manage", "q": "withdraw"}), None),
            (
                json!({"action": "manage", "q": "withdraw", "value": "a lot"}),
                None,
            ),
            (
                json!({"action": "manage", "q": "deposit", "value": 5}),
                None,
            ),
            (json!({"action": "manage", "value": 5}), None),
            (json!({"action": "logs"}), None),
        ] {
            assert_eq!(request_of(&decoded(payload.clone())), expected, "{payload}");
        }
    }

    /// RE 67fa7689b: the answer is the window's own `cdw` event with the keys the window reads, and nothing of the
    /// clan answers' `message` wrapper (`event`, `self`).
    #[test]
    fn the_answer_carries_the_windows_keys() {
        assert_eq!(CastleTaxWindowReply::EVENT, "cdw");
        let shown = CastleTaxShown {
            balance: 300,
            clan: "Lions".to_owned(),
            refusal: None,
            history: Vec::new(),
        };
        let answer = serde_json::to_value(reply(CastleTaxRequest::Withdraw(200), shown)).unwrap();
        assert_eq!(
            answer,
            json!({
                "type": "success", "action": "manage", "message": "", "balance": 300, "clan": "Lions",
                "results": [],
            })
        );
        let refused = CastleTaxShown {
            balance: 500,
            clan: "Lions".to_owned(),
            refusal: Some("Only the clan leader can take the castle tax.".to_owned()),
            history: Vec::new(),
        };
        let answer = serde_json::to_value(reply(CastleTaxRequest::Stats, refused)).unwrap();
        assert_eq!(answer["type"], "error");
        assert_eq!(answer["action"], "stats");
        assert_eq!(
            answer["message"],
            "Only the clan leader can take the castle tax."
        );
        assert_eq!(answer["balance"], 500);
    }

    /// K418 (1), RE 67fa7689b and 8d7a520c7: the history page's rows carry `value`, `created_at`, `clan_name`,
    /// `character_name` and `type`, every one a text the window shows as it is, in the order given (the newest first).
    #[test]
    fn the_history_rows_carry_the_keys_the_window_reads() {
        let shown = CastleTaxShown {
            balance: 500,
            clan: "Lions".to_owned(),
            refusal: None,
            history: vec![
                CastleTaxRow {
                    kind: CastleTaxMove::Withdrawal,
                    value: 200,
                    created_at: "2026-12-31 11:40".to_owned(),
                    clan_name: "Lions".to_owned(),
                    character_name: "Keeper".to_owned(),
                },
                CastleTaxRow {
                    kind: CastleTaxMove::Collection,
                    value: 700,
                    created_at: "2026-12-28 00:00".to_owned(),
                    clan_name: "Lions".to_owned(),
                    character_name: String::new(),
                },
            ],
        };
        let answer = serde_json::to_value(reply(CastleTaxRequest::History, shown)).unwrap();
        assert_eq!(answer["action"], "history");
        assert_eq!(
            answer["results"],
            json!([
                {"value": "200", "created_at": "2026-12-31 11:40", "clan_name": "Lions",
                 "character_name": "Keeper", "type": "1"},
                {"value": "700", "created_at": "2026-12-28 00:00", "clan_name": "Lions",
                 "character_name": "", "type": "2"},
            ])
        );
        assert_ne!(WITHDRAWAL, COLLECTION);
    }
}
