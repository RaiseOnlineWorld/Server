//! A run: the zones of a scenario are filled, left to settle, warmed up and measured.

use crate::memory::resident_bytes;
use crate::report::{Machine, Memory, Parameters, Report, SCHEMA};
use crate::scenario::{Arrival, Rates, Scenario};
use crate::zone::{START_UNIX_MS, TICK_HZ, Zone};
use anyhow::{Result, bail};
use ro_util::ManualClock;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Joins per tick while a zone fills before the measurement.
const JOINS_PER_TICK: usize = 10;
/// Ticks between the last player's first action and the measurement: two seconds of game time.
const WARM_UP: u64 = 60;
/// Game time after which a zone that has not settled is an error of the run: twice the first spawn
/// delay of a field, and time for the players' views to fill.
const SETTLE_LIMIT: Duration = Duration::from_secs(60);

/// What to run.
#[derive(Debug, Clone)]
pub struct Options {
    /// The scenario.
    pub scenario: Scenario,
    /// Players per zone.
    pub players: usize,
    /// Copies of the scenario's zones.
    pub instances: usize,
    /// Ticks to measure.
    pub ticks: u64,
    /// The seed of every generator.
    pub seed: u64,
    /// How often the players act.
    pub rates: Rates,
    /// What the report is called.
    pub label: String,
    /// The real time after which the measurement stops where it is.
    pub time_limit: Duration,
}

/// Moves the clock by one tick. The clock counts whole milliseconds, so of three ticks one is 34 ms
/// long and two are 33 ms: 30 ticks are one second.
fn advance(clock: &ManualClock, tick: &mut u64) {
    *tick = tick.saturating_add(1);
    let millis = if tick.is_multiple_of(3) { 34 } else { 33 };
    clock.advance(Duration::from_millis(millis));
}

/// Where this runs.
pub fn machine() -> Machine {
    Machine {
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        processors: std::thread::available_parallelism().map_or(0, usize::from),
        release: !cfg!(debug_assertions),
    }
}

/// Runs `options` and reports. Call it on a current-thread runtime: nothing else may run while a tick
/// is timed.
///
/// # Errors
/// No players or ticks, a zone that cannot be built or does not settle, or a packet that cannot be
/// read.
pub async fn run(options: &Options) -> Result<Report> {
    if options.players == 0 || options.ticks == 0 || options.instances == 0 {
        bail!("a run needs at least one player, one tick and one instance");
    }
    let clock = Arc::new(ManualClock::new(START_UNIX_MS));
    let mut tick = 0_u64;
    let mut zones = Vec::new();
    for copy in 0..options.instances {
        for plan in &options.scenario.zones {
            let number = u32::try_from(zones.len())?.saturating_add(1);
            // Every zone its own generator, and the same one in every run.
            let seed = options.seed.wrapping_add(u64::from(number));
            let zone = Zone::new(
                *plan,
                options.players,
                number,
                seed,
                options.rates,
                clock.clone(),
            )
            .await?;
            let name = if options.instances == 1 {
                plan.name.to_owned()
            } else {
                format!("{} {}", plan.name, copy.saturating_add(1))
            };
            zones.push((name, zone));
        }
    }
    let before_bytes = resident_bytes();

    let joins = match options.scenario.arrival {
        Arrival::Before => {
            fill(&mut zones, options.players, &clock, &mut tick).await?;
            0
        }
        Arrival::Within(time) => ticks_in(time),
    };
    for (_, zone) in &mut zones {
        zone.start_acting();
    }
    if options.scenario.arrival == Arrival::Before {
        for _ in 0..WARM_UP {
            step(&mut zones, &clock, &mut tick).await?;
        }
    }
    let after_bytes = resident_bytes();

    for (_, zone) in &mut zones {
        zone.start_measuring();
    }
    let began = Instant::now();
    let mut measured = 0_u64;
    while measured < options.ticks && began.elapsed() < options.time_limit {
        for (_, zone) in &mut zones {
            // So many players should be in by the end of this tick.
            let due = share(options.players, measured.saturating_add(1), joins);
            while zone.logged_in() < due {
                zone.log_in().await?;
            }
        }
        step(&mut zones, &clock, &mut tick).await?;
        measured = measured.saturating_add(1);
    }

    let everybody = options
        .players
        .saturating_mul(zones.len())
        .try_into()
        .unwrap_or(u64::MAX);
    // During a join storm the players come in while the memory is not looked at.
    let memory = before_bytes
        .zip(after_bytes)
        .filter(|_| options.scenario.arrival == Arrival::Before)
        .map(|(before_bytes, after_bytes)| Memory {
            before_bytes,
            after_bytes,
            per_player_bytes: after_bytes.saturating_sub(before_bytes) / u64::max(everybody, 1),
        });
    Ok(Report {
        schema: SCHEMA,
        label: options.label.clone(),
        machine: machine(),
        parameters: Parameters {
            scenario: options.scenario.name.to_owned(),
            players: options.players,
            instances: options.instances,
            ticks: options.ticks,
            seed: options.seed,
            moves_per_s: options.rates.moves_per_s,
        },
        stopped_early: measured < options.ticks,
        zones: zones
            .into_iter()
            .map(|(name, zone)| zone.report(name))
            .collect(),
        memory,
        saves: None,
    })
}

/// Every zone once, then whatever its World had to do.
async fn step(zones: &mut [(String, Zone)], clock: &ManualClock, tick: &mut u64) -> Result<()> {
    advance(clock, tick);
    for (_, zone) in zones {
        zone.tick()?;
    }
    tokio::task::yield_now().await;
    Ok(())
}

/// Logs everybody in, a few per tick, and waits until they all see each other.
async fn fill(
    zones: &mut [(String, Zone)],
    players: usize,
    clock: &ManualClock,
    tick: &mut u64,
) -> Result<()> {
    let mut full_since = None;
    loop {
        for (_, zone) in zones.iter_mut() {
            for _ in 0..JOINS_PER_TICK {
                if zone.logged_in() < players {
                    zone.log_in().await?;
                }
            }
        }
        step(zones, clock, tick).await?;
        if zones.iter().any(|(_, zone)| zone.logged_in() < players) {
            continue;
        }
        if zones.iter().all(|(_, zone)| zone.is_settled()) {
            return Ok(());
        }
        let since = *full_since.get_or_insert(*tick);
        if tick.saturating_sub(since) > ticks_in(SETTLE_LIMIT) {
            let open: Vec<&str> = zones
                .iter()
                .filter(|(_, zone)| !zone.is_settled())
                .map(|(name, _)| name.as_str())
                .collect();
            bail!("not settled {SETTLE_LIMIT:?} after the last join: {open:?}");
        }
    }
}

/// The ticks of `time`.
fn ticks_in(time: Duration) -> u64 {
    time.as_secs().saturating_mul(u64::from(TICK_HZ))
}

/// How many of `players` are in after `done` of `ticks` ticks; all of them when they do not come one by
/// one.
fn share(players: usize, done: u64, ticks: u64) -> usize {
    if done >= ticks {
        return players;
    }
    let all = u64::try_from(players).unwrap_or(u64::MAX);
    let due = all.saturating_mul(done).checked_div(ticks).unwrap_or(all);
    usize::try_from(due).unwrap_or(players)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_util::Clock;

    #[test]
    fn thirty_ticks_are_one_second() {
        let clock = ManualClock::new(0);
        let mut tick = 0;
        for _ in 0..30 {
            advance(&clock, &mut tick);
        }
        assert_eq!(clock.unix_millis(), 1_000);
        assert_eq!(tick, 30);
    }

    #[test]
    fn a_storm_of_500_in_300_ticks_comes_evenly() {
        assert_eq!(share(500, 3, 300), 5);
        assert_eq!(share(500, 150, 300), 250);
        assert_eq!(share(500, 299, 300), 498);
        assert_eq!(share(500, 300, 300), 500);
        assert_eq!(share(500, 1, 0), 500);
        assert_eq!(ticks_in(Duration::from_secs(10)), 300);
    }
}
