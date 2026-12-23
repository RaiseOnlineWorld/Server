# `content.dungeon_difficulty` — level range per difficulty of a dungeon

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/dungeon_difficulty.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 38 elements -> 38 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Dungeon/DT_DungeonInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `DungeonsInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `^ZoneMainPort` | integer | dungeon | — | — | no | verified |  |
| `difficulty` | `_index` | smallint | difficulty (position in LevelDungeon) | — | EDungeonDifficulty | no | guessed | position in LevelDungeon; 4 entries for most dungeons, 5 for the clan dungeons; read as EDungeonDifficulty (0 normal, 1 hard, 2 hell, 3 death, 4 heroes) because the feature texts come in the order Easy, Hard, Hell, Death; not traced in client code |
| `level_range` | `_value` | text | allowed character levels or NOT ACTIVE | — | — | no | verified | verbatim: 'min-max' (e.g. 55-85) or 'NOT ACTIVE' (4 rows); consumers parse min-max, NOT ACTIVE = closed, anything else is a load error (dungeon_difficulty.md) |

### 2a. Guessed columns

- `difficulty`: position in LevelDungeon; 4 entries for most dungeons, 5 for the clan dungeons; read as EDungeonDifficulty (0 normal, 1 hard, 2 hell, 3 death, 4 heroes) because the feature texts come in the order Easy, Hard, Hell, Death; not traced in client code

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dungeon_difficulty_pkey` | `(zone_id, difficulty)` | 38 distinct |
| Foreign key | `dungeon_difficulty_zone_id_fkey` | -> `content.dungeon(zone_id)` | 0 violations |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `LevelDungeon` text kept verbatim. Consumers (server content loader, 14h) parse it at load: `^(\d+)-(\d+)$` gives minimum and maximum level; the exact text `NOT ACTIVE` means the difficulty is closed (registration refused); any other text is a load error naming the row, so a client patch with a new form is reviewed instead of guessed. All 38 values today are one of the two forms. Splitting into two integer columns would need a rule the extractor does not have. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Position -> EDungeonDifficulty is guessed (see column). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (15000, 0): '55-85'.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
