# `game.collection_race_run` — race-specific state of a collection race run (the run itself is a game.event_run, K69)

Mapping: `docs/data/mapping/collection_race_run.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K67); event_run_id added by K69 |
| Extractor | none (not imported) |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `CollectionRacePlusEventState` in `PortalEventDetailsInfo`; `MMOGameState` fields `CollectionRacePlusEventSerial`, `CollectionRaceStart/ExpireUnixTimeUTC`, `bCollectionRaceActive`, `CollectionRacePlusCompletedTotal` | all columns | verified |

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_serial` | `EventSerial` | integer | key of one run (int32 in Rise; CollectionRacePlusEventSerial in MMOGameState) | — | — | no | verified |  |
| `event_run_id` | — | bigint | the generic run (foreign key to game.event_run, 14h, K69); unique: one race per run | — | — | no | verified |  |
| `scenario_id` | `ScenarioId` | integer | foreign key to content.collection_race_scenario | — | — | no | verified |  |
| `title` | `Title` | text | copy of the scenario title at the start (the client shows it) | — | — | no | verified |  |
| `completed_total` | `CompletedTotal` | integer | completions of all characters so far; checked against maximum_completions | — | — | no | verified |  |
| `maximum_completions` | `MaxCompletions` | integer | copy from the scenario at the start | — | — | no | verified |  |
| `per_user_limit` | `PerUserLimit` | integer | copy from the scenario at the start | — | — | no | verified |  |
| `count_per_completion` | `CountPerCompletion` | integer | copy from the scenario at the start | — | — | no | verified |  |

### 2a. Guessed columns

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `collection_race_run_pkey` | `(event_serial)` | Rise identifies the run by EventSerial; the character tables key on it |
| Unique | `collection_race_run_event_run_id_key` | `(event_run_id)` | one race per run |
| Foreign key | `collection_race_run_event_run_id_fkey` | -> `game.event_run(event_run_id)` ON DELETE RESTRICT | K69 (14h, game 0007, before this migration) |
| Foreign key | `collection_race_run_scenario_id_fkey` | -> `content.collection_race_scenario` ON DELETE RESTRICT | |
| Check | `collection_race_run_completed_total_check` | `completed_total >= 0` | |
| Index | `collection_race_run_scenario_id_fk_idx` | `(scenario_id)` | covering index of the foreign key (K109; game 0011) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | K69: every run is a `game.event_run` (14h); zone, start, end and active state (Rise MainZoneNumber, EventStart/ExpireUnixTimeUTC, bCollectionRaceActive) live there; this table keeps only the race-specific state. | evidence above | SDK, RPC list |
| 2 | Counters of the whole server are persisted so a restart during a run keeps `completed_total` (MaxCompletions must hold across restarts). | evidence above | SDK, RPC list |
| 3 | `maximum_completions`, `per_user_limit`, `count_per_completion` are copied at the start like Rise does (the event state carries them), so an operator edit does not change a running race. | evidence above | SDK, RPC list |

**Logout, crash, misuse:** completed_total is written with every completion (same transaction as the character row), so MaxCompletions cannot be exceeded after a crash.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Whether `event_serial` is a server-wide counter or the scenario id plus a sequence (observation). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Constraints:** a second grant or completion for the same key is rejected by the primary key or check.
