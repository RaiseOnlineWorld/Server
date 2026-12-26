//! What a run found, as a file a later run is compared with, and as text.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// The layout of [`Report`]; raised by every change after which old and new files cannot be compared.
pub const SCHEMA: u32 = 1;

/// How a set of durations is spread, in nanoseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spread {
    /// The middle one.
    pub p50_ns: u64,
    /// 99 of 100 are at most this.
    pub p99_ns: u64,
    /// The longest.
    pub max_ns: u64,
    /// The average.
    pub mean_ns: u64,
}

/// `d` in nanoseconds.
pub fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

impl Spread {
    /// The spread of `samples` by nearest rank; zeros for none.
    pub fn of(mut samples: Vec<u64>) -> Self {
        samples.sort_unstable();
        let Some(max_ns) = samples.last().copied() else {
            return Self::default();
        };
        let rank = |percent: usize| {
            let at = samples.len().saturating_mul(percent).div_ceil(100);
            samples.get(at.saturating_sub(1)).copied().unwrap_or(max_ns)
        };
        let sum: u128 = samples.iter().map(|&n| u128::from(n)).sum();
        let count = u128::try_from(samples.len()).unwrap_or(u128::MAX);
        Self {
            p50_ns: rank(50),
            p99_ns: rank(99),
            max_ns,
            mean_ns: u64::try_from(sum / count.max(1)).unwrap_or(u64::MAX),
        }
    }
}

/// A kind of request the instance handled in compute.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestCost {
    /// How many.
    pub count: u64,
    /// The average time of one handler.
    pub mean_ns: u64,
}

/// A kind of message that left on TCP.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcpKind {
    /// How many copies, one per receiver.
    pub messages: u64,
    /// Their bytes on the wire, frame included.
    pub bytes: u64,
    /// The time to encode and, where the catalog says so, compress them. The network tasks pay it, not
    /// the tick.
    pub encode_ns: u64,
}

/// A kind of bunch that left on UDP.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UdpKind {
    /// How many.
    pub bunches: u64,
    /// Their content in bits, headers excluded.
    pub bits: u64,
}

/// The highest values seen during the measurement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peaks {
    /// Inputs that waited for one tick.
    pub inbound_queue: usize,
    /// Messages one connection had in its TCP queue after a tick.
    pub tcp_queue: usize,
    /// Datagrams of all connections in the UDP queue after a tick.
    pub udp_queue: usize,
    /// Packets one connection had in flight after a tick.
    pub packets_in_flight: usize,
}

/// What happened in the zone, so that a cheap tick cannot come from players that did nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Happened {
    /// Players in the instance at the end.
    pub players: usize,
    /// Living spawned monsters at the end.
    pub monsters: usize,
    /// How many subjects a player saw at the end, on average.
    pub mean_visible: u64,
    /// Players below their full health at the end.
    pub hurt_players: usize,
    /// Dead players at the end: they do nothing any more, so many of them make a run cheap.
    pub dead_players: usize,
    /// Item transactions (a pick-up is one).
    pub item_transactions: u64,
    /// Character saves handed to the persistence queue.
    pub saves: u64,
    /// Players that received nothing at all during the measurement.
    pub players_without_output: usize,
    /// Ticks after which a connection still waited for an acknowledgement of an earlier tick.
    pub reliable_stalls: u64,
    /// Inputs the full inbound queue refused.
    pub refused_inputs: u64,
    /// Connections the instance closed.
    pub closed_connections: u64,
}

/// One instance of a run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneReport {
    /// The zone's name, with a number when the run held several of it.
    pub zone: String,
    /// The ticks measured.
    pub ticks: u64,
    /// The whole tick.
    pub tick: Spread,
    /// Ticks longer than the tick period.
    pub overruns: u64,
    /// Per part of the tick.
    pub parts: BTreeMap<String, Spread>,
    /// Per kind of request.
    pub requests: BTreeMap<String, RequestCost>,
    /// Per kind of TCP message.
    pub tcp: BTreeMap<String, TcpKind>,
    /// Per kind of UDP bunch.
    pub udp: BTreeMap<String, UdpKind>,
    /// UDP datagrams.
    pub datagrams: u64,
    /// Their bytes.
    pub datagram_bytes: u64,
    /// Bytes a player received per second of game time, TCP and UDP.
    pub bytes_per_player_per_s: u64,
    /// The highest values.
    pub peaks: Peaks,
    /// What happened.
    pub happened: Happened,
    /// A hash of every byte every player received; equal for two runs with equal parameters.
    pub output_hash: u64,
    /// Heap blocks of the average tick (feature `heap` only).
    pub heap_blocks_per_tick: Option<u64>,
}

/// The saves of `save_storm`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveReport {
    /// Characters saved.
    pub characters: usize,
    /// Items each of them holds.
    pub items_per_character: usize,
    /// From the first save queued to the last one committed.
    pub total_ns: u64,
    /// `total_ns` over the number of characters: the time one save holds the writer.
    pub per_save_ns: u64,
    /// Saves that did not commit.
    pub failed: usize,
    /// The most connections of the writer's pool in use at once, sampled every millisecond.
    pub most_at_once: usize,
    /// How often that was sampled.
    pub samples: u64,
    /// The connections of the writer's pool.
    pub pool_connections: u32,
    /// The capacity of the persistence queue.
    pub queue_capacity: usize,
}

/// The machine and the build.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// The operating system.
    pub os: String,
    /// The processor's architecture.
    pub arch: String,
    /// Logical processors.
    pub processors: usize,
    /// Whether the build is optimised; a debug build proves nothing about time.
    pub release: bool,
}

/// What was asked of the run. Two reports are compared only when these are equal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parameters {
    /// The scenario.
    pub scenario: String,
    /// Players per zone.
    pub players: usize,
    /// Copies of the scenario's zones in this process.
    pub instances: usize,
    /// Ticks to measure.
    pub ticks: u64,
    /// The seed.
    pub seed: u64,
    /// Movement states per second of a walking player.
    pub moves_per_s: u32,
}

/// The memory of the process.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    /// Before the first player.
    pub before_bytes: u64,
    /// With every player in.
    pub after_bytes: u64,
    /// The difference per player, the simulated client's own half included.
    pub per_player_bytes: u64,
}

/// A run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// [`SCHEMA`].
    pub schema: u32,
    /// What the caller called it (a commit, a change).
    pub label: String,
    /// Where it ran.
    pub machine: Machine,
    /// What was asked.
    pub parameters: Parameters,
    /// The time limit ended the run before its ticks were done.
    pub stopped_early: bool,
    /// The zones.
    pub zones: Vec<ZoneReport>,
    /// The memory, where the system tells it.
    pub memory: Option<Memory>,
    /// The saves of `save_storm`.
    pub saves: Option<SaveReport>,
}

impl Report {
    /// Reads a report file.
    ///
    /// # Errors
    /// A file that cannot be read, is no report, or has another layout.
    pub fn read(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let report: Self = serde_json::from_str(&text)
            .with_context(|| format!("{} is no report", path.display()))?;
        if report.schema != SCHEMA {
            bail!(
                "{} has layout {}, this program writes {SCHEMA}",
                path.display(),
                report.schema
            );
        }
        Ok(report)
    }

    /// Writes the report as JSON.
    ///
    /// # Errors
    /// A path that cannot be written.
    pub fn write(&self, path: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn report(players: usize) -> Report {
        Report {
            schema: SCHEMA,
            parameters: Parameters {
                scenario: "crowd".to_owned(),
                players,
                ..Parameters::default()
            },
            zones: vec![ZoneReport::default()],
            ..Report::default()
        }
    }

    #[test]
    fn percentiles_are_nearest_ranks() {
        let spread = Spread::of((1..=200).rev().collect());
        assert_eq!(
            spread,
            Spread {
                p50_ns: 100,
                p99_ns: 198,
                max_ns: 200,
                mean_ns: 100,
            }
        );
        assert_eq!(Spread::of(vec![7]).p99_ns, 7);
        assert_eq!(Spread::of(Vec::new()), Spread::default());
    }

    #[test]
    fn a_report_survives_its_file() {
        let path = std::env::temp_dir().join(format!("ro-bench-{}.json", std::process::id()));
        let written = report(500);
        written.write(&path).unwrap();
        let read = Report::read(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read.unwrap(), written);
    }

    #[test]
    fn a_report_of_another_layout_is_refused() {
        let path = std::env::temp_dir().join(format!("ro-bench-old-{}.json", std::process::id()));
        let old = Report {
            schema: SCHEMA + 1,
            ..report(500)
        };
        old.write(&path).unwrap();
        let read = Report::read(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(read.unwrap_err().to_string().contains("has layout 2"));
    }
}
