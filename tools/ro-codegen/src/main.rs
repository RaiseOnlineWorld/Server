//! The `ro-codegen` command line.
//!
//! Exit codes: 0 success (warnings included), 1 the catalog cannot be loaded or has errors, `check`
//! found differences or `diff` found differing records, 2 wrong arguments.
#![allow(clippy::print_stdout, reason = "stdout is the interface of this tool")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use ro_codegen::generate::{GenError, check, generate_with, write_generated};
use ro_codegen::matrix::{Matrix, TestEvidence};
use ro_codegen::schema::schema_json;
use ro_codegen::{Catalog, Severity, load, validate};
use ro_util::ClientBuild;

/// Protocol catalog tool.
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
#[expect(clippy::large_enum_variant, reason = "parsed once at startup")]
enum Command {
    /// Loads the catalog of one client build and reports errors and open points.
    Validate {
        #[command(flatten)]
        catalog: CatalogArg,
        /// The client build whose layer is merged, for example 2026-12-04.
        #[arg(long, value_parser = ClientBuild::new)]
        build: ClientBuild,
    },
    /// Generates `crates/ro-protocol/src/generated/` and `docs/protocol/` and deletes stale files
    /// there. Refuses a catalog with validation errors.
    Generate {
        #[command(flatten)]
        target: Target,
    },
    /// Generates in memory and compares with the files on disk; exits 1 and lists the files when
    /// they differ.
    Check {
        #[command(flatten)]
        target: Target,
    },
    /// Lists what differs between the catalogs of two client builds (K36). Reads only. Exits 1 when a
    /// record differs. The report for people, with the client data and what it touches in our server,
    /// is `ro-build-diff` (docs/tools/build-diff.md).
    Diff {
        #[command(flatten)]
        catalog: CatalogArg,
        /// The older client build.
        #[arg(long, value_parser = ClientBuild::new)]
        from: ClientBuild,
        /// The newer client build.
        #[arg(long, value_parser = ClientBuild::new)]
        to: ClientBuild,
        /// The catalog directory of the newer build, when it is not the one of the older build.
        #[arg(long)]
        to_catalog: Option<PathBuf>,
    },
    /// Writes the JSON schema of the catalog files to `schema.json` in the catalog directory.
    Schema {
        #[command(flatten)]
        catalog: CatalogArg,
    },
    /// Converts a legacy source of the Node prototype into catalog files (rerun on every client
    /// patch, K36).
    ImportLegacy {
        #[command(subcommand)]
        what: Legacy,
    },
}

#[derive(Subcommand)]
enum Legacy {
    /// The enum records of a UE5CEDumper dump to `catalog/enums`.
    Enums {
        /// The dump (`*-dump-*-Ingame.jsonl`).
        #[arg(long)]
        dump: PathBuf,
        /// The output directory, normally `catalog/enums`.
        #[arg(long)]
        out: PathBuf,
    },
    /// The TCP field matrix to `catalog/tcp/opcodes`, with the Phase 1 marker.
    Tcp {
        /// `tcp-field-matrix.json`.
        #[arg(long)]
        matrix: PathBuf,
        /// The prototype's `tests/pcap-golden/frames.jsonl`, which holds the Dorion login capture
        /// the Phase 1 set is computed from.
        #[arg(long)]
        frames: PathBuf,
        /// The enum files whose names a field's semantic may name.
        #[arg(long, default_value = "catalog/enums")]
        enums: PathBuf,
        /// The output directory, normally `catalog/tcp/opcodes`.
        #[arg(long)]
        out: PathBuf,
    },
    /// Replicated classes and structs to `catalog/udp`, their build values to the build layer.
    Udp {
        /// `class-net-field-tables.json`.
        #[arg(long)]
        class_net: PathBuf,
        /// `replayout-cmd-tables.json`.
        #[arg(long)]
        cmd: PathBuf,
        /// `handle-value-matrix.json`, for the meanings of the fields.
        #[arg(long)]
        handle_values: Option<PathBuf>,
        /// `static-actor-classes.json`, for class network checksums.
        #[arg(long = "static")]
        static_classes: PathBuf,
        /// The UE5CEDumper dump (`*-dump-*-Ingame.jsonl`): class paths and structs.
        #[arg(long)]
        dump: PathBuf,
        /// The SDK header of the same dump: array elements and byte enums of struct members.
        #[arg(long)]
        sdk: PathBuf,
        /// `udp-channel-map.json`: archetype checksums and the Phase 1 classes.
        #[arg(long)]
        channel_map: PathBuf,
        /// The enum files.
        #[arg(long, default_value = "catalog/enums")]
        enums: PathBuf,
        /// The output directory, normally `catalog/udp`.
        #[arg(long)]
        out: PathBuf,
        /// The build layer directory, normally `catalog/builds/<build>/udp`.
        #[arg(long)]
        build_out: PathBuf,
    },
    /// Every RPC of the replicated classes to `catalog/udp/rpcs`, field indices to the build layer.
    Rpc {
        /// `c2s-rpc-registry.json`.
        #[arg(long)]
        registry: PathBuf,
        /// `rpc-value-matrix.json`.
        #[arg(long)]
        values: PathBuf,
        /// `class-net-field-tables.json`: all RPCs with their parameters, also the s2c ones.
        #[arg(long)]
        class_net: PathBuf,
        /// `rpc-param-types-live.json`.
        #[arg(long)]
        rpc_types: PathBuf,
        /// `docs/pc-rpc-sequence.md`, for Phase 1.
        #[arg(long)]
        sequence: PathBuf,
        /// `udp-channel-map.json`: the class of a channel of the sequence.
        #[arg(long)]
        channel_map: PathBuf,
        /// The enum files.
        #[arg(long, default_value = "catalog/enums")]
        enums: PathBuf,
        /// The output directory, normally `catalog/udp`.
        #[arg(long)]
        out: PathBuf,
        /// The build layer directory, normally `catalog/builds/<build>/udp`.
        #[arg(long)]
        build_out: PathBuf,
    },
    /// The control channel messages to `catalog/udp/nmt.toml`.
    Nmt {
        /// `nmt-corpus.jsonl`.
        #[arg(long)]
        corpus: PathBuf,
        /// `docs/nmt-wire-formats.md`.
        #[arg(long)]
        docs: PathBuf,
        /// The output directory, normally `catalog/udp`.
        #[arg(long)]
        out: PathBuf,
    },
    /// Unavoidable constants to `catalog/udp/constants.toml`.
    Constants {
        /// `static-actor-classes.json`.
        #[arg(long = "static")]
        static_classes: PathBuf,
        /// The output directory, normally `catalog/udp`.
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Args)]
struct Target {
    #[command(flatten)]
    catalog: CatalogArg,
    /// The client build whose layer is merged, for example 2026-12-04.
    #[arg(long, value_parser = ClientBuild::new)]
    build: ClientBuild,
    /// The repository root the generated folders are relative to.
    #[arg(long, default_value = ".")]
    root: PathBuf,
}

#[derive(Args)]
struct CatalogArg {
    /// The catalog directory.
    #[arg(long, default_value = "catalog")]
    catalog: PathBuf,
}

fn main() -> anyhow::Result<ExitCode> {
    match Cli::parse().command {
        Command::Validate { catalog, build } => run_validate(&catalog.catalog, &build),
        Command::Generate { target } => run_generate(&target),
        Command::Check { target } => run_check(&target),
        Command::Diff {
            catalog,
            from,
            to,
            to_catalog,
        } => run_diff(
            &load(&catalog.catalog, &from)?,
            &load(to_catalog.as_ref().unwrap_or(&catalog.catalog), &to)?,
        ),
        Command::ImportLegacy { what } => {
            let summary = match what {
                Legacy::Enums { dump, out } => {
                    ro_codegen::legacy::enums::import_enums(&dump, &out)?
                }
                Legacy::Tcp {
                    matrix,
                    frames,
                    enums,
                    out,
                } => ro_codegen::legacy::tcp::import_tcp(&matrix, &frames, &enums, &out)?,
                Legacy::Udp {
                    class_net,
                    cmd,
                    handle_values,
                    static_classes,
                    dump,
                    sdk,
                    channel_map,
                    enums,
                    out,
                    build_out,
                } => ro_codegen::legacy::udp::import_udp(
                    &ro_codegen::legacy::udp::UdpPaths {
                        class_net: &class_net,
                        cmd: &cmd,
                        handle_values: handle_values.as_deref(),
                        static_classes: &static_classes,
                        dump: &dump,
                        sdk: &sdk,
                        channel_map: &channel_map,
                    },
                    &enums,
                    &out,
                    &build_out,
                )?,
                Legacy::Rpc {
                    registry,
                    values,
                    class_net,
                    rpc_types,
                    sequence,
                    channel_map,
                    enums,
                    out,
                    build_out,
                } => ro_codegen::legacy::rpc::import_rpc(
                    &ro_codegen::legacy::rpc::RpcPaths {
                        registry: &registry,
                        values: &values,
                        class_net: &class_net,
                        rpc_types: &rpc_types,
                        sequence: &sequence,
                        channel_map: &channel_map,
                    },
                    &enums,
                    &out,
                    &build_out,
                )?,
                Legacy::Nmt { corpus, docs, out } => {
                    ro_codegen::legacy::nmt::import_nmt(&docs, &corpus, &out)?
                }
                Legacy::Constants {
                    static_classes,
                    out,
                } => ro_codegen::legacy::constants::import_constants(&static_classes, &out)?,
            };
            for warning in &summary.warnings {
                eprintln!("warning: {warning}");
            }
            for note in &summary.notes {
                println!("{note}");
            }
            println!(
                "wrote {} records in {} files",
                summary.records,
                summary.files.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Schema { catalog } => {
            let path = catalog.catalog.join("schema.json");
            std::fs::write(&path, schema_json()?)
                .with_context(|| format!("writing {}", path.display()))?;
            println!("wrote {}", path.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_diff(from: &Catalog, to: &Catalog) -> anyhow::Result<ExitCode> {
    let diff = ro_codegen::diff::diff(from, to)?;
    print!("{diff}");
    Ok(if diff.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Findings go to stderr, the summary to stdout.
fn run_validate(root: &Path, build: &ClientBuild) -> anyhow::Result<ExitCode> {
    let catalog = load(root, build)?;
    let findings = validate(&catalog);

    let mut counts: BTreeMap<(Severity, &str), usize> = BTreeMap::new();
    for finding in &findings {
        let severity = finding.severity();
        eprintln!("{}: {finding}", label(severity));
        *counts.entry((severity, finding.name())).or_default() += 1;
    }

    println!("records of build {build}:");
    for (kind, n) in catalog.record_counts() {
        println!("  {kind}: {n}");
    }
    println!("findings:");
    for ((severity, name), n) in &counts {
        println!("  {} {name}: {n}", label(*severity));
    }
    let errors = findings
        .iter()
        .filter(|f| f.severity() == Severity::Error)
        .count();
    println!("{errors} errors, {} warnings", findings.len() - errors);
    Ok(if errors == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Loads the catalog; prints the errors of a refused catalog.
fn generation_input(target: &Target) -> anyhow::Result<Catalog> {
    Ok(load(&target.catalog.catalog, &target.build)?)
}

/// Prints why generation failed and returns the exit code, or passes other errors on.
fn refused(error: GenError) -> anyhow::Result<ExitCode> {
    match error {
        GenError::Invalid(errors) => {
            for e in &errors {
                eprintln!("error: {e}");
            }
            eprintln!("{} validation errors: nothing generated", errors.len());
            Ok(ExitCode::FAILURE)
        }
        other => Err(other.into()),
    }
}

fn run_generate(target: &Target) -> anyhow::Result<ExitCode> {
    let catalog = generation_input(target)?;
    let evidence = TestEvidence::scan(&target.root)?;
    let generated = match generate_with(&catalog, &evidence) {
        Ok(generated) => generated,
        Err(e) => return refused(e),
    };
    let written = write_generated(&target.root, &generated)?;
    for stale in &written.removed {
        println!("removed {stale}");
    }
    println!(
        "wrote {} files for build {}",
        written.written.len(),
        target.build
    );
    Ok(ExitCode::SUCCESS)
}

fn run_check(target: &Target) -> anyhow::Result<ExitCode> {
    let catalog = generation_input(target)?;
    let report = match check(&catalog, &target.root) {
        Ok(report) => report,
        Err(e) => return refused(e),
    };
    for (what, files) in [
        ("differs", &report.differing),
        ("missing", &report.missing),
        ("stale", &report.stale),
    ] {
        for file in files {
            eprintln!("{what}: {file}");
        }
    }
    if catalog.matrix.is_some() {
        let matrix = Matrix::new(&catalog, &TestEvidence::scan(&target.root)?);
        println!("implementation matrix (K112):");
        for line in matrix.report_lines() {
            println!("  {line}");
        }
        if let Some(current) = &matrix.current {
            println!(
                "  client {} (build {}): {} of {} rows need a trial (K254, K256)",
                current.version,
                current.build,
                matrix.need_a_trial().len(),
                matrix.rows.len()
            );
        }
        for marker in &matrix.unknown_markers {
            eprintln!("coverage marker names no record: {marker}");
        }
        for marker in &matrix.misplaced_markers {
            eprintln!("misplaced coverage marker: {marker}");
        }
    }
    if report.is_clean() {
        println!("generated files are current for build {}", target.build);
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("generated files are not current: run `ro-codegen generate`");
        Ok(ExitCode::FAILURE)
    }
}

fn label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}
