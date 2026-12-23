//! The writer of the development wire log (plan Task 41, `ro_protocol::wire_dump`).
//!
//! - **Switch:** `log.wire_dump` (default `false`), development only: [`crate::config::Config`]
//!   refuses it in production, and [`start_wire_log`] refuses it again.
//! - **File:** `log.dir/wire.log.<YYYY-MM-DD>`, daily rotation, `log.max_files` kept, like the main
//!   log file (K95); never the console, the main log or the ring.
//! - **Line:** `YYYY-MM-DD HH:MM:SS.mmm ` (local time) and the event line of
//!   `ro_protocol::wire_dump::format_event`.
//! - **Throttle:** per connection and record at most `log.wire_dump_lines_per_minute` lines in a
//!   window of one minute that starts with the first line; the lines held back are reported in one
//!   `WIRE-SUPPRESSED` line when the window ends. Events the sessions dropped on a full channel are
//!   reported in a `WIRE-DROPPED` line.
//! - **Thread:** one thread of its own (`ro-wire-dump`) owns the file and does the formatting, so
//!   the sessions only copy bytes into a bounded channel (R-ARCH-1). It ends once every sender is
//!   gone.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use ro_protocol::wire_dump::{
    CHANNEL_CAPACITY, Peer, WireDump, WireEvent, WireReceiver, format_dropped, format_event,
    format_suppressed,
};
use ro_util::{Clock, SystemClock};
use tracing_appender::rolling::{RollingFileAppender, Rotation};

use super::format::{LineEnv, SystemEnv, write_local_time};
use super::subsystem;
use crate::config::{LogConfig, Mode};

/// Base name of the wire log files; the rotation appends the date.
pub const FILE_PREFIX: &str = "wire.log";

/// The throttle window.
pub const THROTTLE_WINDOW: Duration = Duration::from_secs(60);

/// How long the writer waits for an event before it reports ended windows and dropped events.
const IDLE: Duration = Duration::from_secs(1);

/// One connection and record in the current window.
#[derive(Debug, Clone, Copy)]
struct Slot {
    start: Instant,
    written: u32,
    suppressed: u64,
}

/// Lines per connection and record and window (module documentation).
#[derive(Debug)]
pub struct Throttle {
    limit: u32,
    slots: HashMap<(Peer, Cow<'static, str>), Slot>,
}

/// What the throttle decided for one event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Admission {
    /// Whether the line is written.
    pub write: bool,
    /// The lines held back in the window of this connection and record that just ended, if any.
    pub ended_suppressed: Option<u64>,
}

impl Throttle {
    /// At most `limit` lines per connection and record and window.
    pub fn new(limit: u32) -> Self {
        Self {
            limit,
            slots: HashMap::new(),
        }
    }

    /// Counts one event of `peer` and `record` (its throttle key) at `now`.
    pub fn admit(
        &mut self,
        peer: &Peer,
        record: impl Into<Cow<'static, str>>,
        now: Instant,
    ) -> Admission {
        let slot = self
            .slots
            .entry((peer.clone(), record.into()))
            .or_insert(Slot {
                start: now,
                written: 0,
                suppressed: 0,
            });
        let mut ended_suppressed = None;
        if now.saturating_duration_since(slot.start) >= THROTTLE_WINDOW {
            ended_suppressed = (slot.suppressed > 0).then_some(slot.suppressed);
            *slot = Slot {
                start: now,
                written: 0,
                suppressed: 0,
            };
        }
        let write = slot.written < self.limit;
        if write {
            slot.written = slot.written.saturating_add(1);
        } else {
            slot.suppressed = slot.suppressed.saturating_add(1);
        }
        Admission {
            write,
            ended_suppressed,
        }
    }

    /// Ends the windows that are over at `now`: forgets them and returns the ones that held lines
    /// back, with their counts, sorted.
    pub fn expire(&mut self, now: Instant) -> Vec<(Peer, Cow<'static, str>, u64)> {
        let mut ended = Vec::new();
        self.slots.retain(|(peer, record), slot| {
            if now.saturating_duration_since(slot.start) < THROTTLE_WINDOW {
                return true;
            }
            if slot.suppressed > 0 {
                ended.push((peer.clone(), record.clone(), slot.suppressed));
            }
            false
        });
        ended.sort_by(|a, b| (&a.1, a.0.to_string()).cmp(&(&b.1, b.0.to_string())));
        ended
    }
}

/// Formats and writes the events (module documentation).
pub struct WireWriter<W, E = SystemEnv> {
    out: W,
    env: E,
    clock: Arc<dyn Clock>,
    throttle: Throttle,
}

impl<W: Write, E: LineEnv> WireWriter<W, E> {
    /// A writer to `out` with time stamps from `env`, the throttle timed by `clock`.
    pub fn new(out: W, env: E, clock: Arc<dyn Clock>, lines_per_minute: u32) -> Self {
        Self {
            out,
            env,
            clock,
            throttle: Throttle::new(lines_per_minute),
        }
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        let mut text = String::with_capacity(line.len().saturating_add(25));
        write_local_time(&mut text, &self.env.now()).map_err(io::Error::other)?;
        text.push(' ');
        text.push_str(line);
        text.push('\n');
        self.out.write_all(text.as_bytes())
    }

    /// Writes the line of `event` unless the throttle holds it back.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn on_event(&mut self, event: &WireEvent) -> io::Result<()> {
        let key = event.throttle_key();
        let admission = self
            .throttle
            .admit(&event.peer, key.clone(), self.clock.now());
        if let Some(count) = admission.ended_suppressed {
            self.write_line(&format_suppressed(&event.peer, &key, count))?;
        }
        if admission.write {
            self.write_line(&format_event(event))?;
        }
        Ok(())
    }

    /// Reports the windows that ended and the events dropped on a full channel.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn on_idle(&mut self, dropped: u64) -> io::Result<()> {
        for (peer, record, count) in self.throttle.expire(self.clock.now()) {
            self.write_line(&format_suppressed(&peer, &record, count))?;
        }
        if dropped > 0 {
            self.write_line(&format_dropped(dropped))?;
        }
        self.out.flush()
    }

    /// The writer's clock reading (the throttle's time).
    pub fn now(&self) -> Instant {
        self.clock.now()
    }

    /// The output.
    pub fn into_inner(self) -> W {
        self.out
    }
}

/// Runs the writer until every sender is gone. A write error is logged once to the main log and
/// the lines are dropped from then on (the game never waits for the wire log).
pub fn run<W: Write, E: LineEnv>(rx: &WireReceiver, writer: &mut WireWriter<W, E>) {
    let mut failed = false;
    let mut last_idle = writer.now();
    loop {
        let (result, waited) = match rx.recv_timeout(IDLE) {
            Ok(event) => (writer.on_event(&event), false),
            Err(RecvTimeoutError::Timeout) => (Ok(()), true),
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Ended windows, dropped events and the flush: once per second, not after every line.
        let now = writer.now();
        let result = if waited || now.saturating_duration_since(last_idle) >= IDLE {
            last_idle = now;
            result.and_then(|()| writer.on_idle(rx.take_dropped()))
        } else {
            result
        };
        if let Err(error) = result
            && !failed
        {
            failed = true;
            tracing::error!(target: subsystem::BOOT, %error, "wire log file not writable; its lines are dropped");
        }
    }
    let _ = writer.on_idle(rx.take_dropped());
}

/// Starts the wire log of `cfg` (module documentation): the sender the sessions get, or
/// [`WireDump::off`] when `log.wire_dump` is `false`.
///
/// # Errors
/// The switch in production, or the file or the thread could not be created.
pub fn start_wire_log(cfg: &LogConfig, mode: Mode) -> anyhow::Result<WireDump> {
    if !cfg.wire_dump {
        return Ok(WireDump::off());
    }
    if mode == Mode::Production {
        bail!("log.wire_dump is for development only and is refused in production");
    }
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
        .with_context(|| format!("opening the wire log in {}", cfg.dir.display()))?;
    let (dump, rx) = WireDump::channel(CHANNEL_CAPACITY);
    let mut writer = WireWriter::new(
        appender,
        SystemEnv,
        Arc::new(SystemClock),
        cfg.wire_dump_lines_per_minute,
    );
    std::thread::Builder::new()
        .name("ro-wire-dump".to_owned())
        .spawn(move || run(&rx, &mut writer))
        .context("starting the wire log thread")?;
    tracing::warn!(
        target: subsystem::BOOT,
        dir = %cfg.dir.display(),
        file = FILE_PREFIX,
        lines_per_minute = cfg.wire_dump_lines_per_minute,
        "wire dump on (development only): every message whose matrix record is not implemented is logged"
    );
    Ok(dump)
}
