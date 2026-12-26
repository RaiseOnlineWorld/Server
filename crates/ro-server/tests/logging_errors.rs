//! Failure paths of `init_logging`. They fail before the global subscriber is installed,
//! so they can share one process.

use ro_server::config::{LogConfig, LogFileFormat};
use ro_server::logging::init_logging;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

fn cfg(dir: std::path::PathBuf, level: &str) -> LogConfig {
    LogConfig {
        dir,
        level: level.to_owned(),
        file_format: LogFileFormat::Json,
        console: false,
        ring_lines: 0,
        wire_dump: false,
        wire_dump_lines_per_minute: 20,
        max_files: 0,
        max_mib_per_day: 1024,
    }
}

#[test]
fn log_dir_that_is_a_file_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("not-a-dir");
    std::fs::write(&file, b"x").unwrap();
    assert!(init_logging(&cfg(file, "info")).is_err());
}

#[test]
fn uncreatable_log_file_is_an_error_not_a_panic() {
    let tmp = tempfile::tempdir().unwrap();
    // Learn today's file name from a probe directory, then occupy that name with a
    // directory in the real log dir so the appender cannot open the file.
    let probe = tmp.path().join("probe");
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("ro-server.log")
        .build(&probe)
        .unwrap();
    drop(appender);
    let name = std::fs::read_dir(&probe)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name();
    let dir = tmp.path().join("logs");
    std::fs::create_dir_all(dir.join(name)).unwrap();
    assert!(init_logging(&cfg(dir, "info")).is_err());
}

#[test]
fn invalid_level_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(init_logging(&cfg(tmp.path().to_path_buf(), "loud")).is_err());
}
