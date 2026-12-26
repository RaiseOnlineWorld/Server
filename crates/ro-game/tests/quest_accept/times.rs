//! The times of the quests as the client sees them (Phase 5 Task 13): the list a quest leaves when it may come
//! again or ran out, and the dates in the server's zone. What the database keeps of it is in
//! `save/quest_days.rs`.

use ro_db::{OwedPoints, QuestResets, QuestRow};
use ro_game::game_day::{DAILY_RESET_MINUTE_UTC, game_day};
use ro_game::helper::period_start;
use ro_game::quest::schedule::{daily_reset, repeatable_at};
use ro_protocol::facts;

use super::*;

/// Finishes [`HOURLY`] now, as the turn-in will.
fn finish_hourly(s: &mut Stay) -> Timestamp {
    s.accept(&[HOURLY]);
    let again = repeatable_at(&s.quest(HOURLY), s.now()).unwrap();
    s.finish(HOURLY, Some(again));
    again
}

/// The hashes of the finished quests in each list sent since `mark`.
fn completed(s: &Stay, mark: usize) -> Vec<Vec<i32>> {
    s.calls::<pawn::UpdateCompletedQuestInfoParams>(mark)
        .into_iter()
        .map(|p| {
            let list = p.completed_quests_data.unwrap_or_default();
            list.iter().map(|q| q.task_progress.quest_hash).collect()
        })
        .collect()
}

#[tokio::test]
async fn a_repeat_opens_exactly_at_its_time() {
    let mut s = stay().await;
    let start = s.now();
    let again = finish_hourly(&mut s);
    assert_eq!(again, start + SignedDuration::from_hours(i64::from(HOURS)));
    s.accept(&[HOURLY]);
    assert_eq!(s.accepted(), []);
    let wait = again.duration_since(s.now()) - SignedDuration::from_millis(1);
    s.advance(wait);
    s.accept(&[HOURLY]);
    assert_eq!(s.accepted(), [], "a millisecond early");
    s.advance(SignedDuration::from_millis(1));
    s.accept(&[HOURLY]);
    assert_eq!(s.accepted(), [HOURLY]);
    assert_eq!(s.log().get(HOURLY).unwrap().count(), 1, "and was done once");
}

// covers: rpc:ModularPlayerCharacter_C.UpdateCompletedQuestInfo
#[tokio::test]
async fn a_repeat_that_opens_sends_the_completed_list() {
    let mut s = stay().await;
    s.accept(&[WOLVES]);
    s.finish(WOLVES, None);
    let again = finish_hourly(&mut s);
    let wait = again.duration_since(s.now());
    let mark = s.mark();
    s.advance(wait - SignedDuration::from_secs(2));
    s.advance(SignedDuration::from_secs(1));
    assert_eq!(completed(&s, mark), [] as [Vec<i32>; 0]);
    s.advance(SignedDuration::from_secs(1));
    s.advance(SignedDuration::from_secs(1));
    assert_eq!(completed(&s, mark), [vec![WOLVES.0]], "once");
    // It is out of the list that is sent, and still finished in the log: its count goes on.
    assert!(s.log().has_finished(&s.quest(HOURLY)));
}

/// An expiry looks to the client like giving the quest up.
#[tokio::test]
async fn a_quest_that_runs_out_leaves_the_list() {
    let mut s = stay().await;
    s.accept(&[HURRY, BEARS]);
    let limit = SignedDuration::from_mins(i64::from(MINUTES));
    s.advance(limit);
    assert_eq!(s.accepted(), [HURRY, BEARS]);
    let mark = s.mark();
    s.advance(SignedDuration::from_secs(1));
    assert_eq!(s.accepted(), [BEARS]);
    assert_eq!(
        s.told(mark),
        ["ClinetGiveQuest", "UpdateAcceptedCompletedQuests"]
    );
    let known = ro_db::QuestCount {
        quest: HURRY,
        count: 0,
    };
    assert_eq!(s.quest_jobs(), [QuestChange::Abandon(known)]);
}

/// The client compares the dates with the clock of a machine in Turkey.
#[tokio::test]
async fn the_wire_dates_carry_the_server_zone() {
    let mut s = stay().await;
    let mark = s.mark();
    s.accept(&[HURRY]);
    let told = s.calls::<pawn::ClinetNewAcceptQuestParams>(mark);
    let state = told[0].new_quest_durum.clone().unwrap().task_progress;
    let ticks = |minutes: i64| {
        (s.now().as_millisecond() + minutes * 60_000) * facts::UDP_DATE_TIME_TICKS_PER_MS
            + facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS
    };
    // the official zone, UTC+3 (`server_utc_offset_hours`)
    assert_eq!(facts::UDP_DATE_TIME_SERVER_LOCAL_OFFSET_S, 180 * 60);
    assert_eq!(state.accep_date.ticks, ticks(180));
    let end = ticks(180 + i64::from(MINUTES));
    assert_eq!(state.quest_expiration_date.ticks, end);
}

/// K228 (3): 168 hours are a week from the turn-in, to the second.
#[test]
fn a_weekly_quest_waits_seven_days_from_its_turn_in() {
    let mut quest = hunt(HOURLY);
    quest.repeat_hours = Some(168);
    let at = |text: &str| text.parse::<Timestamp>().unwrap();
    let done = at("2026-12-22T21:59:58+03:00");
    let again = at("2026-12-29T21:59:58+03:00");
    assert_eq!(repeatable_at(&quest, done), Some(again));
    quest.repeat_hours = None;
    assert_eq!(repeatable_at(&quest, done), None);
}

/// The assistant's day is the game day. Needs the zone of `phase-4/p4-helper` in the facts.
#[test]
fn the_helper_uses_the_same_day() {
    let at: Timestamp = "2026-12-22T21:59:59.999+03:00".parse().unwrap();
    let start: Timestamp = "2026-12-21T22:00:00+03:00".parse().unwrap();
    let next = at.as_millisecond() + 1;
    let minute = DAILY_RESET_MINUTE_UTC;
    assert_eq!(
        period_start(at.as_millisecond(), minute),
        start.as_millisecond()
    );
    assert_eq!(period_start(next, minute), next);
    // The setting `daily_reset_minute_utc` moves it (P9-355): an hour later, the old day still runs.
    let later = minute + 60;
    assert_eq!(
        period_start(next, later),
        start.as_millisecond() + 3_600_000
    );
    let first = game_day(at, DAILY_RESET_MINUTE_UTC);
    assert_eq!(first.starts_at(DAILY_RESET_MINUTE_UTC), start);
    let shown = facts::UDP_HELPER_RESET_LOCAL_S - facts::UDP_HELPER_SERVER_UTC_OFFSET_S;
    assert_eq!(shown, i64::from(DAILY_RESET_MINUTE_UTC) * 60);
}

/// A clock that steps back over the reset neither resets again nor clears what was done meanwhile.
#[test]
fn a_clock_that_steps_back_resets_nothing_twice() {
    let content = world(vec![hunt(WOLVES)])
        .quest_reset_hash(QuestHash(WOLVES.0))
        .build()
        .unwrap();
    let at = |text: &str| text.parse::<Timestamp>().unwrap();
    let due = |done: &str, last: Option<&str>, now: &str| {
        let row = QuestRow {
            quest: WOLVES,
            hash: QuestHash(WOLVES.0),
            completed: true,
            tasks: [0; 5],
            accepted_at: at(done),
            completed_at: Some(at(done)),
            count: 1,
            repeatable_at: None,
            expires_at: None,
            owed: OwedPoints::default(),
        };
        let log = QuestLog::from_stored(ro_util::CharacterId(1), &[row], &content.quests);
        let last = QuestResets {
            character: last.map(at),
            account: None,
        };
        let minute = DAILY_RESET_MINUTE_UTC;
        let reset = daily_reset(&log, &content.quests, &last, at(now), minute);
        assert_eq!(reset.character, !reset.quests.is_empty());
        reset.character
    };
    let (before, reset) = ("2026-12-22T21:59:00+03:00", "2026-12-22T22:00:01+03:00");
    assert!(due(before, None, reset), "vacuum guard");
    // Back to 21:58; the quest is done again at 21:59, and 22:00 comes a second time.
    assert!(!due(before, Some(reset), before));
    assert!(!due(before, Some(reset), reset));
    assert!(due(before, Some(reset), "2026-12-23T22:00:00+03:00"));
    // Done on the new day, no reset recorded yet: it stays.
    assert!(!due(reset, None, "2026-12-22T23:00:00+03:00"));
}
