//! The official rule for leaving a running event (Phase 7 Task 14): the second leave within seven days
//! bars the character from the next three occurrences of that event ([`LeaveBan`], PN 4.2.0). An event
//! without the rule, such as Deathmatch, never bars.
//!
//! **What counts as a leave** is the caller's: `Server_PvpEscape`, or a connection that is not back within
//! 60 seconds (K226 (3)). Each is reported once, when the character's place in the room is given up.
//!
//! **What counts as an occurrence:** one start of the event, however many rooms it opened; one that was
//! cancelled does not count (guessed). Nothing is written when an occurrence passes: the record keeps the
//! occurrence of the second leave, and the caller counts the ones after it.

use ro_content::event::config::LeaveBan;

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// `game.character_event_ban` with the proposed column `banned_after_run_id`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeaveRecord {
    /// Leaves that count together now.
    pub escape_count: u32,
    /// Bans so far.
    pub ban_count: u32,
    /// The last leave, Unix seconds.
    pub last_escape_at: Option<i64>,
    /// The occurrence (`event_run_id`) of the leave that brought the last ban.
    pub banned_after_run: Option<i64>,
}

impl LeaveRecord {
    /// The record after a leave from the occurrence `run`; `None` = the event has no penalty and nothing
    /// is written.
    ///
    /// The table keeps the last leave only, so the days are counted from one leave to the next. With the
    /// official two leaves that is the same as counting from the first. A leave exactly `window_days`
    /// after the last one starts the count again.
    #[must_use]
    pub fn after_leave(&self, rule: Option<&LeaveBan>, run: i64, now: i64) -> Option<Self> {
        let rule = rule?;
        let window = i64::from(rule.window_days.get()) * SECONDS_PER_DAY;
        // A clock that stepped back gives a negative distance: still within the window.
        let counts_on = self
            .last_escape_at
            .is_some_and(|last| now.saturating_sub(last) < window);
        let earlier = if counts_on { self.escape_count } else { 0 };
        let escapes = earlier.saturating_add(1);
        let last_escape_at = Some(self.last_escape_at.map_or(now, |last| last.max(now)));
        Some(if escapes >= u32::from(rule.leaves.get()) {
            Self {
                escape_count: 0,
                ban_count: self.ban_count.saturating_add(1),
                last_escape_at,
                banned_after_run: Some(run),
            }
        } else {
            Self {
                escape_count: escapes,
                last_escape_at,
                ..*self
            }
        })
    }

    /// Whether the character is barred from an occurrence before which `occurrences_since` others took
    /// place after [`Self::banned_after_run`]. An occurrence whose registration is open beside this one and
    /// that starts sooner is one of them.
    pub fn is_barred(&self, rule: Option<&LeaveBan>, occurrences_since: u32) -> bool {
        rule.is_some_and(|rule| {
            self.banned_after_run.is_some()
                && occurrences_since < u32::from(rule.barred_events.get())
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::num::NonZeroU8;

    const NOW: i64 = 1_797_937_200;

    fn official() -> LeaveBan {
        LeaveBan {
            leaves: NonZeroU8::new(2).unwrap(),
            window_days: NonZeroU8::new(7).unwrap(),
            barred_events: NonZeroU8::new(3).unwrap(),
        }
    }

    fn left_once() -> LeaveRecord {
        LeaveRecord::default()
            .after_leave(Some(&official()), 10, NOW)
            .unwrap()
    }

    #[test]
    fn first_leave_is_free() {
        let record = left_once();
        assert_eq!((record.escape_count, record.ban_count), (1, 0));
        assert!(!record.is_barred(Some(&official()), 0));
    }

    #[test]
    fn second_leave_bars_three_runs() {
        let record = left_once()
            .after_leave(Some(&official()), 12, NOW + 7 * SECONDS_PER_DAY - 1)
            .unwrap();
        assert_eq!(
            record,
            LeaveRecord {
                escape_count: 0,
                ban_count: 1,
                last_escape_at: Some(NOW + 7 * SECONDS_PER_DAY - 1),
                banned_after_run: Some(12),
            }
        );
        for before in 0..3 {
            assert!(record.is_barred(Some(&official()), before), "{before}");
        }
    }

    #[test]
    fn fourth_run_is_open_again() {
        let record = left_once().after_leave(Some(&official()), 12, NOW).unwrap();
        assert!(!record.is_barred(Some(&official()), 3));
        // The next leave is a first one again.
        let next = record.after_leave(Some(&official()), 16, NOW + 1).unwrap();
        assert_eq!((next.escape_count, next.ban_count), (1, 1));
        assert!(!next.is_barred(Some(&official()), 3));
    }

    #[test]
    fn old_leave_is_forgotten() {
        let record = left_once()
            .after_leave(Some(&official()), 30, NOW + 7 * SECONDS_PER_DAY)
            .unwrap();
        assert_eq!((record.escape_count, record.ban_count), (1, 0));
    }

    #[test]
    fn deathmatch_never_bars() {
        assert_eq!(left_once().after_leave(None, 12, NOW), None);
        let banned = LeaveRecord {
            banned_after_run: Some(12),
            ..LeaveRecord::default()
        };
        assert!(!banned.is_barred(None, 0));
    }

    #[test]
    fn a_clock_step_back_forgets_no_leave() {
        let record = left_once()
            .after_leave(Some(&official()), 12, NOW - 30 * SECONDS_PER_DAY)
            .unwrap();
        assert_eq!(record.ban_count, 1);
        assert_eq!(record.last_escape_at, Some(NOW));
    }
}
