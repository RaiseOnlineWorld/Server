# `game.king_candidate` — who stands for king, and for which clan

Mapping: [`../mapping/king_candidate.toml`](../mapping/king_candidate.toml). Rules and tests: the pure parts of Phase 7 Task 36.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 36 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P22); migration game/0353_king_election.sql. Column `note` approved 2026-12-23 (K258 (1)); migration game/0354_king_candidate_note.sql |
| Extractor | none |
| Rows | one per clan and election at most |
| Depends on | game.king_election, game.character |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `king_election_id` | — | bigint | the election (foreign key) | — | — | no | guessed | server: new |
| `character_id` | — | bigint | the candidate (foreign key) | — | — | no | guessed | server: new |
| `clan_id` | — | integer | the clan behind the candidate | — | — | no | guessed | server: new |
| `nominated_by_character_id` | — | bigint | the leader who named them (foreign key) | — | — | no | guessed | server: new |
| `created_at` | — | timestamptz | when | — | — | no | guessed | server: new |
| `note` | — | text | the candidate's note, shown in the list of the kingdom window (`note`); written by the leader with the nomination (`join`), changed by the candidate until the count (`applicant_note`); a muted player writes none | — | — | yes | guessed | server: new (K258 (1)); at most 255 characters (guessed: a chat line), never empty |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `king_election_id` | server: new |
| `character_id` | server: new |
| `clan_id` | server: new |
| `nominated_by_character_id` | server: new |
| `created_at` | server: new |
| `note` | server: new (K258 (1)); its length is ours |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `king_candidate_pkey` | `(king_election_id, character_id)` | |
| Unique | `king_candidate_king_election_id_clan_id_key` | `(king_election_id, clan_id)` | |
| Foreign key | `king_candidate_king_election_id_fkey` | `(king_election_id)` -> `game.king_election(king_election_id)` ON DELETE RESTRICT | |
| Foreign key | `king_candidate_character_id_fkey` | `(character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Foreign key | `king_candidate_nominated_by_character_id_fkey` | `(nominated_by_character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `king_candidate_note_check` | `note IS NULL OR char_length(note) BETWEEN 1 AND 255` | K258 (1): limited length; one form for no note |
| Index | `king_candidate_character_id_idx` | `(character_id)` | covers the foreign key (K109) |
| Index | `king_candidate_nominated_by_character_id_idx` | `(nominated_by_character_id)` | covers the foreign key (K109) |
| Checked reference | none (no database key) | `clan_id` -> `game.clan` (Phase 6): no foreign key, so that a clan can be dissolved while its candidate stands | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One candidate a clan | the unique rule decides, not a counter in memory | Phase 7 plan P22 |
| 2 | The note is kept (K258 (1)) | the client's window sends it with `join` and `applicant_note` and shows it in the list; a muted writer's note is not stored (the nomination itself goes through), and a muted candidate cannot change it | user 2026-12-23 |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
