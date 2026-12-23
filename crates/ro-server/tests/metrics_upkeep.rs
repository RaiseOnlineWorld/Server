//! The recorder stays small although nobody reads `/metrics` (Phase 4 Task 39): the heap is counted with
//! `dhat`, whose allocator this binary installs, so the test has a binary of its own.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::time::{Duration, Instant};

use metrics_exporter_prometheus::PrometheusBuilder;
use ro_server::monitor::Monitor;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// The samples of one round: an `f64` each.
const SAMPLES: usize = 200_000;
/// What a round takes at least while the recorder keeps every sample.
const KEPT_BYTES: usize = SAMPLES * size_of::<f64>();
/// Well above the summary the samples are moved into, far below one round of kept samples.
const EMPTIED_BYTES: usize = KEPT_BYTES / 4;
/// The longest a round may take to be emptied.
const LIMIT: Duration = Duration::from_secs(20);

fn held() -> usize {
    dhat::HeapStats::get().curr_bytes
}

#[test]
fn samples_nobody_reads_are_emptied_until_the_monitor_is_dropped() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let histogram =
        metrics::with_local_recorder(&recorder, || metrics::histogram!("ro_test_seconds"));
    let round = || {
        for _ in 0..SAMPLES {
            histogram.record(0.01);
        }
    };

    // Vacuum guard: without the upkeep the recorder keeps every sample.
    let before = held();
    round();
    round();
    assert!(
        held() >= before + 2 * KEPT_BYTES,
        "the recorder does not keep the samples: {before} became {}",
        held()
    );

    // With it, round after round, the memory comes back.
    let monitor = Monitor::start(&handle, Duration::from_millis(5));
    for number in 0..5 {
        round();
        let started = Instant::now();
        while held() >= before + EMPTIED_BYTES {
            assert!(
                started.elapsed() < LIMIT,
                "round {number}: {before} became {} and stays",
                held()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    // Emptied, not lost: every sample is counted.
    let text = handle.render();
    let count = format!("ro_test_seconds_count {}", 7 * SAMPLES);
    assert!(text.contains(&count), "{text}");

    // The thread ends with the monitor.
    drop(monitor);
    std::thread::sleep(Duration::from_millis(500));
    let before = held();
    round();
    std::thread::sleep(Duration::from_millis(500));
    assert!(held() >= before + KEPT_BYTES, "the upkeep still runs");
}
