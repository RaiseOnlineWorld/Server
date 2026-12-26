//! What one zone adds up while it is measured.

use crate::clock::TickTimes;
use crate::report::{Happened, Peaks, RequestCost, Spread, TcpKind, UdpKind, ZoneReport, nanos};
use crate::zone::{PERIOD, TICK_HZ};
use std::collections::BTreeMap;
use std::time::Duration;

/// What is counted while the measurement runs.
#[derive(Default)]
pub struct Tally {
    pub ticks: u64,
    pub overruns: u64,
    pub totals: Vec<u64>,
    pub parts: BTreeMap<&'static str, Vec<u64>>,
    pub requests: BTreeMap<&'static str, (u64, Duration)>,
    pub tcp: BTreeMap<&'static str, TcpKind>,
    pub udp: BTreeMap<&'static str, UdpKind>,
    pub datagrams: u64,
    pub datagram_bytes: u64,
    pub peaks: Peaks,
    pub stalls: u64,
    pub refused_inputs: u64,
    pub closed: u64,
    pub item_transactions: u64,
    pub saves: u64,
    /// Heap blocks of the ticks, while the feature `heap` counts them.
    pub heap_blocks: Option<u64>,
}

impl Tally {
    /// Adds one tick, for which `waiting` inputs were queued and which took `blocks` heap blocks.
    pub fn tick(&mut self, times: &TickTimes, waiting: usize, blocks: Option<u64>) {
        self.ticks = self.ticks.saturating_add(1);
        self.totals.push(nanos(times.total));
        if times.total > PERIOD {
            self.overruns = self.overruns.saturating_add(1);
        }
        for (part, time) in &times.parts {
            let samples = self.parts.entry(part.as_str()).or_default();
            samples.push(nanos(*time));
        }
        for (kind, cost) in &times.requests {
            let sum = self.requests.entry(*kind).or_default();
            sum.0 = sum.0.saturating_add(cost.count);
            sum.1 = sum.1.saturating_add(cost.time);
        }
        if let Some(blocks) = blocks {
            let sum = self.heap_blocks.get_or_insert(0);
            *sum = sum.saturating_add(blocks);
        }
        self.peaks.inbound_queue = self.peaks.inbound_queue.max(waiting);
    }

    /// The report of the zone `zone`, whose players received `received` bytes that hash to
    /// `output_hash`.
    pub fn report(
        self,
        zone: String,
        happened: Happened,
        received: u64,
        output_hash: u64,
    ) -> ZoneReport {
        // Bytes per player and second of game time, which is ticks / rate seconds.
        let players = u64::try_from(happened.players).unwrap_or(u64::MAX);
        let bytes_per_player_per_s = received
            .saturating_mul(u64::from(TICK_HZ))
            .checked_div(players.saturating_mul(self.ticks))
            .unwrap_or(0);
        ZoneReport {
            zone,
            ticks: self.ticks,
            tick: Spread::of(self.totals),
            overruns: self.overruns,
            parts: self
                .parts
                .into_iter()
                .map(|(name, samples)| (name.to_owned(), Spread::of(samples)))
                .collect(),
            requests: self
                .requests
                .into_iter()
                .map(|(name, (count, time))| {
                    let mean_ns = nanos(time).checked_div(count).unwrap_or(0);
                    (name.to_owned(), RequestCost { count, mean_ns })
                })
                .collect(),
            tcp: named(self.tcp),
            udp: named(self.udp),
            datagrams: self.datagrams,
            datagram_bytes: self.datagram_bytes,
            bytes_per_player_per_s,
            peaks: self.peaks,
            happened,
            output_hash,
            heap_blocks_per_tick: self
                .heap_blocks
                .and_then(|blocks| blocks.checked_div(self.ticks)),
        }
    }
}

fn named<V>(map: BTreeMap<&'static str, V>) -> BTreeMap<String, V> {
    map.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_game::instance::TickPart;

    #[test]
    fn two_players_of_30_ticks_received_for_one_second() {
        let mut tally = Tally::default();
        for ms in 1..=30 {
            let mut times = TickTimes {
                total: Duration::from_millis(ms + 5),
                ..TickTimes::default()
            };
            times
                .parts
                .insert(TickPart::Apply, Duration::from_millis(ms));
            tally.tick(&times, 7, None);
        }
        let happened = Happened {
            players: 2,
            ..Happened::default()
        };
        let report = tally.report("town".to_owned(), happened, 5_000, 1);
        assert_eq!(report.bytes_per_player_per_s, 2_500);
        assert_eq!(report.parts["apply"].max_ns, 30_000_000);
        // 34 and 35 ms are over the 33.3 ms of a tick.
        assert_eq!((report.ticks, report.overruns), (30, 2));
        assert_eq!(report.peaks.inbound_queue, 7);
        assert_eq!(report.heap_blocks_per_tick, None);
    }
}
