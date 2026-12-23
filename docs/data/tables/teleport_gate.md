# `content.teleport_gate` — teleport destinations with level range and gold cost

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/teleport_gate.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 25 -> 25 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Zone/DT_TeleportGateInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `GateTeleportInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Level actors | `PlayerTown_C` in the umaps (`character-creation-rules.json` startLocation evidence) | destination point by `GateName` = row key | observed |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `gate_name` | `_row` | text | destination name | — | — | no | verified | row key = Name = GateName of the PlayerTown actor in the level (destination point) |
| `minimum_level` | `MinLevel` | integer | lowest character level allowed | — | — | no | verified |  |
| `maximum_level` | `MaxLevel` | integer | highest character level allowed | — | — | no | verified |  |
| `zone_id` | `LevelNumber` | integer | zone number of the destination | — | — | no | verified | LevelNumber: zone number of the destination (7000 Dorion, 1000, 2000, ...); 0 for 15 villages and camps inside a zone. Checked reference to the server-owned content.zone_definition (14f): the loader and the import report check it; no database key (R-DATA-4), 0 means no own zone |
| `teleport_cost` | `TeleportCost` | bigint | gold the teleport costs | — | — | no | guessed | value verified (SDK int32); the currency (gold) is read from the teleport window and the clan Marketplace text, not from a client check |

### 2a. Guessed columns

- `teleport_cost`: value verified (SDK int32); the currency (gold) is read from the teleport window and the clan Marketplace text, not from a client check

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `teleport_gate_pkey` | `(gate_name)` | 25 distinct |
| Checked reference | none (no database key) | `zone_id` -> server-owned `content.zone_definition(zone_id)` (14f), checked by the loader and listed by the import report (R-DATA-4: an imported table must not depend on operator data); 0 = no own zone; `[[reference]]` with `none_value = 0`, `expected_violations = 0` (all ten zone numbers are in the 14f seed) | 15 rows have 0; 3500 and 17000 are not in QUEST_MANAGER.ZoneBaseNum; check against 14f when it exists |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `LevelNumber` -> `zone_id` (shared identifier); 0 kept as in the source. | data | DataTable, SDK |
| 2 | `PlayerTown` (destination actor) is asserted null: the DataTable cannot reference a level actor; the position is in the level file (14f). | data | DataTable, SDK |
| 3 | UI texts and images dropped. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Currency of `TeleportCost` (gold assumed from the window and the clan Marketplace text; status guessed). | nothing in Phase 0 | observation (K33) |
| 2 | 17000 is the zone of DarkValleyWAR here and the port of the dungeon Darkness Cavern in DT_DungeonInfoDB. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 'Dorion': 1..85, zone 7000, cost 10000.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
