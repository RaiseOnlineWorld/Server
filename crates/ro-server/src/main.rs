//! The `ro-server` binary: loads the configuration, boots, and runs until a stop signal (Ctrl+C,
//! Ctrl+Break, console close, system shutdown, SIGTERM) or the admin `shutdown` command; all take
//! the one shutdown path (K94 P8). With a command it does that one thing and ends
//! ([`ro_server::operations`]).
#![allow(
    clippy::print_stdout,
    reason = "stdout is the interface of the one-shot commands"
)]

use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, Subcommand};
use ipnet::IpNet;
use ro_server::boot::boot;
use ro_server::config::{
    ADMIN_TOKEN_VARIABLE, Config, DB_URL_VARIABLE, load_config, require_environment,
};
use ro_server::env::load_dotenv_from;
use ro_server::firewall::FirewallOptions;
use ro_server::logging::{announce_running, subsystem};
use ro_server::operations;
use ro_server::shutdown::{StopCause, listen_for_signals};

/// RiseOnline dedicated server.
#[derive(Parser)]
struct Args {
    /// Path of the configuration file.
    #[arg(long, global = true, default_value = "config/development.toml")]
    config: PathBuf,
    /// Without a command the server starts.
    #[command(subcommand)]
    command: Option<Command>,
}

/// The one-shot commands (docs/tools/deployment.md).
#[derive(Subcommand)]
enum Command {
    /// Applies the pending migrations and gives the database roles their rights. Run it as the owner
    /// role, never while a server runs.
    Migrate,
    /// Prints how the database compares with this binary: up-to-date, behind, ahead, dirty or
    /// checksum-mismatch. Writes nothing.
    SchemaStatus,
    /// Prints the nftables rules for this server's rows. Changes nothing.
    Firewall {
        /// The port SSH listens on.
        #[arg(long, default_value_t = 22)]
        ssh_port: u16,
        /// A network SSH is open to, for example 198.51.100.0/24. Several times; none: everybody.
        #[arg(long)]
        ssh_from: Vec<IpNet>,
    },
}

/// Runs a one-shot command.
async fn run_command(cfg: &Config, command: Command) -> anyhow::Result<()> {
    match command {
        Command::Migrate => {
            for line in operations::migrate(cfg).await? {
                println!("{line}");
            }
        }
        Command::SchemaStatus => println!("{}", operations::schema_status(cfg).await?),
        Command::Firewall { ssh_port, ssh_from } => {
            let options = FirewallOptions { ssh_port, ssh_from };
            print!("{}", operations::firewall(cfg, &options).await?);
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cwd = std::env::current_dir().context("reading the current directory")?;
    load_dotenv_from(&cwd)?;
    let args = Args::parse();
    let cfg = load_config(&args.config)?;
    if let Some(command) = args.command {
        return run_command(&cfg, command).await;
    }
    require_environment(cfg.mode, &[DB_URL_VARIABLE, ADMIN_TOKEN_VARIABLE], |name| {
        std::env::var(name).ok()
    })?;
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
