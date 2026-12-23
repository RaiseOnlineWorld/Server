# Naming Standard for the Database (K17)

Binding for every table, column, constraint and index in the `content` and `game` schemas (R-DATA-1). Meaning, unit and range of a column never change when it is renamed (K33). Meaning and values come from Rise sources only; HDKO is inspiration (K40, R-DATA-6). The machine-readable form of every rename is the mapping file (`docs/data/mapping/_format.md`).

All examples are real: the source names are from `sqlite_master_game_db.sql`, the `live_ram_*.jsonl` files or the SDK (`RiseOnline-Win64-Shipping_SDK-Ingame.h`).

## 1. Schemas and tables

| Rule | Statement | Before → after |
|---|---|---|
| N-1 | `content` holds static game content (imported from the client or server-owned, spec §11.1.1). `game` holds dynamic data (accounts, characters, instances, progress, logs). Foreign keys go only `game` → `content` (never the reverse), are never `ON DELETE CASCADE` (R-DATA-2) and are written `ON DELETE RESTRICT`. | `game.item_instance.item_id` → `content.item` |
| N-2 | Table name: **singular** snake_case noun, `^[a-z][a-z0-9_]*$`, at most 63 bytes. Chosen by meaning, not by mechanical conversion. | `ITEMBASE` → `content.item_base`; `LEVEL_UP` → `content.level_exp`; `PlayerInfoDb` → `game.character` |
| N-3 | A table name is unique across both schemas. The mapping file is named after the table without the schema. | `content.level_exp` → `docs/data/mapping/level_exp.toml` |
| N-4 | A family of source tables with the same columns and a numeric suffix becomes one table with a column holding the number. | `ITEMEXT_0` … `ITEMEXT_40` → `content.item` + column `extension_number` (K57) |
| N-5 | A source family that differs per member keeps one table per member, named by meaning. | `MAGIC_TYPE4` → `content.skill_buff` |
| N-6 | Join (many-to-many or group-to-member) table: `<owner>_<member>`, singular, primary key = both ids. | `SELLINGITEM` (group, item, prices) → `content.npc_shop_item`, primary key `(selling_group_id, item_id)` |
| N-7 | Names of tables from the Turkish or misspelled source: fix to English (see N-23). | `SPESIFIC_TITLE_BONUS` → `content.specific_title_bonus` |

## 2. Columns

### 2.1 Conversion of a source name

Apply in this order:

1. **Split** at lower→upper and acronym boundaries; digits stay attached to the preceding word; lower-case; join with `_`. `MaxHPPct` → `max_hp_pct` (then N-10, N-14: `maximum_health_percent`), `RequiredID1` → `required_id1`.
2. **Drop the Hungarian prefix** (N-8).
3. **Apply the semantic rules** below, in the order N-9 (ids; wins over N-8 when the remaining word is `Num`, `No`, `Index` or `ID`), then booleans, units, spelling.
4. Keep the original name in the mapping file (`source` or `original`) and in the column comment (N-24).

| Rule | Statement | Before → after |
|---|---|---|
| N-8 | Drop a Hungarian prefix when it is a lower-case prefix from `m_`, `str`, `sh`, `by`, `s`, `n`, `i`, `b` followed by an upper-case letter or digit. A bare name that equals a prefix (`str` = strength) has no prefix. | `strName` → `name`; `shMonsterNum` → `monster_num` (then N-9: `monster_id`); `byValidGroup` → `valid_group`; `nZoneNo` → `zone_no` (then N-9: `zone_id`); `iNum` → `num` (then N-9); `m_ZoneKickCount` → `zone_kick_count`; `bPremiumType` → `premium_type`; `str` (MAGIC_TYPE4) → `str`, then N-10 |
| N-9 | Identifier columns end in `_id`: a remaining last word `Num`, `No`, `Index` or `ID` is replaced by `_id`, and a bare `num` is named after the entity the table describes. The primary key of table `t` is `t_id`, and a foreign key to it is also `t_id` (or `<role>_<t>_id` when a table has two). A natural key that is not an identifier keeps its domain name. | `ITEMBASE.Num` → `item_base_id`; `ITEMEXT_n.Num` → `item_id` (K57); `MAGIC.iNum` → `skill_id`; `PREMIUM_ITEM_EXP.nIndex` → `premium_exp_id`; `ZONE_BONUS.nZoneNo` → `zone_id`; `LEVEL_UP.Level` → `level` |
| N-10 | Column names are fully written English words: every abbreviation is spelled out. Decided for the skill tables (K53) and applied to every table of the project (ruling P57; the unit words of K60 follow it). The Rise spelling stays in the mapping and the comment (N-24). | `Sta`/`dex`/`Cha`/`str`/`Intel` (MAGIC_TYPE4) → `stamina`/`dexterity`/`charisma`/`strength`/`intelligence`; `Ac` → `defense`; `MaxHPPct` → `maximum_health_percent` (group 14c) |
| N-11 | Booleans: `is_<adjective or state>`, type `boolean`. A column is a flag only if the source **declares** it so: SQLite `BOOLEAN`, an SDK `bool`, JSON `true`/`false`, or Rise names it a flag. A 0/1 integer is converted with `convert = "int_to_bool"`. Data that merely happens to hold 0/1 stays an integer (`MAGIC_TRIGGER.ResetChargeAfterDead` shows only `1`: not proof). | `isTargetSelectDisabled` (MonsterInfoDb) → `is_target_select_disabled`; `duplicateRow` → `is_duplicate_row` |
| N-12 | Instants: `<event>_at`, type `timestamptz`, always UTC. A source `DateTime` struct or Unix-seconds integer is converted by the repository layer in `game` tables; no imported source column is a date today. | `PlayerInfoDb.LogOutUnixTime` (int32) → `logged_out_at timestamptz`; `StartTime` (DateTime) → `started_at` |
| N-13 | Durations and counts of time keep the source unit and carry it as a plural suffix: `_milliseconds`, `_seconds`, `_minutes` (K60), `_hours` (written out, K53; `_ms`, `_sec` are rejected). A **singular** `_minute`, `_hour`, `_day` names a clock or calendar component, not a duration, and carries no unit (K60). A source whose unit is not known gets **no** suffix and `unit = "unresolved"` in the mapping (R-PROTO-10). The mapping key `unit` (`sec`, `ms`, `minutes`, `hours`, `percent_x1`, `basis_points`, `unresolved`) is mandatory for every numeric column that has a unit suffix. | `AuctionHouseExpirationHours` → `auction_house_expiration_hours`; `GameTotalSeconds` → `game_total_seconds`; `MAGIC_TYPE4.Duration` (seconds, proven by group 14c) → `duration_seconds`; `MAGIC.CastTime` → `cast_time`, `unit = "unresolved"`; a reset interval in minutes → `reset_minutes`, `unit = "minutes"`; an event start at 22 o'clock → `event_hour` (no unit) |
| N-14 | **Percent**: integer column with the word `percent` (K53; `pct` is rejected). The stored number is **the source number, unchanged** (`70` means 70 %); it is never divided, multiplied or turned into a fraction. Mapping: `unit = "percent_x1"`; comment: `unit: percent x 1`. The word `Percent`/`Pct` becomes `percent` wherever it stands, and such a column is a percent column; a bare `sPercent` becomes `percent`. | `ZONE_BONUS.nExpPercent` (smallint) → `experience_percent smallint`; `PREMIUM_ITEM.ExpRestorePercent` → `experience_restore_percent`; `MAGIC_TYPE4.ACPct` → `defense_percent`; `ACBonusClassPercent` → `defense_bonus_class_percent` |
| N-15 | **Basis points**: suffix `_basis_points` (K53; `_bp` is rejected), only when Rise itself defines the unit as 1/10000 (SDK or enum comment). Written `unit: basis points`. If the unit is not proven, the column keeps its source name without a suffix and the unit goes to Open questions. | `MAGIC_TRIGGER.TriggerSuccessRate` (3000, 10000 observed) → `trigger_success_rate`, `unit = "unresolved"` until verified |
| N-16 | **Closed list** of columns that are `bigint` whatever the source width: (a) currency amounts and prices (gold, noah, `BuyPrice`, `SellPrice`), (b) experience amounts, (c) loyalty amounts, (d) any `FString` or `CHAR(n)` column that holds a number. Reason: checked arithmetic stays in range (R-RUST-3). Every other column follows N-18. The string→integer conversion is `convert = "str_to_int"`; the wire encoder converts back (spec §11.3). | `LEVEL_UP.MaxExp` (CHAR(128), "8787513576") → `maximum_experience bigint`; `PlayerInfoDb.Gold` (FString) → `gold bigint`; `SELLINGITEM.BuyPrice` (INT, price) → `buy_price bigint` |
| N-17 | Text is `text`, never `varchar(n)`: `n` in the SQLite schema is a client buffer artefact. An empty source string stays an empty string (not NULL); NULL only where the source has null. | `ITEMBASE.strDesc` (334 empty strings) → `description text NOT NULL` |
| N-18 | **Integer width** (see 2.2). | |
| N-19 | **Enum columns**: an integer column with the **declared source width** (N-18) and **no** PostgreSQL `ENUM` type and **no** `CHECK` (one recorded exception: container and slot range of `game.inventory_slot`, K58). The mapping names the catalog enum (`enum = "AuthorityTypes"`), the comment says `enum: AuthorityTypes`. The Rust side decodes with the generated `TryFrom` (R-PROTO-4); an import never fails on a value a newer client adds. A discrete column without a resolved catalog enum is a plain integer with `note = "enum unresolved"`. | `PlayerInfoDb.Authority` (int32; values 0, 1, 11, 12, 250, 255) → `game.account.authority integer` (declared int32), `enum = "AuthorityTypes"` |
| N-20 | **Reserved words**: a name that is a PostgreSQL reserved keyword (categories R and T in `pg_get_keywords()`) is never used or quoted; replace it by the plain-English word that expresses the source meaning. Identifiers are never quoted anywhere. | `ITEMBASE.strDesc` → `desc` is reserved → `description`. (`user_id` is fine: only a column named exactly `user` is reserved.) |
| N-21 | Casing differences between the RAM file and the schema do not matter in the database; the mapping uses the spelling of the **JSONL key** and notes the schema spelling. | `COEFFICIENT`: RAM `club`, `hp`, schema `Club`, `Hp` → one column each, `club`, `health_factor` (named by N-10) |
| N-22 | Percent-like fractions that are real numbers are not percents: no `percent`, type `real`, unit in the comment. | `COEFFICIENT.Hitrate` (9.99e-05..) → `hitrate real` |
| N-23 | **Turkish or misspelled** source names are translated or corrected only when the meaning is unambiguous (typo of an English word, or a translation Rise itself shows). Otherwise the transliterated name is kept and the column goes to Open questions. The wrong spelling stays in the mapping `source` and the comment. | `byNatoinChange` → `nation_change`; `byVisoin` → `vision`; `AgreeMaxHpDamege` → `agree_maximum_health_damage`; `strNameYeni`/`strDescYeni`/`strFilesYeni` (ITEMBASE schema, "yeni" = new, not in RAM) → not imported, listed as ignored; `AgrryMode` (meaning unresolved) → `agrry_mode`, open question |
| N-24 | **Original name**: every column and table gets `COMMENT ... IS 'Rise: <original>'`; add `; unit: …` and `; enum: …` when they apply. A column that does not exist in Rise gets `HDKO: <name>` (inspiration) or `server: new`. | `COMMENT ON COLUMN content.level_exp.maximum_experience IS 'Rise: MaxExp'`; `COMMENT ON COLUMN content.zone_bonus.experience_percent IS 'Rise: nExpPercent; unit: percent x 1'` |

**N-24 unit words.** The `; unit: …` part of a column comment uses exactly these words, one per value of the mapping key `unit` (`_format.md` section 5). Code takes them from `ro_import::mapping::Unit::comment_word()`, which a test compares with this table; group tests build the expected comments with it.

| `unit` | Comment | Meaning |
|---|---|---|
| `percent_x1` | `unit: percent x 1` | percent, the source number unchanged (N-14) |
| `basis_points` | `unit: basis points` | 1/10000 (N-15) |
| `sec` | `unit: seconds` | duration in seconds (N-13) |
| `ms` | `unit: milliseconds` | duration in milliseconds (N-13) |
| `minutes` | `unit: minutes` | duration in minutes (N-13, K60) |
| `hours` | `unit: hours` | duration in hours (N-13) |
| `unresolved` | `unit: unresolved` | a duration or rate whose unit is not proven (N-13, R-PROTO-10) |

### 2.2 Integer width (N-18)

The **declared** source type decides, never the observed data (a client patch can exceed today's maximum). The importer rejects an out-of-range value as a row error, which forces a review.

| Source declaration | Column type |
|---|---|
| `TINYINT`, `SMALLINT`, `int16_t`, `uint8_t`/`ByteProperty` | `smallint` (PostgreSQL has no 1-byte integer) |
| `INT`, `INTEGER`, `int32_t`/`IntProperty`, `uint16_t`/`UInt16Property` | `integer` (`uint16_t` reaches 65535, so not `smallint`) |
| `int64_t`, `uint32_t`/`UInt32Property` | `bigint` |
| `TEXT`, `STRING`, `VARCHAR(n)`, `CHAR(n)`, `FString` holding text | `text` |
| `FString` or `CHAR(n)` that holds a number | `bigint` (N-16) |
| `BOOLEAN`, SDK `bool`, JSON bool | `boolean` (N-11) |
| no declared type (`FishingSuccessRateBonus NOT NULL`) | the SDK type if there is one; else the JSON type seen in the RAM rows (integer → `integer`, string → `text`), with `note = "undeclared"` |
| money, experience, loyalty (N-16) | `bigint` whatever the source width |
| `uint64_t`/`UInt64Property` or a number above `bigint` | **no automatic type**: `bigint` is signed, so a plain `bigint` can corrupt values above 2^63-1. No table of Tasks 14a-14g is known to need one (the SDK's `uint64_t` fields seen are hashes, bit sets and engine handles); the first table that does stops and asks the user (AskUserQuestion) |
| `REAL`, `float` | `real`; `double` → `double precision` |
| enum (N-19) | the declared width of the column (`ByteProperty` → `smallint`, `IntProperty` → `integer`) |

A column is never narrower than its source declaration. It may be wider only for N-16. Example: `LEVEL_UP.Level` (INT) → `level integer`; `ZONE_BONUS.nZoneNo` (smallint) → `zone_id smallint`.

## 3. Constraints and indexes

Names are written explicitly in the migration and equal PostgreSQL's own defaults, so they are predictable. If a generated name exceeds 63 bytes, shorten the column part and keep the suffix.

| Rule | Object | Pattern | Example |
|---|---|---|---|
| N-25 | Primary key | `<table>_pkey` | `level_exp_pkey` on `(level)` |
| N-26 | Foreign key | `<table>_<column>_fkey` | `item_instance_item_id_fkey`; `npc_shop_item_item_id_fkey` |
| N-27 | Unique | `<table>_<columns>_key` | `quest_map_quest_path_key` |
| N-28 | Index | `<table>_<columns>_idx` | `npc_shop_item_item_id_idx` (index every foreign key column that is not the first column of the primary key) |
| N-29 | Check | `<table>_<column>_check` | `level_exp_maximum_experience_check` (`maximum_experience >= 0`) |

Rules for keys: a source table without a declared primary key (`SELLINGITEM`, `LEVEL_UP`) gets the natural key that the data proves unique (checked in the table document); if the data has exact duplicate rows, the mapping says `duplicates = "collapse_identical"` and the table document records the count (`SELLINGITEM`: 2 duplicated pairs of 615 rows). No surrogate key is invented for imported tables; a surrogate key (`bigint generated always as identity`) exists only in `game` tables. Exception: `game.item_instance.item_serial` is a plain `bigint` drawn by the server from a CSPRNG (no identity, no sequence; K58, rule in `docs/data/tables/item_instance.md` §3).

## 4. Checklist for a table design

1. Table name by N-2/N-3 and schema by N-1.
2. Each column: N-8 prefix, N-9 id, N-11..N-17 type and unit, N-19 enum, N-20 reserved word, N-23 spelling.
3. Width by 2.2; every `bigint` that is not a plain 64-bit id has its reason in the table document.
4. Constraint and index names by N-25..N-29.
5. Every source column is mapped or ignored with a reason (`_format.md`).
6. Original names in mapping and `COMMENT` (N-24).

## User decisions that refine this standard

- **Column names are fully written English words** (no abbreviations such as `cd`, `qty`, `req`); the Rise name stays in the mapping and in a column COMMENT (K53; project-wide by ruling P57).
- **Minutes** (K60): durations end in `_minutes` with `unit = "minutes"`; singular `_minute`/`_hour` are clock components without a unit.
- **Skill tables keep the Rise table names** (`magic`, `magic_type_1` … `magic_type_9`, `magic_type_18`, `magic_trigger`) instead of descriptive names (K53). Whether other groups keep Rise table names is asked per group.
- **`item_id` always means the full item number** (the number used on the wire, in shops, quests and drops), owned by the ITEMEXT-based item table; the ITEMBASE key is named `item_base_id` (controller ruling P54, from groups 14b, 14d and 14e).
- **Quests are referenced by the integer `quest_id` of the quest mapping table** (K50).
- **Operator values live in separate tables** (overrides, drop groups, chances) that the import never touches (K51, K52); companion settings of an imported table are named `<parent>_server_setting`, keyed like the parent, kind `server_owned`, without a foreign key to the parent (K52, K69).
