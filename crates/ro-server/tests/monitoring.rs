//! The monitoring files (`ops/monitoring/`) and `docs/tools/monitoring.md` against the metrics the code
//! really writes (Phase 8 Task 6): a renamed metric would leave an alert that never fires. Reads the
//! source tree only; no database, no server.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_server::monitor::HISTOGRAMS;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn files_below(dir: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_below(&path, extensions, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| extensions.contains(&e))
        {
            out.push(path);
        }
    }
}

/// The production part of every source file of `crates/` (without its unit tests).
fn sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root().join("crates")).unwrap() {
        let crate_dir = entry.unwrap().path();
        // A folder kept for a later crate (`crates/ro-script`, only its `.gitkeep`) has no code yet.
        if !crate_dir.join("Cargo.toml").is_file() {
            continue;
        }
        files_below(&crate_dir.join("src"), &["rs"], &mut files);
    }
    files
        .into_iter()
        .map(|path| {
            let text = read(&path);
            let code = text
                .split("#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or_default()
                .to_owned();
            (path, code)
        })
        .collect()
}

fn is_name(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'
}

/// The words of `text` that begin with `prefix`.
fn words(text: &str, prefix: &str) -> BTreeSet<String> {
    text.split(|c: char| !is_name(c))
        .filter(|w| w.starts_with(prefix) && w.len() > prefix.len())
        .map(str::to_owned)
        .collect()
}

/// `const NAME: &str = "ro_..."` of a file: name of the constant to metric.
fn constants(code: &str) -> BTreeMap<String, String> {
    code.lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("const ")?;
            let (name, rest) = rest.split_once(": &str = \"")?;
            let (value, _) = rest.split_once('"')?;
            value
                .starts_with("ro_")
                .then(|| (name.trim().to_owned(), value.to_owned()))
        })
        .collect()
}

/// The arguments of every call of the metrics macro `name` in `code`.
fn calls<'a>(code: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("{name}!(");
    code.match_indices(&open)
        .map(|(at, _)| {
            let rest = &code[at + open.len()..];
            let mut depth = 1usize;
            let end = rest
                .char_indices()
                .find(|(_, c)| {
                    match c {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })
                .expect("the call ends")
                .0;
            &rest[..end]
        })
        .collect()
}

/// Every metric the code writes, by the macro that writes it.
fn metrics_of(macro_name: &str) -> BTreeSet<String> {
    let sources = sources();
    // A name imported from another file is found there; the same constant name may stand in two crates,
    // so the own file comes first.
    let mut everywhere = BTreeMap::new();
    for (_, code) in &sources {
        everywhere.extend(constants(code));
    }
    let mut found = BTreeSet::new();
    for (path, code) in &sources {
        let own = constants(code);
        for call in calls(code, macro_name) {
            let first = call.split(',').next().unwrap_or_default().trim();
            let metric = match first.strip_prefix('"') {
                Some(literal) => literal.trim_end_matches('"').to_owned(),
                None => {
                    let constant = first.rsplit("::").next().unwrap_or_default();
                    own.get(constant)
                        .or_else(|| everywhere.get(constant))
                        .unwrap_or_else(|| panic!("{}: which metric is {first:?}?", path.display()))
                        .clone()
                }
            };
            found.insert(metric);
        }
    }
    found
}

fn all_metrics() -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for kind in ["counter", "gauge", "histogram"] {
        all.extend(metrics_of(kind));
    }
    // Vacuum guard: the oldest, a histogram and the newest are among them.
    for known in ["ro_up", "ro_tick_duration_seconds", "ro_db_up"] {
        assert!(all.contains(known), "{known} not found in {all:?}");
    }
    assert!(all.len() > 40, "{all:?}");
    all
}

/// The files with queries: dashboards and rules.
fn query_files() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    files_below(
        &root().join("ops/monitoring/central"),
        &["json", "yml"],
        &mut files,
    );
    assert!(files.len() >= 8, "{files:?}");
    files.into_iter().map(|p| (p.clone(), read(&p))).collect()
}

#[test]
fn every_dashboard_query_names_an_existing_metric() {
    let metrics = all_metrics();
    let histograms: BTreeSet<&str> = HISTOGRAMS.iter().map(|(name, _)| *name).collect();
    let mut scripts = Vec::new();
    files_below(&root().join("scripts/db"), &["sh"], &mut scripts);
    let scripts: String = scripts.iter().map(|p| read(p)).collect();
    // What the machine's exporter offers and the files use.
    let machine = [
        "node_cpu_seconds_total",
        "node_filesystem_avail_bytes",
        "node_filesystem_size_bytes",
        "node_memory_MemAvailable_bytes",
    ];
    let mut checked = 0;
    for (path, text) in query_files() {
        for word in words(&text, "ro_") {
            let base = ["_bucket", "_count", "_sum"]
                .iter()
                .find_map(|suffix| word.strip_suffix(suffix))
                .filter(|base| histograms.contains(base));
            // A histogram has no value of its own, only buckets, a count and a sum.
            let known =
                base.is_some() || (metrics.contains(&word) && !histograms.contains(word.as_str()));
            assert!(known, "{}: no metric {word}", path.display());
            checked += 1;
        }
        for word in words(&text, "rizeonline_") {
            assert!(
                scripts.contains(&format!("echo \"{word}")),
                "{}: no script of scripts/db writes {word}",
                path.display()
            );
            checked += 1;
        }
        for word in text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| w.starts_with("node_"))
        {
            assert!(machine.contains(&word), "{}: {word}", path.display());
        }
    }
    assert!(checked > 30, "only {checked} names checked");
}

#[test]
fn every_histogram_has_fixed_buckets() {
    let written = metrics_of("histogram");
    let listed: BTreeSet<String> = HISTOGRAMS.iter().map(|(n, _)| (*n).to_owned()).collect();
    assert_eq!(written, listed);
}

/// A label's values come from the code or from the rows of the server's own network, never from a
/// player: a new key is added here only after that question was asked.
#[test]
fn metric_labels_hold_no_personal_data() {
    let allowed: BTreeSet<&str> = [
        // Fixed words; `class`: the catalog's class of an actor.
        "carrier",
        "class",
        "direction",
        "kind",
        "level",
        "limit",
        "mode",
        "pool",
        "profile",
        "queue",
        "reason",
        "result",
        "stage",
        "state",
        // Channels and zone endpoints of this server, and its client build.
        "client_build",
        "endpoint_id",
        "instance_id",
    ]
    .into();
    let mut seen = BTreeSet::new();
    for (path, code) in sources() {
        for kind in ["counter", "gauge", "histogram"] {
            for call in calls(&code, kind) {
                for part in call.split("=>").collect::<Vec<_>>().split_last().unwrap().1 {
                    let key = part.trim_end().trim_end_matches('"');
                    let key = key.rsplit('"').next().unwrap_or_default();
                    assert!(
                        allowed.contains(key),
                        "{}: label {key:?} in {call}",
                        path.display()
                    );
                    seen.insert(key.to_owned());
                }
            }
        }
    }
    assert!(seen.contains("instance_id") && seen.len() > 8, "{seen:?}");
}

#[test]
fn both_sides_name_an_ended_instance_the_same_way() {
    assert!(metrics_of("gauge").contains(ro_admin::INSTANCE_OPEN));
}

#[test]
fn the_document_explains_every_metric_and_every_alert() {
    let document = read(&root().join("docs/tools/monitoring.md"));
    let explained = words(&document, "ro_");
    for metric in all_metrics() {
        assert!(
            explained.contains(&metric),
            "docs/tools/monitoring.md does not explain {metric}"
        );
    }
    let mut alerts = 0;
    for (path, text) in query_files() {
        let names: Vec<&str> = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("- alert: "))
            .collect();
        let steps = text
            .lines()
            .filter(|l| l.trim_start().starts_with("do: "))
            .count();
        assert_eq!(
            names.len(),
            steps,
            "{}: an alert without `do`",
            path.display()
        );
        for name in names {
            assert!(
                document.contains(&format!("| `{name}` |")),
                "docs/tools/monitoring.md does not explain the alert {name}"
            );
            alerts += 1;
        }
    }
    assert!(alerts > 10, "only {alerts} alerts found");
}

/// No address, no token and no chat stands in the committed files: only this machine itself.
#[test]
fn the_monitoring_files_hold_no_address_and_no_secret() {
    let mut files = Vec::new();
    files_below(
        &root().join("ops/monitoring"),
        &["json", "yml", "alloy", "service", "md"],
        &mut files,
    );
    assert!(files.len() >= 10, "{files:?}");
    for path in files {
        let text = read(&path);
        for word in text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
            if word.parse::<std::net::Ipv4Addr>().is_ok() {
                assert_eq!(word, "127.0.0.1", "{}", path.display());
            }
        }
        assert!(
            !text.contains("RO_ADMIN_TOKEN") && !text.contains(":9130"),
            "{}: the monitoring must not know the admin API",
            path.display()
        );
    }
}
