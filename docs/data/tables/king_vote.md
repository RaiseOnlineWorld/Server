# `game.king_vote` — the votes; one per account and election

Mapping: [`../mapping/king_vote.toml`](../mapping/king_vote.toml). Rules and tests: the pure parts of Phase 7 Task 36.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 36 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P23); migration game/0353_king_election.sql |
| Extractor | none |
| Rows | one per voting account and election |
| Depends on | game.king_election, game.account, game.character, game.king_candidate |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `king_election_id` | — | bigint | the election (foreign key) | — | — | no | guessed | server: new |
| `account_id` | — | bigint | the voting account (foreign key) | — | — | no | guessed | server: new |
| `voter_character_id` | — | bigint | the character that voted (foreign key) | — | — | no | guessed | server: new |
| `candidate_character_id` | — | bigint | the candidate (foreign key with the election) | — | — | no | guessed | server: new |
| `created_at` | — | timestamptz | when | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `king_election_id` | server: new |
| `account_id` | server: new |
| `voter_character_id` | server: new |
| `candidate_character_id` | server: new |
| `created_at` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `king_vote_pkey` | `(king_election_id, account_id)` | |
| Foreign key | `king_vote_king_election_id_fkey` | `(king_election_id)` -> `game.king_election(king_election_id)` ON DELETE RESTRICT | |
| Foreign key | `king_vote_account_id_fkey` | `(account_id)` -> `game.account(account_id)` ON DELETE RESTRICT | |
| Foreign key | `king_vote_voter_character_id_fkey` | `(voter_character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Foreign key | `king_vote_king_election_id_candidate_character_id_fkey` | `(king_election_id, candidate_character_id)` -> `game.king_candidate(king_election_id, character_id)` ON DELETE RESTRICT | |
| Index | `king_vote_account_id_idx` | `(account_id)` | covers the foreign key (K109) |
| Index | `king_vote_voter_character_id_idx` | `(voter_character_id)` | covers the foreign key (K109) |
| Index | `king_vote_king_election_id_candidate_character_id_idx` | `(king_election_id, candidate_character_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The key refuses the second vote | two requests at once cannot both be stored; if the user decides "one vote a character" (U14) the key becomes the character | Phase 7 plan P23 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | One vote an account or a character? | the key | user, U14 |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
