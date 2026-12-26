//! Runs against each other: a later one with an earlier one, and one with few players with one with
//! many.

use crate::report::{Report, ZoneReport};
use crate::text::{by_weight, ms};
use anyhow::{Result, bail};
use std::fmt::Write as _;

/// `new` against `base` in percent of `base`; `None` when `base` is 0.
fn percent(base: u64, new: u64) -> Option<u64> {
    let scaled = u128::from(new).checked_mul(100)?;
    u64::try_from(scaled.checked_div(u128::from(base))?).ok()
}

/// The differences between two runs, as text. It judges nothing: how much two runs of one build differ
/// has to be seen first, by running the same build twice.
///
/// # Errors
/// Reports of different parameters, machines, builds, or runs that stopped early.
pub fn compare(base: &Report, new: &Report) -> Result<String> {
    if base.parameters != new.parameters {
        bail!(
            "different parameters: {:?} and {:?}",
            base.parameters,
            new.parameters
        );
    }
    if base.machine != new.machine {
        bail!(
            "different machines or builds: {:?} and {:?}",
            base.machine,
            new.machine
        );
    }
    if base.stopped_early || new.stopped_early {
        bail!("a run that stopped early measured other ticks");
    }
    let mut out = String::new();
    let _ = writeln!(out, "{} -> {} (100 % = unchanged)", base.label, new.label);
    let mut line = |zone: &str, what: &str, b: u64, n: u64| {
        let share = percent(b, n).map_or_else(|| "new".to_owned(), |p| format!("{p} %"));
        let _ = writeln!(out, "{zone:<10} {what:<32} {b:>14} {n:>14} {share:>8}");
    };
    for (b, n) in base.zones.iter().zip(&new.zones) {
        line(&b.zone, "tick p50 ns", b.tick.p50_ns, n.tick.p50_ns);
        line(&b.zone, "tick p99 ns", b.tick.p99_ns, n.tick.p99_ns);
        line(&b.zone, "ticks over the period", b.overruns, n.overruns);
        line(
            &b.zone,
            "bytes per player and second",
            b.bytes_per_player_per_s,
            n.bytes_per_player_per_s,
        );
        let names: std::collections::BTreeSet<&String> =
            b.parts.keys().chain(n.parts.keys()).collect();
        for name in names {
            let p99 = |z: &ZoneReport| z.parts.get(name).map_or(0, |s| s.p99_ns);
            line(&b.zone, &format!("{name} p99 ns"), p99(b), p99(n));
        }
        if b.output_hash != n.output_hash {
            line(&b.zone, "NOT THE SAME OUTPUT", b.output_hash, n.output_hash);
        }
    }
    if let (Some(b), Some(n)) = (&base.memory, &new.memory) {
        line(
            "process",
            "bytes per player",
            b.per_player_bytes,
            n.per_player_bytes,
        );
    }
    if let (Some(b), Some(n)) = (&base.saves, &new.saves) {
        line("saves", "ns per save", b.per_save_ns, n.per_save_ns);
    }
    Ok(out)
}

/// How the median of a tick and of its parts grows with the number of players, for runs that differ
/// in nothing else: for each step the exponent `e` of `time ~ players^e`. 1 is a cost per player, 2 a
/// cost per pair of players.
///
/// # Errors
/// Fewer than two runs, or runs with the same number of players.
pub fn growth(runs: &[Report]) -> Result<String> {
    if runs.len() < 2 {
        bail!("growth needs at least two numbers of players");
    }
    let mut out = String::new();
    for pair in runs.windows(2) {
        let [small, large] = pair else {
            continue;
        };
        let (from, to) = (small.parameters.players, large.parameters.players);
        if from == 0 || to <= from {
            bail!("the numbers of players must rise: {from} then {to}");
        }
        let _ = writeln!(out, "\n{from} -> {to} players: exponent of the median");
        for (s, l) in small.zones.iter().zip(&large.zones) {
            let mut row = |what: &str, a: u64, b: u64| {
                if let Some(e) = exponent(from, to, a, b) {
                    let _ = writeln!(
                        out,
                        "{:<10} {what:<24} {:>13} {:>13} {e:>6.2}",
                        s.zone,
                        ms(a),
                        ms(b)
                    );
                }
            };
            row("tick", s.tick.p50_ns, l.tick.p50_ns);
            for (name, b) in by_weight(&l.parts, |s| s.p50_ns) {
                let a = s.parts.get(name).map_or(0, |s| s.p50_ns);
                row(name, a, b.p50_ns);
            }
        }
    }
    Ok(out)
}

/// `e` of `b / a = (to / from)^e`; `None` where a time is 0 or the numbers are equal.
#[allow(
    clippy::cast_precision_loss,
    reason = "nanoseconds of a tick and numbers of players are far below 2^52"
)]
fn exponent(from: usize, to: usize, a: u64, b: u64) -> Option<f64> {
    if a == 0 || b == 0 || from == 0 || from == to {
        return None;
    }
    Some((b as f64 / a as f64).ln() / (to as f64 / from as f64).ln())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::report::{Parameters, SCHEMA, Spread};
    use std::collections::BTreeMap;

    fn report(players: usize, p50_ns: u64) -> Report {
        let tick = Spread {
            p50_ns,
            p99_ns: p50_ns * 2,
            max_ns: p50_ns * 3,
            mean_ns: p50_ns,
        };
        Report {
            schema: SCHEMA,
            label: "x".to_owned(),
            parameters: Parameters {
                scenario: "crowd".to_owned(),
                players,
                ..Parameters::default()
            },
            zones: vec![ZoneReport {
                zone: "town".to_owned(),
                tick,
                parts: BTreeMap::from([("apply".to_owned(), tick)]),
                ..ZoneReport::default()
            }],
            ..Report::default()
        }
    }

    #[test]
    fn only_runs_of_the_same_parameters_and_build_are_compared() {
        let text = compare(&report(500, 1_000), &report(500, 1_500)).unwrap();
        assert!(text.contains("150 %"), "{text}");
        assert!(compare(&report(500, 1_000), &report(250, 1_000)).is_err());
        let mut release = report(500, 1_000);
        release.machine.release = true;
        assert!(compare(&report(500, 1_000), &release).is_err());
        let mut early = report(500, 1_000);
        early.stopped_early = true;
        assert!(compare(&report(500, 1_000), &early).is_err());
    }

    #[test]
    fn a_cost_per_pair_grows_with_exponent_two() {
        assert_eq!(exponent(100, 200, 10, 40), Some(2.0));
        assert_eq!(exponent(100, 200, 10, 20), Some(1.0));
        assert_eq!(exponent(100, 200, 0, 20), None);
        let text = growth(&[report(100, 1_000_000), report(200, 4_000_000)]).unwrap();
        assert!(text.contains("2.00"), "{text}");
        assert!(growth(&[report(100, 1)]).is_err());
        assert!(growth(&[report(200, 1), report(100, 1)]).is_err());
    }
}
