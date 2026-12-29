//! The month of the action points (Phase 6 Task 18) over entries of a real instance with the writer and the
//! repository. The clock starts on 6 December 2025; the next month of points begins on 1 January at 22:00
//! Turkish time.

use super::quests::*;
use super::*;
use jiff::civil::{Date, date};

/// From the start of the clock to the end of the month.
const TO_JANUARY: u64 = 2_294_000;

impl Stay {
    fn points(&mut self) -> i32 {
        self.player().action_points
    }

    async fn stored_points(&self) -> (i32, Option<Date>) {
        let characters = &self.f.characters.inner;
        let row = characters.load(self.character).await.unwrap().unwrap();
        (row.action_points, row.action_points_reset_day)
    }

    /// Lets the writer do what is queued.
    async fn written(&mut self) {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    fn pass(&mut self, seconds: u64) {
        self.f.clock.advance(Duration::from_secs(seconds));
        self.tick();
    }
}

/// `reset_happens_once_across_a_restart`, `a_new_day_inside_the_month_resets_nothing`.
#[tokio::test(start_paused = true)]
async fn the_action_points_end_with_their_month() {
    let mut s = stay_in(content_of([]), &[]).await;
    s.player().earn_action_points(8);
    s.save();
    s.written().await;
    assert_eq!(s.stored_points().await, (8, Some(date(2025, 12, 5))));
    s.pass(5 * 86_400);
    assert_eq!(s.points(), 8, "another day of the month");
    s.player().earn_action_points(4);
    s.pass(TO_JANUARY - 5 * 86_400 - 1);
    assert_eq!(s.points(), 12);
    s.written().await;
    s.pass(1);
    assert_eq!(s.points(), 0);
    s.written().await;
    let january = Some(date(2026, 1, 1));
    assert_eq!(s.stored_points().await, (0, january), "saved at once");
    s.player().earn_action_points(3);
    s.pass(2);
    assert_eq!(s.points(), 3, "once");
    s.leave().await;
    s.written().await;
    s.enter().await;
    assert_eq!(s.points(), 3, "nor after another entry");
    assert_eq!(s.stored_points().await, (3, january));
}

/// P9-441: the client hears the end of a month of action points once: `Client_ResetPointCallback(ActionPoint)`
/// with `SendClientActionPointsChange(0)` at the change, nothing on the later passes. The harness's player has
/// no UDP session, so each call shows as the line of a dropped call, which names it.
// covers: rpc:ModularPlayerCharacter_C.Client_ResetPointCallback
#[tokio::test(start_paused = true)]
async fn the_end_of_a_month_is_told_once() {
    let mut s = stay_in(content_of([]), &[]).await;
    s.player().earn_action_points(8);
    s.pass(TO_JANUARY - 1);
    let log = crate::log_lines::LogLines::default();
    {
        let _guard = log.install();
        s.pass(1);
        s.pass(2);
        s.pass(86_400);
    }
    assert_eq!(s.points(), 0);
    assert_eq!(log.count(&["Client_ResetPointCallback"]), 1);
    assert_eq!(log.count(&["SendClientActionPointsChange"]), 1);
}

/// `offline_player_is_reset_at_login`.
#[tokio::test(start_paused = true)]
async fn a_player_who_was_away_starts_the_month_at_nothing() {
    let mut s = stay_in(content_of([]), &[]).await;
    s.player().earn_action_points(8);
    s.leave().await;
    s.written().await;
    s.f.clock.advance(Duration::from_secs(TO_JANUARY - 1));
    s.enter().await;
    assert_eq!(s.points(), 8, "the month is not over");
    s.leave().await;
    s.written().await;
    s.f.clock.advance(Duration::from_secs(1));
    s.enter().await;
    assert_eq!(s.points(), 0);
    s.save();
    s.written().await;
    assert_eq!(s.stored_points().await, (0, Some(date(2026, 1, 1))));
}
