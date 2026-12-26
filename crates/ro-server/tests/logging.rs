use ro_server::config::{LogConfig, LogFileFormat};
use ro_server::logging::init_logging;
use serde_json::Value;

#[test]
/// One test per binary: `init_logging` installs a process-global subscriber, so a second call
/// in the same process would fail under plain `cargo test`.
fn production_file_gets_json_lines_and_the_ring_gets_human_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("nested").join("logs");
    let cfg = LogConfig {
        dir: dir.clone(),
        level: "warn".to_owned(),
        file_format: LogFileFormat::Json,
        console: false,
        ring_lines: 16,
        wire_dump: false,
        wire_dump_lines_per_minute: 20,
        max_files: 7,
        max_mib_per_day: 1024,
    };
    let logging = init_logging(&cfg).unwrap();
    let ring = logging.ring().expect("ring_lines = 16 installs a ring");
    tracing::info!(target: "ro_admin::server", "quiet info");
    tracing::warn!(target: "ro_admin::server", marker = 42, "hello log");
    drop(logging); // flushes the background writer

    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "one daily file expected: {files:?}");
    let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("ro-server.log"), "{name}");
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(!text.contains("quiet info"), "level filter");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text}");
    let v: Value = serde_json::from_str(lines[0]).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    for key in ["ts", "level", "thread", "subsystem", "msg", "fields"] {
        assert!(keys.contains(&key), "key {key} missing: {}", lines[0]);
    }
    assert_eq!(keys.len(), 6, "{}", lines[0]);
    assert_eq!(v["level"], "warn");
    assert_eq!(v["subsystem"], "admin");
    assert_eq!(v["msg"], "hello log");
    assert_eq!(v["fields"]["marker"], 42);
    assert!(!v["thread"].as_str().unwrap().is_empty());
    // RFC 3339 with milliseconds and offset: 2026-12-08T10:11:12.345+03:00 (or Z-less -hh:mm).
    let ts = v["ts"].as_str().unwrap();
    assert_eq!(ts.len(), 29, "{ts}");
    assert_eq!(&ts[10..11], "T");
    assert_eq!(&ts[19..20], ".");
    assert!(matches!(&ts[23..24], "+" | "-"), "{ts}");

    let tail = ring.tail(16);
    assert_eq!(tail.len(), 1, "{tail:?}");
    assert!(
        tail[0].ends_with("] admin: hello log marker=42") && tail[0].contains("] [warn] ["),
        "{}",
        tail[0]
    );
}
