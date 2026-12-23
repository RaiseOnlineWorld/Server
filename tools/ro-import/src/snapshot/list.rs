//! The fixed list of files a snapshot consists of, and the origins they come from.

use std::path::{Path, PathBuf};

use ro_util::ClientBuild;

/// Origin of the files of the Node prototype's data pipeline. No file of the list comes from it any
/// more (G-K36-04, G-K36-05); manifests of older snapshots name it.
pub const PROTOTYPE_ORIGIN: &str = "prototype";

/// Origin of the client tables read from RAM by `tools/ro-ramtables` (Task 13b,
/// `docs/data/live-ram-tables.md`). Its root is the tool's output directory: either one dump directory
/// (it holds `inventory.json`) or a directory of them, see [`super::dumps`].
pub const RAMTABLES_ORIGIN: &str = "ramtables";

/// Origin of the pak and level exports of `tools/ro-uexport` (Task 14E, K71). Its root is the
/// exporter's output directory (`<repo>/tmp/uexport/<build>/` by default, see [`default_uexport_dir`]);
/// the files are in the same relative paths as in the snapshot.
pub const UEXPORT_ORIGIN: &str = "uexport";

/// Origin of the tables of the client's game database (`Content/Database/pakchunk0-game.pak`), written by
/// `tools/ro-gamedb export` (K265). Its root is one export directory (it holds `inventory.json`); the tables
/// that the `ramtables` dump holds too are compared before anything is copied (see [`super::gamedb`]).
pub const GAMEDB_ORIGIN: &str = "gamedb";

/// Every origin this tool knows.
pub(super) const ORIGINS: &[&str] = &[
    GAMEDB_ORIGIN,
    PROTOTYPE_ORIGIN,
    RAMTABLES_ORIGIN,
    UEXPORT_ORIGIN,
];

/// Where `ro-uexport` writes a build by default, below the repository root (git-ignored).
pub fn default_uexport_dir(build: &ClientBuild) -> PathBuf {
    Path::new("tmp").join("uexport").join(build.as_str())
}

/// Snapshot paths that a manifest taken before the `uexport` origin was listed does not have yet.
/// `ro-import check-mappings` reports a source block that reads one of them from such a manifest as
/// pending instead of missing. Every entry is listed for `uexport` (checked by a unit test); a
/// manifest of the current list has none of them pending.
pub const UEXPORT_PLANNED: &[&str] = &[
    "data/assets/pak_data_assets.jsonl",
    "data/levels/DefaultGame.ini",
    "data/levels/level-actors.jsonl",
    "data/quests/pak_quest_assets.jsonl",
];

/// The snapshot name of a `ramtables` file is this prefix and the file name the tool writes
/// (`ITEMBASE.jsonl` becomes `dump_ram_ITEMBASE.jsonl`), as the approved 14b paper says
/// (`task-14b-approval.md`, `_format.md` section 4). It keeps them apart from the prototype's
/// `live_ram_*.jsonl` of the same tables.
pub const RAMTABLES_PREFIX: &str = "dump_ram_";

/// The snapshot name of a `gamedb` file: this prefix and the file name the tool writes
/// (`ZONE_BONUS.jsonl` becomes `game_db_ZONE_BONUS.jsonl`), apart from the `dump_ram_` file of a table that
/// both origins hold.
pub const GAMEDB_PREFIX: &str = "game_db_";

/// The client's own database schema, as `ro-ramtables schema` writes it next to the tables of a dump, and
/// where the snapshot stores it. No mapping reads it: the build diff compares it (`crate::diff`).
pub const SCHEMA_SOURCE: &str = "client_schema.sql";
pub(crate) const SCHEMA_TARGET: &str = "schema/client_schema.sql";

/// A file or pattern of the fixed list.
pub(super) struct Listed {
    /// Which source root it is found in. A further tool gets its own constant and its own `--from`.
    pub origin: &'static str,
    /// Below that root; `*` in the file name only.
    pub source: &'static str,
    /// Directory within the snapshot, empty or ending in `/`.
    pub target_dir: &'static str,
    /// Put before the file name within the snapshot.
    pub target_prefix: &'static str,
}

const fn uexport(source: &'static str, target_dir: &'static str) -> Listed {
    Listed {
        origin: UEXPORT_ORIGIN,
        source,
        target_dir,
        target_prefix: "",
    }
}

const fn game_db_table(source: &'static str) -> Listed {
    Listed {
        origin: GAMEDB_ORIGIN,
        source,
        target_dir: "",
        target_prefix: GAMEDB_PREFIX,
    }
}

const fn ram_table(source: &'static str) -> Listed {
    Listed {
        origin: RAMTABLES_ORIGIN,
        source,
        target_dir: "",
        target_prefix: RAMTABLES_PREFIX,
    }
}

/// The authoritative files: the exports of `tools/ro-uexport` and the tables `tools/ro-ramtables` reads
/// from memory dumps (`docs/data/live-ram-tables.md`), exactly those the mappings read
/// (`docs/data/mapping/*.toml`), and the client's schema. Every one is made by a tool of this repository
/// from a client build, so a snapshot of a new build holds nothing of an older one. Nothing else is ever
/// copied.
pub(super) const LISTED: &[Listed] = &[
    // 14E exports (P62 as amended by P66: values equal to the prototype's, or the differences
    // explained in task-14s2-report.md). The intermediates `pak_mmo_database.jsonl` and
    // `pak_worldmap_assets.jsonl` and the run report stay in the export directory: no mapping reads them.
    uexport("data/quests/pak_quest_assets.jsonl", "data/quests/"),
    uexport("data/worldmap/worldmap-pois.jsonl", "data/worldmap/"),
    uexport("data/worldmap/worldmap-maps.json", "data/worldmap/"),
    uexport("data/database/monster-info.jsonl", "data/database/"),
    uexport("data/database/pak_mmo_datatables.jsonl", "data/database/"),
    uexport("data/assets/pak_data_assets.jsonl", "data/assets/"),
    uexport("data/levels/level-actors.jsonl", "data/levels/"),
    uexport("data/levels/DefaultGame.ini", "data/levels/"),
    Listed {
        origin: RAMTABLES_ORIGIN,
        source: SCHEMA_SOURCE,
        target_dir: "schema/",
        target_prefix: "",
    },
    // 14a character rules
    ram_table("LEVEL_UP.jsonl"),
    ram_table("COEFFICIENT.jsonl"),
    ram_table("DMCharacterData.jsonl"),
    // 14b items
    ram_table("ITEMBASE.jsonl"),
    ram_table("ITEMEXT_*.jsonl"),
    ram_table("SET_ITEM.jsonl"),
    ram_table("SET_ITEMEXTRA.jsonl"),
    ram_table("CHANGE_ITEM.jsonl"),
    ram_table("ITEM_RUNEGEARSCORE.jsonl"),
    // 14c magic
    ram_table("MAGIC.jsonl"),
    ram_table("MAGIC_TRIGGER.jsonl"),
    ram_table("MAGIC_TYPE1.jsonl"),
    ram_table("MAGIC_TYPE2.jsonl"),
    ram_table("MAGIC_TYPE3.jsonl"),
    ram_table("MAGIC_TYPE4.jsonl"),
    ram_table("MAGIC_TYPE5.jsonl"),
    ram_table("MAGIC_TYPE6.jsonl"),
    ram_table("MAGIC_TYPE7.jsonl"),
    ram_table("MAGIC_TYPE8.jsonl"),
    ram_table("MAGIC_TYPE9.jsonl"),
    ram_table("MAGIC_TYPE18.jsonl"),
    // 14e character rules, drops and exchanges
    ram_table("BONUS_CLAMPLIMIT.jsonl"),
    ram_table("BONUS_MAXLIMIT.jsonl"),
    ram_table("CLASS_REDUCE.jsonl"),
    ram_table("RANK_REWARDS.jsonl"),
    ram_table("RATE_INFO_EXCHANGE.jsonl"),
    ram_table("RATE_INFO_EXCHANGE_POOL.jsonl"),
    ram_table("RATE_INFO_MONSTER.jsonl"),
    ram_table("RATE_INFO_MONSTER_POOL.jsonl"),
    ram_table("SPESIFIC_TITLE_BONUS.jsonl"),
    ram_table("PREMIUM_ITEM.jsonl"),
    ram_table("PREMIUM_ITEM_EXP.jsonl"),
    ram_table("SELLINGITEM.jsonl"),
    // 14d quests
    ram_table("QUEST_MANAGER.jsonl"),
    // 14i professions
    ram_table("GATHERING_BONUS.jsonl"),
    ram_table("GATHERING_TOOLS.jsonl"),
    ram_table("MMOCraftInfoLevel_ExpLevel.jsonl"),
    // K265: tables of the game database file that the client never loads into RAM
    game_db_table("GATHERING_TOOLBONUS.jsonl"),
];

#[cfg(test)]
#[path = "list_tests.rs"]
mod tests;
