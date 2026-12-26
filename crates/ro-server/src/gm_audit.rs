//! What a GM did, as rows of `game.account_event` (Phase 8 Task 21): kind `GmCommand`, source `Gm` with the
//! GM's account, or `Admin` for the admin API. The row belongs to the account it was done to, or to the GM
//! when it named nobody. The game never waits for the database: the rows go through a queue to one task, which
//! repeats a refused write for a while ([`crate::kick_log`]).

use std::sync::Arc;

use ro_db::{AccountEventSource, NewGmEvent, PgAccountEvents};
use ro_game::gm::GmAudit;
use ro_util::Clock;
use tokio::sync::mpsc;

use crate::kick_log::until_written;

/// Rows that wait for the database. Guessed: a person clicks, so more is a fault.
const QUEUE: usize = 1024;

/// Starts the task that writes the rows; returns where they go.
pub fn spawn_gm_audit(events: PgAccountEvents, clock: Arc<dyn Clock>) -> mpsc::Sender<GmAudit> {
    let (tx, mut rx) = mpsc::channel::<GmAudit>(QUEUE);
    tokio::spawn(async move {
        while let Some(done) = rx.recv().await {
            if let Some(row) = row_of(done, clock.unix_millis()) {
                until_written(row.account, "what a GM did", || events.record_gm(&row)).await;
            }
        }
    });
    tx
}

/// The row of `done`; `None` when it belongs to no account.
fn row_of(done: GmAudit, unix_millis: i64) -> Option<NewGmEvent> {
    Some(NewGmEvent {
        account: done.account()?,
        character: done.target.map(|(_, character)| character),
        source: if done.actor.is_some() {
            AccountEventSource::Gm
        } else {
            AccountEventSource::Admin
        },
        actor: done.actor,
        detail: done.detail,
        at: jiff::Timestamp::from_millisecond(unix_millis).ok()?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use ro_util::{AccountId, CharacterId};

    #[test]
    fn a_row_says_who_did_it_to_whom() {
        let target = Some((AccountId(2), CharacterId(20)));
        let row = row_of(GmAudit::new(Some(AccountId(1)), target, "x", "done"), 0).unwrap();
        assert_eq!(
            (row.account, row.character, row.actor),
            (AccountId(2), Some(CharacterId(20)), Some(AccountId(1)))
        );
        assert_eq!(row.source, AccountEventSource::Gm);
        let own = row_of(GmAudit::new(Some(AccountId(1)), None, "x", "done"), 0).unwrap();
        assert_eq!((own.account, own.character), (AccountId(1), None));
        let admin = row_of(GmAudit::new(None, target, "x", "done"), 0).unwrap();
        assert_eq!(
            (admin.source, admin.actor),
            (AccountEventSource::Admin, None)
        );
        assert_eq!(row_of(GmAudit::new(None, None, "x", "done"), 0), None);
    }
}
