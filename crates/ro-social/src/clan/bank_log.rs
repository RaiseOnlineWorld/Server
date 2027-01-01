//! The Clan Bank log window (`WBP_ClanBankLog`, P11-034) on the clan socket: `clan-bank {action, filter}` (catalog
//! `clan_bank`). `logs` is answered with the moves of the bank (`clan_bank_log_reply`), `get` with the window's header
//! (`clan_bank_info_reply`, `guessed`), which is asked for on its own: the moves read the diary, the header only the
//! clan's state (social-desks-2). The keys are those the window reads (RE `e4d362403`,
//! `docs/phase-11/re-p11-b19-shapes-corrections.md`); the moves themselves go over the zone.
//!
//! Left out of a row, their meaning or values are not read: `text`, `kind` and the row's `is_premium`. A row of
//! coins carries `amount` 0, one of an item `gold` "0" (`guessed`). Without a verified character or a clan there is
//! no answer, as with the other clan windows; an `action` the window does not send is logged and not answered.

use ro_protocol::socketio::{ClanBank, ClanBankInfoReply, ClanBankLogReply};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::SERVICE;
use super::seat::ClanSeat;
use super::service::{BankHeader, BankLog, BankLogRow, BankMove};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// `action` of the moves (the window's literal).
const LOGS: &str = "logs";
/// `action` of the header (the window's literal).
const GET: &str = "get";
/// `filter` and a row's `type` of a deposit (the window's literal).
const PUT: &str = "put";
/// `filter` and a row's `type` of a withdrawal (the window's literal).
const TAKE: &str = "take";
/// `type` of an answer the window does not show as an error.
const SUCCESS: &str = "success";

/// Whether `event` is this window's.
pub(super) fn takes(event: &str) -> bool {
    event == ClanBank::EVENT
}

/// What a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// The moves of `filter`, every move with `None`.
    Logs(Option<BankMove>),
    /// The header.
    Get,
}

/// The page of `request`; `None` for an `action` the window does not send.
fn page(request: &ClanBank) -> Option<Page> {
    match request.action.as_str() {
        LOGS => Some(Page::Logs(match request.filter.as_deref() {
            Some(PUT) => Some(BankMove::Put),
            Some(TAKE) => Some(BankMove::Take),
            // The window sends nothing, or a word of its own, for all of them.
            _ => None,
        })),
        GET => Some(Page::Get),
        _ => None,
    }
}

/// Carries out and answers one event of the window.
pub(super) async fn on_event(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, payload: Value) {
    let Some(request) = sio::decode::<ClanBank>(tap, SERVICE, ClanBank::EVENT, payload) else {
        return;
    };
    let Some(page) = page(&request) else {
        SocialViolation::Malformed.record(SERVICE, &socket.id, "clan-bank action");
        return;
    };
    let Some((character, service)) = seat.holder() else {
        return;
    };
    match page {
        Page::Logs(filter) => {
            let Some(log) = service.bank_log(character, filter).await else {
                return;
            };
            let reply = logs(&log);
            sio::emit(tap, socket, SERVICE, ClanBankLogReply::EVENT, &reply);
        }
        Page::Get => {
            let Some(shown) = service.bank_header(character).await else {
                return;
            };
            let reply = header(&shown);
            sio::emit(tap, socket, SERVICE, ClanBankInfoReply::EVENT, &reply);
        }
    }
}

fn logs(log: &BankLog) -> ClanBankLogReply {
    let rows = log.rows.iter().map(row).collect();
    ClanBankLogReply::new(SUCCESS.to_owned(), String::new(), rows)
}

fn header(shown: &BankHeader) -> ClanBankInfoReply {
    ClanBankInfoReply::new(
        SUCCESS.to_owned(),
        String::new(),
        shown.coins.to_string(),
        i32::from(shown.is_premium),
    )
}

fn row(row: &BankLogRow) -> Value {
    let kind = match row.kind {
        BankMove::Put => PUT,
        BankMove::Take => TAKE,
    };
    json!({
        "character_name": row.character_name,
        "item_name": row.item_name,
        "created_at": row.at,
        "amount": row.pieces,
        "gold": row.coins.to_string(),
        "type": kind,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;

    fn request(payload: Value) -> ClanBank {
        serde_json::from_value(payload).unwrap()
    }

    #[test]
    fn the_pages_of_the_window_are_read() {
        for (payload, expected) in [
            (json!({"action": "logs"}), Some(Page::Logs(None))),
            (
                json!({"action": "logs", "filter": "put"}),
                Some(Page::Logs(Some(BankMove::Put))),
            ),
            (
                json!({"action": "logs", "filter": "take"}),
                Some(Page::Logs(Some(BankMove::Take))),
            ),
            (
                json!({"action": "logs", "filter": "all"}),
                Some(Page::Logs(None)),
            ),
            (json!({"action": "get", "filter": "put"}), Some(Page::Get)),
            (json!({"action": "history"}), None),
        ] {
            assert_eq!(page(&request(payload.clone())), expected, "{payload}");
        }
    }

    #[test]
    fn a_row_carries_the_keys_the_window_reads_and_no_other() {
        let log = BankLog {
            rows: vec![
                BankLogRow {
                    kind: BankMove::Put,
                    character_name: "Bea".to_owned(),
                    item_name: "Sword".to_owned(),
                    pieces: 3,
                    coins: 0,
                    at: "2026-12-31T10:00:00Z".to_owned(),
                },
                BankLogRow {
                    kind: BankMove::Take,
                    character_name: "Cid".to_owned(),
                    item_name: String::new(),
                    pieces: 0,
                    coins: 700,
                    at: "2026-12-31T09:00:00Z".to_owned(),
                },
            ],
        };
        let reply = serde_json::to_value(logs(&log)).unwrap();
        assert_eq!(reply["event"], "clan-bank");
        assert_eq!(reply["action"], "logs");
        assert_eq!(reply["type"], "success");
        assert_eq!(reply["message"], "");
        let rows = reply["results"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "vacuum guard");
        assert_eq!(
            rows[0],
            json!({
                "character_name": "Bea", "item_name": "Sword", "created_at": "2026-12-31T10:00:00Z",
                "amount": 3, "gold": "0", "type": "put",
            })
        );
        assert_eq!(
            rows[1],
            json!({
                "character_name": "Cid", "item_name": "", "created_at": "2026-12-31T09:00:00Z",
                "amount": 0, "gold": "700", "type": "take",
            })
        );
        let shown = BankHeader {
            coins: 1_500,
            is_premium: true,
        };
        let header = serde_json::to_value(header(&shown)).unwrap();
        assert_eq!(
            header,
            json!({
                "event": "clan-bank", "type": "success", "action": "get", "message": "",
                "gold": "1500", "is_premium": 1,
            })
        );
    }
}
