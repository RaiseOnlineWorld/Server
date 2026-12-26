//! The most the log file may grow in one day (Phase 8 Task 4).
//!
//! What a client can cause is logged at most once a minute for each connection, but clients can come from
//! many addresses, and every refused login is a line. A full disk would stop the database too, so the
//! file has a limit that holds whatever happens: once a day's lines have reached it only `error` lines
//! are written, and one line says so; at twice the limit nothing more is written until the next day. The
//! console, the ring and the metrics go on. What is left out counts in
//! [`LINES_DROPPED_TOTAL`].
//!
//! The day is that of the time stamps. The count starts anew with the process, so a server that is
//! restarted during the day may write another day's worth.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

use super::format::{LineEnv, notice};
use crate::config::LogFileFormat;

/// Log lines the day's limit left out of the file.
pub const LINES_DROPPED_TOTAL: &str = "ro_log_lines_dropped_total";

/// The writer of the log file with its limit (module documentation). Lock-free: a tick may log.
#[derive(Debug)]
pub struct DayCap<W, E> {
    inner: W,
    env: E,
    format: LogFileFormat,
    max_bytes: u64,
    /// The day the count is of.
    day: AtomicI32,
    written: AtomicU64,
    /// The day's line about the limit is written.
    is_told: AtomicBool,
}

/// What happens to one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Write,
    /// The first line left out today: say so instead.
    Tell,
    Drop,
}

impl<W, E: LineEnv> DayCap<W, E> {
    /// Lets `max_bytes` a day through to `inner`, whose lines have the form `format`.
    pub fn new(inner: W, env: E, format: LogFileFormat, max_bytes: u64) -> Self {
        let day = AtomicI32::new(today(&env));
        Self {
            inner,
            env,
            format,
            max_bytes,
            day,
            written: AtomicU64::new(0),
            is_told: AtomicBool::new(false),
        }
    }

    fn admit(&self, len: usize, is_error: bool) -> Verdict {
        let day = today(&self.env);
        if self.day.swap(day, Ordering::Relaxed) != day {
            self.written.store(0, Ordering::Relaxed);
            self.is_told.store(false, Ordering::Relaxed);
        }
        let limit = if is_error {
            self.max_bytes.saturating_mul(2)
        } else {
            self.max_bytes
        };
        let len = u64::try_from(len).unwrap_or(u64::MAX);
        if self.written.load(Ordering::Relaxed).saturating_add(len) <= limit {
            self.written.fetch_add(len, Ordering::Relaxed);
            return Verdict::Write;
        }
        metrics::counter!(LINES_DROPPED_TOTAL).increment(1);
        if self.is_told.swap(true, Ordering::Relaxed) {
            Verdict::Drop
        } else {
            Verdict::Tell
        }
    }
}

/// A number that differs between two days.
fn today(env: &impl LineEnv) -> i32 {
    let now = env.now();
    i32::from(now.year()) * 512 + i32::from(now.month()) * 32 + i32::from(now.day())
}

impl<'a, W, E> MakeWriter<'a> for DayCap<W, E>
where
    W: Write + Clone + 'a,
    E: LineEnv,
{
    type Writer = CappedLine<'a, W, E>;

    fn make_writer(&'a self) -> Self::Writer {
        CappedLine {
            cap: self,
            is_error: false,
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
        CappedLine {
            cap: self,
            is_error: *meta.level() == Level::ERROR,
        }
    }
}

/// The writer of one line. The formatting layer hands a whole line over in one call.
#[derive(Debug)]
pub struct CappedLine<'a, W, E> {
    cap: &'a DayCap<W, E>,
    is_error: bool,
}

impl<W: Write + Clone, E: LineEnv> Write for CappedLine<'_, W, E> {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        let cap = self.cap;
        match cap.admit(line.len(), self.is_error) {
            Verdict::Write => cap.inner.clone().write_all(line)?,
            Verdict::Tell => {
                let text = notice(
                    cap.format,
                    &cap.env,
                    "the log file has reached log.max_mib_per_day: only error lines until tomorrow",
                );
                cap.inner.clone().write_all(text.as_bytes())?;
            }
            Verdict::Drop => {}
        }
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.cap.inner.clone().flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::format::tests::FixedEnv;
    use std::fmt;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Sink {
        fn lines(&self) -> Vec<String> {
            let bytes = self.0.lock().unwrap().clone();
            let text = String::from_utf8(bytes).unwrap();
            text.lines().map(str::to_owned).collect()
        }
    }

    /// A clock the test moves by days.
    #[derive(Clone)]
    struct Days(Arc<Mutex<FixedEnv>>);

    impl LineEnv for Days {
        fn now(&self) -> jiff::ZonedDateTime {
            self.0.lock().unwrap().now()
        }
        fn with_thread_label(&self, f: &mut dyn FnMut(&str) -> fmt::Result) -> fmt::Result {
            f("test")
        }
    }

    fn line(cap: &DayCap<Sink, Days>, text: &str, is_error: bool) {
        let mut writer = CappedLine { cap, is_error };
        writer.write_all(text.as_bytes()).unwrap();
    }

    /// Ten lines of ten bytes fit; then one line tells it, errors go on up to twice the limit, and the
    /// next day starts anew.
    #[test]
    fn a_full_day_writes_only_errors_and_says_so_once() {
        let sink = Sink::default();
        let env = Days(Arc::new(Mutex::new(FixedEnv::new())));
        let cap = DayCap::new(sink.clone(), env.clone(), LogFileFormat::Json, 100);
        for _ in 0..1_000 {
            line(&cap, "123456789\n", false);
        }
        let lines = sink.lines();
        assert_eq!(lines.len(), 11, "{lines:?}");
        let told: serde_json::Value = serde_json::from_str(&lines[10]).unwrap();
        assert_eq!(told["level"], "error");
        assert_eq!(told["ts"], "2026-12-08T10:11:12.345+03:00");
        assert!(told["msg"].as_str().unwrap().contains("max_mib_per_day"));

        for _ in 0..1_000 {
            line(&cap, "an error.\n", true);
        }
        let lines = sink.lines();
        assert_eq!(lines.len(), 21, "ten errors, no second notice");
        assert_eq!(lines[20], "an error.");

        let tomorrow = FixedEnv::new()
            .now()
            .checked_add(jiff::Span::new().days(1))
            .unwrap();
        env.0.lock().unwrap().now = tomorrow;
        line(&cap, "a new day\n", false);
        assert_eq!(sink.lines().len(), 22);
    }

    #[test]
    fn the_notice_has_the_form_of_the_file() {
        let text = notice(LogFileFormat::Human, &FixedEnv::new(), "full");
        assert_eq!(text, "[2026-12-08 10:11:12.345] [error] [log] boot: full\n");
    }
}
