# `game.hunting_race_score` — the score of a player in a weekly hunting race

Mapping: [`../mapping/hunting_race_score.toml`](../mapping/hunting_race_score.toml). Rules and tests: the pure parts of Phase 7 Task 31.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 31 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (new (K233 (1))); migration game/0352_hunting_race_score.sql |
| Extractor | none |
| Rows | one per player with a counted kill and race |
| Depends on | game.event_run, game.character |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_run_id` | — | bigint | the race (foreign key) | — | — | no | guessed | server: new |
| `character_id` | — | bigint | the player (foreign key) | — | — | no | guessed | server: new |
| `points` | — | bigint | 840 a kill, divided equally among the members of a party | — | — | no | guessed | server: new |
| `reached_at` | — | timestamptz | time of the last counted kill; at equal points the earlier one is ahead | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_run_id` | server: new |
| `character_id` | server: new |
| `points` | server: new |
| `reached_at` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `hunting_race_score_pkey` | `(event_run_id, character_id)` | |
| Foreign key | `hunting_race_score_event_run_id_fkey` | `(event_run_id)` -> `game.event_run(event_run_id)` ON DELETE RESTRICT | |
| Foreign key | `hunting_race_score_character_id_fkey` | `(character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `hunting_race_score_points_check` | `points > 0` | |
| Index | `hunting_race_score_character_id_idx` | `(character_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Written once a minute, changed rows only, all in one statement | never per kill (K171); a crash costs the last minute at most | K171 |
| 2 | Not the tables of the client's race | `game.character_collection_race` and its counters hang on a scenario with monsters by number and party size; this race counts every fitting monster | K233 (1) |
| 3 | Prizes need no table | they are placement rows of `content.event_completion_reward`; the claim is `game.character_event_reward` | K69, K229 (4) |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
