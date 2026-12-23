//! How fast a client of the official server sends (`ro-pcap walk-zone --rates`): the evidence the
//! limits of `ro_game::pace` are measured against (`docs/phase-3/guessed-values.md`).
//!
//! Per session the most datagrams, bytes and RPC calls that fell into any window of the lengths of
//! [`WINDOWS`], and the same per RPC. A datagram is counted as it was sent, resends included; a call
//! once, as the server takes it. The report holds counts and RPC names only.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The window lengths, in nanoseconds, with their names in the report.
const WINDOWS: [(&str, u128); 4] = [
    ("0.1 s", 100_000_000),
    ("1 s", 1_000_000_000),
    ("2 s", 2_000_000_000),
    ("10 s", 10_000_000_000),
];

/// The call a client makes once per NPC of the level at its entry.
const NPC_QUESTION: &str = ".ServerGetNpcClinet";

/// What a client sent: the time and the weight (1, or the bytes) of each event, in capture order.
type Events = Vec<(u128, u64)>;

/// The client's datagrams and calls of one session.
#[derive(Default)]
pub(super) struct Rates {
    datagrams: Events,
    bytes: Events,
    calls: BTreeMap<String, Events>,
    /// How many calls on objects of a class came over the channel of what actor.
    carried: BTreeMap<(&'static str, &'static str), usize>,
}

/// The largest weight of `events` in any window of `length`.
fn peak(events: &[(u128, u64)], length: u128) -> u64 {
    let mut sorted = events.to_vec();
    sorted.sort_unstable_by_key(|(at, _)| *at);
    let (mut first, mut held, mut most) = (0usize, 0u64, 0u64);
    for (at, weight) in &sorted {
        held = held.saturating_add(*weight);
        while let Some((old, gone)) = sorted.get(first)
            && at.saturating_sub(*old) >= length
        {
            held = held.saturating_sub(*gone);
            first += 1;
        }
        most = most.max(held);
    }
    most
}

/// `events` as a report line: how many, then the peak of every window.
fn line(name: &str, events: &Events) -> String {
    let mut out = format!("  {name}: {} in all;", events.len());
    for (window, length) in WINDOWS {
        let _ = write!(out, " {} in {window};", peak(events, length));
    }
    out
}

impl Rates {
    /// The client sent a datagram of `bytes` at `at`.
    pub(super) fn datagram(&mut self, at: u128, bytes: usize) {
        self.datagrams.push((at, 1));
        self.bytes
            .push((at, u64::try_from(bytes).unwrap_or(u64::MAX)));
    }

    /// The client called `name` at `at`.
    pub(super) fn call(&mut self, at: u128, name: String) {
        self.calls.entry(name).or_default().push((at, 1));
    }

    /// A call on an object of `class` came over the channel of `actor`.
    pub(super) fn carried(&mut self, actor: &'static str, class: &'static str) {
        *self.carried.entry((actor, class)).or_default() += 1;
    }

    /// The report of the session `n`.
    pub(super) fn report(&self, n: usize) -> String {
        let all: Events = self.calls.values().flatten().copied().collect();
        // The server's limit of calls leaves the question for an NPC out (`ro_game::pace`).
        let others: Events = self
            .calls
            .iter()
            .filter(|(name, _)| !name.ends_with(NPC_QUESTION))
            .flat_map(|(_, events)| events)
            .copied()
            .collect();
        let mut lines = vec![
            format!("session {n}: the most a client sent in any window"),
            line("datagrams", &self.datagrams),
            line("bytes", &self.bytes),
            line("calls", &all),
            line("calls without the NPC question", &others),
        ];
        lines.extend(self.calls.iter().map(|(name, events)| line(name, events)));
        lines.extend(self.carried.iter().map(|((actor, class), calls)| {
            format!("  {calls} calls on {class} over the channel of {actor}")
        }));
        lines.push(String::new());
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u128 = 1_000_000;

    /// A window is open at its end: events exactly one length apart never share it.
    #[test]
    fn a_peak_is_the_most_weight_of_one_window() {
        let events = [(0, 1), (999 * MS, 2), (1_000 * MS, 4), (5_000 * MS, 3)];
        assert_eq!(peak(&events, 1_000 * MS), 6);
        assert_eq!(peak(&events, 1_001 * MS), 7);
        assert_eq!(peak(&[], 1_000 * MS), 0);
    }

    #[test]
    fn a_report_counts_datagrams_and_calls_by_name() {
        let mut rates = Rates::default();
        rates.datagram(0, 40);
        rates.datagram(50 * MS, 60);
        rates.call(0, "A.One".to_owned());
        rates.call(0, "A.Two".to_owned());
        rates.call(3_000 * MS, "A.One".to_owned());
        let report = rates.report(2);
        assert!(
            report.contains("bytes: 2 in all; 100 in 0.1 s;"),
            "{report}"
        );
        assert!(
            report.contains("calls: 3 in all; 2 in 0.1 s; 2 in 1 s; 2 in 2 s; 3 in 10 s;"),
            "{report}"
        );
        assert!(report.contains("A.One: 2 in all; 1 in 0.1 s;"), "{report}");
    }
}
