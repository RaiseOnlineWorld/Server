//! The quest history as rows of `game.quest_log` (K388, P9-356; `docs/data/tables/quest_log.md`): the accepts and
//! abandons the instances hand over. The game never waits for the database: the events go through a queue to one
//! task, which repeats a refused write for a while, as the kicks and the play events do ([`crate::kick_log`]).

use std::time::Duration;

use ro_db::{PgQuestLog, QuestLogRow};
use ro_game::quest::history::QuestHistoryEntry;
use tokio::sync::mpsc;

use crate::logging::subsystem;

/// Events that wait for the database. Guessed: an accept is rare beside a move.
const QUEUE: usize = 4096;

/// How often and how long a refused write is repeated: ten minutes, as the kicks ([`crate::kick_log`]).
const RETRY_EVERY: Duration = Duration::from_secs(10);
const TRIES: u32 = 60;

/// Starts the task that writes the rows; returns where the instances send the events.
pub fn spawn_quest_log(log: PgQuestLog) -> mpsc::Sender<QuestHistoryEntry> {
    let (tx, mut rx) = mpsc::channel::<QuestHistoryEntry>(QUEUE);
    tokio::spawn(async move {
        while let Some(entry) = rx.recv().await {
            let Some(row) = row_of(&entry) else {
                tracing::error!(
                    target: subsystem::DB,
                    character_id = entry.character.0,
                    "a quest event with a time out of range is not written"
                );
                continue;
            };
            write(&log, &row).await;
        }
    });
    tx
}

/// Repeats the write of `row` until the database takes it or [`TRIES`] is over.
async fn write(log: &PgQuestLog, row: &QuestLogRow) {
    for tried in 1..=TRIES {
        let Err(error) = log.record(row).await else {
            return;
        };
        if tried == 1 || tried == TRIES {
            tracing::error!(
                target: subsystem::DB,
                character_id = row.character.0,
                quest_id = row.quest,
                tried,
                %error,
                "not written to the quest log"
            );
        }
        tokio::time::sleep(RETRY_EVERY).await;
    }
}

/// The row of an event; `None` for a time outside a timestamp's range.
fn row_of(entry: &QuestHistoryEntry) -> Option<QuestLogRow> {
    Some(QuestLogRow {
        at: jiff::Timestamp::from_millisecond(entry.at_ms).ok()?,
        character: entry.character,
        quest: entry.quest.0,
        event: i16::from(u8::from(entry.event)),
        npc: entry.npc.map(|npc| npc.0),
        zone: entry.zone.0,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use ro_protocol::enums::QuestLogEvent;
    use ro_util::{CharacterId, NpcId, QuestId, ZoneId};

    /// K388: an accept keeps its NPC, an abandon names none; the stored numbers are the client's types 1 and 2.
    #[test]
    fn a_row_carries_the_event_as_the_client_numbers_it() {
        let entry = |event, npc| QuestHistoryEntry {
            character: CharacterId(7),
            quest: QuestId(1_001),
            event,
            npc,
            zone: ZoneId(21),
            at_ms: 1_000,
        };
        let accepted = row_of(&entry(QuestLogEvent::Accepted, Some(NpcId(14_031)))).unwrap();
        assert_eq!(
            (accepted.event, accepted.npc, accepted.quest, accepted.zone),
            (1, Some(14_031), 1_001, 21)
        );
        let abandoned = row_of(&entry(QuestLogEvent::Abandoned, None)).unwrap();
        assert_eq!((abandoned.event, abandoned.npc), (2, None));
        assert_eq!(abandoned.at, jiff::Timestamp::from_second(1).unwrap());
    }
}
