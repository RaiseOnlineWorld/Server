//! The side services' packet-logging libraries stay at `info` even at `log.level = "trace"`: they
//! log raw Socket.IO packets and WebSocket frames, session keys included, at `debug` and `trace`
//! (R-SEC-1, plan Task 34 controller addition 1).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_server::config::{LogConfig, LogFileFormat};
use ro_server::logging::init_logging;

#[test]
/// One test per binary: `init_logging` installs a process-global subscriber.
fn packet_logging_targets_are_capped_at_info_at_trace_level() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = LogConfig {
        dir: tmp.path().to_owned(),
        level: "trace".to_owned(),
        file_format: LogFileFormat::Json,
        console: false,
        ring_lines: 64,
        wire_dump: false,
        wire_dump_lines_per_minute: 20,
        max_files: 7,
        max_mib_per_day: 1024,
    };
    let logging = init_logging(&cfg).unwrap();
    let ring = logging.ring().expect("ring_lines = 64 installs a ring");
    assert_eq!(ro_social::PACKET_LOGGING_TARGETS.len(), 4, "vacuum guard");
    for target in ro_social::PACKET_LOGGING_TARGETS {
        emit(target);
    }
    // Our own trace lines still pass: the level is trace.
    tracing::trace!(target: "ro_game::world", "own trace line");
    drop(logging); // flushes the file writer

    let file = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .next()
        .unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    let tail = ring.tail(64).join("\n");
    for out in [&text, &tail] {
        assert!(out.contains("own trace line"), "trace level works: {out}");
        assert!(
            !out.contains("SECRET-PACKET"),
            "a packet line leaked: {out}"
        );
        for target in ro_social::PACKET_LOGGING_TARGETS {
            assert!(
                out.contains(&format!("visible info of {target}")),
                "{target} info line missing: {out}"
            );
        }
    }
}

/// A `debug` and a `trace` line with a fake session key, and an `info` line, under `target`
/// (`tracing` macros need a literal target).
fn emit(target: &str) {
    macro_rules! lines {
        ($t:literal) => {{
            tracing::trace!(target: $t, "trace SECRET-PACKET sid=abc");
            tracing::debug!(target: $t, "debug SECRET-PACKET sid=abc");
            tracing::info!(target: $t, "visible info of {}", $t);
        }};
    }
    match target {
        "socketioxide" => lines!("socketioxide"),
        "engineioxide" => lines!("engineioxide"),
        "tungstenite" => lines!("tungstenite"),
        "tokio_tungstenite" => lines!("tokio_tungstenite"),
        other => panic!("no literal target for {other}: extend `emit`"),
    }
}
