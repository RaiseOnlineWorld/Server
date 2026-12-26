//! Real time for the parts of a tick. The simulated world runs on a hand-moved clock, so its own
//! duration metric reads zero; this probe reads the machine's clock at the instance's marks.

use ro_game::instance::{InstanceInput, TickPart, TickProbe};
use ro_protocol::matrix;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The time and number of one kind of request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    /// How many were handled.
    pub count: u64,
    /// How long their handlers took together, in compute.
    pub time: Duration,
}

/// What one tick took.
#[derive(Debug, Clone, Default)]
pub struct TickTimes {
    /// The whole tick.
    pub total: Duration,
    /// Per part, in the order of [`TickPart::ALL`]; a part that did not run is missing.
    pub parts: BTreeMap<TickPart, Duration>,
    /// Per kind of input, within [`TickPart::Requests`].
    pub requests: BTreeMap<&'static str, Cost>,
}

#[derive(Debug, Default)]
struct State {
    began: Option<Instant>,
    part: Option<(TickPart, Instant)>,
    request: Option<(&'static str, Instant)>,
    times: TickTimes,
}

impl State {
    fn end_request(&mut self, now: Instant) {
        if let Some((kind, since)) = self.request.take() {
            let cost = self.times.requests.entry(kind).or_default();
            cost.count = cost.count.saturating_add(1);
            cost.time = cost
                .time
                .saturating_add(now.saturating_duration_since(since));
        }
    }

    fn end_part(&mut self, now: Instant) {
        self.end_request(now);
        if let Some((part, since)) = self.part.take() {
            let time = self.times.parts.entry(part).or_default();
            *time = time.saturating_add(now.saturating_duration_since(since));
        }
    }
}

/// The probe of one instance.
#[derive(Debug, Default)]
pub struct PartClock {
    state: Mutex<State>,
}

impl PartClock {
    fn state(&self) -> MutexGuard<'_, State> {
        // One thread ticks and reads; a poisoned lock only means an earlier panic of that thread.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A tick starts now.
    pub fn begin(&self) {
        let mut state = self.state();
        *state = State::default();
        state.began = Some(Instant::now());
    }

    /// The tick has ended: what it took.
    pub fn end(&self) -> TickTimes {
        let now = Instant::now();
        let mut state = self.state();
        state.end_part(now);
        let mut times = std::mem::take(&mut state.times);
        if let Some(began) = state.began.take() {
            times.total = now.saturating_duration_since(began);
        }
        times
    }
}

impl TickProbe for PartClock {
    fn enter(&self, part: TickPart) {
        let now = Instant::now();
        let mut state = self.state();
        state.end_part(now);
        state.part = Some((part, now));
    }

    fn request(&self, input: &InstanceInput) {
        let kind = input_kind(input);
        let now = Instant::now();
        let mut state = self.state();
        state.end_request(now);
        state.request = Some((kind, now));
    }
}

/// The name of an input in the report: a zone TCP message by its matrix record, the rest by what it
/// is.
pub fn input_kind(input: &InstanceInput) -> &'static str {
    match input {
        InstanceInput::Tcp { msg, .. } => {
            matrix::tcp_record(msg).map_or("tcp message without a matrix record", |r| r.id)
        }
        InstanceInput::Udp { .. } => "udp datagram",
        InstanceInput::PlayerJoin(_) => "player join",
        InstanceInput::PlayerLeave { .. } => "player leave",
        InstanceInput::UdpAttach(_) => "udp attach",
        InstanceInput::UdpDetached { .. } => "udp detached",
        InstanceInput::ItemTxnDone { .. } => "item transaction answer",
        InstanceInput::ChannelList(_) => "channel list",
        _ => "other input",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_entered_twice_is_added_up_and_an_absent_one_is_missing() {
        let clock = PartClock::default();
        clock.begin();
        clock.enter(TickPart::Input);
        clock.enter(TickPart::Apply);
        clock.enter(TickPart::Input);
        let times = clock.end();
        let parts: Vec<TickPart> = times.parts.keys().copied().collect();
        assert_eq!(parts, [TickPart::Input, TickPart::Apply]);
        assert!(times.parts.values().sum::<Duration>() <= times.total);
    }

    #[test]
    fn requests_are_counted_by_kind_and_a_new_tick_starts_from_nothing() {
        let clock = PartClock::default();
        clock.begin();
        clock.enter(TickPart::Requests);
        clock.request(&InstanceInput::Shutdown);
        clock.request(&InstanceInput::Shutdown);
        clock.enter(TickPart::PlayerTimers);
        let first = clock.end();
        assert_eq!(first.requests.len(), 1);
        assert_eq!(first.requests["other input"].count, 2);
        clock.begin();
        let second = clock.end();
        assert!(second.requests.is_empty() && second.parts.is_empty());
    }
}
