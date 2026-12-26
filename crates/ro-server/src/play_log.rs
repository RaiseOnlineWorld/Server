//! What happened to players in the game, as rows of `game.account_event` (Phase 8 Task 20): the reports of other
//! players and the captchas. The game never waits for the database: the events go through a queue to one task,
//! which repeats a refused write for a while ([`crate::kick_log`]).

use std::sync::Arc;

use ro_db::{AccountEventKind, NewPlayEvent, PgAccountEvents};
use ro_game::play_event::{PlayEvent, PlayEventKind};
use ro_util::Clock;
use tokio::sync::mpsc;

use crate::kick_log::until_written;

/// Events that wait for the database. Guessed.
const QUEUE: usize = 1024;

/// Starts the task that writes the rows; returns where they go.
pub fn spawn_play_log(events: PgAccountEvents, clock: Arc<dyn Clock>) -> mpsc::Sender<PlayEvent> {
    let (tx, mut rx) = mpsc::channel::<PlayEvent>(QUEUE);
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            if let Some(row) = row_of(event, clock.unix_millis()) {
                until_written(row.account, "an event of the game", || {
                    events.record_play(&row)
                })
                .await;
            }
        }
    });
    tx
}

fn row_of(event: PlayEvent, unix_millis: i64) -> Option<NewPlayEvent> {
    let (kind, actor, captcha) = match event.what {
        PlayEventKind::Reported { by } => (AccountEventKind::PlayerReport, Some(by), None),
        PlayEventKind::CaptchaPassed(kind) => (AccountEventKind::CaptchaPassed, None, Some(kind)),
        PlayEventKind::CaptchaFailed(kind) => (AccountEventKind::CaptchaFailed, None, Some(kind)),
    };
    Some(NewPlayEvent {
        account: event.account,
        character: event.character,
        kind,
        actor,
        detail: captcha.map(|kind| format!("kind {kind}")),
        at: jiff::Timestamp::from_millisecond(unix_millis).ok()?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use ro_util::{AccountId, CharacterId};

    #[test]
    fn a_row_belongs_to_the_player_it_happened_to() {
        let row = |what| {
            let event = PlayEvent {
                account: AccountId(2),
                character: CharacterId(20),
                what,
            };
            row_of(event, 1_000).unwrap()
        };
        let reported = row(PlayEventKind::Reported { by: AccountId(1) });
        assert_eq!(
            (reported.account, reported.kind, reported.actor),
            (
                AccountId(2),
                AccountEventKind::PlayerReport,
                Some(AccountId(1))
            )
        );
        let failed = row(PlayEventKind::CaptchaFailed(3));
        assert_eq!(
            (failed.kind, failed.actor, failed.detail.as_deref()),
            (AccountEventKind::CaptchaFailed, None, Some("kind 3"))
        );
    }
}
