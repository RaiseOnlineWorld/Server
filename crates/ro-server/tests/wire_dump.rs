//! The writer of the development wire log (plan Task 41): the throttle per connection and record,
//! the time-stamped lines, the suppressed and dropped reports, the switch (off by default,
//! refused in production) and the daily file of its own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_bitstream::BitWriter;
use ro_protocol::matrix::{self, Impl};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::wire_dump::{Flow, Outcome, Peer, RpcObject, WireDump, WireTap};
use ro_server::config::{LogConfig, LogFileFormat, Mode};
use ro_server::logging::daily::DailyFile;
use ro_server::logging::format::LineEnv;
use ro_server::logging::wire::{
    FILE_PREFIX, THROTTLE_WINDOW, Throttle, WireWriter, run, start_wire_log,
};
use ro_util::{Clock, ManualClock};

/// A call no handler serves yet: the wire log writes only records that are not `implemented`
/// (`AntiCheatMessageToServer` is implemented since Phase 8 Task 20, `Server_ApplySurrenderVote` since
/// Phase 7).
/// The coin item's call waits for evidence (K210 (5)): it is logged and changes nothing.
const RECORD: &str = "rpc:MMOPlayerController_C.ServerPlayerRocoItem";

/// A fixed local time and thread.
struct FixedEnv;

impl LineEnv for FixedEnv {
    fn now(&self) -> jiff::ZonedDateTime {
        jiff::civil::date(2026, 12, 10)
            .at(12, 34, 56, 789_000_000)
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .unwrap()
    }

    fn with_thread_label(&self, f: &mut dyn FnMut(&str) -> fmt::Result) -> fmt::Result {
        f("test")
    }
}

/// A local clock the test moves (Istanbul: midnight there is 21:00 UTC the day before).
#[derive(Clone)]
struct MovedEnv(Arc<std::sync::Mutex<jiff::civil::DateTime>>);

impl LineEnv for MovedEnv {
    fn now(&self) -> jiff::ZonedDateTime {
        self.0
            .lock()
            .unwrap()
            .to_zoned_datetime(jiff::tz::TimeZone::fixed(jiff::tz::offset(3)))
            .unwrap()
    }

    fn with_thread_label(&self, f: &mut dyn FnMut(&str) -> fmt::Result) -> fmt::Result {
        f("test")
    }
}

/// G-K36-14: the file is the one of the local day, from the first line after midnight on; the oldest
/// beyond the kept number go, files of others stay.
#[test]
fn the_wire_log_starts_a_new_file_each_day() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    for other in [
        "wire.log.2026-12-01",
        "wire.log.bak",
        "ro-server.log.2026-12-01",
    ] {
        std::fs::write(dir.path().join(other), "old").unwrap();
    }
    let at =
        |day: i8, hour: i8, minute: i8| jiff::civil::date(2026, 12, day).at(hour, minute, 0, 0);
    let clock = Arc::new(std::sync::Mutex::new(at(10, 23, 59)));
    let mut file = DailyFile::open(dir.path(), FILE_PREFIX, 2, MovedEnv(clock.clone())).unwrap();
    let files = || {
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    file.write_all(b"before\n").unwrap();
    assert_eq!(
        files(),
        [
            "ro-server.log.2026-12-01",
            "wire.log.2026-12-01",
            "wire.log.2026-12-10",
            "wire.log.bak"
        ]
    );
    *clock.lock().unwrap() = at(11, 0, 1);
    file.write_all(b"after\n").unwrap();
    file.write_all(b"later\n").unwrap();
    assert_eq!(
        files(),
        [
            "ro-server.log.2026-12-01",
            "wire.log.2026-12-10",
            "wire.log.2026-12-11",
            "wire.log.bak"
        ]
    );
    let text =
        |day: &str| std::fs::read_to_string(dir.path().join(format!("wire.log.{day}"))).unwrap();
    assert_eq!(text("2026-12-10"), "before\n");
    assert_eq!(text("2026-12-11"), "after\nlater\n");
}

/// The unserved call of [`RECORD`] with the item number `item`.
fn use_coin(tap: &WireTap, item: i32) {
    // Vacuum guard: an implemented record writes no line, and every test here would then count
    // lines of nothing.
    let state = matrix::record(RECORD).map(|r| r.impl_state);
    assert!(
        matches!(state, Some(Impl::None | Impl::Stub)),
        "the tests need a call that is not implemented: {RECORD} is {state:?}"
    );
    let mut w = BitWriter::new();
    pc::ServerPlayerRocoItemParams {
        itemslot: Some(2),
        item_num: Some(item),
    }
    .encode(&mut w)
    .unwrap();
    let bits = w.num_bits();
    tap.rpc(
        Flow::In,
        "MMOPlayerController_C",
        "ServerPlayerRocoItem",
        Some(95),
        RpcObject::Actor,
        Outcome::NotServed,
        &w.finish(false),
        bits,
    );
}

#[test]
fn the_throttle_counts_per_connection_and_record_and_window() {
    let mut throttle = Throttle::new(2);
    let start = Instant::now();
    let a = Peer::Character(1);
    let b = Peer::Character(2);
    let admit = |t: &mut Throttle, peer: &Peer, at: Duration| t.admit(peer, RECORD, start + at);
    assert!(admit(&mut throttle, &a, Duration::ZERO).write);
    assert!(admit(&mut throttle, &a, Duration::from_secs(1)).write);
    let third = admit(&mut throttle, &a, Duration::from_secs(2));
    assert!(!third.write, "the third line of the window is held back");
    assert_eq!(third.ended_suppressed, None);
    assert!(
        admit(&mut throttle, &b, Duration::from_secs(2)).write,
        "another connection"
    );
    assert!(
        throttle.admit(&a, "rpc:Other_C.Other", start).write,
        "another record"
    );
    let next = admit(&mut throttle, &a, THROTTLE_WINDOW);
    assert!(next.write, "a new window");
    assert_eq!(next.ended_suppressed, Some(1));
    assert!(
        admit(&mut throttle, &a, THROTTLE_WINDOW).write,
        "the second line"
    );
    assert!(!admit(&mut throttle, &a, THROTTLE_WINDOW).write);
    assert_eq!(
        throttle.expire(start + THROTTLE_WINDOW),
        Vec::new(),
        "still open"
    );
    assert_eq!(
        throttle.expire(start + THROTTLE_WINDOW * 2),
        vec![(a, std::borrow::Cow::Borrowed(RECORD), 1)],
        "the second window held one line back"
    );
}

#[test]
fn the_writer_stamps_lines_and_reports_suppressed_and_dropped_events() {
    let clock = Arc::new(ManualClock::new(1_796_000_000_000));
    let (dump, rx) = WireDump::channel(16);
    let tap = dump.tap(Peer::Character(42));
    for _ in 0..3 {
        use_coin(&tap, 171);
    }
    let mut writer = WireWriter::new(
        Vec::new(),
        FixedEnv,
        Arc::clone(&clock) as Arc<dyn Clock>,
        2,
    );
    while let Some(event) = rx.try_recv() {
        writer.on_event(&event).unwrap();
    }
    writer.on_idle(0).unwrap();
    clock.advance(THROTTLE_WINDOW);
    writer.on_idle(3).unwrap();
    let text = String::from_utf8(writer.into_inner()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    for line in &lines[..2] {
        assert!(
            line.starts_with("2026-12-10 12:34:56.789 [RPC-IN rec=rpc:MMOPlayerController_C.ServerPlayerRocoItem "),
            "{line}"
        );
        assert!(
            line.contains("params={itemslot=Some(2), ItemNum=Some(171)}"),
            "{line}"
        );
    }
    assert_eq!(
        lines[2],
        format!("2026-12-10 12:34:56.789 [WIRE-SUPPRESSED rec={RECORD} peer=char:42 count=1]")
    );
    assert_eq!(lines[3], "2026-12-10 12:34:56.789 [WIRE-DROPPED count=3]");
}

#[test]
fn the_writer_loop_ends_when_every_sender_is_gone() {
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(1_796_000_000_000));
    let (dump, rx) = WireDump::channel(16);
    use_coin(&dump.tap(Peer::Character(7)), 2);
    drop(dump);
    let mut writer = WireWriter::new(Vec::new(), FixedEnv, clock, 20);
    run(&rx, &mut writer);
    let text = String::from_utf8(writer.into_inner()).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains("peer=char:7"), "{text}");
}

fn log_config(dir: std::path::PathBuf, wire_dump: bool) -> LogConfig {
    LogConfig {
        dir,
        level: "info".to_owned(),
        file_format: LogFileFormat::Json,
        console: false,
        ring_lines: 0,
        wire_dump,
        wire_dump_lines_per_minute: 20,
        max_files: 7,
        max_mib_per_day: 1024,
    }
}

#[test]
fn the_switch_off_starts_nothing_and_production_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("logs");
    let off = start_wire_log(&log_config(dir.clone(), false), Mode::Development).unwrap();
    assert!(!off.is_on());
    assert!(!dir.exists(), "no file without the switch");
    let err = start_wire_log(&log_config(dir.clone(), true), Mode::Production).unwrap_err();
    assert!(format!("{err:#}").contains("log.wire_dump"), "{err:#}");
    assert!(!dir.exists(), "no file in production");
}

#[test]
fn the_development_switch_writes_its_own_daily_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("logs");
    let dump = start_wire_log(&log_config(dir.clone(), true), Mode::Development).unwrap();
    assert!(dump.is_on());
    use_coin(&dump.tap(Peer::Character(9)), 65261);
    drop(dump);
    // The writer thread owns the file; wait for its line (bounded, then fail).
    let deadline = Instant::now() + Duration::from_secs(30);
    let (name, text) = loop {
        let files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert!(files.len() <= 1, "one daily file: {files:?}");
        if let Some(file) = files.first() {
            let text = std::fs::read_to_string(file).unwrap();
            if text.contains("peer=char:9") {
                break (
                    file.file_name().unwrap().to_string_lossy().into_owned(),
                    text,
                );
            }
        }
        assert!(Instant::now() < deadline, "the wire log line never arrived");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(name.starts_with(&format!("{FILE_PREFIX}.")), "{name}");
    assert!(
        text.contains("params={itemslot=Some(2), ItemNum=Some(65261)}"),
        "{text}"
    );
}
