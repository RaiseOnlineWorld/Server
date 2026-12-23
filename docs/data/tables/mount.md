# `content.mount` — mount speed per mount item

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/mount.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 48 -> 48 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Mount/DT_MountInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `MountInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| SDK struct | `MountInfoServerDT {Speed, ItemNum}` | the server-side form of this table | verified |
| Item tables | dump `ITEMEXT_*` | mount items, `Effect1` = mount skill | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `item_id` | `ItemNum` | integer | mount item | — | — | no | verified | mount item (content.item(item_id)); 48 of 48 exist in the item tables |
| `speed` | `Speed` | real | movement speed while mounted | unresolved | — | no | verified | SDK float; 900..1100; unit guessed UE units per second |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `mount_pkey` | `(item_id)` | 48 distinct |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)` (14b); `[[reference]]` with `expected_violations = 0` | 0 violations against the dump item tables |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Only the two fields of `MountInfoServerDT` become columns; visuals, display name, stars and `Status` (false in all rows) are dropped with reasons. | data | DataTable, SDK |
| 2 | The mount skill: item `Effect1` -> `magic_type_18` row of `action_type` 2 for 48 of 48. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of `speed` (900..1100); compare with the walk speed when the movement check is built (Phase 1/2). | answered by K98 (O-4): cm/s replacing the run base while mounted (guessed, docs/phase-1/guessed-values.md); loaded as `ro_content::MountTable`, used by the speed check (Task 36) | live read of `MaxWalkSpeed` while mounted |
| 2 | Meaning of `Status` (false everywhere). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 800450010: speed 900.0.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
