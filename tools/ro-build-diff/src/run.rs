//! Running the three comparisons and putting them into one report.

use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::{Context as _, bail};
use ro_codegen::{Severity, load, validate};
use ro_import::diff::{DiffOptions, diff_builds};
use ro_import::snapshot::MANIFEST_FILE;
use ro_util::ClientBuild;

use crate::client_types::{self, ClientTypes};
use crate::finding::{Area, Danger, Finding, Touches, count};
use crate::report::{NotChecked, Report};
use crate::usage::Usage;
use crate::{catalog, content};

/// What to compare.
#[derive(Debug, Clone)]
pub struct Options {
    /// The older client build.
    pub from: ClientBuild,
    /// The newer client build.
    pub to: ClientBuild,
    /// The repository: its mappings, migrations and code are searched for what changed.
    pub root: PathBuf,
    /// The catalog with the layer of the older build.
    pub from_catalog: PathBuf,
    /// The catalog with the layer of the newer build.
    pub to_catalog: PathBuf,
    /// The directory of all snapshots.
    pub builds_dir: PathBuf,
    /// The UE5CEDumper type lists of both clients.
    pub types: Option<(PathBuf, PathBuf)>,
}

/// Compares two client builds. Reads only. An error when nothing could be compared: an empty report
/// would look like a harmless patch.
pub fn run(options: &Options) -> anyhow::Result<Report> {
    let mut report = Report {
        from: options.from.clone(),
        to: options.to.clone(),
        compared: Vec::new(),
        not_checked: Vec::new(),
        findings: Vec::new(),
    };
    types_part(options, &mut report)?;
    catalog_part(options, &mut report)?;
    content_part(options, &mut report)?;
    if report.compared.is_empty() {
        let missing: Vec<&str> = report.not_checked.iter().map(|n| n.what.as_str()).collect();
        bail!("nothing could be compared: {}", missing.join("; "));
    }
    look_up(options, &mut report)?;
    report.settle();
    Ok(report)
}

/// Finds what of ours names each finding, which can change its danger.
fn look_up(options: &Options, report: &mut Report) -> anyhow::Result<()> {
    let words: BTreeSet<String> = report
        .findings
        .iter()
        .flat_map(|f| f.words.iter().cloned())
        .collect();
    let usage = Usage::scan(&options.root, &words)?;
    if usage.files == 0 {
        bail!(
            "{}: no catalog, mapping, migration or code found; --root must be the repository",
            options.root.display()
        );
    }
    for finding in &mut report.findings {
        let mut found = Touches::default();
        usage.add_to(&finding.words, &mut found);
        if let Some(danger) = finding.if_used.filter(|_| !found.is_empty()) {
            finding.danger = danger;
        }
        usage.add_to(&finding.words, &mut finding.touches);
    }
    Ok(())
}

fn catalog_part(options: &Options, report: &mut Report) -> anyhow::Result<()> {
    let what = "Our protocol catalog";
    for (root, build) in [
        (&options.from_catalog, &options.from),
        (&options.to_catalog, &options.to),
    ] {
        let layer = root.join("builds").join(build.as_str());
        if !layer.is_dir() {
            report.not_checked.push(NotChecked {
                what: format!("{what}: numbers and fields of all messages"),
                why: format!(
                    "There is no layer {}. Write it from the new client first \
                     (docs/tools/build-diff.md, step 4).",
                    layer.display()
                ),
                details: Vec::new(),
            });
            return Ok(());
        }
    }
    let from = load(&options.from_catalog, &options.from)?;
    let to = load(&options.to_catalog, &options.to)?;
    let errors: Vec<String> = validate(&to)
        .into_iter()
        .filter(|f| f.severity() == Severity::Error)
        .map(|f| f.to_string())
        .collect();
    if !errors.is_empty() {
        let mut finding = Finding::new(
            Danger::Breaks,
            Area::Messages,
            format!(
                "The catalog of {} has {}",
                options.to,
                count(errors.len(), "error")
            ),
            "No code can be generated from it. Correct the catalog first, then compare again.",
        );
        finding.details = errors;
        report.findings.push(finding);
    }
    let diff = ro_codegen::diff::diff(&from, &to)?;
    report.compared.push(format!(
        "{what}: {} records, {} differ",
        diff.compared,
        diff.records.len()
    ));
    if !diff.unproven.is_empty() {
        report.not_checked.push(NotChecked {
            what: format!(
                "{} the layer of {} has no record for",
                count(diff.unproven.len(), "verified message"),
                options.to
            ),
            why: "They look the same because both builds read the same file, which proves nothing about \
                  the new client. TCP, web, chat, clan and auction messages are in no list the client \
                  has: play with the new client and compare a capture, or read the new program."
                .to_owned(),
            details: diff.unproven.iter().cloned().collect(),
        });
    }
    report.findings.extend(catalog::findings(&diff));
    Ok(())
}

fn content_part(options: &Options, report: &mut Report) -> anyhow::Result<()> {
    for build in [&options.from, &options.to] {
        let manifest = options.builds_dir.join(build.as_str()).join(MANIFEST_FILE);
        if !manifest.is_file() {
            report.not_checked.push(NotChecked {
                what: "The client data: items, monsters, skills, quests, texts, maps".to_owned(),
                why: format!(
                    "There is no snapshot {}. Take it first (docs/tools/build-diff.md, step 3).",
                    manifest.display()
                ),
                details: Vec::new(),
            });
            return Ok(());
        }
    }
    let diff = diff_builds(&DiffOptions {
        builds_dir: options.builds_dir.clone(),
        from: options.from.clone(),
        to: options.to.clone(),
        mapping_dir: options.root.join("docs/data/mapping"),
    })?;
    report.compared.push(format!(
        "Client data: {} equal, {} written differently with the same values, {} differ",
        count(diff.equal_files, "file"),
        diff.same_values.len(),
        count(diff.tables.len(), "table")
    ));
    for (origin, root) in &diff.same_source {
        report.not_checked.push(NotChecked {
            what: format!("The `{origin}` files of the new snapshot"),
            why: format!(
                "Both snapshots took them from `{root}`: the new one was probably filled with the files \
                 of the old client. Extract them again."
            ),
            details: Vec::new(),
        });
    }
    if !diff.not_refreshed.is_empty() {
        report.not_checked.push(NotChecked {
            what: format!(
                "{} of the old prototype",
                count(diff.not_refreshed.len(), "file")
            ),
            why: "They are the same in both snapshots, and no tool of this repository reads them from a \
                  client (G-K36-04, G-K36-05). They are probably copies of the old client's files."
                .to_owned(),
            details: diff
                .not_refreshed
                .iter()
                .map(|note| {
                    let tables: Vec<&str> = note.readers.iter().map(|r| r.target.as_str()).collect();
                    match tables.as_slice() {
                        [] => format!("{} (read by no mapping)", note.file),
                        tables => format!("{} -> {}", note.file, tables.join(", ")),
                    }
                })
                .collect(),
        });
    }
    report.findings.extend(content::findings(&diff));
    Ok(())
}

fn types_part(options: &Options, report: &mut Report) -> anyhow::Result<()> {
    let what = "The client's own list of calls, replicated fields, structs and enums";
    let Some((from, to)) = &options.types else {
        report.not_checked.push(NotChecked {
            what: what.to_owned(),
            why: "No type lists were given (`--from-types`, `--to-types`). Without them a new call of the \
                  client stays unseen (docs/tools/build-diff.md, step 2)."
                .to_owned(),
            details: Vec::new(),
        });
        return Ok(());
    };
    let read = |path: &PathBuf| ClientTypes::read(path).context("reading a type list");
    let (from, to) = (read(from)?, read(to)?);
    if from.program.is_some() && from.program == to.program && options.from != options.to {
        report.not_checked.push(NotChecked {
            what: format!("{what}, of the new client"),
            why: "Both type lists name the same program file, so both come from the same client."
                .to_owned(),
            details: Vec::new(),
        });
    }
    if to.errors > 0 {
        report.not_checked.push(NotChecked {
            what: format!("Parts of {}", what.to_lowercase()),
            why: format!(
                "The dumper counted {} while it read the new client; something may be missing.",
                count(usize::try_from(to.errors).unwrap_or(usize::MAX), "error")
            ),
            details: Vec::new(),
        });
    }
    let findings = client_types::findings(&from, &to);
    report
        .compared
        .push(format!("{what}: {}", count(findings.len(), "change")));
    report.findings.extend(findings);
    Ok(())
}
