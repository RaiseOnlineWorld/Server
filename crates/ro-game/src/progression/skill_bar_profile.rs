//! The skill bar profiles of the H menu's Save/Load window, entries 1# to 4# (F 20690 / F 20691, official guides
//! 2024-09-18; RE-3.1, `docs/phase-11/re-p11-re31-skillbar-saveload-server-limit.md` on phase-4-item): the client
//! emits the socket.io events `saveskillbar`, `loadskillbar` and `skillbarremove`, and the server keeps the profiles.
//!
//! Only the limit on a load is kept here (K411 (15), resolved by RE-3.1: the client has no timer, so the server
//! refuses a load that comes too soon). The requests arrive on the clan socket's `character-shortcuts` (RE-3.1 part
//! 2, catalog `clan.c2s.character_shortcuts`; `ro_social::skill_bar`), and the server's desk
//! (`ro_server::skill_bar_desk`) asks one [`LoadGate`] per character before it reads the stored profiles.

use std::time::{Duration, Instant};

/// A profile is loaded once in 10 minutes at most (F 20690). Saving and deleting have no limit in the guide.
pub const LOAD_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// When a character last loaded a skill bar profile, and whether it may load one now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LoadGate {
    last: Option<Instant>,
}

impl LoadGate {
    /// A load at `now`: allowed when none was in the last [`LOAD_INTERVAL`], and then the next wait starts from
    /// `now`. A refused load changes nothing.
    ///
    /// # Errors
    /// The time left until the next load is allowed.
    pub fn try_load(&mut self, now: Instant) -> Result<(), Duration> {
        let left = self
            .last
            .map(|at| LOAD_INTERVAL.saturating_sub(now.saturating_duration_since(at)))
            .filter(|left| *left > Duration::ZERO);
        match left {
            Some(left) => Err(left),
            None => {
                self.last = Some(now);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F 20690: a second load inside 10 minutes is refused with the time left; at 10 minutes it is allowed.
    #[test]
    fn a_profile_loads_once_in_ten_minutes() {
        let start = Instant::now();
        let mut gate = LoadGate::default();
        assert_eq!(gate.try_load(start), Ok(()), "the first load");
        let minute = Duration::from_secs(60);
        assert_eq!(gate.try_load(start + minute), Err(9 * minute));
        let almost = start + LOAD_INTERVAL - Duration::from_millis(1);
        assert_eq!(gate.try_load(almost), Err(Duration::from_millis(1)));
        assert_eq!(gate.try_load(start + LOAD_INTERVAL), Ok(()));
        assert_eq!(
            gate.try_load(start + LOAD_INTERVAL + minute),
            Err(9 * minute),
            "the wait starts again from the allowed load"
        );
    }

    /// A refused load does not move the wait.
    #[test]
    fn a_refused_load_keeps_the_wait() {
        let start = Instant::now();
        let mut gate = LoadGate::default();
        assert_eq!(gate.try_load(start), Ok(()));
        let half = LOAD_INTERVAL / 2;
        assert_eq!(gate.try_load(start + half), Err(half), "vacuum guard");
        assert_eq!(gate.try_load(start + LOAD_INTERVAL), Ok(()));
    }
}
