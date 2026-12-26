//! The kicks the rules gave, over a restart (Phase 8 Task 19, G-P8-53). They are rows of
//! `game.account_event`, which exists for this: kind `Kick`, source `Policy`, with the violation behind it.
//!
//! - **Written** by a task of its own. The instance hands a kick over without waiting; the task repeats a
//!   write the database refuses for a while.
//! - **Read once**, before the first instance starts: the kicks that still count go to World, which gives
//!   each account's ledger along with its next login. No login asks the database (K171).
//!
//! The table only grows, so a kick that turned out to be our fault keeps its row and comes back with the next
//! restart. It costs nothing: three of them put the account on the GMs' list, no more.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use ro_db::{DbError, NewKick, PgAccountEvents};
use ro_game::instance::KickRecord;
use ro_game::violation::ViolationKind;
use ro_game::violation_policy::{PastKick, Rules};
use ro_protocol::enums::AccountViolationKind as Stored;
use ro_util::{AccountId, Clock};
use tokio::sync::mpsc;

use crate::logging::subsystem;

/// Kicks that wait for the database. Guessed: more in one outage are a fault of ours.
const QUEUE: usize = 1024;

/// How often and how long a refused write is repeated: ten minutes, past the outage that empties the server.
const RETRY_EVERY: Duration = Duration::from_secs(10);
const TRIES: u32 = 60;

fn stored(kind: ViolationKind) -> i16 {
    let kind = match kind {
        ViolationKind::SpeedExceeded => Stored::SpeedExceeded,
        ViolationKind::InvalidPosition => Stored::InvalidPosition,
        ViolationKind::MalformedPacket => Stored::MalformedPacket,
        ViolationKind::UnknownOpcode => Stored::UnknownOpcode,
        ViolationKind::FloodRate => Stored::FloodRate,
        ViolationKind::UnexpectedMessage => Stored::UnexpectedMessage,
        ViolationKind::UnauthorizedGm => Stored::UnauthorizedGm,
        ViolationKind::DuplicateItem => Stored::DuplicateItem,
        ViolationKind::RefusedCall => Stored::RefusedCall,
        ViolationKind::ClientReport => Stored::ClientReport,
    };
    i16::from(u8::from(kind))
}

fn from_stored(code: i16) -> Option<ViolationKind> {
    ViolationKind::ALL
        .into_iter()
        .find(|kind| stored(*kind) == code)
}

/// Starts the task that writes the kicks; returns where the instances send them.
pub fn spawn_kick_log(events: PgAccountEvents, clock: Arc<dyn Clock>) -> mpsc::Sender<KickRecord> {
    let (tx, mut rx) = mpsc::channel::<KickRecord>(QUEUE);
    tokio::spawn(async move {
        while let Some(kick) = rx.recv().await {
            let Ok(at) = jiff::Timestamp::from_millisecond(clock.unix_millis()) else {
                continue;
            };
            let row = NewKick {
                account: kick.account,
                character: kick.character,
                violation_kind: stored(kick.finding.violation.kind),
                count: i32::try_from(kick.finding.count).unwrap_or(i32::MAX),
                detail: kick.finding.record_text(),
                at,
            };
            until_written(row.account, "a kick", || events.record_kick(&row)).await;
        }
    });
    tx
}

/// Repeats `write`, a row of the history of `account`, until the database takes it or [`TRIES`] is over.
pub(crate) async fn until_written<F>(account: AccountId, what: &'static str, write: impl Fn() -> F)
where
    F: Future<Output = Result<(), DbError>>,
{
    for tried in 1..=TRIES {
        let Err(error) = write().await else {
            return;
        };
        if tried == 1 || tried == TRIES {
            tracing::error!(
                target: subsystem::DB,
                account_id = account.0,
                what,
                tried,
                %error,
                "not written to the account's history"
            );
        }
        tokio::time::sleep(RETRY_EVERY).await;
    }
}

/// The kicks that still count, the oldest first.
///
/// # Errors
/// [`DbError`].
pub async fn past_kicks(
    events: &PgAccountEvents,
    clock: &dyn Clock,
    rules: &Rules,
) -> Result<Vec<PastKick>, DbError> {
    let now_ms = clock.unix_millis();
    let window = i64::try_from(rules.review_window().as_millis()).unwrap_or(i64::MAX);
    let since = jiff::Timestamp::from_millisecond(now_ms.saturating_sub(window))
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    let rows = events.kicks_since(since).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let ago = now_ms.saturating_sub(row.at.as_millisecond());
            Some(PastKick {
                account: row.account,
                kind: from_stored(row.violation_kind)?,
                ago: Duration::from_millis(u64::try_from(ago).unwrap_or(0)),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalog's numbers are those of the kinds, one for each.
    #[test]
    fn every_kind_comes_back_as_itself() {
        for (number, kind) in (1..).zip(ViolationKind::ALL) {
            assert_eq!(stored(kind), number, "{kind:?}");
            assert_eq!(from_stored(number), Some(kind));
        }
        assert_eq!(from_stored(0), None);
        assert_eq!(from_stored(99), None);
    }
}
