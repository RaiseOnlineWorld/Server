# `content.awake_level_required_item` — items and currencies an awake level upgrade costs

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/awake_level_required_item.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 160 elements -> 160 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Gameplay/DT_PlayerAwakening` (one record per path, P66) | rows | verified |
| SDK struct | `CharacterAwakeLevelDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `awake_level` | `^CharacterAwakeData.AwakeCharacterLevel` | integer | awake level | — | — | no | verified |  |
| `position` | `_index` | integer | order | — | — | no | verified |  |
| `item_id` | `ItemNum` | integer | required item (also Coin, EXP, Battle Point, Action Point pseudo items) | — | — | no | verified | content.item(item_id); 8 distinct, all exist (900000000 Coin, 900001000 EXP, 900002000 Battle Point, 900004000 Action Point, ...) |
| `amount` | `Amount` | bigint | amount required | — | — | no | verified | int32 in the SDK; bigint by N-16 because it holds gold (item Coin, up to 300,000,000) and experience |
| `duration` | `Duration` | integer | Duration field of NeedItemInfo | — | — | no | guessed | SDK int32; 1 in all 160 rows; same field name as the item Duration of other Rise reward structs |

### 2a. Guessed columns

- `duration`: SDK int32; 1 in all 160 rows; same field name as the item Duration of other Rise reward structs

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `awake_level_required_item_pkey` | `(awake_level, position)` | 160 distinct |
| Foreign key | `awake_level_required_item_awake_level_fkey` | -> `content.awake_level` | 0 violations |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)` (14b); `[[reference]]` with `expected_violations = 0`, measured against the imported content.item (the pseudo items 900000000.. exist there) | 0 violations against the dump item tables |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `amount` bigint (N-16): the Coin item 900000000 carries gold up to 300,000,000. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | `duration` is 1 in every row. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (1, 0): item 900000000, amount 50000000.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
