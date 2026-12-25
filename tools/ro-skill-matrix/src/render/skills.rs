//! The page of one package: every skill of it, identical copies in one line, every number visible.

use std::fmt::Write as _;

use crate::model::{Group, Matrix, Row, State};
use crate::settings::Settings;

use super::{cell, check, claims, copies, phases, server};

pub(super) fn page(matrix: &Matrix, settings: &Settings, package: &str, title: &str) -> String {
    let rows: Vec<&Row> = matrix
        .rows
        .iter()
        .filter(|r| r.package == package)
        .collect();
    let groups = copies(rows.iter().copied());
    let mut out = format!("# Skills: {title}\n\n");
    let _ = writeln!(
        out,
        "Package `{package}` of the [skill matrix](../skill-matrix.md): {} skills in {} different ones. \
         Who checks it writes to `data/skill-matrix/reviews/{package}.toml` and to nothing else.\n",
        rows.len(),
        groups.len()
    );
    out.push_str(
        "**Server** names each part as the engine carries it out: built, **inert** (accepted, changes \
         nothing) or **not done**. **Check** is what a person found and on which client; a check on an older client \
         is to be done again (K254). **Text against server** is the automatic comparison: a difference is a \
         question, not a proof. **Phase** owns what is open.\n\n\
         | Skill | Numbers | Who | Text | Server | State | Check | Text against server | Phase |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for group in &groups {
        let Some(row) = group.first() else { continue };
        let mut who = String::new();
        if row.group == Group::Class {
            let _ = write!(who, "class {}, level {}", group.classes(), row.level);
            if row.points > 0 {
                let _ = write!(who, ", {} points", row.points);
            }
            who.push_str("; ");
        }
        who.push_str(&group.users());
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            cell(&row.text.name),
            group.ids(),
            cell(&who),
            cell(&row.text.description),
            server(row),
            state(row),
            check(row),
            claims(row),
            phases(row, settings)
        );
    }
    out
}

fn state(row: &Row) -> String {
    let mut out = row.state.as_str().to_owned();
    if row.state == State::Implemented && !row.untested.is_empty() {
        let _ = write!(out, "<br>no test for {}", row.untested.join(", "));
    }
    if let Some(date) = &row.played {
        let _ = write!(out, "<br>played {date}");
    }
    out
}
