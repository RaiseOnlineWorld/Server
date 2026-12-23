# `content.npc_stat_value_status` — status and evidence of one value of content.npc_stat (per NPC and column)

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | verified |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned) |
| Rows | one row per filled npc_stat value |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| none | server: new | provenance (R-PROTO-10) | - |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `npc_id` | — | integer | npc_stat.npc_id | — | — | no | verified |  |
| `column_name` | — | text | npc_stat column the status belongs to (e.g. maximum_health) | — | — | no | verified |  |
| `value_status` | — | text | observed / operator / guessed | — | — | no | verified |  |
| `value_basis` | — | text | capture and frame, or who entered it and why | — | — | no | verified |  |
| `recorded_at` | — | timestamptz | when the value was recorded (UTC) | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_stat_value_status_pkey` | (npc_id, column_name) |  |
| Foreign key | `npc_stat_value_status_npc_id_fkey` | -> content.npc_stat(npc_id) ON DELETE RESTRICT |  |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Per-value status instead of one row status | a row mixes observed (level, maximum health from captures) and unknown or operator values; R-PROTO-10 needs the status of each value | data / SDK |

## 5. Open questions

none.

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** (7111, level, observed, Dorion capture InitNpcClinet NpcLevel 70); (70002, defense, observed, the middle of the P-DMG range 335 .. 352, K161) and 31 status rows for each of the 140 Phase 3 monsters of content 0035 … 0037 (`npc_stat.md` section 7).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
