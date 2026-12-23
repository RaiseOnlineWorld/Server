# `game.character_collection_race` — a character's acceptance and completions in a collection race run

Mapping: `docs/data/mapping/character_collection_race.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K67) |
| Extractor | none (not imported) |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `CollectionRacePlusCurrentStatus` (member of `MMO_Native_Player`, the character pawn) | all columns | verified |
| RPC | `Server_CollectionRacePlusAcceptRequest`, `Server_CollectionRacePlusComplete`, `Server_CollectionRacePlusGetStatusAll` | accept, complete, status | verified |

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | Character (foreign key, 14a) | — | — | no | verified |  |
| `event_serial` | — | integer | Run (foreign key to game.collection_race_run); the status repeats ScenarioId and the run times, which are kept in the run | — | — | no | verified |  |
| `is_accepted` | `bAccepted` | boolean | the character accepted the race (Server_CollectionRacePlusAcceptRequest) | — | — | no | verified |  |
| `accepted_at` | `AcceptUnixTimeUTC` | timestamptz | Unix seconds UTC in Rise; NULL before acceptance | — | — | yes | verified |  |
| `completed_count` | `CompletedCount` | integer | completions of this character in the run; checked against per_user_limit (Server_CollectionRacePlusComplete) | — | — | no | verified |  |

### 2a. Guessed columns

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_collection_race_pkey` | `(character_id, event_serial)` | |
| Foreign key | `character_collection_race_character_id_fkey` | -> `game.character` ON DELETE RESTRICT | 14a |
| Foreign key | `character_collection_race_event_serial_fkey` | -> `game.collection_race_run` ON DELETE RESTRICT | |
| Check | `character_collection_race_completed_count_check` | `completed_count >= 0` | |
| Check | `character_collection_race_accepted_check` | `is_accepted = (accepted_at IS NOT NULL)` | |
| Index | `character_collection_race_event_serial_fk_idx` | `(event_serial)` | covering index of the foreign key (K109; game 0011) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Owner is the character: the status struct is a member of the character pawn, not of the account. | evidence above | SDK, RPC list |
| 2 | A completion increments `completed_count` and the run's `completed_total` in one transaction with the reward items, checked against `per_user_limit` and `maximum_completions` (a client sending Complete twice gets nothing the second time). | evidence above | SDK, RPC list |

**Logout, crash, misuse:** Progress is saved with the character; without it a relog would reset kills and allow repeated completions.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is progress kept across logout (assumed yes: the status has an accept time and is fetched by GetStatusAll after login). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Constraints:** a second grant or completion for the same key is rejected by the primary key or check.
