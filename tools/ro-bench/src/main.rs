//! `ro-bench`: load inside the process and the tick profile (`docs/tools/ro-bench.md`).

#![allow(clippy::print_stdout, reason = "a command line program")]

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use ro_bench::compare::{compare, growth};
use ro_bench::report::{Parameters, Report, SCHEMA};
use ro_bench::run::machine;
use ro_bench::save_storm::save_storm;
use ro_bench::scenario::{NAMES, Rates, Scenario};
use ro_bench::{Options, run};
use std::path::PathBuf;
use std::time::Duration;

#[cfg(feature = "heap")]
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// The scenario that has no simulated players.
const SAVE_STORM: &str = "save_storm";

#[derive(Parser)]
#[command(
    name = "ro-bench",
    about = "Load inside the process and the tick profile"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Runs one scenario and reports it.
    Run(RunArgs),
    /// Runs one scenario with several numbers of players and tells how each part of the tick grows.
    Growth(GrowthArgs),
    /// Shows two reports of the same scenario side by side.
    Compare {
        /// The earlier report.
        base: PathBuf,
        /// The later report.
        new: PathBuf,
    },
}

#[derive(Args)]
struct Common {
    /// Ticks to measure; 30 are one second of game time.
    #[arg(long, default_value_t = 900)]
    ticks: u64,
    /// The seed: equal seeds give equal runs.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Movement states a walking player sends per second.
    #[arg(long, default_value_t = Rates::DEFAULT.moves_per_s)]
    moves_per_s: u32,
    /// The measurement of one run stops after this many seconds.
    #[arg(long, default_value_t = 300)]
    time_limit_s: u64,
    /// What the report is called, for example the commit.
    #[arg(long, default_value = "")]
    label: String,
}

#[derive(Args)]
struct RunArgs {
    /// idle, spread, crowd, combat, join_storm, mixed or save_storm.
    #[arg(long)]
    scenario: String,
    /// Players per zone; the number of characters for save_storm.
    #[arg(long, default_value_t = 500)]
    players: usize,
    /// Copies of the scenario's zones in this process.
    #[arg(long, default_value_t = 1)]
    instances: usize,
    #[command(flatten)]
    common: Common,
    /// Prints the report as JSON.
    #[arg(long)]
    json: bool,
    /// Writes the report as JSON into this file.
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Args)]
struct GrowthArgs {
    /// idle, spread, crowd, combat or mixed.
    #[arg(long)]
    scenario: String,
    /// The numbers of players per zone, rising.
    #[arg(long, value_delimiter = ',', default_values_t = [125_usize, 250, 500])]
    players: Vec<usize>,
    #[command(flatten)]
    common: Common,
    /// Writes each report into this directory as `<scenario>-<players>.json`.
    #[arg(long)]
    out_dir: Option<PathBuf>,
}

fn main() -> Result<()> {
    // Counts blocks until the program ends, then writes `dhat-heap.json`.
    #[cfg(feature = "heap")]
    let _profiler = dhat::Profiler::new_heap();
    // Sends the spans of the tick's phases to a running Tracy (`--features tracy`, spec §16).
    #[cfg(feature = "tracy")]
    {
        use tracing_subscriber::layer::SubscriberExt;
        use tracing_subscriber::util::SubscriberInitExt;
        tracing_subscriber::registry()
            .with(tracing_tracy::TracyLayer::default())
            .try_init()
            .context("the Tracy subscriber")?;
    }
    match Cli::parse().command {
        Command::Run(args) => run_one(&args),
        Command::Growth(args) => run_growth(&args),
        Command::Compare { base, new } => {
            print!("{}", compare(&Report::read(&base)?, &Report::read(&new)?)?);
            Ok(())
        }
    }
}

fn options(name: &str, players: usize, instances: usize, common: &Common) -> Result<Options> {
    let Some(scenario) = Scenario::named(name) else {
        bail!(
            "unknown scenario {name}: {}, {SAVE_STORM}",
            NAMES.join(", ")
        );
    };
    Ok(Options {
        scenario,
        players,
        instances,
        ticks: common.ticks,
        seed: common.seed,
        rates: Rates {
            moves_per_s: common.moves_per_s,
        },
        label: common.label.clone(),
        time_limit: Duration::from_secs(common.time_limit_s),
    })
}

/// A run of simulated players on one thread: nothing else runs while a tick is timed.
fn simulate(options: &Options) -> Result<Report> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?
        .block_on(run(options))
}

fn run_one(args: &RunArgs) -> Result<()> {
    let report = if args.scenario == SAVE_STORM {
        let saves = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?
            .block_on(save_storm(args.players))?;
        Report {
            schema: SCHEMA,
            label: args.common.label.clone(),
            machine: machine(),
            parameters: Parameters {
                scenario: SAVE_STORM.to_owned(),
                players: args.players,
                ..Parameters::default()
            },
            saves: Some(saves),
            ..Report::default()
        }
    } else {
        simulate(&options(
            &args.scenario,
            args.players,
            args.instances,
            &args.common,
        )?)?
    };
    if let Some(path) = &args.out {
        report.write(path)?;
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", report.text());
    }
    Ok(())
}

fn run_growth(args: &GrowthArgs) -> Result<()> {
    if let Some(dir) = &args.out_dir {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let mut reports = Vec::new();
    for &players in &args.players {
        let report = simulate(&options(&args.scenario, players, 1, &args.common)?)?;
        if let Some(dir) = &args.out_dir {
            report.write(&dir.join(format!("{}-{players}.json", args.scenario)))?;
        }
        print!("{}", report.text());
        reports.push(report);
    }
    print!("{}", growth(&reports)?);
    Ok(())
}
