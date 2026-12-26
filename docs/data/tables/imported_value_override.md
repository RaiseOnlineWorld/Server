# `content.imported_value_override` — values a GM changed against the imported ones

Mapping: [`../mapping/imported_value_override.toml`](../mapping/imported_value_override.toml). The history of the changes: [`content_edit.md`](content_edit.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 8, Task 22c |
| Table status | guessed (our own table) |
| Approval | approved 2026-12-22 (K234 (2); `_approvals.md`); migration content/0400 |
| Extractor | none; no import writes it (K52) |
| Rows | none at install; one per changed value |

## 1. Sources

### 1a. Base sources (Rise)

none. The GM's panel and its records: [`re-gm.md`](../../phase-8/re-gm.md), RE8-8.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `override_id` | — | bigint | row number | — | — | no | guessed | identity |
| `table_name` | — | text | a table of the `content` schema | — | — | no | guessed | only those of `EditTable` |
| `row_key` | — | jsonb | the key columns and their values, `{"item_id": 110010041}` | — | — | no | guessed | jsonb compares without regard to the order of the keys |
| `column_name` | — | text | the column | — | — | no | guessed | only those of `EditTable::columns` |
| `value` | — | jsonb | the value in force | that of the column | — | no | guessed | a number |
| `is_enabled` | — | boolean | false = taken back, the imported value applies | — | — | no | guessed | the row stays, so the next edit updates it |
| `changed_by_account_id` | — | bigint | the GM of the last change | — | — | no | guessed | no foreign key: content never points at game |
| `updated_at` | — | timestamptz | the last change | — | — | no | guessed | injected clock |

### 2a. Guessed columns

All, as a table of our own.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `imported_value_override_pkey` | `(override_id)` | — |
| Unique | `imported_value_override_cell_key` | `(table_name, row_key, column_name)` | one override of a value |
| Checks | `imported_value_override_row_key_check`, `imported_value_override_value_check` | an object, a number | — |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The loader lays the values over the rows it reads, before it converts and checks them | an edited value passes the same rules as an imported one | `ro_content::overrides` |
| 2 | An edit is committed only after a full load over it succeeded | a bad edit changes nothing | the same |
| 3 | The monsters' values (`npc_stat`) are changed here too, although the table is our own | its rows are observed values with a status each, and migrations add to them | the same |
| 4 | The drop tables are not: an edit writes their own rows | they are the operator's (K51) | the same |
| 5 | A column that says what a row is (kind, slot, class, stacking, effect type) cannot be changed | items that exist were made under the old value | the same |
| 6 | At every load, an override that no longer fits or that breaks a rule is set aside and reported; the server starts. Of two that only break a rule together the later one goes | a new client build may drop a row or change a value beside it | `ro_content::overrides`, `load/edits.rs` |

`premium_type_override`, `premium_exp_override` and `quest_rule_override` stay: they hold decisions of the user, not edits of a GM.

## 5. Open questions

none

## 6. Verification

Unit tests of `ro_content::overrides`; `crates/ro-content/tests/phase3_npc_magic/edits.rs` (every column, a rule, an import), `tests/load.rs` (`an_edit_survives_the_next_import`); `crates/ro-db/tests/phase8_tables.rs`; mapping vs migration: `ro-import check-mappings`.
