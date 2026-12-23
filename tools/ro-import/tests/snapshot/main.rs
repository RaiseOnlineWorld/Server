//! Taking a snapshot, its path guard and credential scan, and opening it against the manifest.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ro_import::ImportError;
use ro_import::snapshot::{
    FindingKind, GAMEDB_ORIGIN, Manifest, RAMTABLES_ORIGIN, Snapshot, SnapshotError,
    SnapshotOptions, SnapshotSummary, UEXPORT_ORIGIN, snapshot_file_allowed, take_snapshot,
};
use ro_util::{ClientBuild, ManualClock};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// 2026-12-07T00:00:00Z
const NOW_MILLIS: i64 = 1_796_601_600_000;

/// Every file of the fixed list that the exporter makes, below its output directory. The snapshot stores
/// it under the same path.
const EXPORTED: [&str; 8] = [
    "data/worldmap/worldmap-pois.jsonl",
    "data/worldmap/worldmap-maps.json",
    "data/database/monster-info.jsonl",
    "data/database/pak_mmo_datatables.jsonl",
    "data/quests/pak_quest_assets.jsonl",
    "data/assets/pak_data_assets.jsonl",
    "data/levels/level-actors.jsonl",
    "data/levels/DefaultGame.ini",
];

/// The client's schema: its name in a dump directory and in the snapshot.
const SCHEMA: (&str, &str) = ("client_schema.sql", "schema/client_schema.sql");

/// Every table of the `ramtables` list, as `tools/ro-ramtables` names it in a dump directory. The
/// snapshot stores it as `dump_ram_<file>`. `ITEMEXT_*` is a pattern: the pipeline writes two of them.
const RAM_LISTED: [&str; 38] = [
    "BONUS_CLAMPLIMIT.jsonl",
    "BONUS_MAXLIMIT.jsonl",
    "CHANGE_ITEM.jsonl",
    "CLASS_REDUCE.jsonl",
    "COEFFICIENT.jsonl",
    "DMCharacterData.jsonl",
    "GATHERING_BONUS.jsonl",
    "GATHERING_TOOLS.jsonl",
    "ITEMBASE.jsonl",
    "ITEMEXT_0.jsonl",
    "ITEMEXT_10.jsonl",
    "ITEM_RUNEGEARSCORE.jsonl",
    "LEVEL_UP.jsonl",
    "MAGIC.jsonl",
    "MAGIC_TRIGGER.jsonl",
    "MAGIC_TYPE1.jsonl",
    "MAGIC_TYPE2.jsonl",
    "MAGIC_TYPE3.jsonl",
    "MAGIC_TYPE4.jsonl",
    "MAGIC_TYPE5.jsonl",
    "MAGIC_TYPE6.jsonl",
    "MAGIC_TYPE7.jsonl",
    "MAGIC_TYPE8.jsonl",
    "MAGIC_TYPE9.jsonl",
    "MAGIC_TYPE18.jsonl",
    "MMOCraftInfoLevel_ExpLevel.jsonl",
    "PREMIUM_ITEM.jsonl",
    "PREMIUM_ITEM_EXP.jsonl",
    "QUEST_MANAGER.jsonl",
    "RANK_REWARDS.jsonl",
    "RATE_INFO_EXCHANGE.jsonl",
    "RATE_INFO_EXCHANGE_POOL.jsonl",
    "RATE_INFO_MONSTER.jsonl",
    "RATE_INFO_MONSTER_POOL.jsonl",
    "SELLINGITEM.jsonl",
    "SET_ITEM.jsonl",
    "SET_ITEMEXTRA.jsonl",
    "SPESIFIC_TITLE_BONUS.jsonl",
];

/// Entries of the fixed list for `ramtables`: `ITEMEXT_*` covers two files of `RAM_LISTED`, and the
/// schema is one more.
const RAM_LISTED_ENTRIES: usize = RAM_LISTED.len() - 1 + 1;

/// The `gamedb` list (as `tools/ro-gamedb` names the files), and the table the export shares with the RAM
/// dumps, which is compared (K265).
const GAMEDB_LISTED: [&str; 1] = ["GATHERING_TOOLBONUS.jsonl"];
const GAMEDB_SHARED: &str = "ITEMBASE";

/// The two dumps of `tools/ro-ramtables`; the first by name is taken.
const DUMPS: [&str; 2] = ["Rise_A_dump", "Rise_B_dump"];

struct Pipeline {
    dir: TempDir,
}

impl Pipeline {
    fn new() -> Self {
        let this = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        for path in EXPORTED {
            this.write(path, "{\"a\":1}\r\n{\"a\":2}\r\n");
        }
        this.write_game_db(
            "inventory.json",
            &format!(
                "{{\"tool\": \"ro-gamedb\", \"build\": \"2026-12-04\", \"tables\": [{{\"name\": \"{GAMEDB_SHARED}\", \"file\": \"{GAMEDB_SHARED}.jsonl\"}}]}}"
            ),
        );
        this.write_game_db(
            &format!("{GAMEDB_SHARED}.jsonl"),
            "{\"Num\":3}\n{\"Num\":2}\n{\"Num\":1}\n",
        );
        for file in GAMEDB_LISTED {
            this.write_game_db(file, "{\"Id\":1}\n{\"Id\":2}\n");
        }
        for dump in DUMPS {
            this.write_dump(dump, "inventory.json", "{\"build\": \"2026-12-04\"}");
            this.write_dump(dump, SCHEMA.0, "CREATE TABLE A (Id INTEGER);\n");
            for file in RAM_LISTED {
                this.write_dump(dump, file, "{\"Num\":1}\n{\"Num\":2}\n{\"Num\":3}\n");
            }
        }
        this
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("pipeline")
    }

    /// The output directory of `tools/ro-ramtables`, one subdirectory per dump.
    fn ram_root(&self) -> PathBuf {
        self.dir.path().join("ram-tables")
    }

    fn write_dump(&self, dump: &str, file: &str, content: &str) {
        let path = self.ram_root().join(dump).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// The output directory of `tools/ro-gamedb export`.
    fn game_db_root(&self) -> PathBuf {
        self.dir.path().join("game-db")
    }

    fn write_game_db(&self, file: &str, content: &str) {
        let path = self.game_db_root().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn builds(&self) -> PathBuf {
        self.dir.path().join("builds")
    }

    fn target(&self) -> PathBuf {
        self.builds().join("2026-12-04")
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn options(&self, overwrite: bool) -> SnapshotOptions {
        SnapshotOptions {
            roots: BTreeMap::from([
                (GAMEDB_ORIGIN.to_owned(), self.game_db_root()),
                (RAMTABLES_ORIGIN.to_owned(), self.ram_root()),
                (UEXPORT_ORIGIN.to_owned(), self.root()),
            ]),
            builds_dir: self.builds(),
            build: build("2026-12-04"),
            overwrite,
        }
    }

    fn take(&self) -> Result<SnapshotSummary, SnapshotError> {
        take_snapshot(&self.options(false), &ManualClock::new(NOW_MILLIS))
    }

    fn manifest(&self) -> Manifest {
        Manifest::parse(&fs::read_to_string(self.target().join("manifest.toml")).unwrap()).unwrap()
    }

    /// Everything in `builds/`, to see that nothing partial is left.
    fn builds_entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.builds())
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

fn build(id: &str) -> ClientBuild {
    ClientBuild::new(id).unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

mod guard;
mod open;
mod ramtables;
mod take;
