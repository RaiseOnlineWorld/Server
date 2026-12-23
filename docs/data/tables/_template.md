# `<schema>.<table>` — <one-line purpose>

Copy this file to `docs/data/tables/<table>.md` and fill every section; delete the hints in italics. Names follow `docs/data/naming-standard.md`; the machine-readable mapping is `docs/data/mapping/<table>.toml` (`docs/data/mapping/_format.md`). Base source is Rise, HDKO is inspiration only (K40, R-DATA-6).

| Field | Value |
|---|---|
| Kind | imported / server_owned / schema_only / dynamic |
| Task group | 14a … 14g |
| Table status | *weakest status of the columns and source blocks: verified / observed / guessed* |
| Approval | *date and wording in `docs/data/tables/_approvals.md`* |
| Extractor | *name of the `ro-import` extractor (mapping `[[source]] extractor`), its input, its dropped-path list; `none` for plain JSONL* |
| Rows | *source rows → expected DB rows (and why they differ, e.g. duplicates)* |

## 1. Sources

### 1a. Base sources (Rise)

*One row per source actually used. Delete unused rows; do not leave empty ones.*

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `<TABLE>` | declared columns and types | verified |
| Live RAM rows | `live_ram_<TABLE>.jsonl` (N rows, M keys) | row data | verified |
| Partial cache | `pcache_<TABLE>.jsonl` | rows missing from RAM | observed |
| SDK struct | `<Struct> : TableRowBase` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | shape, `FString` numbers | verified |
| DataTable / MonsterInfoDb | `pak_mmo_datatables.jsonl` path / `monster-info.jsonl` | rows | verified |
| pcap | capture id, frame numbers | wire values, units | observed |
| Enum | `catalog/enums/<file>.toml`: `<EnumName>` | discrete values | verified |

*Which source wins when two disagree: `docs/brainstorm/authoritative-source-map.md`; say it here.*

### 1b. Inspiration (HDKO, K40)

*Only for server-side structure with no Rise counterpart. Everything taken from here is `guessed`. Write "none" if the table is fully Rise-defined.*

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `hdko_ref.<table>` | e.g. drop-group structure | — | guessed |

## 2. Columns

*One row per column of the table, in migration order. `Original` is the exact source key or schema column; `—` if the column is new. `Unit` is the mapping `unit` value (`percent_x1`, `basis_points`, `sec`, `ms`, `hours`, `unresolved`) or `—`. Source columns that are not imported are listed in 2b.*

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `<name>` | `<Original>` | integer | | — | — | no | verified | |

### 2a. Guessed columns

*Copy every row with status `guessed`; a table with none writes "none". These are the observation list (K33).*

### 2b. Source columns not imported

| Source column | In RAM file | In schema | Reason |
|---|---|---|---|
| `<Name>` | no | yes | *e.g. not loaded by the client, Turkish duplicate, unresolved meaning* |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `<table>_pkey` | `(<columns>)` | *proof of uniqueness: query and result; duplicates count and `duplicates` choice* |
| Foreign key | `<table>_<col>_fkey` | `→ content.<t>(<col>)` `ON DELETE RESTRICT` | |
| Index | `<table>_<cols>_idx` | | *query that needs it* |

## 4. Decisions

*Each decision: what, why, source. Include name choices that are not mechanical, width choices from naming standard 2.2, and every difference from KO or HDKO.*

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | | | |

## 5. Open questions

*Anything unresolved (column meaning, unit, enum, source conflict). An unresolved column is listed here and keeps `guessed` or is left out; it is never filled with an estimate (R-PROTO-10). Questions to the user go through AskUserQuestion (K43).*

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (imported kinds).
- **Sample row:** key `<hard-coded key>` equals the source row column by column (R-TEST).
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns` for the table.
- **Enum values:** every value of each enum column exists in the catalog enum.
