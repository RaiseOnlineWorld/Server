//! K388 (P9-356): every accept and abandon the apply phase carries out is handed to the quest history, once, with
//! the giver of an accept and the zone; a refused accept hands nothing. The instance never waits: the events go
//! into a bounded queue (`Instance::set_quest_history`), which the server's writer empties.

use super::*;
use ro_game::quest::history::QuestHistoryEntry;
use ro_protocol::enums::QuestLogEvent;

/// What the history got since the last look: (quest, event, giver, zone).
fn noted(
    log: &mut mpsc::Receiver<QuestHistoryEntry>,
) -> Vec<(QuestId, QuestLogEvent, Option<NpcId>, ZoneId)> {
    std::iter::from_fn(|| log.try_recv().ok())
        .map(|entry| (entry.quest, entry.event, entry.npc, entry.zone))
        .collect()
}

#[tokio::test]
async fn an_accept_and_an_abandon_are_each_written_once() {
    let mut s = stay().await;
    let (tx, mut log) = mpsc::channel(16);
    s.h.instance.set_quest_history(tx);
    let dorion = ZoneId(common::DORION);
    // A refused accept (an NPC that does not offer it) writes nothing.
    let other = s.other();
    s.send(&[accept_call(by_path(&path(WOLVES)), other)]);
    assert_eq!(s.accepted(), []);
    assert_eq!(noted(&mut log), []);
    // Two accepts of one quest in one tick are one accept.
    s.accept(&[WOLVES, WOLVES]);
    s.accept(&[BEARS]);
    assert_eq!(s.accepted(), [WOLVES, BEARS], "vacuum guard");
    assert_eq!(
        noted(&mut log),
        [
            (WOLVES, QuestLogEvent::Accepted, Some(GIVER), dorion),
            (BEARS, QuestLogEvent::Accepted, Some(GIVER), dorion),
        ]
    );
    s.abandon(by_path(&path(BEARS)));
    assert_eq!(s.accepted(), [WOLVES]);
    assert_eq!(
        noted(&mut log),
        [(BEARS, QuestLogEvent::Abandoned, None, dorion)]
    );
    // Abandoning a quest the player does not have writes nothing.
    s.abandon(by_path(&path(BEARS)));
    assert_eq!(noted(&mut log), []);
}

/// The history belongs to the character, and its time is the server's clock at the event.
#[tokio::test]
async fn an_entry_names_the_character_and_the_time_of_the_event() {
    let mut s = stay().await;
    let (tx, mut log) = mpsc::channel(16);
    s.h.instance.set_quest_history(tx);
    let at_ms = s.h.clock.unix_millis();
    s.accept(&[WOLVES]);
    let entry = log.try_recv().unwrap();
    assert_eq!(entry.character, s.h.character);
    assert_eq!(entry.at_ms, at_ms);
    assert!(log.try_recv().is_err(), "vacuum guard: one entry");
}
