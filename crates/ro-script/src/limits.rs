//! The limits of the script host and the meter that enforces time.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ro_util::Clock;

use crate::error::ScriptError;

/// The hooks one request asks at most: `CanAccept` and `Accepted` for an accept, `CanTurnIn` and `TurnedIn`
/// for a turn-in. The instance reserves the steps of all of them before the first call, so a tick must hold
/// them together.
pub const HOOKS_PER_REQUEST: u64 = 2;

/// The limits of the script host. Every value is `guessed` (ours, not a value of the game).
///
/// **Steps limit a script, the clock does not.** A step is one interrupt of Luau: a function call, a
/// return or a loop turn. Counting them gives the same result on every machine and with a clock that
/// stands still (R-ARCH-8), and a thread the system parked for a moment refuses no innocent player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptLimits {
    /// The steps of one call: running the quest's file and its hook.
    pub call_steps: u64,
    /// The steps of one instance per tick; a call that might not fit waits for the next tick.
    pub tick_steps: u64,
    /// When the calls of a tick have taken this long, the next ones wait for the next tick. Nothing is
    /// refused by it.
    pub tick_time: Duration,
    /// Ends a call that ran this long although it did not use up its steps. Wide on purpose: reaching it
    /// is a fault of the host.
    pub call_backstop: Duration,
    /// The memory one call may add, in bytes. It bounds what a single library call can work on.
    pub call_bytes: usize,
    /// The memory of one VM, in bytes.
    pub vm_bytes: usize,
    /// The steps of one file while it is loaded and checked (never in a tick).
    pub load_steps: u64,
    /// The backstop of one file while it is loaded.
    pub load_backstop: Duration,
    /// The most requests of one hook.
    pub call_actions: usize,
    /// The cost units one hook may spend on API functions (`crate::api::ApiFunction::cost`).
    pub call_cost: u32,
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            call_steps: 10_000,
            tick_steps: 40_000,
            tick_time: Duration::from_millis(4),
            call_backstop: Duration::from_millis(50),
            call_bytes: 256 * 1024,
            vm_bytes: 16 * 1024 * 1024,
            load_steps: 100_000,
            load_backstop: Duration::from_secs(1),
            call_actions: 8,
            call_cost: 1_000,
        }
    }
}

impl ScriptLimits {
    /// Checks that the limits fit together.
    ///
    /// # Errors
    /// [`ScriptError::Limits`] names the first contradiction.
    pub fn validate(&self) -> Result<(), ScriptError> {
        if self.call_steps == 0 || self.load_steps == 0 {
            return Err(ScriptError::Limits("a step limit is 0"));
        }
        if self.call_steps > self.tick_steps {
            return Err(ScriptError::Limits(
                "one call may take more steps than a tick has: no call could ever start",
            ));
        }
        if self.call_steps.saturating_mul(HOOKS_PER_REQUEST) > self.tick_steps {
            return Err(ScriptError::Limits(
                "the hooks of one request do not fit into a tick: an accept or a turn-in with two \
                 hooks could never start",
            ));
        }
        if self.tick_time.is_zero() || self.call_backstop.is_zero() || self.load_backstop.is_zero()
        {
            return Err(ScriptError::Limits("a time limit is 0"));
        }
        // 0 means "no limit" to the VM.
        if self.call_bytes == 0 || self.vm_bytes == 0 {
            return Err(ScriptError::Limits("a memory limit is 0"));
        }
        if self.call_bytes > self.vm_bytes / 2 {
            return Err(ScriptError::Limits(
                "one call may use more than half of the VM's memory",
            ));
        }
        Ok(())
    }
}

/// Why the meter stopped a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopReason {
    /// The backstop of the clock.
    Time,
    /// The steps are used up.
    Steps,
}

impl StopReason {
    /// The message of the log line.
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::Time => "the backstop of the clock is reached",
            Self::Steps => "the step limit is reached",
        }
    }
}

/// A stop and the line it happened in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) reason: StopReason,
    pub(crate) line: Option<u32>,
}

/// What a finished run used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Used {
    pub(crate) steps: u64,
    pub(crate) time: Duration,
    pub(crate) stop: Option<Stop>,
}

#[derive(Debug)]
struct Run {
    started: Instant,
    deadline: Instant,
    steps: u64,
    steps_left: u64,
    stopped: Option<Stop>,
}

/// Measures the run in progress. The VM's interrupt asks it at every call and loop turn. The lock is
/// never contended: the VM and its host live in one task.
pub(crate) struct Meter {
    clock: Arc<dyn Clock>,
    run: Mutex<Option<Run>>,
}

impl Meter {
    pub(crate) fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            run: Mutex::new(None),
        }
    }

    fn run(&self) -> MutexGuard<'_, Option<Run>> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts to measure.
    pub(crate) fn start(&self, steps: u64, backstop: Duration) {
        let now = self.clock.now();
        *self.run() = Some(Run {
            started: now,
            deadline: now.checked_add(backstop).unwrap_or(now),
            steps,
            steps_left: steps,
            stopped: None,
        });
    }

    /// Ends the run; a stop is reported even if the script went on after it.
    pub(crate) fn finish(&self) -> Used {
        match self.run().take() {
            Some(run) => Used {
                steps: run.steps.saturating_sub(run.steps_left),
                time: self.clock.now().saturating_duration_since(run.started),
                stop: run.stopped,
            },
            None => Used::default(),
        }
    }

    /// One step of the script. Once a run is stopped, every further step fails too. `line` is asked
    /// only at the stop.
    pub(crate) fn step(&self, line: impl FnOnce() -> Option<u32>) -> Result<(), StopReason> {
        let mut guard = self.run();
        // Nothing is measured while the host itself works in the VM.
        let Some(run) = guard.as_mut() else {
            return Ok(());
        };
        if let Some(stop) = run.stopped {
            return Err(stop.reason);
        }
        let reason = match run.steps_left.checked_sub(1) {
            None => StopReason::Steps,
            Some(left) => {
                run.steps_left = left;
                if self.clock.now() < run.deadline {
                    return Ok(());
                }
                StopReason::Time
            }
        };
        run.stopped = Some(Stop {
            reason,
            line: line(),
        });
        Err(reason)
    }
}

#[cfg(test)]
mod tests {
    use ro_util::ManualClock;

    use super::*;

    #[test]
    fn the_default_limits_fit_together() {
        assert_eq!(ScriptLimits::default().validate(), Ok(()));
    }

    #[test]
    fn contradicting_limits_are_refused() {
        let good = ScriptLimits::default();
        let bad = [
            ScriptLimits {
                call_steps: 0,
                ..good
            },
            ScriptLimits {
                call_steps: good.tick_steps + 1,
                ..good
            },
            ScriptLimits {
                call_steps: good.tick_steps / HOOKS_PER_REQUEST + 1,
                ..good
            },
            ScriptLimits {
                call_backstop: Duration::ZERO,
                ..good
            },
            ScriptLimits {
                vm_bytes: 0,
                ..good
            },
            ScriptLimits {
                call_bytes: good.vm_bytes,
                ..good
            },
        ];
        for limits in bad {
            assert!(
                matches!(limits.validate(), Err(ScriptError::Limits(_))),
                "{limits:?}"
            );
        }
    }

    #[test]
    fn the_steps_end_a_run_while_the_clock_stands_still() {
        let meter = Meter::new(Arc::new(ManualClock::new(0)));
        meter.start(2, Duration::from_millis(50));
        assert_eq!(meter.step(|| None), Ok(()));
        assert_eq!(meter.step(|| None), Ok(()));
        assert_eq!(meter.step(|| Some(4)), Err(StopReason::Steps));
        assert_eq!(meter.step(|| Some(5)), Err(StopReason::Steps), "it holds");
        assert_eq!(
            meter.finish(),
            Used {
                steps: 2,
                time: Duration::ZERO,
                stop: Some(Stop {
                    reason: StopReason::Steps,
                    line: Some(4),
                }),
            }
        );
        assert_eq!(meter.step(|| None), Ok(()), "nothing is measured");
    }

    #[test]
    fn the_backstop_ends_a_run_that_stands_still() {
        let clock = Arc::new(ManualClock::new(0));
        let meter = Meter::new(clock.clone());
        meter.start(10, Duration::from_millis(50));
        clock.advance(Duration::from_millis(49));
        assert_eq!(meter.step(|| None), Ok(()));
        clock.advance(Duration::from_millis(1));
        assert_eq!(meter.step(|| None), Err(StopReason::Time));
        let used = meter.finish();
        assert_eq!(used.time, Duration::from_millis(50));
        assert_eq!(used.steps, 2);
    }
}
