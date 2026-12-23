//! The `ro-gamedb` command line (docs/tools/ro-gamedb.md).
//!
//! `ro-gamedb export --build <build> --out <dir> [--pak <file> | --plain <file>]`. The key is `RO_GAMEDB_KEY` (32 hex digits)
//! from the environment, else from the first `.env` upwards; it is never printed. Without `--pak` the file is
//! `$RO_CLIENT_PAKS_DIR/../Database/pakchunk0-game.pak`.
//!
//! Exit codes: 0 success, 1 failure, 2 wrong arguments (clap).
#![allow(clippy::print_stdout, reason = "stdout is the interface of this tool")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Parser, Subcommand};
use ro_gamedb::cipher::Key;
use ro_gamedb::export::{Inventory, export, export_plain};
use ro_util::ClientBuild;
use zeroize::Zeroizing;

const KEY_VARIABLE: &str = "RO_GAMEDB_KEY";
const PAKS_VARIABLE: &str = "RO_CLIENT_PAKS_DIR";
/// The game database below the client's `Content` directory, seen from the pak directory.
const DEFAULT_PAK: &[&str] = &["..", "Database", "pakchunk0-game.pak"];

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Writes every table of the game database as JSONL with an inventory.json.
    Export {
        /// Client build of the file (e.g. 2026-12-17).
        #[arg(long)]
        build: String,
        /// Output directory, new or empty.
        #[arg(long)]
        out: PathBuf,
        /// The enciphered database; default from RO_CLIENT_PAKS_DIR.
        #[arg(long, conflicts_with = "plain")]
        pak: Option<PathBuf>,
        /// A database that is deciphered already (no key needed); the inventory then names no pak.
        #[arg(long)]
        plain: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ro-gamedb: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Export {
            build,
            out,
            pak,
            plain,
        } => {
            let build = ClientBuild::new(&build).map_err(|e| anyhow!("--build: {e}"))?;
            if let Some(plain) = plain {
                let bytes = std::fs::read(&plain)
                    .with_context(|| format!("reading {}", plain.display()))?;
                let inventory = export_plain(&bytes, &build, &out)?;
                print_summary(&inventory, &out);
                return Ok(());
            }
            load_env_file()?;
            let pak = match pak {
                Some(path) => path,
                None => default_pak()?,
            };
            let key = key_from_environment()?;
            let bytes =
                std::fs::read(&pak).with_context(|| format!("reading {}", pak.display()))?;
            let name = pak
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let inventory = export(&bytes, &name, &key, &build, &out)?;
            print_summary(&inventory, &out);
            Ok(())
        }
    }
}

fn print_summary(inventory: &Inventory, out: &Path) {
    let rows: u64 = inventory.tables.iter().map(|t| t.rows).sum();
    println!(
        "ro-gamedb: {} tables, {rows} rows, database sha256 {} -> {}",
        inventory.tables.len(),
        inventory.database.sha256,
        out.display()
    );
}

/// Reads `.env` when one of the two variables is not set; messages never show content of the file.
fn load_env_file() -> anyhow::Result<()> {
    if std::env::var_os(KEY_VARIABLE).is_some() && std::env::var_os(PAKS_VARIABLE).is_some() {
        return Ok(());
    }
    match dotenvy::dotenv() {
        Ok(_) => Ok(()),
        Err(e) if e.not_found() => Ok(()),
        Err(dotenvy::Error::Io(e)) => Err(e).context("reading .env"),
        Err(_) => bail!("the .env file is malformed (content not shown)"),
    }
}

fn default_pak() -> anyhow::Result<PathBuf> {
    let dir = std::env::var_os(PAKS_VARIABLE)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            anyhow!("no game database: pass --pak or set {PAKS_VARIABLE} (environment or .env)")
        })?;
    Ok(DEFAULT_PAK
        .iter()
        .fold(PathBuf::from(dir), |path, part| path.join(part)))
}

fn key_from_environment() -> anyhow::Result<Key> {
    let text = Zeroizing::new(
        std::env::var(KEY_VARIABLE)
            .map_err(|_| anyhow!("no key: set {KEY_VARIABLE} (environment or .env)"))?,
    );
    Ok(Key::from_hex(&text)?)
}
