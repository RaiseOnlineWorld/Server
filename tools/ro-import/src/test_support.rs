//! Test support (feature `test-support`, off by default; decision K130): the imported build
//! snapshot as a clone of a template database. A test that needs the content of the real snapshot
//! (a content consumer), not the import itself, takes [`imported`]: the first test of a key imports
//! into the template once ([`TestDb::from_template`], concurrent processes wait for that one
//! import), every test gets its own clone, dropped with the handle. The tests of the import itself
//! (`import_run`, `sync`, the mappings, the group tests that check their own import and parity
//! reports) still import for real.
#![allow(
    clippy::panic,
    reason = "a test helper must fail loudly, never skip (R-TEST-2)"
)]

use std::fs::Metadata;
use std::path::Path;
use std::time::UNIX_EPOCH;

use ro_db::test_support::{KeyHasher, TestDb};

use crate::{ImportOptions, run_import};

/// The template key of an import with `options`: everything its result depends on besides the
/// migration set (which names the template too). The importer's code is the test binary (its size
/// and change time: a rebuilt binary gets a new template); then the build, the `only` table, the
/// mapping files (names and contents; the directory is usually a temporary copy), every file of the
/// build snapshot (path, size, change time), the contents of its manifest (the files' checksums) and
/// the quest-map declarations of the build.
pub fn snapshot_key(options: &ImportOptions) -> String {
    let mut hash = KeyHasher::new();
    match std::env::current_exe().and_then(std::fs::metadata) {
        Ok(meta) => feed_metadata(&mut hash, &meta),
        Err(e) => panic!("cannot read the test binary for the template key: {e}"),
    }
    hash.feed(options.build.as_str().as_bytes());
    hash.feed(format!("{:?}", options.only).as_bytes());
    for (name, path) in files_below(&options.mapping_dir) {
        hash.feed(name.as_bytes());
        match std::fs::read(&path) {
            Ok(bytes) => hash.feed(&bytes),
            Err(e) => panic!("cannot read mapping {}: {e}", path.display()),
        }
    }
    let snapshot = options.builds_dir.join(options.build.as_str());
    let files = files_below(&snapshot);
    assert!(
        !files.is_empty(),
        "the build snapshot {} has no files",
        snapshot.display()
    );
    for (name, path) in files {
        hash.feed(name.as_bytes());
        match std::fs::metadata(&path) {
            Ok(meta) => feed_metadata(&mut hash, &meta),
            Err(e) => panic!("cannot read {}: {e}", path.display()),
        }
    }
    // The manifest's checksums: a file restored with its size and change time but other contents
    // changes the key too (review M2).
    hash.feed(&std::fs::read(snapshot.join(crate::snapshot::MANIFEST_FILE)).unwrap_or_default());
    let declarations = options
        .repository_root
        .join("data/quest-map")
        .join(format!("{}.toml", options.build.as_str()));
    hash.feed(&std::fs::read(declarations).unwrap_or_default());
    hash.finish()
}

/// A clone of the template that holds the import of `options` (K130). Panics when the import fails
/// (the failed build leaves no template behind).
pub async fn imported(options: &ImportOptions) -> TestDb {
    let key = snapshot_key(options);
    let (db, _) = TestDb::from_template(&key, |pool| async move {
        run_import(&pool, options)
            .await
            .map(|_| String::new())
            .map_err(|e| e.to_string())
    })
    .await;
    db
}

/// The levels the nation zones load in client build 2026-12-04: their default before content 0171 bound
/// them to the renewed levels of 2026-12-17 (K248, Phase 5 Task 1c). 0171 keeps them as candidates.
pub const LEVELS_OF_2026_12_04: [(i32, &str); 4] = [
    (1000, "/Game/Maps/ProteanKingdom/L_ProteanKingdom"),
    (2000, "/Game/Maps/LunaskarKingdom/L_LunaskarKingdom"),
    (3000, "/Game/Maps/HaddarLighlands/L_HaddarLighlands"),
    (4000, "/Game/Maps/HagardCastle/L_HagardCastle"),
];

/// Makes [`LEVELS_OF_2026_12_04`] the default levels of their zones again, for a test that serves the
/// zones of the snapshot of 2026-12-04: that snapshot lacks two of the renewed levels (REMAKE Lunaskar and
/// Haddar), so after content 0171 its nation zones would open levels without actors. The server itself
/// serves only client build 2026-12-17 (K248). Panics unless each of the four rows is there.
pub async fn serve_levels_of_2026_12_04(db: &TestDb) {
    let zones: Vec<i32> = LEVELS_OF_2026_12_04.iter().map(|(zone, _)| *zone).collect();
    let levels: Vec<String> = LEVELS_OF_2026_12_04
        .iter()
        .map(|(_, level)| (*level).to_owned())
        .collect();
    // runtime: test support (K81); at most one default per zone, so the old ones go first
    let cleared =
        sqlx::query("UPDATE content.zone_map SET is_default = false WHERE zone_id = ANY($1)")
            .bind(&zones)
            .execute(db.pool())
            .await;
    let set = sqlx::query(
        "UPDATE content.zone_map AS z SET is_default = true \
         FROM unnest($1::integer[], $2::text[]) AS l (zone_id, level_path) \
         WHERE z.zone_id = l.zone_id AND z.level_path = l.level_path",
    )
    .bind(&zones)
    .bind(&levels)
    .execute(db.pool())
    .await;
    match (cleared, set) {
        (Ok(_), Ok(done)) if done.rows_affected() == 4 => {}
        (cleared, set) => {
            panic!("the levels of 2026-12-04 could not be served: {cleared:?} {set:?}")
        }
    }
}

fn feed_metadata(hash: &mut KeyHasher, meta: &Metadata) {
    hash.feed(&meta.len().to_le_bytes());
    let changed = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    hash.feed(&changed.to_le_bytes());
}

/// Every file below `dir` as (path relative to `dir` with `/`, full path), sorted by the relative
/// path.
fn files_below(dir: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut out = Vec::new();
    let mut pending = vec![(String::new(), dir.to_owned())];
    while let Some((prefix, path)) = pending.pop() {
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(e) => panic!("cannot list {}: {e}", path.display()),
        };
        for entry in entries.flatten() {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            match entry.file_type() {
                Ok(t) if t.is_dir() => pending.push((format!("{name}/"), entry.path())),
                Ok(_) => out.push((name, entry.path())),
                Err(e) => panic!("cannot read {}: {e}", entry.path().display()),
            }
        }
    }
    out.sort();
    out
}
