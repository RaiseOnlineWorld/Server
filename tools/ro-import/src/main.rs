//! The `ro-import` command line.
//!
//! Exit codes: 0 success or parity, 1 the report or `diff` found a difference, `check-mappings` a broken rule or
//! `copy-drops` rows that differ from the client lists, `level-spawner` rows that differ from the seed,
//! `game-server-rows` rows that exist (nothing written without `--replace`), 2 error (also wrong arguments).
#![allow(clippy::print_stdout, reason = "stdout is the interface of this tool")]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use ro_db::{PgPool, connect, migrate_all};
use ro_import::check::check_mappings;
use ro_import::diff::{DiffOptions, diff_builds};
use ro_import::drops::{CopyOptions, DropError, run_drop_copy, run_drop_coverage};
use ro_import::extract::ExtractorRegistry;
use ro_import::game_server_rows::{Written, parse_rows, write_rows};
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::local_values::{LOCAL_VALUES_VARIABLE, apply_local_values, read_local_values};
use ro_import::quest_decisions::seed_quest_decisions;
use ro_import::registry::RegistrySteps;
use ro_import::seed::{DEVELOPMENT_SERVER_ID, seed_game_server};
use ro_import::snapshot::{
    FromGameDbOptions, MANIFEST_FILE, Manifest, SnapshotOptions, UEXPORT_ORIGIN,
    default_uexport_dir, ram_tables_from_gamedb, take_snapshot,
};
use ro_import::{ImportOptions, run_import, run_report};
use ro_util::{ClientBuild, SystemClock};

/// The variable with the database URL when `--db` is not given.
const DB_URL_VARIABLE: &str = "RO_DB_URL";
const EXIT_DIFFERENCE: u8 = 1;
const EXIT_ERROR: u8 = 2;

/// Snapshots of client data and their import into the `content` schema.
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Copies the authoritative source files to `<builds-dir>/<build>/` and writes the manifest.
    Snapshot {
        /// `<origin>=<directory>`, once per origin: `ramtables` (the output of `ro-ramtables extract` and
        /// `schema`: one dump directory or a directory of them) and `uexport` (the output of
        /// `ro-uexport`, by default `tmp/uexport/<build>`).
        #[arg(long, required = true)]
        from: Vec<String>,
        #[command(flatten)]
        build: BuildArgs,
        /// Replace an existing snapshot, or a committed manifest that does not match the files.
        #[arg(long)]
        overwrite: bool,
    },
    /// Writes the RAM tables of a build without a memory dump from its game database export (K340), in
    /// the form of an earlier build's dump, into a new directory that `snapshot --from ramtables=<out>`
    /// takes like a dump (docs/tools/ro-gamedb.md section 6).
    RamFromGamedb {
        /// The client build.
        #[arg(long, value_parser = ClientBuild::new)]
        build: ClientBuild,
        /// The `ro-gamedb export` of the build.
        #[arg(long)]
        gamedb: PathBuf,
        /// A `ro-ramtables` dump directory of an earlier build: the columns, stored types and keys.
        #[arg(long)]
        like: PathBuf,
        /// The `ro-uexport` output of the build (MMOCraftInfoLevel_ExpLevel); default `tmp/uexport/<build>`.
        #[arg(long)]
        uexport: Option<PathBuf>,
        /// The new directory to write.
        #[arg(long)]
        out: PathBuf,
    },
    /// Applies pending migrations, writes the development game-server rows when `game.game_server`
    /// has none (K116), then synchronizes the imported tables with the snapshot.
    Import {
        #[command(flatten)]
        data: DataArgs,
        /// Do not write the development game-server rows (production: its rows are inserted by the
        /// operator, docs/phase-2/two-pc-setup.md).
        #[arg(long)]
        skip_game_server_seed: bool,
    },
    /// Compares the imported tables with the snapshot and counts the monsters and chests with and
    /// without drop rows. Exit code 1 if the tables differ.
    Report(DataArgs),
    /// Lists what differs in the client data of two snapshots, without a database (K36). Exit code 1
    /// if anything does. The report for people is `ro-build-diff` (docs/tools/build-diff.md).
    Diff {
        /// The older client build.
        #[arg(long, value_parser = ClientBuild::new)]
        from: ClientBuild,
        /// The newer client build.
        #[arg(long, value_parser = ClientBuild::new)]
        to: ClientBuild,
        /// The directory of all snapshots.
        #[arg(long, default_value = "data/builds")]
        builds_dir: PathBuf,
        /// The directory of the mapping files.
        #[arg(long, default_value = "docs/data/mapping")]
        mapping_dir: PathBuf,
    },
    /// Applies the pending migrations and nothing else to the database `--db` names: the scratch database of a tool,
    /// such as the mutation runner's (P9-550). No default, so it never migrates the development database by accident.
    Migrate {
        /// The database URL.
        // Not clap's `env`: its help text would print the value (R-SEC-1).
        #[arg(long)]
        db: String,
    },
    /// Copies the client's drop and chest lists (imported display lists) into the operator tables:
    /// writes the rows of monsters, chests and groups those tables do not have yet and lists every row
    /// that differs from the client lists. Exit code 1 if rows differ or are blocked (left unchanged).
    CopyDrops {
        #[command(flatten)]
        db: DbArgs,
        /// Also replace the copied columns (item, group, amount, duration, expiry, slot) of rows that
        /// differ and write the missing rows of known monsters, chests and groups. Chances, weights,
        /// conditions and descriptions are kept; rows that are not in the client lists are never touched.
        #[arg(long)]
        overwrite: bool,
    },
    /// Prints the report `drop_coverage`: where the client's display lists and the operator tables
    /// differ (docs/data/tables/monster_drop_slot.md 2e). Only reads.
    DropCoverage {
        #[command(flatten)]
        db: DbArgs,
    },
    /// Seeds the server-owned spawn and event tables of group 14h from the level export of a snapshot
    /// (`spawn_point.md` section 7): writes the rows the tables do not have yet and lists every row that
    /// differs from the seed, is missing, blocked, or whose actor the client no longer has. Never
    /// changes or deletes a row. Exit code 1 if anything is listed.
    LevelSpawner {
        #[command(flatten)]
        build: BuildArgs,
        #[command(flatten)]
        db: DbArgs,
    },
    /// Writes the operator's local event values into the seeded events (K220 (4)): the file
    /// `event-values.toml` of the folder RO_LOCAL_VALUES_DIR, which lies outside the repository. Without
    /// the variable nothing is read and nothing changes. Run it after `level-spawner`.
    LocalValues {
        #[command(flatten)]
        db: DbArgs,
    },
    /// Writes the game-server rows of a TOML file (K116, docs/tools/game-servers.md) after applying
    /// pending migrations: only into an empty `game.game_server` (exit code 1 when rows exist and
    /// nothing was written), or with `--replace` over every row of the file's server id.
    GameServerRows {
        /// The TOML file of the rows.
        #[arg(long)]
        file: PathBuf,
        /// Replace the rows of the file's server id (its listeners, zone endpoints and channels).
        #[arg(long)]
        replace: bool,
        #[command(flatten)]
        db: DbArgs,
    },
    /// Checks every mapping file with the parser of the import, without a database. With `--build`,
    /// also their source files against the committed manifest of that build. Exit code 1 on any
    /// broken rule or missing file; planned extractors and pending files are listed only.
    CheckMappings {
        /// The directory of the mapping files.
        #[arg(long, default_value = "docs/data/mapping")]
        mapping_dir: PathBuf,
        /// The client build whose committed `manifest.toml` the source files are checked against.
        #[arg(long, value_parser = ClientBuild::new)]
        build: Option<ClientBuild>,
        /// The directory of all snapshots.
        #[arg(long, default_value = "data/builds")]
        builds_dir: PathBuf,
    },
}

#[derive(Args)]
struct BuildArgs {
    /// The client build, for example 2026-12-04.
    #[arg(long, value_parser = ClientBuild::new)]
    build: ClientBuild,
    /// The directory of all snapshots.
    #[arg(long, default_value = "data/builds")]
    builds_dir: PathBuf,
}

#[derive(Args)]
struct DbArgs {
    /// The database URL. Default: RO_DB_URL from the environment or a .env file.
    // Not clap's `env`: its help text would print the value (R-SEC-1).
    #[arg(long)]
    db: Option<String>,
}

#[derive(Args)]
struct DataArgs {
    #[command(flatten)]
    build: BuildArgs,
    /// The database URL. Default: RO_DB_URL from the environment or a .env file.
    // Not clap's `env`: its help text would print the value (R-SEC-1).
    #[arg(long)]
    db: Option<String>,
    /// The directory of the mapping files.
    #[arg(long, default_value = "docs/data/mapping")]
    mapping_dir: PathBuf,
    /// The repository, for committed files besides the snapshot (registry declarations).
    #[arg(long, default_value = ".")]
    repository_root: PathBuf,
    /// Only this table. Such an import never changes the recorded build of the content.
    #[arg(long)]
    only: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Cli::parse().command).await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

async fn run(command: Command) -> anyhow::Result<ExitCode> {
    match command {
        Command::Snapshot {
            from,
            build,
            overwrite,
        } => snapshot(&from, build, overwrite),
        Command::RamFromGamedb {
            build,
            gamedb,
            like,
            uexport,
            out,
        } => ram_from_gamedb(FromGameDbOptions {
            uexport: uexport.unwrap_or_else(|| default_uexport_dir(&build)),
            build,
            gamedb,
            like,
            out,
        }),
        Command::Import {
            data,
            skip_game_server_seed,
        } => import(data, skip_game_server_seed).await,
        Command::Report(args) => report(args).await,
        Command::Diff {
            from,
            to,
            builds_dir,
            mapping_dir,
        } => diff(&DiffOptions {
            builds_dir,
            from,
            to,
            mapping_dir,
        }),
        Command::CopyDrops { db, overwrite } => copy_drops(db, overwrite).await,
        Command::DropCoverage { db } => drop_coverage(db).await,
        Command::Migrate { db } => migrate(&db).await,
        Command::LevelSpawner { build, db } => level_spawner(build, db).await,
        Command::LocalValues { db } => local_values(db).await,
        Command::GameServerRows { file, replace, db } => game_server_rows(&file, replace, db).await,
        Command::CheckMappings {
            mapping_dir,
            build,
            builds_dir,
        } => check(&mapping_dir, build.as_ref(), &builds_dir),
    }
}

fn check(
    mapping_dir: &std::path::Path,
    build: Option<&ClientBuild>,
    builds_dir: &std::path::Path,
) -> anyhow::Result<ExitCode> {
    let manifest = match build {
        Some(build) => {
            let path = builds_dir.join(build.as_str()).join(MANIFEST_FILE);
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let manifest =
                Manifest::parse(&text).map_err(|e| anyhow!("{}: {e}", path.display()))?;
            if manifest.client_build != *build {
                bail!("{} is of build {}", path.display(), manifest.client_build);
            }
            Some(manifest)
        }
        None => None,
    };
    let result = check_mappings(mapping_dir, manifest.as_ref())?;
    for planned in &result.planned {
        println!("planned: {planned}");
    }
    for pending in &result.pending {
        println!("pending: {pending}");
    }
    for later in &result.later_builds {
        println!("later build: {later}");
    }
    for problem in &result.problems {
        println!("FAILED: {problem}");
    }
    for missing in &result.missing {
        println!("FAILED: {missing}");
    }
    let files = if manifest.is_some() {
        format!(
            "{} missing file(s), {} pending file(s)",
            result.missing.len(),
            result.pending.len()
        )
    } else {
        "file check not run (no --build)".to_owned()
    };
    println!(
        "{} mapping files valid, {} checked reference(s), {} declared range(s), {} broken rule(s), {} planned extractor use(s), {files}",
        result.mappings,
        result.references,
        result.ranges,
        result.problems.len(),
        result.planned.len(),
    );
    if result.passed() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(EXIT_DIFFERENCE))
    }
}

fn ram_from_gamedb(options: FromGameDbOptions) -> anyhow::Result<ExitCode> {
    let summary = ram_tables_from_gamedb(&options)?;
    for (table, rows) in &summary.tables {
        println!("{rows:>6}  {table}");
    }
    for asset in &summary.skipped_assets {
        println!("left out (the earlier dump did not read it): {asset}");
    }
    let rows: usize = summary.tables.iter().map(|(_, n)| n).sum();
    println!(
        "{} tables, {rows} rows of build {} written to {}",
        summary.tables.len(),
        options.build,
        options.out.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn snapshot(from: &[String], build: BuildArgs, overwrite: bool) -> anyhow::Result<ExitCode> {
    let mut roots = BTreeMap::new();
    for value in from {
        let (origin, directory) = value
            .split_once('=')
            .ok_or_else(|| anyhow!("--from `{value}`: expected <origin>=<directory>"))?;
        if roots
            .insert(origin.to_owned(), PathBuf::from(directory))
            .is_some()
        {
            bail!("--from is given twice for `{origin}`");
        }
    }
    roots
        .entry(UEXPORT_ORIGIN.to_owned())
        .or_insert_with(|| default_uexport_dir(&build.build));
    let options = SnapshotOptions {
        roots,
        builds_dir: build.builds_dir,
        build: build.build,
        overwrite,
    };
    let summary = take_snapshot(&options, &SystemClock)?;
    for (source, files) in &summary.matched {
        println!("{files:>4}  {source}");
    }
    if !summary.cross_checked.is_empty() {
        let rows: usize = summary.cross_checked.iter().map(|(_, n)| n).sum();
        println!(
            "gamedb = ramtables: {} tables, {rows} rows equal",
            summary.cross_checked.len()
        );
    }
    for finding in &summary.findings {
        println!("note: {finding}");
    }
    let files: usize = summary.matched.iter().map(|(_, n)| n).sum();
    println!("{files} files in {}", summary.dir.display());
    if summary.manifest_kept {
        println!("they match the committed manifest, which was kept");
    }
    Ok(ExitCode::SUCCESS)
}

async fn import(args: DataArgs, skip_game_server_seed: bool) -> anyhow::Result<ExitCode> {
    let (pool, options) = open(args).await?;
    migrate_all(&pool).await?;
    if skip_game_server_seed {
        println!("game.game_server: seed skipped (--skip-game-server-seed)");
    } else if seed_game_server(&pool).await? {
        println!(
            "game.game_server: development row {DEVELOPMENT_SERVER_ID} written (every listener on 127.0.0.1)"
        );
    } else {
        println!(
            "game.game_server: rows exist, seed not written (existing rows are never changed)"
        );
    }
    let report = run_import(&pool, &options).await?;
    for registry in &report.registries {
        for line in &registry.lines {
            println!("{}: {line}", registry.table);
        }
    }
    for t in &report.tables {
        println!(
            "{}: {} rows ({} inserted, {} updated, {} deleted; {} identical source rows collapsed)",
            t.table, t.db_rows, t.inserted, t.updated, t.deleted, t.collapsed_rows
        );
    }
    println!("{} tables imported", report.tables.len());
    let decisions = seed_quest_decisions(&pool).await?;
    println!(
        "decided quest rows: {} switches and {} overrides added (existing rows are never changed)",
        decisions.switches, decisions.overrides
    );
    for key in &decisions.unknown {
        println!("decided quest rows: the build has no quest {key}; its decision has no effect");
    }
    for (quest, kind, npc, zone, is_offered) in &decisions.contrary {
        println!(
            "quest switch against the build (K342 (1)): quest {quest}, type {kind}, NPC {npc}, zone {zone}: \
             ours is_offered {is_offered}, the build's registration the opposite"
        );
    }
    if report.build_info_updated {
        println!("build of the whole content: {}", options.build);
    } else {
        println!("the recorded build of the content was not changed (--only)");
    }
    Ok(ExitCode::SUCCESS)
}

fn diff(options: &DiffOptions) -> anyhow::Result<ExitCode> {
    let diff = diff_builds(options)?;
    print!("{diff}");
    if diff.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(EXIT_DIFFERENCE))
    }
}

async fn report(args: DataArgs) -> anyhow::Result<ExitCode> {
    let (pool, options) = open(args).await?;
    let report = run_report(&pool, &options).await?;
    print!("{report}");
    // The operator's drop tables are never imported, so nothing above says that a new monster has none.
    if options.only.is_none() {
        match run_drop_coverage(&pool).await {
            Ok(coverage) => print!("{}", coverage.summary()),
            // The report already says that a table was never imported.
            Err(error @ DropError::NotImported(_)) => println!("drop coverage: {error}"),
            Err(error) => return Err(error.into()),
        }
    }
    if report.is_parity() {
        println!("parity with build {}", options.build);
        Ok(ExitCode::SUCCESS)
    } else {
        println!("DIFFERENT from build {}", options.build);
        Ok(ExitCode::from(EXIT_DIFFERENCE))
    }
}

async fn game_server_rows(
    file: &std::path::Path,
    replace: bool,
    db: DbArgs,
) -> anyhow::Result<ExitCode> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let rows = parse_rows(&text).map_err(|e| anyhow!("{}: {e}", file.display()))?;
    let pool = connect(&database_url(db.db)?).await?;
    migrate_all(&pool).await?;
    let id = rows.server.id;
    let written = write_rows(&pool, &rows, replace).await?;
    if let Written::Replaced(old) = written {
        // What the replace overwrote, so a wrong RO_DB_URL or server id shows at once (G-Q-65).
        println!(
            "game.game_server: replaced server {id}: deleted {} server row, {} listeners, {} zone endpoints, {} channels",
            old.servers, old.listeners, old.zone_endpoints, old.channels
        );
    }
    if written == Written::RowsExist {
        println!(
            "game.game_server: rows exist, nothing written (--replace overwrites server {id})"
        );
        return Ok(ExitCode::from(EXIT_DIFFERENCE));
    }
    println!(
        "game.game_server: server {id} written ({} listeners, {} zone endpoints)",
        rows.listeners.len(),
        rows.zone_endpoints.len()
    );
    Ok(ExitCode::SUCCESS)
}

async fn copy_drops(args: DbArgs, overwrite: bool) -> anyhow::Result<ExitCode> {
    // No migration here: the copy needs an imported database, and `import` migrates.
    let pool = connect(&database_url(args.db)?).await?;
    let report = run_drop_copy(&pool, &CopyOptions { overwrite }).await?;
    print!("{report}");
    if report.matches() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(EXIT_DIFFERENCE))
    }
}

async fn migrate(url: &str) -> anyhow::Result<ExitCode> {
    let pool = connect(url).await?;
    migrate_all(&pool).await?;
    println!("migrations applied");
    Ok(ExitCode::SUCCESS)
}

async fn drop_coverage(args: DbArgs) -> anyhow::Result<ExitCode> {
    let pool = connect(&database_url(args.db)?).await?;
    print!("{}", run_drop_coverage(&pool).await?);
    Ok(ExitCode::SUCCESS)
}

async fn level_spawner(build: BuildArgs, args: DbArgs) -> anyhow::Result<ExitCode> {
    // No migration here: the seed needs an imported database, and `import` migrates.
    let pool = connect(&database_url(args.db)?).await?;
    let options = SpawnerOptions {
        builds_dir: build.builds_dir,
        build: build.build,
    };
    let report = run_level_spawner(&pool, &options).await?;
    print!("{report}");
    if report.matches() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(EXIT_DIFFERENCE))
    }
}

async fn local_values(args: DbArgs) -> anyhow::Result<ExitCode> {
    load_env_file_without(LOCAL_VALUES_VARIABLE)?;
    let folder = std::env::var_os(LOCAL_VALUES_VARIABLE)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let values = read_local_values(folder.as_deref())?;
    if values.events.is_empty() {
        println!("no local values ({LOCAL_VALUES_VARIABLE}); nothing changed");
        return Ok(ExitCode::SUCCESS);
    }
    let pool = connect(&database_url(args.db)?).await?;
    let changed = apply_local_values(&pool, &values).await?;
    println!("local values written to {changed} event(s) and title(s), marked guessed");
    Ok(ExitCode::SUCCESS)
}

fn database_url(db: Option<String>) -> anyhow::Result<String> {
    match db {
        Some(url) => Ok(url),
        None => url_from_environment(),
    }
}

async fn open(args: DataArgs) -> anyhow::Result<(PgPool, ImportOptions)> {
    let url = database_url(args.db)?;
    let options = ImportOptions {
        builds_dir: args.build.builds_dir,
        build: args.build.build,
        mapping_dir: args.mapping_dir,
        only: args.only,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: args.repository_root,
    };
    Ok((connect(&url).await?, options))
}

/// The variable from the environment, else from the first `.env` upwards. Messages never show content
/// of the file.
/// Loads the .env file when the environment does not hold `variable`.
fn load_env_file_without(variable: &str) -> anyhow::Result<()> {
    if std::env::var_os(variable).is_none() {
        match dotenvy::dotenv() {
            Ok(_) => {}
            Err(e) if e.not_found() => {}
            Err(dotenvy::Error::Io(e)) => return Err(e).context("reading .env"),
            Err(_) => bail!("the .env file is malformed (content not shown)"),
        }
    }
    Ok(())
}

fn url_from_environment() -> anyhow::Result<String> {
    load_env_file_without(DB_URL_VARIABLE)?;
    match std::env::var(DB_URL_VARIABLE) {
        Ok(url) if !url.trim().is_empty() => Ok(url),
        _ => Err(anyhow!(
            "no database: pass --db or set {DB_URL_VARIABLE} (environment or .env)"
        )),
    }
}
