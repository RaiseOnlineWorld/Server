//! The waves of a dungeon (Phase 7 Task 11b): the wave spawner of Kaleb's arena, `EgyptionEventSpawner_C`.
//!
//! Its four numbers and what they are for are verified (`docs/data/tables/spawn_point.md`): a timer brings monsters, a
//! break of some seconds comes again and again, and a door opens some seconds after a player has entered. `guessed` is the
//! rest: a player has entered when it stands in the spawner's radius, each turn of the timer brings the next row of the
//! list, a turn that falls into a break comes at its end, and after the last row nothing more comes. With the numbers of
//! the level the six rows are through after 190 s, 40 s before the door opens.
//!
//! The monsters of the waves are no points of the run: the room counts only the `dungeonSpawner_C` slots.
//!
//! Pure: the instance spawns.

use std::time::{Duration, Instant};

use ro_content::event::dungeon::WaveTimes;

/// What is due.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaveStep {
    /// The waves that come now, by their place in the list.
    pub waves: Vec<usize>,
    /// The door opens now.
    pub opens_door: bool,
}

/// The waves of one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waves {
    times: WaveTimes,
    /// How many waves the list has.
    count: usize,
    started: Option<Instant>,
    /// The next wave.
    next: usize,
    is_door_open: bool,
}

impl Waves {
    /// `count` waves that wait for the first player.
    pub fn new(times: WaveTimes, count: usize) -> Self {
        Self {
            times,
            count,
            started: None,
            next: 0,
            is_door_open: false,
        }
    }

    /// Whether they still wait for a player.
    pub fn is_waiting(&self) -> bool {
        self.started.is_none()
    }

    /// Whether everything has come and the door is open.
    pub fn is_over(&self) -> bool {
        self.next >= self.count && self.is_door_open
    }

    /// The first player has entered; a second call changes nothing.
    pub fn start(&mut self, now: Instant) {
        self.started.get_or_insert(now);
    }

    /// When wave `index` comes, counted from the start; `None` = never.
    fn due(&self, index: usize) -> Option<Duration> {
        let turn = u32::try_from(index).ok()?.checked_add(1)?;
        let at = self.times.interval.checked_mul(turn)?;
        let every = self.times.break_every.as_millis();
        if every == 0 {
            return Some(at);
        }
        // The break after each full `break_every`.
        let into = at.as_millis().checked_rem(every)?;
        let into = Duration::from_millis(u64::try_from(into).ok()?);
        let is_in_break = at >= self.times.break_every && into < self.times.break_length;
        if is_in_break {
            at.checked_add(self.times.break_length.checked_sub(into)?)
        } else {
            Some(at)
        }
    }

    /// What is due at `now` and was not before.
    pub fn poll(&mut self, now: Instant) -> WaveStep {
        let mut step = WaveStep::default();
        let Some(started) = self.started else {
            return step;
        };
        let passed = now.saturating_duration_since(started);
        while self.next < self.count && self.due(self.next).is_some_and(|due| due <= passed) {
            step.waves.push(self.next);
            self.next += 1;
        }
        if !self.is_door_open && passed >= self.times.door_after {
            self.is_door_open = true;
            step.opens_door = true;
        }
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KALEB: WaveTimes = WaveTimes {
        interval: Duration::from_secs(30),
        break_every: Duration::from_secs(60),
        break_length: Duration::from_secs(10),
        door_after: Duration::from_secs(230),
    };

    /// The second at which each wave and the door came, looked at once a second.
    fn log(mut waves: Waves, seconds: u64) -> (Vec<u64>, Option<u64>) {
        let start = Instant::now();
        waves.start(start);
        let (mut came, mut door) = (Vec::new(), None);
        for second in 0..=seconds {
            let step = waves.poll(start + Duration::from_secs(second));
            came.extend(step.waves.iter().map(|_| second));
            if step.opens_door {
                assert_eq!(door.replace(second), None, "the door opens once");
            }
        }
        (came, door)
    }

    #[test]
    fn next_wave_waits_for_its_time() {
        let (came, _) = log(Waves::new(KALEB, 6), 600);
        assert_eq!(came, [30, 70, 90, 130, 150, 190]);
        let without_break = WaveTimes {
            break_every: Duration::ZERO,
            ..KALEB
        };
        assert_eq!(log(Waves::new(without_break, 3), 600).0, [30, 60, 90]);
    }

    #[test]
    fn door_opens_after_the_delay() {
        assert_eq!(log(Waves::new(KALEB, 6), 229).1, None);
        assert_eq!(log(Waves::new(KALEB, 6), 600).1, Some(230));
        // Also without a single wave.
        assert_eq!(log(Waves::new(KALEB, 0), 600), (vec![], Some(230)));
    }

    #[test]
    fn nothing_comes_before_a_player_entered() {
        let mut waves = Waves::new(KALEB, 6);
        let now = Instant::now();
        assert!(waves.is_waiting());
        assert_eq!(
            waves.poll(now + Duration::from_secs(900)),
            WaveStep::default()
        );
        waves.start(now + Duration::from_secs(900));
        waves.start(now + Duration::from_secs(2_000));
        let step = waves.poll(now + Duration::from_secs(930));
        assert_eq!(step.waves, [0], "the first player counts");
    }

    #[test]
    fn a_long_tick_loses_no_wave() {
        let mut waves = Waves::new(KALEB, 6);
        let now = Instant::now();
        waves.start(now);
        let step = waves.poll(now + Duration::from_secs(300));
        assert_eq!(
            (step.waves, step.opens_door),
            (vec![0, 1, 2, 3, 4, 5], true)
        );
        assert!(waves.is_over());
        assert_eq!(
            waves.poll(now + Duration::from_secs(900)),
            WaveStep::default()
        );
    }
}
