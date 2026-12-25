//! The lists the client gets: at the login, whenever it asks, and after a change. They are the log, in the
//! log's order, and the quests in them can be named back by the number the server gave them.

use ro_db::{OwedPoints, QuestRow};
use ro_protocol::structs::QuestStatusCpp;

use super::*;

/// The client asks for its quests `times` times in one tick; the lists it got.
fn ask(s: &mut Stay, times: usize) -> Vec<(Vec<QuestStatusCpp>, Vec<QuestStatusCpp>)> {
    let mark = s.mark();
    let params = pawn::GetServerQuestParams {};
    let calls: Vec<_> = (0..times)
        .map(|_| call(&params, &udp::MODULAR_PLAYER_CHARACTER_C))
        .collect();
    s.send(&calls);
    s.h.ack();
    lists(s, mark)
}

fn lists(s: &Stay, mark: usize) -> Vec<(Vec<QuestStatusCpp>, Vec<QuestStatusCpp>)> {
    s.calls::<pawn::UpdateAcceptedCompletedQuestsParams>(mark)
        .into_iter()
        .map(|p| {
            (
                p.accepted_quests.unwrap_or_default(),
                p.completed_quests.unwrap_or_default(),
            )
        })
        .collect()
}

fn hashes(list: &[QuestStatusCpp]) -> Vec<i32> {
    list.iter().map(|q| q.task_progress.quest_hash).collect()
}

/// A log as the entry loads it, before the client asks for the first time. The instance gives the quests
/// their network ids when the connection attaches; here the log is put in after that, so a new accept
/// makes it look again.
fn load(s: &mut Stay, rows: &[QuestRow]) {
    let content = content();
    let player = s.player_mut();
    player.quests = QuestLog::from_stored(player.character, rows, &content.quests);
}

fn row(s: &Stay, quest: QuestId, completed: bool, minute: i64) -> QuestRow {
    let at = |minute| s.now() - SignedDuration::from_mins(600 - minute);
    QuestRow {
        quest,
        hash: QuestHash(quest.0),
        completed,
        tasks: if completed { [0; 5] } else { [2, 4, 0, 0, 0] },
        accepted_at: at(minute),
        completed_at: completed.then(|| at(minute + 1)),
        count: i32::from(completed),
        repeatable_at: None,
        expires_at: None,
        owed: OwedPoints::default(),
    }
}

// covers: rpc:ModularPlayerCharacter_C.GetServerQuest rpc:ModularPlayerCharacter_C.UpdateAcceptedCompletedQuests
#[tokio::test]
async fn the_list_after_login_equals_the_log() {
    let mut s = stay().await;
    assert_eq!(ask(&mut s, 1), [(vec![], vec![])], "a new character");
    let rows = [
        row(&s, HURRY, false, 20),
        row(&s, WOLVES, true, 5),
        row(&s, BEARS, false, 10),
        // May come again at once: finished in the log, not in the list that is sent.
        row(&s, DAILY_BREAD, true, 6),
        // Not in this build: the client could not load it.
        row(&s, QuestId(99), true, 7),
    ];
    load(&mut s, &rows);
    s.accept(&[HOURLY]);
    let all = ask(&mut s, 1);
    let [(accepted, completed)] = &all[..] else {
        panic!("{all:?}");
    };
    // In the order of the acceptances, which the places of the other records name.
    assert_eq!(hashes(accepted), [BEARS.0, HURRY.0, HOURLY.0]);
    let order: Vec<i32> = s.accepted().iter().map(|quest| quest.0).collect();
    assert_eq!(hashes(accepted), order);
    let state = &accepted[0].task_progress;
    assert_eq!((state.task1, state.task2, state.completed), (2, 4, 0));
    assert_eq!(hashes(completed), [WOLVES.0]);
    let state = &completed[0].task_progress;
    assert_eq!((state.completed, state.count), (1, 1));
}

/// The ids are given when the connection attaches, so the first answer already names every quest.
#[tokio::test]
async fn a_new_connection_gets_the_names_of_a_loaded_log() {
    let mut s = stay().await;
    s.accept(&[WOLVES, BEARS]);
    s.finish(WOLVES, None);
    let all = ask(&mut s, 1);
    let (accepted, completed) = &all[0];
    let named = |list: &[QuestStatusCpp]| -> Vec<u64> {
        list.iter().map(|quest| quest.quest.net_guid).collect()
    };
    let (accepted, completed) = (named(accepted), named(completed));
    assert_eq!((accepted.len(), completed.len()), (1, 1));
    let cache = s.h.instance.zone().unwrap().netguids();
    for (guid, quest) in [(accepted[0], BEARS), (completed[0], WOLVES)] {
        let object = cache.lookup(ro_net_ue::NetGuid(guid)).unwrap();
        let name = object.path.as_ref().unwrap().name.to_text().unwrap();
        assert_eq!(name, format!("Quest{}", quest.0));
    }
}

/// Asked twice in a tick, answered once.
#[tokio::test]
async fn a_repeated_request_of_one_tick_is_answered_once() {
    let mut s = stay().await;
    s.accept(&[WOLVES]);
    assert_eq!(ask(&mut s, 3).len(), 1);
    assert_eq!(ask(&mut s, 1).len(), 1, "and again in the next one");
}

/// Once the client has the server's number for a quest it names the quest by that number alone.
#[tokio::test]
async fn a_quest_is_named_back_by_the_number_the_server_gave_it() {
    let mut s = stay().await;
    let mark = s.mark();
    s.accept(&[WOLVES, BEARS]);
    let told = s.calls::<pawn::ClinetNewAcceptQuestParams>(mark);
    let bears = told[1].new_quest_durum.clone().unwrap().quest;
    assert_eq!(bears.export, None);
    s.abandon(bears.clone());
    assert_eq!(s.accepted(), [WOLVES]);
    let giver = s.giver();
    s.send(&[accept_call(bears, giver)]);
    assert_eq!(s.accepted(), [WOLVES, BEARS]);
}

/// The client's engine keeps the spelling of a name it met first.
#[tokio::test]
async fn the_case_of_a_path_does_not_matter() {
    let mut s = stay().await;
    let giver = s.giver();
    let odd = by_path("/Game/MMO/quests/Test/QUEST1.quest1");
    s.send(&[accept_call(odd, giver)]);
    assert_eq!(s.accepted(), [WOLVES]);
}

/// The lists after giving a quest up are the log again, and the next places follow from them.
#[tokio::test]
async fn the_lists_after_an_abandon_equal_the_log() {
    let mut s = stay().await;
    s.accept(&[WOLVES, BEARS, HURRY]);
    let mark = s.mark();
    s.abandon(by_path(&path(WOLVES)));
    let all = lists(&s, mark);
    assert_eq!(all.len(), 1);
    assert_eq!(hashes(&all[0].0), [BEARS.0, HURRY.0]);
    assert_eq!(hashes(&all[0].1), [] as [i32; 0]);
    let mark = s.mark();
    s.abandon(by_path(&path(HURRY)));
    let index = s.calls::<pawn::ClinetGiveQuestParams>(mark)[0].index;
    assert_eq!(index, Some(1));
}
