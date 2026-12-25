//! The overview: the totals, the kinds of effects, the findings and the packages.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::model::{Group, Matrix, PACKAGES, Row, State};
use crate::settings::{Finding, KindEntry, Settings};

use super::{Copies, cell, copies, phases, refusal};

pub(super) fn page(matrix: &Matrix, settings: &Settings) -> String {
    let mut out = String::from(INTRO);
    totals(&mut out, matrix);
    checks(&mut out, matrix, settings);
    kinds(&mut out, matrix, settings);
    findings(&mut out, matrix, settings);
    packages(&mut out, matrix);
    out
}

const INTRO: &str = "# Skill matrix\n\n\
User decision K224: every skill has a row and is ticked off one by one. Generated from the imported build and \
from the engine itself (`ro_game::audit`); how to write it anew: [`docs/tools/skill-matrix.md`](../tools/skill-matrix.md). Do not edit.\n\n\
States, in this order:\n\n\
- `none`: the cast is refused, nobody ever casts the skill, or no code exists.\n\
- `stub`: it is accepted, but at least one part of it does nothing.\n\
- `implemented`: every part does what its row says.\n\
- `tested`: implemented, and a registered test covers every kind of part it has (marker `// covers-skill: <kind>`).\n\
- `verified`: tested, and somebody compared it with its text and the official source, with the evidence named. A \
skill whose text differs from the engine cannot be verified.\n\n\
`played` is a mark beside the state: the user saw it work in the game on that day.\n\n\
Every check and every `verified` names the client version it was made on (K254). With a new patch all of them count as \
`to check again` until a recording, the client's files or a test on the new version proves them.\n\n\
Other pages: [buffs and debuffs by type](skills/buff-types.md), [what the items of the web shop do](skills/shop-items.md), [open questions](skills/open-questions.md) for the \
RE session and for online research, and one page per package below.\n\n";

fn totals(out: &mut String, matrix: &Matrix) {
    out.push_str("## Totals\n\n");
    let head = |out: &mut String, first: &str| {
        let _ = writeln!(
            out,
            "| {first} | Skills | none | stub | implemented | tested | verified | text differs | played |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- |"
        );
    };
    let line = |out: &mut String, name: &str, rows: &[&Row]| {
        let _ = write!(out, "| {name} | {}", rows.len());
        for state in State::ALL {
            let _ = write!(
                out,
                " | {}",
                rows.iter().filter(|r| r.state == state).count()
            );
        }
        let _ = writeln!(
            out,
            " | {} | {} |",
            rows.iter().filter(|r| r.differs()).count(),
            rows.iter().filter(|r| r.played.is_some()).count()
        );
    };
    let select = |keep: &dyn Fn(&Row) -> bool| -> Vec<&Row> {
        matrix.rows.iter().filter(|r| keep(r)).collect()
    };
    head(out, "Who uses it");
    for group in Group::ALL {
        line(out, group.as_str(), &select(&|r| r.group == group));
    }
    line(out, "all", &select(&|_| true));
    out.push_str("\nWhat a player can get today (in the class tree, by a skill quest, or from an item with a source):\n\n");
    head(out, "Obtainable");
    for group in [Group::Class, Group::Item] {
        line(
            out,
            group.as_str(),
            &select(&|r| r.obtainable && r.group == group),
        );
    }
    out.push_str("\nBy class line and nation:\n\n");
    head(out, "Class line");
    for name in ["warrior", "rogue", "mage", "priest"] {
        for (nation, hundreds) in [("Lunaskar", 1), ("Protean", 2)] {
            line(
                out,
                &format!("{name}, {nation}"),
                &select(&|r| r.line() == Some(name) && r.class / 100 == hundreds),
            );
        }
    }
    out.push('\n');
}

/// What the checks of Task 38b found, by who uses the skill.
fn checks(out: &mut String, matrix: &Matrix, settings: &Settings) {
    let _ = writeln!(
        out,
        "## What the checks found\n\n\
         Each skill was compared by hand with its text, its rows and the code; the page of its package holds the \
         finding. The states above come from the engine alone and know nothing of this: **engine: whole** counts \
         the skills it carries out part by part although a person found something wrong or missing. The client that \
         counts today: **{}**.\n",
        settings.kinds.client
    );
    out.push_str("| Who uses it |");
    for finding in Finding::ALL {
        let _ = write!(out, " {} |", finding.as_str());
    }
    out.push_str(" fixed since | not checked | engine: whole | to check again |\n| --- |");
    out.push_str(&" --- |".repeat(Finding::ALL.len() + 4));
    out.push('\n');
    let mut line = |name: &str, rows: &[&Row]| {
        let count = |keep: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| keep(r)).count();
        let _ = write!(out, "| {name} |");
        for finding in Finding::ALL {
            let found = count(&|r| {
                r.check
                    .as_ref()
                    .is_some_and(|c| c.finding == finding && c.fixed.is_none())
            });
            let _ = write!(out, " {found} |");
        }
        let _ = writeln!(
            out,
            " {} | {} | {} | {} |",
            count(&|r| r.check.as_ref().is_some_and(|c| c.fixed.is_some())),
            count(&|r| r.check.is_none()),
            count(&|r| r.state >= State::Implemented && r.open_finding().is_some()),
            count(&Row::is_to_check_again)
        );
    };
    for group in Group::ALL {
        let rows: Vec<&Row> = matrix.rows.iter().filter(|r| r.group == group).collect();
        line(group.as_str(), &rows);
    }
    let rows: Vec<&Row> = matrix.rows.iter().collect();
    line("all", &rows);
    out.push('\n');
}

fn kinds(out: &mut String, matrix: &Matrix, settings: &Settings) {
    out.push_str(
        "## Kinds of effects\n\n\
         Every part of a skill has a kind. **Source** is where its rule comes from: RE (the client's code), \
         capture (the official server), online, HDKO or guessed; HDKO's values stay guessed (K138).\n\n\
         | Kind | What | Skills | built | inert | not done | Source | Tests | Phase |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for (kind, tests) in &matrix.tests {
        let Some(entry) = settings.kinds.kinds.get(kind) else {
            continue;
        };
        let mut counts = [0_usize; 3];
        for part in matrix.rows.iter().flat_map(|r| &r.audit.parts) {
            if part.kind.to_string() == *kind
                && let Some(count) = counts.get_mut(part.support as usize)
            {
                *count += 1;
            }
        }
        let [built, inert, refused] = counts;
        let tests = if tests.is_empty() {
            "none".to_owned()
        } else {
            tests.join(", ")
        };
        let what = match &entry.played {
            Some(date) => format!("{} (played {date})", entry.what),
            None => entry.what.clone(),
        };
        let _ = writeln!(
            out,
            "| `{kind}` | {} | {} | {built} | {inert} | {refused} | {} | {tests} | {} |",
            cell(&what),
            built + inert + refused,
            entry.source.as_str(),
            entry.phase
        );
    }
    out.push('\n');
}

/// The entry of a line of the open kinds: a kind in backticks, or a refusal.
fn entry_of<'a>(settings: &'a Settings, line: &str) -> Option<&'a KindEntry> {
    match line.strip_prefix("never cast: ") {
        Some(why) => settings.kinds.refusals.get(&why.replace(' ', "_")),
        None => settings.kinds.kinds.get(line.trim_matches('`')),
    }
}

/// Whether a row belongs to the findings.
fn is_finding(row: &Row) -> bool {
    row.state <= State::Stub || row.differs() || row.open_finding().is_some()
}

fn findings(out: &mut String, matrix: &Matrix, settings: &Settings) {
    out.push_str(
        "## Findings\n\n\
         Every skill that is missing, inert, whose text differs from the engine or in which a check found something \
         wrong or missing. The proposal per kind \
         comes from `data/skill-matrix/kinds.toml`. \"Build now\" means Phase 4.\n\n\
         ### What to build, by kind\n\n\
         Sorted by the number of skills a player can get, then by the skills of monsters.\n\n\
         | Open kind | What | Obtainable skills | Monster skills | Phase | Proposal |\n\
         | --- | --- | --- | --- | --- | --- |\n",
    );
    let mut open: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for row in &matrix.rows {
        let refused = refusal(row, settings).and(row.audit.refusal);
        let reasons = row.open_kinds().into_iter().map(|k| format!("`{k}`"));
        let refused = refused.map(|why| format!("never cast: {}", why.replace('_', " ")));
        for kind in reasons.chain(refused) {
            let counts = open.entry(kind).or_default();
            if row.obtainable {
                counts.0 += 1;
            }
            if row.group == Group::Monster {
                counts.1 += 1;
            }
        }
    }
    let mut open: Vec<(String, (usize, usize))> = open.into_iter().collect();
    open.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (kind, (players, monsters)) in open {
        let Some(KindEntry {
            what,
            phase,
            proposal,
            ..
        }) = entry_of(settings, &kind)
        else {
            continue;
        };
        let _ = writeln!(
            out,
            "| {kind} | {} | {players} | {monsters} | {phase} | {} |",
            cell(what),
            cell(proposal.as_deref().unwrap_or("–"))
        );
    }
    section(
        out,
        "Class skills a player can get",
        "Sorted by the level that opens them: a low level touches every player of the class.",
        matrix,
        settings,
        |r| r.group == Group::Class && r.obtainable,
        |r| (r.level, r.text.name.clone()),
    );
    section(
        out,
        "Item skills a player can get",
        "What the web shop sells comes first, then what the NPC shops sell, then the rest.",
        matrix,
        settings,
        |r| r.group == Group::Item && r.obtainable,
        |r| (item_rank(r), r.text.name.clone()),
    );
    section(
        out,
        "Monster skills",
        "The open zones first, in the order Lunaskar, Protean, Death Valley, Dorion.",
        matrix,
        settings,
        |r| r.group == Group::Monster,
        |r| {
            let rank = r.open_zone.and_then(|z| i32::try_from(z).ok());
            (rank.unwrap_or(i32::MAX), r.text.name.clone())
        },
    );
    section(
        out,
        "Skills without a way to get them",
        "Class skills in no tree and no quest, and items without a source. They wait until a source turns up.",
        matrix,
        settings,
        |r| !r.obtainable && matches!(r.group, Group::Class | Group::Item),
        |r| (r.level, r.text.name.clone()),
    );
    out.push_str(
        "\n### No user found\n\nNo item, monster, set or event of the data names these skills: \
         [skills/without-user.md](skills/without-user.md).\n\n",
    );
}

/// The web shop first, then the NPC shops, then the rest.
fn item_rank(row: &Row) -> i32 {
    let has = |word: &str| row.users.iter().any(|u| u.contains(word));
    if has("web shop") {
        0
    } else if has("NPC shop") {
        1
    } else {
        2
    }
}

fn section(
    out: &mut String,
    title: &str,
    order: &str,
    matrix: &Matrix,
    settings: &Settings,
    keep: impl Fn(&Row) -> bool,
    rank: impl Fn(&Row) -> (i32, String),
) {
    let rows: Vec<&Row> = matrix
        .rows
        .iter()
        .filter(|r| keep(r) && is_finding(r))
        .collect();
    let mut groups: Vec<Copies<'_>> = copies(rows.iter().copied());
    groups.sort_by_key(|g| g.first().map(&rank));
    let _ = writeln!(
        out,
        "\n### {title}\n\n{order} {} skills in {} different ones.\n\n\
         | Skill | Numbers | Who | State | Open parts | Check | Phase | Page |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- |",
        rows.len(),
        groups.len()
    );
    for group in &groups {
        let Some(row) = group.first() else { continue };
        let who = if row.group == Group::Class {
            format!("class {}, level {}", group.classes(), row.level)
        } else {
            group.users()
        };
        let open: Vec<String> = row.open_kinds().iter().map(|k| format!("`{k}`")).collect();
        let found = row.check.as_ref().map_or("not checked", |c| {
            if c.fixed.is_some() {
                "fixed"
            } else {
                c.finding.as_str()
            }
        });
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | [{}](skills/{}.md) |",
            cell(&row.text.name),
            group.ids(),
            cell(&who),
            row.state.as_str(),
            open.join(", "),
            found,
            phases(row, settings),
            row.package,
            row.package
        );
    }
}

fn packages(out: &mut String, matrix: &Matrix) {
    out.push_str(
        "## Packages for the check of every skill (Task 38b)\n\n\
         Each package has its own page and its own review file `data/skill-matrix/reviews/<package>.toml`, so \
         several people can work at the same time.\n\n\
         | Package | What | Skills | Different ones | Text differs |\n| --- | --- | --- | --- | --- |\n",
    );
    for (package, title) in PACKAGES {
        let rows: Vec<&Row> = matrix
            .rows
            .iter()
            .filter(|r| r.package == package)
            .collect();
        let groups = copies(rows.iter().copied());
        let _ = writeln!(
            out,
            "| [{package}](skills/{package}.md) | {} | {} | {} | {} |",
            cell(title),
            rows.len(),
            groups.len(),
            groups
                .iter()
                .filter(|g| g.first().is_some_and(Row::differs))
                .count()
        );
    }
}
