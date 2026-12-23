//! One imported database per group test binary, used by all read-only checks of the group.
//!
//! The test runner is `cargo nextest`, which runs every test in its own process: a database shared
//! between tests would be imported once per test anyway. So a group test binary has ONE
//! `#[tokio::test]` that imports the group once ([`ImportedGroup::import`]) and then runs its
//! read-only checks, plain `async fn check(group: &ImportedGroup)`, one after the other through
//! [`check`]. Tests that mutate the database, or need another import set, stay separate
//! `#[tokio::test]`s with their own `TestDb::pooled()`.
#![allow(dead_code, reason = "each test binary uses a part of it")]

use std::future::Future;

use ro_db::test_support::TestDb;
use ro_import::{ImportOptions, ImportReport, ParityReport, run_import, run_report};

/// A migrated database with one group imported, and the reports of that import and of the parity
/// check right after it. Checks only read it.
pub struct ImportedGroup {
    pub db: TestDb,
    pub import: ImportReport,
    pub parity: ParityReport,
}

impl ImportedGroup {
    /// Migrates a new database, imports with `options`, and reports parity. Panics on any error.
    pub async fn import(options: &ImportOptions) -> Self {
        let db = TestDb::pooled().await;
        let import = run_import(db.pool(), options).await.unwrap();
        let parity = run_report(db.pool(), options).await.unwrap();
        Self { db, import, parity }
    }
}

/// Runs one read-only check of the group; the name is printed first, so the output of a failing run
/// (`--nocapture`, or the failure report) shows which check it was.
#[allow(
    clippy::print_stdout,
    reason = "names the running check in the test output"
)]
pub async fn check(name: &str, run: impl Future<Output = ()>) {
    println!("check: {name}");
    run.await;
}
