//! What `/metrics` leaves out: the series of instances that have ended.
//!
//! A recorder never forgets a series, and its own idle timeout is no way out: it drops a counter that
//! did not move for a while although its owner still holds the handle, and every later count is lost.
//! So the owner of the per-instance series says when it ends (the gauge `ro_instance_open` goes from 1
//! to 0, `ro-game` `instance/metrics.rs`) and the text loses every line with that `instance_id`.

use std::collections::HashSet;

/// 1 while the instance runs, 0 once it ended. The name is written by `ro-game` (R-ARCH-5: no dependency
/// between the two crates); `ro-server::monitoring` checks that both use the same.
pub const INSTANCE_OPEN: &str = "ro_instance_open";

/// The label that names an instance.
const INSTANCE_LABEL: &str = "instance_id=\"";

/// The value of the instance label of a sample line.
fn instance_of(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once(INSTANCE_LABEL)?;
    rest.split_once('"').map(|(id, _)| id)
}

/// `text` without the samples of ended instances.
pub(crate) fn without_ended_instances(text: String) -> String {
    match filtered(&text) {
        Some(kept) => kept,
        None => text,
    }
}

/// `None` when no instance has ended: the text stays as it is.
fn filtered(text: &str) -> Option<String> {
    let ended: HashSet<&str> = text
        .lines()
        .filter(|line| {
            line.strip_prefix(INSTANCE_OPEN)
                .is_some_and(|rest| rest.starts_with('{'))
        })
        .filter(|line| line.rsplit(' ').next() == Some("0"))
        .filter_map(instance_of)
        .collect();
    if ended.is_empty() {
        return None;
    }
    let mut kept = String::with_capacity(text.len());
    for line in text.lines() {
        let gone = !line.starts_with('#') && instance_of(line).is_some_and(|id| ended.contains(id));
        if !gone {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_instance_leaves_no_series() {
        let text = "# TYPE ro_instance_open gauge\n\
                    ro_instance_open{instance_id=\"4\"} 0\n\
                    ro_instance_open{instance_id=\"41\"} 1\n\
                    \n\
                    ro_instance_players{instance_id=\"4\"} 0\n\
                    ro_instance_players{instance_id=\"41\"} 7\n\
                    ro_disappear_total{instance_id=\"4\",reason=\"left\"} 3\n\
                    ro_tick_duration_seconds_bucket{instance_id=\"4\",le=\"0.001\"} 9\n\
                    ro_up 1\n";
        assert_eq!(
            without_ended_instances(text.to_owned()),
            "# TYPE ro_instance_open gauge\n\
             ro_instance_open{instance_id=\"41\"} 1\n\
             \n\
             ro_instance_players{instance_id=\"41\"} 7\n\
             ro_up 1\n"
        );
    }

    #[test]
    fn running_instances_keep_the_text_as_it_is() {
        let text =
            "ro_instance_open{instance_id=\"4\"} 1\nro_instance_players{instance_id=\"4\"} 0\n";
        assert_eq!(without_ended_instances(text.to_owned()), text);
        // An idle instance of a server without the gauge is not taken for an ended one.
        let old = "ro_instance_players{instance_id=\"4\"} 0\n";
        assert_eq!(without_ended_instances(old.to_owned()), old);
    }

    /// The recorder writes the gauge's zero as `0`: the text this module looks for.
    #[test]
    fn the_recorder_writes_an_ended_instance_the_way_it_is_read() {
        let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
        let handle = recorder.handle();
        metrics::with_local_recorder(&recorder, || {
            metrics::gauge!(INSTANCE_OPEN, "instance_id" => "9").set(0.0);
            metrics::counter!("ro_ai_scans_total", "instance_id" => "9").increment(2);
        });
        let text = handle.render();
        assert!(
            text.contains("ro_ai_scans_total{instance_id=\"9\"} 2"),
            "{text}"
        );
        let kept = without_ended_instances(text);
        assert!(!kept.contains("instance_id"), "{kept}");
    }
}
