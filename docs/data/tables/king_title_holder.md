# `game.king_title_holder` — who holds a title of the king

Mapping: [`../mapping/king_title_holder.toml`](../mapping/king_title_holder.toml). Titles: [`king_title`](king_title.md). Rules: `crates/ro-game/src/world/ranking/title.rs`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 26 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K240 (1); P15 of the Phase 7 plan, there named `game.king_title`); migration `migrations/game/0380_king_title.sql`; the columns `note` and `note_written_at` approved 2026-12-25 (K331), migration `migrations/game/0545_king_note.sql` |
| Extractor | none |
| Rows | at most 16 per nation |
| Depends on | content.king_title, game.character |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `KingTitleOwnerInfo` | one character per title and nation | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `nation` | — | integer | The nation | — | Nation | no | guessed | server: new |
| `title_id` | — | smallint | The title | — | — | no | guessed | server: new |
| `character_id` | — | bigint | Who holds it | — | — | no | guessed | server: new |
| `assigned_by_character_id` | — | bigint | The king who gave it; NULL = the election or an operator | — | — | yes | guessed | server: new |
| `assigned_at` | — | timestamptz | When | — | — | no | guessed | server: new |
| `note` | — | text | The king's own note, shown as `lunaskar_note` / `protean_note` of the kingdom window; only on the king's row (title 1); 1 to 255 characters | — | — | yes | guessed | server: new (K325, K331; migration `game/0545_king_note.sql`) |
| `note_written_at` | — | timestamptz | When the king wrote it; NULL exactly when there is no note | — | — | yes | guessed | server: new (K325, K331) |

### 2a. Guessed columns

All.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `king_title_holder_pkey` | `(nation, title_id)` | one holder per title |
| Unique | `king_title_holder_character_id_key` | `(character_id)` | one title per character |
| Foreign key | `king_title_holder_title_id_fkey` | `(title_id)` → `content.king_title(title_id)` ON DELETE RESTRICT | |
| Foreign key | `king_title_holder_character_id_fkey` | `(character_id)` → `game.character(character_id)` ON DELETE RESTRICT | |
| Foreign key | `king_title_holder_assigned_by_character_id_fkey` | `(assigned_by_character_id)` → `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `king_title_holder_nation_check` | `nation IN (1, 2)` | |
| Check | `king_title_holder_note_check` | `note IS NULL OR char_length(note) BETWEEN 1 AND 255` | as the candidate's note (K258 (1)) |
| Check | `king_title_holder_note_title_check` | `note IS NULL OR title_id = 1` | only the king writes one |
| Check | `king_title_holder_note_written_at_check` | `(note IS NULL) = (note_written_at IS NULL)` | |
| Index | `king_title_holder_title_id_idx` | `(title_id)` | covers the foreign key (K109) |
| Index | `king_title_holder_assigned_by_character_id_idx` | `(assigned_by_character_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A row is deleted when the title is taken; no history | the log line names who, what and whom | K171 |
| 2 | The row of a deleted character or one of another nation counts as gone: it is not loaded, and the next assignment removes it | a character is deleted by the login API, which knows nothing of titles | server: new |
| 3 | At the end of a reign all titles of the nation fall, in the transaction that counts the votes | guessed | Phase 7 plan, Task 26 |
| 4 | The king writes a note of his own with the window's `applicant_note` while he reigns and is no candidate of an open election (guessed); a new king starts without one, as the count writes his row anew | K325, K331 | user 2026-12-25 |

## 5. Open questions

None.

## 6. Verification

`ro-import::sign_in_tables` (columns, comments, keys, checks, indexes), `ro-db::event_rooms` (`king_titles.rs`).
