//! Keeps the metrics recorder small.
//!
//! The recorder stores every sample of a histogram until somebody reads `/metrics` or calls `run_upkeep`,
//! which moves the samples into fixed summaries. `install_recorder` starts no clean-up of its own, so a
//! server nobody watches would grow without end: the tick time and the sight count of every player are
//! histograms.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use metrics_exporter_prometheus::PrometheusHandle;

use crate::logging::subsystem;

/// How often the histograms are emptied; the interval the library itself uses with its own listener.
pub const UPKEEP_INTERVAL: Duration = Duration::from_secs(5);

/// Runs the upkeep until it is dropped.
pub struct Monitor {
    /// Dropped with the monitor: the thread ends.
    _stop: Sender<()>,
}

impl Monitor {
    /// Starts the upkeep of `metrics`, at once and then every `interval`. A failure costs memory, never
    /// the start of the server: it is logged.
    pub fn start(metrics: &PrometheusHandle, interval: Duration) -> Self {
        let (stop, stopped) = channel::<()>();
        let handle = metrics.clone();
        // Its own thread: emptying the histograms of every instance would hold a game thread.
        let thread = std::thread::Builder::new()
            .name("ro-monitor".to_owned())
            .spawn(move || {
                loop {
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
