//! Logging and console output (K95, R-LOG-1..9, R-RUST-8).
//!
//! One global `tracing` subscriber with up to three layers, all filtered at `log.level`:
//! - the log file: daily rotating `ro-server.log.<date>` in `log.dir`, `log.max_files` kept;
//!   JSON lines ([`format::JsonFormat`]) or, in development only, the human pattern; at most
//!   `log.max_mib_per_day` a day ([`day_cap`]);
//! - the console (stdout, `log.console`): the human pattern ([`format::HumanFormat`]), level
//!   coloured on a terminal;
//! - the ring ([`ring::LogRing`], `log.ring_lines`, 0 = off): the human pattern without colour,
//!   served by the admin API as `GET /logs/tail`.
//!
//! The development wire log (`log.wire_dump`, plan Task 41) has a file and a thread of its own
//! ([`wire`]); it is not a layer of this subscriber.
//!
//! Every line names its subsystem ([`subsystem`]), derived from the `tracing` target.
//!
//! The libraries under the side services that log raw Socket.IO packets and WebSocket frames,
//! session keys included, at `debug` and `trace` ([`ro_social::PACKET_LOGGING_TARGETS`]) are capped
//! at `info` in every layer, whatever `log.level` is (R-SEC-1).

mod console;
pub mod daily;
pub mod day_cap;
pub mod format;
pub mod ring;
pub mod subsystem;
pub mod wire;

use std::num::NonZeroUsize;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use anyhow::Context;
use tracing::level_filters::LevelFilter;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::config::{LogConfig, LogFileFormat, Mode};
use day_cap::DayCap;
use format::{HumanFormat, JsonFormat, SystemEnv};
use ring::LogRing;

/// Base name of the log files; the rotation appends the date.
const FILE_PREFIX: &str = "ro-server.log";

/// The installed logging. Keep it alive until shutdown: dropping it flushes the background file
/// writer.
pub struct Logging {
    _file_guard: WorkerGuard,
    ring: Option<Arc<LogRing>>,
}

impl Logging {
    /// The in-memory ring, `None` when `log.ring_lines` is 0.
    pub fn ring(&self) -> Option<Arc<LogRing>> {
        self.ring.clone()
    }
}

type BoxedLayer = Box<dyn Layer<tracing_subscriber::Registry> + Send + Sync>;

/// The filter of one layer: `level` for every target, but at most `info` for the side services'
/// packet-logging libraries ([`ro_social::packet_log_directives`]). A level at or below `info`
/// already covers them; adding the cap there would raise them above it. The lines a client can cause
/// at will are off at every level ([`ro_social::silenced_log_directives`]).
pub fn layer_filter(level: LevelFilter) -> anyhow::Result<EnvFilter> {
    let cap = LevelFilter::from_str(ro_social::PACKET_LOGGING_CAP)
        .context("ro_social::PACKET_LOGGING_CAP is not a level")?;
    let mut filter = EnvFilter::builder().parse(level.to_string())?;
    let mut directives = ro_social::silenced_log_directives();
    if level > cap {
        directives.extend(ro_social::packet_log_directives());
    }
    for directive in directives {
        filter = filter.add_directive(
            directive
                .parse()
                .with_context(|| format!("side-service log directive {directive:?}"))?,
        );
    }
    Ok(filter)
}

/// Installs the global subscriber (module documentation).
pub fn init_logging(cfg: &LogConfig) -> anyhow::Result<Logging> {
    let level = LevelFilter::from_str(&cfg.level)
        .with_context(|| format!("invalid log level {:?}", cfg.level))?;
    std::fs::create_dir_all(&cfg.dir)
        .with_context(|| format!("creating log directory {}", cfg.dir.display()))?;

    let mut builder = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(FILE_PREFIX);
    if cfg.max_files > 0 {
        builder = builder.max_log_files(cfg.max_files);
    }
    let appender = builder
        .build(&cfg.dir)
        .with_context(|| format!("opening the log file in {}", cfg.dir.display()))?;
    let (file_writer, file_guard) = tracing_appender::non_blocking(appender);

    let max_bytes = u64::from(cfg.max_mib_per_day).saturating_mul(1024 * 1024);
    let file_writer = DayCap::new(file_writer, SystemEnv, cfg.file_format, max_bytes);

    let mut layers: Vec<BoxedLayer> = Vec::with_capacity(3);
    let file = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(file_writer);
    layers.push(match cfg.file_format {
        LogFileFormat::Json => file
            .event_format(JsonFormat::new(SystemEnv))
            .with_filter(layer_filter(level)?)
            .boxed(),
        LogFileFormat::Human => file
            .event_format(HumanFormat::new(SystemEnv))
            .with_filter(layer_filter(level)?)
            .boxed(),
    });
    if cfg.console {
        layers.push(
            tracing_subscriber::fmt::layer()
                .event_format(HumanFormat::new(SystemEnv))
                .with_ansi(console::console_colour())
                .with_writer(std::io::stdout)
                .with_filter(layer_filter(level)?)
                .boxed(),
        );
    }
    let ring = NonZeroUsize::new(cfg.ring_lines).map(|lines| Arc::new(LogRing::new(lines)));
    if let Some(ring) = &ring {
        layers.push(
            tracing_subscriber::fmt::layer()
                .event_format(HumanFormat::new(SystemEnv))
                .with_ansi(false)
                .with_writer(Arc::clone(ring))
                .with_filter(layer_filter(level)?)
                .boxed(),
        );
    }

    tracing_subscriber::registry()
        .with(layers)
        .try_init()
        .context("installing the global tracing subscriber")?;
    Ok(Logging {
        _file_guard: file_guard,
        ring,
    })
}

/// Logs the boot banner (K95, R-LOG-6):
/// `boot: ro-server running (mode=<mode>, config=<path>). Ctrl+C to stop.`
pub fn announce_running(mode: Mode, config: &Path) {
    tracing::info!(
        target: subsystem::BOOT,
        "ro-server running (mode={}, config={}). Ctrl+C to stop.",
        mode.as_str(),
        config.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use format::tests::{FixedEnv, capture};

    /// Phase 8 Task 34: the side services' lines a client can cause at will are off at every level, in
    /// production (`info`) too, where the packet lines need no cap.
    #[test]
    fn lines_a_client_causes_at_will_are_off_at_every_level() {
        for level in [
            LevelFilter::ERROR,
            LevelFilter::INFO,
            LevelFilter::DEBUG,
            LevelFilter::TRACE,
        ] {
            let filter = layer_filter(level).unwrap().to_string();
            for target in ro_social::SILENCED_TARGETS {
                assert!(
                    filter.contains(&format!("{target}=off")),
                    "{level}: {filter}"
                );
            }
        }
    }

    #[test]
    fn banner_names_mode_and_config() {
        let lines = capture(HumanFormat::new(FixedEnv::new()), false, || {
            announce_running(Mode::Development, Path::new("config/development.toml"));
            announce_running(Mode::Production, Path::new("config/production.toml"));
        });
        assert_eq!(
            lines,
            [
                "[2026-12-08 10:11:12.345] [info] [test-thread] boot: ro-server running (mode=development, config=config/development.toml). Ctrl+C to stop.",
                "[2026-12-08 10:11:12.345] [info] [test-thread] boot: ro-server running (mode=production, config=config/production.toml). Ctrl+C to stop.",
            ]
        );
    }
}
