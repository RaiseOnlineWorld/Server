//! The `ro-build-diff` command line.
//!
//! Exit codes: 0 nothing changed, 1 something changed, 2 error (also: nothing could be compared).
#![allow(clippy::print_stdout, reason = "stdout is the interface of this tool")]

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context as _;
use clap::Parser;
use ro_build_diff::{Options, run};
use ro_util::ClientBuild;

const EXIT_CHANGED: u8 = 1;
const EXIT_ERROR: u8 = 2;

/// Says in plain words what a new version of the official client changes for our server, the most
/// dangerous first. Reads two client builds and this repository; writes only the report file.
#[derive(Parser)]
struct Cli {
    /// The client build the server runs now, for example 2026-12-04.
    #[arg(long, value_parser = ClientBuild::new)]
    from: ClientBuild,
    /// The new client build.
    #[arg(long, value_parser = ClientBuild::new)]
    to: ClientBuild,
    /// The type list UE5CEDumper wrote of the old client (`*-Ingame.jsonl`).
    #[arg(long, requires = "to_types")]
    from_types: Option<PathBuf>,
    /// The type list of the new client.
    #[arg(long, requires = "from_types")]
    to_types: Option<PathBuf>,
    /// The repository.
    #[arg(long, default_value = ".")]
    root: PathBuf,
    /// The directory of all snapshots. Default: `data/builds` of the repository.
    #[arg(long)]
    builds_dir: Option<PathBuf>,
    /// The catalog with the layer of the old build. Default: `catalog` of the repository.
    #[arg(long)]
    from_catalog: Option<PathBuf>,
    /// The catalog with the layer of the new build. Default: `catalog` of the repository.
    #[arg(long)]
    to_catalog: Option<PathBuf>,
    /// The report file with every line. Default: `tmp/build-diff/<from>_<to>.md` of the repository.
    #[arg(long)]
    out: Option<PathBuf>,
    /// How many lines of every list are printed; the report file has all.
    #[arg(long, default_value_t = 10)]
    show: usize,
}

fn main() -> ExitCode {
    match compare(Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn compare(cli: Cli) -> anyhow::Result<ExitCode> {
    let catalog = cli.root.join("catalog");
    let out = cli.out.unwrap_or_else(|| {
        cli.root
            .join("tmp/build-diff")
            .join(format!("{}_{}.md", cli.from, cli.to))
    });
    let report = run(&Options {
        from: cli.from,
        to: cli.to,
        from_catalog: cli.from_catalog.unwrap_or_else(|| catalog.clone()),
        to_catalog: cli.to_catalog.unwrap_or(catalog),
        builds_dir: cli
            .builds_dir
            .unwrap_or_else(|| cli.root.join("data/builds")),
        types: cli.from_types.zip(cli.to_types),
        root: cli.root,
    })?;
    if let Some(directory) = out.parent() {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("creating {}", directory.display()))?;
    }
    std::fs::write(&out, report.render(None))
        .with_context(|| format!("writing {}", out.display()))?;
    print!("{}", report.render(Some(cli.show)));
    println!("\nThe full report: {}", out.display());
    Ok(if report.findings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_CHANGED)
    })
}
