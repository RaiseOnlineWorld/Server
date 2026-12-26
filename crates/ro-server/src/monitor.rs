//! What the server says about itself besides the game's own metrics: the buckets of every histogram,
//! the process and database figures, and the read-only listener a monitoring program reads
//! (Phase 8 Task 6, `docs/tools/monitoring.md`). Nothing here is needed to play: without a monitoring
//! program the numbers are kept up to date and nobody reads them.
//!
//! - `ro_build_info{client_build, mode, profile}`: always 1; the labels say what runs
//! - `ro_process_start_time_seconds`: when the server started (Unix time); a change is a restart
//! - `ro_process_resident_bytes`: memory of the process (Linux only: elsewhere the series is missing)
//! - `ro_db_pool_connections{pool, state}`: connections to the database, `pool` = `main` or `writer`,
//!   `state` = `used` or `idle`
//! - `ro_db_up`: 1 while the database answers a question within [`PING_LIMIT`]

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use metrics_exporter_prometheus::{BuildError, Matcher, PrometheusBuilder, PrometheusHandle};
use ro_admin::{AdminHandle, MetricsConfig, spawn_metrics};
use ro_db::PgPool;
use ro_util::{Clock, SystemClock};

use crate::boot::Pools;
use crate::config::Config;
use crate::logging::subsystem;

const BUILD_INFO: &str = "ro_build_info";
const START_TIME: &str = "ro_process_start_time_seconds";
const RESIDENT_BYTES: &str = "ro_process_resident_bytes";
const POOL_CONNECTIONS: &str = "ro_db_pool_connections";
const DB_UP: &str = "ro_db_up";

/// How often the figures are taken and the histograms emptied into their buckets; the interval the library
/// itself uses with its own listener.
pub const UPKEEP_INTERVAL: Duration = Duration::from_secs(5);
/// How often the database is asked whether it is there (guessed).
const PING_INTERVAL: Duration = Duration::from_secs(15);
/// How long it may take to answer (guessed).
const PING_LIMIT: Duration = Duration::from_secs(5);

/// Milliseconds as seconds: 1, 2, 4, 8, 12, 16.6, 20, 25, 33.3, 50, 66.6, 100, 250 and 1000. The limits
/// L1 (16.6 and 25 ms), the period of 30 Hz and L2 (66.6 ms) are edges.
const TICKS: &[f64] = &[
    0.001, 0.002, 0.004, 0.008, 0.012, 0.0166, 0.02, 0.025, 0.0333, 0.05, 0.0666, 0.1, 0.25, 1.0,
];
/// L9 (50 ms) is an edge.
const DATABASE: &[f64] = &[
    0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1.0, 5.0,
];
/// L11 (2 s) and the request limit (10 s) are edges.
const LOGIN: &[f64] = &[0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0];
/// Messages waiting in a queue.
const DEPTH: &[f64] = &[0.0, 1.0, 4.0, 16.0, 64.0, 256.0, 1024.0, 4096.0];
/// Characters and monsters one player sees; 128 is the cap.
const VISIBLE: &[f64] = &[0.0, 8.0, 16.0, 32.0, 64.0, 96.0, 128.0];

/// Every histogram of the server with its buckets. Fixed buckets can be added up over instances; the
/// quantiles the recorder computes by itself cannot. A histogram missing here is a failing test
/// (`ro-server::monitoring`).
pub const HISTOGRAMS: &[(&str, &[f64])] = &[
    ("ro_tick_duration_seconds", TICKS),
    ("ro_server_latency_seconds", TICKS),
    ("ro_persist_db_latency_seconds", DATABASE),
    ("ro_login_duration_seconds", LOGIN),
    ("ro_visible_actors", VISIBLE),
    ("ro_zone_tcp_outbound_queue_depth", DEPTH),
    ("ro_zone_udp_outbound_queue_depth", DEPTH),
];

/// The recorder's settings: the buckets of [`HISTOGRAMS`].
///
/// # Errors
/// Never with the lists above: the recorder refuses an empty one.
pub fn recorder() -> Result<PrometheusBuilder, BuildError> {
    HISTOGRAMS
        .iter()
        .try_fold(PrometheusBuilder::new(), |builder, (name, buckets)| {
            builder.set_buckets_for_metric(Matcher::Full((*name).to_owned()), buckets)
        })
}

/// Keeps the figures up to date until it is dropped.
pub(crate) struct Monitor {
    /// Dropped with the monitor: the thread ends.
    _upkeep: Upkeep,
    ping: tokio::task::JoinHandle<()>,
    /// The read-only listener; dropping it stops it.
    _listener: Option<AdminHandle>,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.ping.abort();
    }
}

impl Monitor {
    /// Starts the figures and, with a token, the read-only listener. Must be called inside the tokio
    /// runtime. A failure costs the numbers, never the start of the server: it is logged.
    pub(crate) fn start(cfg: &Config, metrics: &PrometheusHandle, pools: &Pools) -> Self {
        describe_process(cfg);
        let figures = Figures::new(pools);
        Self {
            _upkeep: Upkeep::with(metrics, UPKEEP_INTERVAL, move || figures.take()),
            ping: tokio::spawn(watch_database(pools.main.clone())),
            _listener: listener(cfg, metrics),
        }
    }
}

/// Empties the histograms into their buckets until it is dropped (Phase 4 Task 39). The recorder keeps
/// every sample until this or a read of `/metrics`, and `install_recorder` starts no clean-up of its own:
/// without it a server nobody watches would grow without end.
pub struct Upkeep {
    /// Dropped with the upkeep: the thread ends.
    _stop: Sender<()>,
}

impl Upkeep {
    /// Starts the upkeep of `metrics`, at once and then every `interval`. A failure costs memory, never
    /// the start of the server: it is logged.
    pub fn start(metrics: &PrometheusHandle, interval: Duration) -> Self {
        Self::with(metrics, interval, || {})
    }

    /// [`Self::start`] that calls `take` before each upkeep.
    fn with(
        metrics: &PrometheusHandle,
        interval: Duration,
        mut take: impl FnMut() + Send + 'static,
    ) -> Self {
        let (stop, stopped) = channel::<()>();
        let handle = metrics.clone();
        // Its own thread: emptying the histograms of every instance would hold a game thread.
        let thread = std::thread::Builder::new()
            .name("ro-monitor".to_owned())
            .spawn(move || {
                loop {
                    take();
                    handle.run_upkeep();
                    match stopped.recv_timeout(interval) {
                        Err(RecvTimeoutError::Timeout) => {}
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            });
        match thread {
            Ok(_) => tracing::info!(
                target: subsystem::BOOT,
                interval_s = interval.as_secs(),
                "metrics upkeep started"
            ),
            Err(error) => {
                tracing::error!(target: subsystem::BOOT, %error, "the metrics upkeep did not start");
            }
        }
        Self { _stop: stop }
    }
}

/// The read-only listener of `[metrics]`; `None` without `RO_METRICS_TOKEN`.
fn listener(cfg: &Config, metrics: &PrometheusHandle) -> Option<AdminHandle> {
    let Some(token) = cfg.metrics.effective_token() else {
        tracing::info!(
            target: subsystem::BOOT,
            "no RO_METRICS_TOKEN: the read-only metrics listener stays off"
        );
        return None;
    };
    let config = MetricsConfig {
        bind: cfg.metrics.bind,
        token: token.to_owned(),
    };
    match spawn_metrics(config, metrics.clone()) {
        Ok(handle) => Some(handle),
        Err(error) => {
            tracing::error!(
                target: subsystem::BOOT,
                %error,
                "the read-only metrics listener did not start; the server runs without it"
            );
            None
        }
    }
}

fn describe_process(cfg: &Config) {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    metrics::gauge!(
        BUILD_INFO,
        "client_build" => cfg.client_build.to_string(),
        "mode" => cfg.mode.as_str(),
        "profile" => profile
    )
    .set(1.0);
    #[allow(
        clippy::cast_precision_loss,
        reason = "milliseconds since 1970 are far below 2^52; the gauge is f64 by the metrics API"
    )]
    metrics::gauge!(START_TIME).set(SystemClock.unix_millis() as f64 / 1000.0);
}

/// The figures of the process and of its database connections.
struct Figures {
    resident: Option<metrics::Gauge>,
    pools: [PoolFigures; 2],
}

struct PoolFigures {
    pool: PgPool,
    used: metrics::Gauge,
    idle: metrics::Gauge,
}

impl PoolFigures {
    fn new(pool: &PgPool, name: &'static str) -> Self {
        let state = |state: &'static str| metrics::gauge!(POOL_CONNECTIONS, "pool" => name, "state" => state);
        Self {
            pool: pool.clone(),
            used: state("used"),
            idle: state("idle"),
        }
    }

    fn take(&self) {
        // Read one after the other, so for a moment more may be idle than there are.
        let open = self.pool.size();
        let idle = u32::try_from(self.pool.num_idle()).unwrap_or(u32::MAX);
        self.used.set(f64::from(open.saturating_sub(idle)));
        self.idle.set(f64::from(idle.min(open)));
    }
}

impl Figures {
    fn new(pools: &Pools) -> Self {
        Self {
            resident: resident_bytes().map(|_| metrics::gauge!(RESIDENT_BYTES)),
            pools: [
                PoolFigures::new(&pools.main, "main"),
                PoolFigures::new(&pools.writer, "writer"),
            ],
        }
    }

    fn take(&self) {
        if let (Some(gauge), Some(bytes)) = (&self.resident, resident_bytes()) {
            #[allow(
                clippy::cast_precision_loss,
                reason = "a memory size is far below 2^52; the gauge is f64 by the metrics API"
            )]
            gauge.set(bytes as f64);
        }
        for pool in &self.pools {
            pool.take();
        }
    }
}

/// The resident memory of this process; `None` where the system has no `/proc`.
fn resident_bytes() -> Option<u64> {
    resident_of(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// `VmRSS` of a `/proc/<pid>/status` text, in bytes.
fn resident_of(status: &str) -> Option<u64> {
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

/// Asks the database every [`PING_INTERVAL`] whether it is there: with nobody in the game no save would
/// show that it has gone.
async fn watch_database(pool: PgPool) {
    let up = metrics::gauge!(DB_UP);
    let mut interval = tokio::time::interval(PING_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !pool.is_closed() {
        interval.tick().await;
        let there = ro_db::is_reachable(&pool, PING_LIMIT).await;
        up.set(if there { 1.0 } else { 0.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resident_memory_is_read_from_the_status_text() {
        let status = "Name:\tro-server\nVmHWM:\t  900 kB\nVmRSS:\t   512 kB\nThreads:\t9\n";
        assert_eq!(resident_of(status), Some(524_288));
        assert_eq!(resident_of("Name:\tro-server\n"), None);
        assert_eq!(resident_of("VmRSS:\t many kB\n"), None);
    }

    #[test]
    fn every_histogram_has_rising_buckets_and_is_written_with_them() {
        let recorder = recorder().unwrap().build_recorder();
        let handle = recorder.handle();
        metrics::with_local_recorder(&recorder, || {
            for (name, buckets) in HISTOGRAMS {
                assert!(buckets.is_sorted_by(|a, b| a < b), "{name}: {buckets:?}");
                metrics::histogram!(*name).record(0.0);
            }
        });
        let text = handle.render();
        assert!(
            text.contains("ro_tick_duration_seconds_bucket{le=\"0.0166\"} 1"),
            "{text}"
        );
        assert!(!text.contains("quantile="), "{text}");
    }
}
