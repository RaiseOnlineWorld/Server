//! The `ro-ramtables` command line.
//!
//! Exit codes: 0 success, 1 a table failed or differs, 2 wrong arguments (clap).
#![allow(clippy::print_stdout, reason = "stdout is the interface of this tool")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};
use ro_ramtables::build::BuildSpec;
use ro_ramtables::compare::{TableDiff, compare_files};
use ro_ramtables::extract::extract_all;
use ro_ramtables::inventory::{Inventory, Status};
use ro_ramtables::minidump::Minidump;
use ro_ramtables::schema::Schema;
use ro_ramtables::schema_pages::{Origin, read_schema};

/// Extracts the client's game database tables from a minidump.
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Args)]
struct Source {
    /// The minidump to read (read-only, never loaded whole).
    #[arg(long)]
    dump: PathBuf,
    /// The build data file (`tools/ro-ramtables/builds/<build>.toml`).
    #[arg(long)]
    build: PathBuf,
    /// The client game DB schema (`sqlite_master_game_db.sql`).
    #[arg(long)]
    schema: PathBuf,
}

#[derive(Subcommand)]
enum Command {
    /// Reads every table and prints the inventory (counts, addresses, structs, status, checks).
    Inventory {
        #[command(flatten)]
        source: Source,
    },
    /// Writes one JSONL file per table and `inventory.json` into `--out`.
    Extract {
        #[command(flatten)]
        source: Source,
        /// Output directory.
        #[arg(long)]
        out: PathBuf,
    },
    /// Recovers rows of game tables from cached SQLite pages into `--out` (part 4).
    Pages {
        #[command(flatten)]
        source: Source,
        /// The RAM extraction of the same dump (for assigning ambiguous pages and comparing rows).
        #[arg(long)]
        ram: PathBuf,
        /// Output directory.
        #[arg(long)]
        out: PathBuf,
    },
    /// Reads the client's own database schema from the page cache of a dump and writes it to `--out`,
    /// which is `client_schema.sql` in the extraction directory of the dump. Exit code 1, and nothing
    /// written, when a table changed and its text is not in the dump.
    Schema {
        /// The minidump.
        #[arg(long)]
        dump: PathBuf,
        /// The build data file.
        #[arg(long)]
        build: PathBuf,
        /// The schema of the older client: a text of which the dump holds only the beginning is taken
        /// from it when root page, length and beginning are the same.
        #[arg(long)]
        known: PathBuf,
        /// The file to write.
        #[arg(long)]
        out: PathBuf,
    },
    /// For a new client build: lists the data addresses each anchored table's loader references.
    Locate {
        /// The minidump.
        #[arg(long)]
        dump: PathBuf,
        /// The build data file (its anchors are used; addresses may still be those of the old build).
        #[arg(long)]
        build: PathBuf,
    },
    /// Compares two extraction directories, or two JSONL files.
    Compare {
        /// First directory or file.
        a: PathBuf,
        /// Second directory or file.
        b: PathBuf,
        /// Key columns (default: the key from A's inventory.json, else the whole row).
        #[arg(long)]
        key: Vec<String>,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            println!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn load(source: &Source) -> anyhow::Result<(Minidump, BuildSpec, Schema, String)> {
    let spec = BuildSpec::load(&source.build)?;
    let text = std::fs::read_to_string(&source.schema)
        .with_context(|| source.schema.display().to_string())?;
    let schema = Schema::parse(&text)?;
    let dump = Minidump::open(&source.dump)?;
    let name = source
        .dump
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok((dump, spec, schema, name))
}

fn all_ok(inv: &Inventory) -> bool {
    inv.tables.iter().all(|t| {
        matches!(
            t.status,
            Status::Extracted | Status::Empty | Status::NotLoaded
        )
    })
}

fn summary(inv: &Inventory) {
    for t in &inv.tables {
        let containers: u64 = t.containers.iter().map(|c| c.declared).sum();
        println!(
            "{:<28} {:<12} rows {:>6}  declared {:>6}  {}",
            t.name,
            format!("{:?}", t.status),
            t.rows,
            containers,
            t.error.as_deref().unwrap_or("")
        );
    }
}

fn run(cli: Cli) -> anyhow::Result<bool> {
    match cli.command {
        Command::Inventory { source } => {
            let (dump, spec, schema, name) = load(&source)?;
            let (inv, _) = extract_all(&dump, &name, &spec, &schema)?;
            println!("{}", serde_json::to_string_pretty(&inv)?);
            Ok(all_ok(&inv))
        }
        Command::Extract { source, out } => {
            let (dump, spec, schema, name) = load(&source)?;
            let (inv, tables) = extract_all(&dump, &name, &spec, &schema)?;
            ro_ramtables::output::write(&out, &inv, &tables)?;
            summary(&inv);
            Ok(all_ok(&inv))
        }
        Command::Compare { a, b, key } => compare(&a, &b, &key),
        Command::Pages { source, ram, out } => {
            let (dump, spec, schema, name) = load(&source)?;
            let rec = ro_ramtables::pages::recover(&dump, &spec, &schema, Some(&ram))?;
            ro_ramtables::output::write_pages(&out, &name, &rec)?;
            println!(
                "slots {} distinct pages {} unparsed {} schema {} unassigned {}",
                rec.slots,
                rec.distinct_pages,
                rec.unparsed_pages,
                rec.schema_pages,
                rec.unassigned_pages
            );
            for e in &rec.entries {
                println!(
                    "{:<26} rows {:>5} pages {:>3} by {:<18} equal_to_ram {:>5} not_in_ram {:>4} new_columns {:?}",
                    e.name,
                    e.rows,
                    e.pages.len(),
                    e.assigned_by.join(","),
                    e.rows_equal_to_ram,
                    e.rows_not_in_ram,
                    e.columns_not_in_ram
                );
            }
            Ok(true)
        }
        Command::Schema {
            dump,
            build,
            known,
            out,
        } => schema(&dump, &build, &known, &out),
        Command::Locate { dump, build } => {
            let spec = BuildSpec::load(&build)?;
            let dump = Minidump::open(&dump)?;
            let mut ok = true;
            for (table, r) in ro_ramtables::locate::locate(&dump, &spec)? {
                match r {
                    Ok(list) => {
                        let configured: Vec<u64> = spec
                            .tables
                            .iter()
                            .filter(|t| t.name == table)
                            .flat_map(|t| t.addresses.iter().chain(&t.arrays).copied())
                            .collect();
                        println!("{table}");
                        for c in list {
                            let mark = if configured.contains(&c.address) {
                                "  <= configured"
                            } else {
                                ""
                            };
                            println!(
                                "    {:#X}  {:<5} from {:#X}{mark}",
                                c.address, c.shape, c.function
                            );
                        }
                    }
                    Err(e) => {
                        ok = false;
                        println!("{table}: {e}");
                    }
                }
            }
            Ok(ok)
        }
    }
}

fn schema(dump: &Path, build: &Path, known: &Path, out: &Path) -> anyhow::Result<bool> {
    let spec = BuildSpec::load(build)?;
    let known = std::fs::read_to_string(known).with_context(|| known.display().to_string())?;
    let found = read_schema(&Minidump::open(dump)?, &spec, &known)?;
    let count = |origin| found.entries.iter().filter(|e| e.origin == origin).count();
    println!(
        "{} read whole, {} equal to the known schema (root page, length, beginning), {} not readable",
        count(Origin::Read),
        count(Origin::Known),
        found.unread.len()
    );
    for u in &found.unread {
        println!(
            "NOT READABLE {}: {} bytes, {}; begins with: {}",
            u.name, u.length, u.why, u.beginning
        );
    }
    if !found.missing_pages.is_empty() {
        println!(
            "NOT CACHED: schema pages {:?}, their tables are unknown",
            found.missing_pages
        );
    }
    if !found.is_complete() {
        println!("nothing written; take another dump, right after the client's start");
        return Ok(false);
    }
    std::fs::write(out, found.text()).with_context(|| out.display().to_string())?;
    println!("wrote {}", out.display());
    Ok(true)
}

fn inventory_key(dir: &Path, table: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dir.join("inventory.json")) else {
        return Vec::new();
    };
    let Ok(inv) = serde_json::from_str::<Inventory>(&text) else {
        return Vec::new();
    };
    inv.tables
        .into_iter()
        .find(|t| t.name == table)
        .map(|t| t.key)
        .unwrap_or_default()
}

fn report(d: &TableDiff) {
    if d.same() {
        println!(
            "{:<28} same ({} rows{})",
            d.name,
            d.rows_a,
            if d.identical_bytes {
                ", identical bytes"
            } else {
                ""
            }
        );
    } else {
        println!(
            "{:<28} DIFFERENT {}",
            d.name,
            serde_json::to_string(d).unwrap_or_default()
        );
    }
}

fn compare(a: &Path, b: &Path, key: &[String]) -> anyhow::Result<bool> {
    if a.is_file() && b.is_file() {
        let name = a
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let key = if key.is_empty() {
            a.parent()
                .map(|p| inventory_key(p, &name))
                .unwrap_or_default()
        } else {
            key.to_vec()
        };
        let d = compare_files(&name, a, b, &key)?;
        report(&d);
        return Ok(d.same());
    }
    let list = |dir: &Path| -> anyhow::Result<std::collections::BTreeSet<String>> {
        let mut s = std::collections::BTreeSet::new();
        for e in std::fs::read_dir(dir).with_context(|| dir.display().to_string())? {
            let p = e?.path();
            if p.extension().is_some_and(|x| x == "jsonl") {
                s.insert(
                    p.file_stem()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                );
            }
        }
        Ok(s)
    };
    let (la, lb) = (list(a)?, list(b)?);
    let mut same = true;
    for name in la.union(&lb) {
        if !la.contains(name) || !lb.contains(name) {
            println!(
                "{name:<28} only in {}",
                if la.contains(name) { "A" } else { "B" }
            );
            same = false;
            continue;
        }
        let k = if key.is_empty() {
            inventory_key(a, name)
        } else {
            key.to_vec()
        };
        let d = compare_files(
            name,
            &a.join(format!("{name}.jsonl")),
            &b.join(format!("{name}.jsonl")),
            &k,
        )?;
        report(&d);
        same &= d.same();
    }
    Ok(same)
}
