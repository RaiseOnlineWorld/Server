# `content.item_list` — item list of the Rise schema; its purpose is unknown

Mapping: [`../mapping/item_list.toml`](../mapping/item_list.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | schema_only |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 as an empty design (K56; `_approvals.md`) |
| Extractor | none |
| Rows | 0 (no source rows) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `ItemList` | declared columns and types | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_id` | `Num` | integer | Full item number | — | — | no | guessed |
| `name` | `Name` | text | Item name | — | — | yes | verified |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `item_id` | column name; same use of Num in ITEMEXT |

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `Grade` | meaning not resolved (column name only); not coded (R-PROTO-1) |
| `ItemBase` | meaning not resolved (column name only); not coded (R-PROTO-1) |
| `Status` | meaning not resolved (column name only); not coded (R-PROTO-1) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_list_pkey` | `(item_id)` | the source declares no key; one row per item is assumed |
| Foreign key | `item_list_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Kept as an empty table | Named in K27 and in the plan. Nothing in the client reads it | K27 |
| 2 | Only `item_id` and `name` are designed | The other three columns have no resolved meaning; they are added when one is found | R-PROTO-1 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What is it for? It may be a leftover of an editor | nothing | drop the table if no use has appeared by Phase 4 |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
