//! The export against a synthetic database (`tests/fixtures/tiny.sqlite`, written by `make_tiny.py`, no
//! client data), enciphered with a made-up test key: the cipher equals the reference
//! (`reference_cipher.py`, the RE peer's formulas), every table comes out as the SQLite library reads it,
//! and the inventory describes the written files.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::fs;
use std::path::{Path, PathBuf};

use ro_gamedb::Error;
use ro_gamedb::cipher::{Key, decrypt, encrypt};
use ro_gamedb::export::{INVENTORY_FILE, Inventory, TOOL, export, export_plain};
use ro_util::ClientBuild;
use sha2::{Digest, Sha256};

const TEST_KEY: &[u8; 16] = b"ro-gamedb tests!";
/// `sha256sum tiny.sqlite`
const TINY_SHA256: &str = "c3a5f50baefe309cfe0adc9d7e14e85dbf200c84d1682876fcd1df75a3bea9e9";
/// `python reference_cipher.py`: tiny.sqlite enciphered with the test key
const TINY_ENCIPHERED_SHA256: &str =
    "4977c1eba7bc47892cca2a459df0a9ef23e7804f82bf21970385140d30808fdd";

fn fixture() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny.sqlite");
    fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn key() -> Key {
    Key::from_bytes(*TEST_KEY)
}

fn build() -> ClientBuild {
    ClientBuild::new("2026-12-17").unwrap()
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap()
}

#[test]
fn the_cipher_is_that_of_the_reference_and_goes_both_ways() {
    let plain = fixture();
    assert_eq!(
        sha256(&plain),
        TINY_SHA256,
        "the fixture changed: run make_tiny.py and reference_cipher.py again"
    );
    let enciphered = encrypt(&plain, &key()).unwrap();
    assert_eq!(sha256(&enciphered), TINY_ENCIPHERED_SHA256);
    assert_ne!(&enciphered[..16], b"SQLite format 3\0");
    assert_eq!(decrypt(&enciphered, &key()).unwrap(), plain);
}

#[test]
fn a_wrong_key_is_refused_on_page_one() {
    let enciphered = encrypt(&fixture(), &key()).unwrap();
    let wrong = Key::from_bytes(*b"ro-gamedb tests?");
    assert!(matches!(decrypt(&enciphered, &wrong), Err(Error::WrongKey)));
    let out = tempfile::tempdir().unwrap();
    let dir = out.path().join("export");
    assert!(matches!(
        export(&enciphered, "x.pak", &wrong, &build(), &dir),
        Err(Error::WrongKey)
    ));
    assert!(!dir.exists(), "nothing is written for a wrong key");
}

fn exported() -> (tempfile::TempDir, PathBuf, Inventory) {
    let enciphered = encrypt(&fixture(), &key()).unwrap();
    let out = tempfile::tempdir().unwrap();
    let dir = out.path().join("export");
    let inventory = export(&enciphered, "tiny.pak", &key(), &build(), &dir).unwrap();
    (out, dir, inventory)
}

#[test]
fn every_table_comes_out_as_sqlite_reads_it() {
    let (_tmp, dir, inventory) = exported();
    let names: Vec<&str> = inventory.tables.iter().map(|t| t.name.as_str()).collect();
    // schema order; SQLite's own sqlite_sequence is left out
    assert_eq!(
        names,
        ["Plain", "Keyed", "Many", "Long", "Added", "Counted"]
    );

    // NULL kept, an empty text, a 6-byte integer, a real stored as an integer read back as a real
    assert_eq!(
        read(&dir, "Plain.jsonl"),
        "{\"id\":1,\"name\":\"Ağaç\",\"rate\":0.5,\"flag\":1}\n\
         {\"id\":-7,\"name\":null,\"rate\":null,\"flag\":0}\n\
         {\"id\":1099511627776,\"name\":\"\",\"rate\":-2.25,\"flag\":255}\n\
         {\"id\":2,\"name\":\"two\",\"rate\":2.0,\"flag\":2}\n"
    );
    // INTEGER PRIMARY KEY is the rowid; rowid order
    assert_eq!(
        read(&dir, "Keyed.jsonl"),
        "{\"Num\":5,\"Value\":\"five\"}\n{\"Num\":7,\"Value\":\"seven\"}\n"
    );
    // columns added later: the old rows get the defaults, a REAL default as a real
    assert_eq!(
        read(&dir, "Added.jsonl"),
        "{\"a\":1,\"b\":9,\"c\":\"x\",\"d\":0.0}\n{\"a\":2,\"b\":9,\"c\":\"x\",\"d\":0.0}\n{\"a\":3,\"b\":4,\"c\":\"y\",\"d\":1.5}\n"
    );
    assert_eq!(
        read(&dir, "Counted.jsonl"),
        "{\"ID\":1,\"v\":10}\n{\"ID\":2,\"v\":20}\n"
    );

    // an interior page: 400 rows in order
    let many = read(&dir, "Many.jsonl");
    let lines: Vec<&str> = many.lines().collect();
    assert_eq!(lines.len(), 400);
    for (i, line) in lines.iter().enumerate() {
        assert_eq!(
            *line,
            format!("{{\"n\":{i},\"label\":\"row {i:03} of the many table\"}}")
        );
    }
    // an overflow chain: 3000 characters over several pages
    assert_eq!(
        read(&dir, "Long.jsonl"),
        format!("{{\"body\":\"{}\"}}\n", "abcdefghij".repeat(300))
    );
}

#[test]
fn the_inventory_describes_the_written_files() {
    let (_tmp, dir, inventory) = exported();
    let written: Inventory = serde_json::from_str(&read(&dir, INVENTORY_FILE)).unwrap();
    assert_eq!(written, inventory);
    assert_eq!(inventory.tool, TOOL);
    assert_eq!(inventory.build.as_str(), "2026-12-17");
    let pak = inventory.pak.as_ref().unwrap();
    assert_eq!(pak.name, "tiny.pak");
    assert_eq!(pak.sha256, TINY_ENCIPHERED_SHA256);
    assert_eq!(pak.bytes, 30 * 1024);
    assert_eq!(inventory.database.sha256, TINY_SHA256);
    assert_eq!(
        (inventory.database.page_size, inventory.database.pages),
        (1024, 30)
    );
    let mut files: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mut listed: Vec<String> = inventory
        .tables
        .iter()
        .map(|t| t.file.clone())
        .chain([INVENTORY_FILE.to_owned()])
        .collect();
    listed.sort();
    assert_eq!(
        files, listed,
        "the directory holds exactly the listed files"
    );
    for table in &inventory.tables {
        let text = read(&dir, &table.file);
        assert_eq!(table.sha256, sha256(text.as_bytes()), "{}", table.name);
        assert_eq!(
            table.rows,
            u64::try_from(text.lines().count()).unwrap(),
            "{}",
            table.name
        );
    }
    let rows: u64 = inventory.tables.iter().map(|t| t.rows).sum();
    assert_eq!(
        rows,
        4 + 2 + 400 + 1 + 3 + 2,
        "vacuum guard: every row of the fixture"
    );
    assert_eq!(inventory.tables[0].columns, ["id", "name", "rate", "flag"]);
}

#[test]
fn a_deciphered_database_gives_the_same_tables_without_a_pak() {
    let (_tmp, dir, enciphered) = exported();
    let out = tempfile::tempdir().unwrap();
    let plain_dir = out.path().join("plain");
    let plain = export_plain(&fixture(), &build(), &plain_dir).unwrap();
    assert_eq!(plain.pak, None);
    assert_eq!(plain.database, enciphered.database);
    assert_eq!(plain.tables, enciphered.tables);
    for table in &plain.tables {
        assert_eq!(read(&plain_dir, &table.file), read(&dir, &table.file));
    }
    // a file that is no plain database is refused
    let other = out.path().join("other");
    let cipher = encrypt(&fixture(), &key()).unwrap();
    assert!(matches!(
        export_plain(&cipher, &build(), &other),
        Err(Error::Malformed(_))
    ));
}

#[test]
fn the_export_writes_into_a_new_or_empty_directory_only() {
    let enciphered = encrypt(&fixture(), &key()).unwrap();
    let out = tempfile::tempdir().unwrap();
    fs::write(out.path().join("left.jsonl"), "{}\n").unwrap();
    assert!(matches!(
        export(&enciphered, "x.pak", &key(), &build(), out.path()),
        Err(Error::NotEmpty(_))
    ));
    assert_eq!(
        fs::read_dir(out.path()).unwrap().count(),
        1,
        "nothing was added"
    );
}

#[test]
fn a_damaged_database_is_refused_without_a_panic() {
    let mut plain = fixture();
    // the root page of `Many` (page 5) gets an impossible page type
    plain[4 * 1024] = 0x07;
    let enciphered = encrypt(&plain, &key()).unwrap();
    let out = tempfile::tempdir().unwrap();
    let result = export(
        &enciphered,
        "x.pak",
        &key(),
        &build(),
        &out.path().join("e"),
    );
    assert!(matches!(result, Err(Error::Malformed(_))), "{result:?}");
    // a cut file
    let cut = &enciphered[..enciphered.len() - 512];
    assert!(matches!(decrypt(cut, &key()), Err(Error::FileSize(_))));
}

/// The client build the test deciphers (K341: the installed client is 17.0.1).
const PEER_BUILD: &str = "2026-12-23";

/// The RE peer's deciphered copy of [`PEER_BUILD`], below the Node prototype checkout.
const PEER_COPY: &str = "data/sqlite-extracted/pakchunk0-game-2026-12-23.decrypted.sqlite";

/// The SHA-256 of the deciphered database of [`PEER_BUILD`], as `ro-gamedb export --build 2026-12-23` printed it
/// (2026-12-25, docs/tools/build-diff.md).
const PLAIN_SHA256: &str = "28791a9e381870419942ab51648ebba2db980e16cad03799e28dc4fc22536f5a";

/// The client's real game database of build 2026-12-23 (`RO_GAMEDB_KEY`, and the client of
/// `RO_CLIENT_PAKS_DIR_2026_12_23`, else of `RO_CLIENT_PAKS_DIR` when its program is of that build;
/// `ro_gamedb::client`, K337, K341; environment or `.env`): our deciphering gives the bytes of the first export
/// and of the RE peer's tool (`C:/riseonlinepoc/data/sqlite-extracted`), and every table reads. Fails without the
/// key or the files, and when no client of the build is configured (no soft skip).
#[test]
#[ignore = "full: a client of build 2026-12-23, the key in .env and the Node prototype checkout"]
fn the_client_database_deciphers_as_the_peers_tool_does() {
    let _ = dotenvy::dotenv();
    let text =
        std::env::var("RO_GAMEDB_KEY").expect("RO_GAMEDB_KEY must be set (environment or .env)");
    let key = Key::from_hex(&text).expect("RO_GAMEDB_KEY is 32 hex digits");
    let client = ro_gamedb::client::paks_dir_from_env(PEER_BUILD).unwrap_or_else(|e| panic!("{e}"));
    let pak = client.paks_dir.join("../Database/pakchunk0-game.pak");
    let enciphered = fs::read(&pak).unwrap_or_else(|e| {
        panic!(
            "the game database of client build {PEER_BUILD} below {}: {e}",
            client.variable
        )
    });
    let legacy = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    let peer = fs::read(Path::new(&legacy).join(PEER_COPY))
        .unwrap_or_else(|e| panic!("the peer's deciphered database {PEER_COPY}: {e}"));
    let plain = decrypt(&enciphered, &key).expect("the key opens the database");
    assert_eq!(sha256(&plain), PLAIN_SHA256);
    assert_eq!(sha256(&plain), sha256(&peer));
    let tables = ro_gamedb::sqlite::read_tables(&plain).expect("every table reads");
    assert_eq!(tables.len(), 87, "the tables of build 2026-12-23");
    assert_eq!(
        tables
            .iter()
            .find(|t| t.name == "GATHERING_TOOLBONUS")
            .map(|t| t.rows.len()),
        Some(704)
    );
    assert_eq!(
        tables
            .iter()
            .find(|t| t.name == "ZONE_BONUS")
            .map(|t| t.rows.len()),
        Some(12)
    );
}
