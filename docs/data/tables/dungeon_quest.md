# `content.dungeon_quest` — quests linked to a dungeon

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/dungeon_quest.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 10 elements -> 10 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Dungeon/DT_DungeonInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `DungeonsInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| 14d | `content.quest_map` | quest_id for the asset path (K50) | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `^ZoneMainPort` | integer | dungeon | — | — | no | verified |  |
| `position` | `_index` | integer | order | — | — | no | verified |  |
| `quest_id` | `_value` | integer | linked quest | — | — | no | verified | asset path resolved through content.quest_map (K50, the id_map key proposed by 14d for Task 13c); the two paths (EarthWorm, BigTail) exist among the pak quests |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dungeon_quest_pkey` | `(zone_id, position)` | 10 distinct |
| Foreign key | `dungeon_quest_zone_id_fkey` | -> `content.dungeon(zone_id)` | 0 violations |
| Foreign key | `dungeon_quest_quest_id_fkey` | -> `content.quest_map(quest_id)` | both paths resolve |
| Index | `dungeon_quest_quest_id_fk_idx` | `(quest_id)` | covering index of the foreign key (K109; content 0015) |

No other index besides the covering index of a foreign key (K109): content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Uses the integer `quest_id` through `id_map` (K50, the column key 14d proposes for Task 13c). | data | DataTable, SDK |
| 2 | The same two quests (EarthWorm, BigTail) are attached to 5 dungeons: looks like test data; kept (K33). | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Purpose of `DungeonQuest` (test values?). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (15000, 0): EarthWorm.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
