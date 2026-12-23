//! The `ro-server` binary: loads the configuration, boots, and runs until a stop signal (Ctrl+C,
//! Ctrl+Break, console close, system shutdown, SIGTERM) or the admin `shutdown` command; all take
//! the one shutdown path (K94 P8).

use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use ro_server::boot::boot;
use ro_server::config::load_config;
use ro_server::env::load_dotenv_from;
use ro_server::logging::{announce_running, subsystem};
use ro_server::shutdown::{StopCause, listen_for_signals};

/// RiseOnline dedicated server.
#[derive(Parser)]
struct Args {
    /// Path of the configuration file.
    #[arg(long, default_value = "config/development.toml")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cwd = std::env::current_dir().context("reading the current directory")?;
    load_dotenv_from(&cwd)?;
    let args = Args::parse();
    let cfg = load_config(&args.config)?;
    let mode = cfg.mode;
    let running = boot(cfg).await?;
    if let Err(error) = listen_for_signals(running.latch()) {
        tracing::error!(
            target: subsystem::SHUTDOWN,
            %error,
            "cannot install the stop signal handlers; shutting down"
        );
        running.latch().request(StopCause::Requested);
    }
    announce_running(mode, &args.config);
    let report = running.run().await;
    // A lossy stop, or one nobody asked for, exits with an error, so a service manager can tell it
    // from a clean one.
    match report.failure() {
        None => Ok(()),
        Some(failure) => anyhow::bail!(failure),
    }
}
