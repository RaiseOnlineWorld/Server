# `game.king_election` — one election of a nation: its times and the elected king

Mapping: [`../mapping/king_election.toml`](../mapping/king_election.toml). Rules and tests: the pure parts of Phase 7 Task 36.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 36 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P21); migration game/0353_king_election.sql |
| Extractor | none |
| Rows | one per nation and month (K279: candidates on the 13th, votes on the 14th, the new king on the 15th) |
| Depends on | game.character |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `king_election_id` | — | bigint | key (identity) | — | — | no | guessed | server: new |
| `nation` | — | integer | the nation | — | Nation | no | guessed | server: new |
| `nomination_starts_at` | — | timestamptz | nominations begin | — | — | no | guessed | server: new |
| `voting_starts_at` | — | timestamptz | votes begin | — | — | no | guessed | server: new |
| `counting_starts_at` | — | timestamptz | the count begins | — | — | no | guessed | server: new |
| `reign_starts_at` | — | timestamptz | the new king reigns | — | — | no | guessed | server: new |
| `reign_ends_at` | — | timestamptz | the next king reigns | — | — | no | guessed | server: new |
| `elected_character_id` | — | bigint | the king (foreign key); NULL = open, or the throne is empty | — | — | yes | guessed | server: new |
| `closed_at` | — | timestamptz | when the count was stored; NULL = open | — | — | yes | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `king_election_id` | server: new |
| `nation` | server: new |
| `nomination_starts_at` | server: new |
| `voting_starts_at` | server: new |
| `counting_starts_at` | server: new |
| `reign_starts_at` | server: new |
| `reign_ends_at` | server: new |
| `elected_character_id` | server: new |
| `closed_at` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `king_election_pkey` | `(king_election_id)` | |
| Unique index | `king_election_open_nation_key` | `(nation) WHERE closed_at IS NULL` | one open election a nation |
| Foreign key | `king_election_elected_character_id_fkey` | `(elected_character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `king_election_nation_check` | `nation IN (1, 2)` | |
| Check | `king_election_times_check` | `nomination_starts_at < voting_starts_at AND voting_starts_at < counting_starts_at AND counting_starts_at <= reign_starts_at AND reign_starts_at < reign_ends_at` | |
| Check | `king_election_elected_check` | `elected_character_id IS NULL OR closed_at IS NOT NULL` | |
| Index | `king_election_elected_character_id_idx` | `(elected_character_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The times are stored, not calculated | a restart or a changed setting does not move a running election | design |
| 2 | The count is one transaction | king, closing, the next election and the title, on the condition `closed_at IS NULL`; the votes are read in it | Phase 7 plan Task 36 |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
