# `game.content_edit` — the history of the values a GM edits

The present values: [`imported_value_override.md`](imported_value_override.md), and the drop tables themselves.

| Field | Value |
|---|---|
| Kind | dynamic (server-written log, append-only) |
| Task group | Phase 8, Task 22c |
| Table status | guessed (our own table) |
| Approval | approved 2026-12-22 (K234 (2); `_approvals.md`), migration game/0451; the column `reason`: approved 2026-12-22 (K240 (2)), migration game/0452 |
| Extractor | none |
| Rows | none at install; one per changed value, undos included |

## 1. Sources

### 1a. Base sources (Rise)

none

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `content_edit_id` | — | bigint | row number; a later edit has a higher one | — | — | no | guessed | identity |
| `occurred_at` | — | timestamptz | server time | — | — | no | guessed | the same for all values of one form |
| `account_id` | — | bigint | the GM | — | — | no | guessed | FK `game.account` |
| `table_name`, `row_key`, `column_name` | — | text, jsonb, text | which value | — | — | no | guessed | as in the override table; `column_name` `*` = a whole row of an operator's drop table that a GM added, removed or put back (P9-289) |
| `old_value` | — | jsonb | the state before | that of the column | — | yes | guessed | SQL NULL = no override, the imported value applied; JSON `null` = the column was empty (a drop slot without a chance). For `*`: the whole row as `to_jsonb` gives it, SQL NULL = there was no row |
| `new_value` | — | jsonb | the state after | that of the column | — | yes | guessed | the same |
| `reverts_edit_id` | — | bigint | the edit this one takes back | — | — | yes | guessed | FK to itself |
| `reason` | — | text | why | — | — | no | guessed | 1 to 200 characters. The game's own GM window has no field for it, so an edit from there says "from the game window" |

### 2a. Guessed columns

All, as a table of our own.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `content_edit_pkey` | `(content_edit_id)` | — |
| Foreign keys | `content_edit_account_id_fkey`, `content_edit_reverts_edit_id_fkey` | `ON DELETE RESTRICT` | — |
| Checks | `content_edit_row_key_check`, `content_edit_value_check`, `content_edit_reason_check` | an object; the two values differ; a reason | — |
| Indexes | `content_edit_table_name_occurred_at_idx`, `content_edit_account_id_idx`, `content_edit_reverts_edit_id_idx` | — | the undo of everything after a time; the foreign keys |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The old state is "no override", not the imported number | an undo then follows an import that came in between | `overrides::undo_one` |
| 2 | An edit can be taken back alone only while it is the last one of its value | otherwise the later edit would vanish without a word | the same |
| 3 | The undo of everything after a time, or of one GM's edits, is one plan; a value that another GM changed afterwards stays and is reported | — | `overrides::undo_since` |
| 4 | The server role may only insert and read | — | `scripts/db/grants.sql` |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | May the table hold the reason? | migration game/0452 | the user |

## 6. Verification

Unit tests of `ro_content::overrides`; `crates/ro-db/tests/phase8_tables.rs`.
