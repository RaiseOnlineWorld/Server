//! The report a person reads.

use std::fmt::Write as _;

use ro_util::ClientBuild;

use crate::finding::{Area, Danger, Finding, count};

/// Something the tool could not compare. It stands in front of the findings: a short list of findings
/// means nothing while half of the client was not looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotChecked {
    /// What was not compared.
    pub what: String,
    /// Why, and what to do about it.
    pub why: String,
    /// The single things, if they can be named.
    pub details: Vec<String>,
}

/// What a new client build changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The older build.
    pub from: ClientBuild,
    /// The newer build.
    pub to: ClientBuild,
    /// What was compared, with counts.
    pub compared: Vec<String>,
    /// What was not.
    pub not_checked: Vec<NotChecked>,
    /// The findings, sorted by danger, area and title.
    pub findings: Vec<Finding>,
}

impl Report {
    /// Sorts the findings and puts the enums nothing of ours names into one.
    pub(crate) fn settle(&mut self) {
        let (unused, mut kept): (Vec<Finding>, Vec<Finding>) = std::mem::take(&mut self.findings)
            .into_iter()
            .partition(|f| {
                f.area == Area::Enums && f.danger == Danger::Harmless && f.touches.code.is_empty()
            });
        if !unused.is_empty() {
            let mut one = Finding::new(
                Danger::Harmless,
                Area::Enums,
                format!(
                    "{} that no message, mapping or code of ours names",
                    count(unused.len(), "changed enum")
                ),
                "Nothing to do.",
            );
            for finding in unused {
                one.details
                    .push(format!("{}: {}", finding.title, finding.details.join("; ")));
            }
            kept.push(one);
        }
        kept.sort_by(|a, b| (a.danger, a.area, &a.title).cmp(&(b.danger, b.area, &b.title)));
        self.findings = kept;
    }

    /// The report as Markdown. With `limit`, a list shows only so many lines and says how many follow.
    pub fn render(&self, limit: Option<usize>) -> String {
        let mut out = String::new();
        // Writing to a String never fails.
        let _ = self.write(&mut out, limit);
        out
    }

    fn write(&self, out: &mut String, limit: Option<usize>) -> std::fmt::Result {
        writeln!(out, "# Client {} -> {}: what changed\n", self.from, self.to)?;
        for danger in Danger::ALL {
            let n = self.of(danger).count();
            writeln!(out, "- {}: {n}", danger.title())?;
        }
        writeln!(out, "- Not checked: {}\n", self.not_checked.len())?;
        writeln!(out, "Compared:\n")?;
        for line in &self.compared {
            writeln!(out, "- {line}")?;
        }
        if !self.not_checked.is_empty() {
            writeln!(out, "\n## NOT CHECKED: this report says nothing about\n")?;
            for item in &self.not_checked {
                writeln!(out, "### {}\n\n{}\n", item.what, item.why)?;
                details(out, &item.details, limit)?;
            }
        }
        for danger in Danger::ALL {
            let findings: Vec<&Finding> = self.of(danger).collect();
            if findings.is_empty() {
                continue;
            }
            writeln!(out, "\n## {} ({})\n", danger.title(), findings.len())?;
            for finding in findings {
                writeln!(out, "### {}: {}\n", finding.area.title(), finding.title)?;
                writeln!(out, "{}\n", finding.advice)?;
                touches(out, finding, limit)?;
                details(out, &finding.details, limit)?;
            }
        }
        Ok(())
    }

    fn of(&self, danger: Danger) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(move |f| f.danger == danger)
    }
}

fn touches(out: &mut String, finding: &Finding, limit: Option<usize>) -> std::fmt::Result {
    let touches = &finding.touches;
    if touches.is_empty() {
        return writeln!(out, "In our server: nothing names it.\n");
    }
    writeln!(out, "In our server:\n")?;
    let lists = [
        ("catalog", &touches.catalog),
        ("mapping", &touches.mappings),
        ("migration", &touches.migrations),
        ("code", &touches.code),
    ];
    for (name, places) in lists {
        let shown = limit.unwrap_or(places.len());
        for place in places.iter().take(shown) {
            writeln!(out, "- {name}: {place}")?;
        }
        rest(out, places.len(), shown)?;
    }
    writeln!(out)
}

fn details(out: &mut String, lines: &[String], limit: Option<usize>) -> std::fmt::Result {
    if lines.is_empty() {
        return Ok(());
    }
    let shown = limit.unwrap_or(lines.len());
    for line in lines.iter().take(shown) {
        // A client text may hold line breaks; one detail is one line.
        writeln!(out, "- {}", line.replace(['\r', '\n'], " "))?;
    }
    rest(out, lines.len(), shown)?;
    writeln!(out)
}

fn rest(out: &mut String, all: usize, shown: usize) -> std::fmt::Result {
    match all.checked_sub(shown) {
        None | Some(0) => Ok(()),
        Some(more) => writeln!(out, "- … and {more} more, in the report file"),
    }
}
