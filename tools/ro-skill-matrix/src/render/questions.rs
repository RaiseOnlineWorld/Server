//! The open questions per kind of effect, sorted by who can answer them (K224: the client's code first,
//! then online research, then HDKO).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ro_game::audit::Support;

use crate::model::Matrix;
use crate::settings::{KindEntry, Settings};

use super::cell;

/// The most skills a question names.
const NAMED: usize = 8;

pub(super) fn page(matrix: &Matrix, settings: &Settings) -> String {
    let mut out = String::from(
        "# Open questions of the skill matrix\n\n\
         Per kind of effect of the [skill matrix](../skill-matrix.md): what has to be known before it can be built \
         or verified. The order of the sources (K224): the client's code, then online research, then HDKO, whose \
         values stay guessed. `riserehberi.com` is never fetched.\n\n",
    );
    let kinds = &settings.kinds;
    section(
        &mut out,
        matrix,
        settings,
        "For the RE session",
        &kinds.ask_re,
        |k| k.ask_re.as_deref(),
    );
    section(
        &mut out,
        matrix,
        settings,
        "For online research",
        &kinds.ask_online,
        |k| k.ask_online.as_deref(),
    );
    out
}

fn section(
    out: &mut String,
    matrix: &Matrix,
    settings: &Settings,
    title: &str,
    general: &[String],
    question: impl Fn(&KindEntry) -> Option<&str>,
) {
    let _ = writeln!(out, "## {title}\n");
    for question in general {
        let _ = writeln!(out, "- {question}");
    }
    let _ = writeln!(
        out,
        "\n| Kind | What | Question | Skills | Examples |\n| --- | --- | --- | --- | --- |"
    );
    for (kind, entry) in &settings.kinds.kinds {
        let Some(question) = question(entry) else {
            continue;
        };
        let mut names: BTreeSet<&str> = BTreeSet::new();
        let mut example = Vec::new();
        let mut count = 0_usize;
        for row in &matrix.rows {
            let Some(part) = row.audit.parts.iter().find(|p| p.kind.to_string() == *kind) else {
                continue;
            };
            count += 1;
            if names.insert(row.text.name.as_str()) && example.len() < NAMED {
                let open = if part.support == Support::Built {
                    ""
                } else {
                    ", open"
                };
                example.push(format!("{} {}{open}", row.id, row.text.name));
            }
        }
        let _ = writeln!(
            out,
            "| `{kind}` | {} | {} | {count} | {} |",
            cell(&entry.what),
            cell(question),
            cell(&example.join("; "))
        );
    }
    out.push('\n');
}
