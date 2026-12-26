//! Line formats of the log (K95, R-LOG-1, R-LOG-4).
//!
//! - [`HumanFormat`]: `[YYYY-MM-DD HH:MM:SS.mmm] [level] [thread] subsystem: message key=value`, the
//!   pattern of the console, the in-memory ring and the development log file. The level is
//!   coloured only when the writer allows ANSI escapes (a terminal).
//! - [`JsonFormat`]: one JSON object per line, the production log file:
//!   `{"ts","level","thread","subsystem","msg","fields"[,"spans"]}`.
//!
//! Both take the time and the thread label from a [`LineEnv`], so tests can pin them.

use std::fmt::{self, Write as _};

use serde::Serialize;
use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, FormattedFields};
use tracing_subscriber::registry::LookupSpan;

use super::subsystem;
use crate::config::LogFileFormat;

/// ANSI colour of each level (the spdlog colours of the HDKO logger K95 adopts).
const COLOUR_ERROR: &str = "\x1b[31;1m";
const COLOUR_WARN: &str = "\x1b[33;1m";
const COLOUR_INFO: &str = "\x1b[32m";
const COLOUR_DEBUG: &str = "\x1b[36m";
const COLOUR_TRACE: &str = "\x1b[37m";
const COLOUR_RESET: &str = "\x1b[0m";

/// Where a log line gets its time and its thread label.
pub trait LineEnv: Send + Sync + 'static {
    /// The current local wall-clock time.
    fn now(&self) -> jiff::ZonedDateTime;
    /// Calls `f` with the label of the calling thread.
    fn with_thread_label(&self, f: &mut dyn FnMut(&str) -> fmt::Result) -> fmt::Result;
}

/// The real clock (local time zone) and the real thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemEnv;

thread_local! {
    /// Computed once per thread, so a log line does not allocate for it.
    static THREAD_LABEL: Box<str> = thread_label(&std::thread::current());
}

/// The thread name, or `t<id>` for an unnamed thread.
fn thread_label(thread: &std::thread::Thread) -> Box<str> {
    if let Some(name) = thread.name() {
        return name.into();
    }
    // `ThreadId` has no stable numeric accessor; its Debug form is `ThreadId(<n>)`.
    let id = format!("{:?}", thread.id());
    let digits = id.trim_start_matches("ThreadId(").trim_end_matches(')');
    format!("t{digits}").into_boxed_str()
}

impl LineEnv for SystemEnv {
    fn now(&self) -> jiff::ZonedDateTime {
        jiff::ZonedDateTime::now()
    }

    fn with_thread_label(&self, f: &mut dyn FnMut(&str) -> fmt::Result) -> fmt::Result {
        match THREAD_LABEL.try_with(|label| f(label)) {
            Ok(result) => result,
            // Thread-local storage is being torn down (a log line from a thread-local destructor).
            Err(_) => f("?"),
        }
    }
}

/// The level name printed in both formats.
fn level_name(level: &Level) -> &'static str {
    match *level {
        Level::ERROR => "error",
        Level::WARN => "warn",
        Level::INFO => "info",
        Level::DEBUG => "debug",
        _ => "trace",
    }
}

fn level_colour(level: &Level) -> &'static str {
    match *level {
        Level::ERROR => COLOUR_ERROR,
        Level::WARN => COLOUR_WARN,
        Level::INFO => COLOUR_INFO,
        Level::DEBUG => COLOUR_DEBUG,
        _ => COLOUR_TRACE,
    }
}

/// `YYYY-MM-DD HH:MM:SS.mmm` in the zone of `t`.
pub(crate) fn write_local_time(w: &mut impl fmt::Write, t: &jiff::ZonedDateTime) -> fmt::Result {
    write!(
        w,
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}

/// RFC 3339 with milliseconds and the UTC offset: `YYYY-MM-DDTHH:MM:SS.mmm+HH:MM`.
fn rfc3339(t: &jiff::ZonedDateTime) -> Result<String, fmt::Error> {
    let mut s = String::with_capacity(29);
    write!(
        s,
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )?;
    let offset = t.offset().seconds();
    let sign = if offset < 0 { '-' } else { '+' };
    let abs = offset.unsigned_abs();
    write!(s, "{sign}{:02}:{:02}", abs / 3600, abs % 3600 / 60)?;
    Ok(s)
}

/// The human line pattern (module documentation).
#[derive(Debug, Clone, Default)]
pub struct HumanFormat<E = SystemEnv> {
    env: E,
}

impl<E: LineEnv> HumanFormat<E> {
    /// A human format that reads time and thread from `env`.
    pub fn new(env: E) -> Self {
        Self { env }
    }
}

impl<S, N, E> FormatEvent<S, N> for HumanFormat<E>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    E: LineEnv,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let meta = event.metadata();
        writer.write_char('[')?;
        write_local_time(&mut writer, &self.env.now())?;
        writer.write_str("] [")?;
        let level = meta.level();
        if writer.has_ansi_escapes() {
            write!(
                writer,
                "{}{}{COLOUR_RESET}",
                level_colour(level),
                level_name(level)
            )?;
        } else {
            writer.write_str(level_name(level))?;
        }
        writer.write_str("] [")?;
        self.env
            .with_thread_label(&mut |label| writer.write_str(label))?;
        write!(writer, "] {}: ", subsystem::of_target(meta.target()))?;
        ctx.format_fields(writer.by_ref(), event)?;
        if let Some(scope) = ctx.event_scope() {
            let mut first = true;
            for span in scope.from_root() {
                writer.write_str(if first { " [" } else { " > " })?;
                first = false;
                writer.write_str(span.name())?;
                let extensions = span.extensions();
                if let Some(fields) = extensions.get::<FormattedFields<N>>()
                    && !fields.fields.is_empty()
                {
                    write!(writer, "{{{}}}", fields.fields)?;
                }
            }
            if !first {
                writer.write_char(']')?;
            }
        }
        writeln!(writer)
    }
}

/// The JSON line format of the production log file (module documentation).
#[derive(Debug, Clone, Default)]
pub struct JsonFormat<E = SystemEnv> {
    env: E,
}

impl<E: LineEnv> JsonFormat<E> {
    /// A JSON format that reads time and thread from `env`.
    pub fn new(env: E) -> Self {
        Self { env }
    }
}

#[derive(Serialize)]
struct JsonLine<'a> {
    ts: &'a str,
    level: &'a str,
    thread: &'a str,
    subsystem: &'a str,
    msg: &'a str,
    fields: &'a Map<String, Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    spans: Vec<JsonSpan>,
}

#[derive(Serialize)]
struct JsonSpan {
    name: &'static str,
    fields: String,
}

/// One `error` line outside `tracing`, for what the log says about itself.
pub(super) fn notice(format: LogFileFormat, env: &impl LineEnv, msg: &str) -> String {
    let now = env.now();
    let mut line = String::new();
    // Writing into a String cannot fail, and the line holds only our own text.
    match format {
        LogFileFormat::Human => {
            line.push('[');
            let _ = write_local_time(&mut line, &now);
            let _ = write!(line, "] [error] [log] {}: {msg}", subsystem::BOOT);
        }
        LogFileFormat::Json => {
            let ts = rfc3339(&now).unwrap_or_default();
            let fields = Map::new();
            let json = JsonLine {
                ts: &ts,
                level: level_name(&Level::ERROR),
                thread: "log",
                subsystem: subsystem::BOOT,
                msg,
                fields: &fields,
                spans: Vec::new(),
            };
            line = serde_json::to_string(&json).unwrap_or_default();
        }
    }
    line.push('\n');
    line
}

/// Collects the fields of an event: `message` apart, the rest as JSON values.
#[derive(Default)]
struct JsonFields {
    message: String,
    fields: Map<String, Value>,
}

impl JsonFields {
    fn put(&mut self, field: &Field, value: Value) {
        if field.name() == "message" {
            self.message = match value {
                Value::String(s) => s,
                other => other.to_string(),
            };
        } else {
            self.fields.insert(field.name().to_owned(), value);
        }
    }
}

impl Visit for JsonFields {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.put(field, Value::String(format!("{value:?}")));
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.put(field, Value::String(value.to_owned()));
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.put(field, Value::from(value));
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.put(field, Value::from(value));
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.put(field, Value::from(value));
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        // NaN and infinities become null: JSON has no number for them.
        self.put(field, Value::from(value));
    }
    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.put(field, Value::String(value.to_string()));
    }
}

impl<S, N, E> FormatEvent<S, N> for JsonFormat<E>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    E: LineEnv,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let meta = event.metadata();
        let mut fields = JsonFields::default();
        event.record(&mut fields);
        let ts = rfc3339(&self.env.now())?;
        let mut thread = String::new();
        self.env.with_thread_label(&mut |label| {
            thread.push_str(label);
            Ok(())
        })?;
        let mut spans = Vec::new();
        if let Some(scope) = ctx.event_scope() {
            for span in scope.from_root() {
                let extensions = span.extensions();
                let formatted = extensions
                    .get::<FormattedFields<N>>()
                    .map(|f| f.fields.clone())
                    .unwrap_or_default();
                spans.push(JsonSpan {
                    name: span.name(),
                    fields: formatted,
                });
            }
        }
        let line = JsonLine {
            ts: &ts,
            level: level_name(meta.level()),
            thread: &thread,
            subsystem: subsystem::of_target(meta.target()),
            msg: &fields.message,
            fields: &fields.fields,
            spans,
        };
        let text = serde_json::to_string(&line).map_err(|_| fmt::Error)?;
        writeln!(writer, "{text}")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::logging::ring::LogRing;
    use std::num::NonZeroUsize;
    use std::sync::Arc;
    use tracing_subscriber::layer::SubscriberExt as _;

    /// A pinned clock (2026-12-08 10:11:12.345 at UTC+03:00) and thread label.
    #[derive(Clone)]
    pub(crate) struct FixedEnv {
        pub(crate) now: jiff::ZonedDateTime,
        pub(crate) thread: &'static str,
    }

    impl FixedEnv {
        pub(crate) fn new() -> Self {
            let now = jiff::civil::date(2026, 12, 8)
                .at(10, 11, 12, 345_000_000)
                .to_zoned_datetime(jiff::tz::TimeZone::fixed(jiff::tz::offset(3)))
                .unwrap();
            Self {
                now,
                thread: "test-thread",
            }
        }
    }

    impl LineEnv for FixedEnv {
        fn now(&self) -> jiff::ZonedDateTime {
            self.now.clone()
        }
        fn with_thread_label(&self, f: &mut dyn FnMut(&str) -> fmt::Result) -> fmt::Result {
            f(self.thread)
        }
    }

    /// Runs `f` with a subscriber whose only layer writes `format` lines into a ring, and returns
    /// the lines. `ansi` sets whether the writer allows colour escapes.
    pub(crate) fn capture<F>(format: F, ansi: bool, f: impl FnOnce()) -> Vec<String>
    where
        F: FormatEvent<
                tracing_subscriber::Registry,
                tracing_subscriber::fmt::format::DefaultFields,
            > + Send
            + Sync
            + 'static,
    {
        let sink = Arc::new(LogRing::new(NonZeroUsize::new(64).unwrap()));
        let layer = tracing_subscriber::fmt::layer()
            .event_format(format)
            .with_ansi(ansi)
            .with_writer(Arc::clone(&sink));
        let subscriber = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(subscriber, f);
        sink.tail(usize::MAX)
    }

    #[test]
    fn human_line_has_time_level_thread_subsystem_message_and_fields() {
        let lines = capture(HumanFormat::new(FixedEnv::new()), false, || {
            tracing::info!(target: "ro_admin::server", addr = "127.0.0.1:9130", "listening");
        });
        assert_eq!(
            lines,
            [
                "[2026-12-08 10:11:12.345] [info] [test-thread] admin: listening addr=\"127.0.0.1:9130\""
            ]
        );
    }

    #[test]
    fn human_line_takes_the_subsystem_from_an_explicit_target() {
        let lines = capture(HumanFormat::new(FixedEnv::new()), false, || {
            tracing::warn!(target: subsystem::SHUTDOWN, step = 2, "closing the database pool");
        });
        assert_eq!(
            lines,
            [
                "[2026-12-08 10:11:12.345] [warn] [test-thread] shutdown: closing the database pool step=2"
            ]
        );
    }

    #[test]
    fn human_level_is_coloured_only_with_ansi() {
        let coloured = capture(HumanFormat::new(FixedEnv::new()), true, || {
            tracing::error!(target: "ro_db", "pool lost");
        });
        assert_eq!(coloured.len(), 1);
        assert!(
            coloured[0].starts_with(
                "[2026-12-08 10:11:12.345] [\x1b[31;1merror\x1b[0m] [test-thread] db: pool lost"
            ),
            "{:?}",
            coloured[0]
        );
        let plain = capture(HumanFormat::new(FixedEnv::new()), false, || {
            tracing::error!(target: "ro_db", "pool lost");
        });
        assert!(!plain[0].contains('\x1b'), "{:?}", plain[0]);
    }

    #[test]
    fn human_line_names_the_enclosing_spans() {
        let lines = capture(HumanFormat::new(FixedEnv::new()), false, || {
            let span = tracing::info_span!(target: "ro_game", "instance", instance_id = 7);
            let _entered = span.enter();
            tracing::debug!(target: "ro_game", "tick");
        });
        assert_eq!(
            lines,
            [
                "[2026-12-08 10:11:12.345] [debug] [test-thread] zone: tick [instance{instance_id=7}]"
            ]
        );
    }

    #[test]
    fn every_level_has_its_name_in_the_human_line() {
        let lines = capture(HumanFormat::new(FixedEnv::new()), false, || {
            tracing::trace!(target: "boot", "a");
            tracing::debug!(target: "boot", "b");
            tracing::info!(target: "boot", "c");
            tracing::warn!(target: "boot", "d");
            tracing::error!(target: "boot", "e");
        });
        let levels: Vec<&str> = lines
            .iter()
            .map(|l| l.split("] [").nth(1).unwrap())
            .collect();
        assert_eq!(levels, ["trace", "debug", "info", "warn", "error"]);
    }

    #[test]
    fn json_line_has_the_documented_keys_in_order() {
        let lines = capture(JsonFormat::new(FixedEnv::new()), false, || {
            tracing::warn!(target: "ro_admin::server", peer = "203.0.113.9", count = 4_u64, ok = false, "admin request refused");
        });
        assert_eq!(lines.len(), 1);
        // The top-level keys come in struct order; the order inside `fields` depends on
        // serde_json features, so `fields` is compared as a value.
        assert!(
            lines[0].starts_with(concat!(
                r#"{"ts":"2026-12-08T10:11:12.345+03:00","level":"warn","thread":"test-thread","#,
                r#""subsystem":"admin","msg":"admin request refused","fields":{"#
            )),
            "{}",
            lines[0]
        );
        let v: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(
            v["fields"],
            serde_json::json!({"count": 4, "ok": false, "peer": "203.0.113.9"})
        );
        assert_eq!(
            v.as_object().unwrap().len(),
            6,
            "no spans key outside a span"
        );
    }

    #[test]
    fn json_line_escapes_text_and_lists_spans() {
        let lines = capture(JsonFormat::new(FixedEnv::new()), false, || {
            let span = tracing::info_span!("session", session_id = 3);
            let _entered = span.enter();
            tracing::info!(target: "ro_login", "quote \" and newline \n kept");
        });
        let v: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(v["msg"], "quote \" and newline \n kept");
        assert_eq!(v["subsystem"], "login");
        assert_eq!(v["fields"], serde_json::json!({}));
        assert_eq!(
            v["spans"],
            serde_json::json!([{"name": "session", "fields": "session_id=3"}])
        );
    }

    #[test]
    fn negative_offsets_are_written_with_a_minus_sign() {
        let t = jiff::civil::date(2026, 1, 2)
            .at(3, 4, 5, 6_000_000)
            .to_zoned_datetime(jiff::tz::TimeZone::fixed(
                jiff::tz::Offset::from_seconds(-(5 * 3600 + 30 * 60)).unwrap(),
            ))
            .unwrap();
        assert_eq!(rfc3339(&t).unwrap(), "2026-01-02T03:04:05.006-05:30");
    }

    #[test]
    fn unnamed_threads_are_labelled_by_id() {
        let label = std::thread::spawn(|| thread_label(&std::thread::current()))
            .join()
            .unwrap();
        assert!(label.starts_with('t'), "{label}");
        assert!(
            label[1..].bytes().all(|b| b.is_ascii_digit()) && label.len() > 1,
            "{label}"
        );
        let named = std::thread::Builder::new()
            .name("ro-admin".to_owned())
            .spawn(|| thread_label(&std::thread::current()))
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(&*named, "ro-admin");
    }
}
