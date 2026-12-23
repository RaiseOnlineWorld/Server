# `content.collection_race_scenario` — collection race scenarios (server-side definitions created by an operator)

Mapping: `docs/data/mapping/collection_race_scenario.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K67) |
| Extractor | none (not imported) |
| Rows | written by the server / admin panel |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `CollectionRacePlusScenario` (`MMOGameState.ActiveCollectionRace`) | all columns | verified |
| Client data | none: scenarios exist only on the server (CreatedBy, CreatedAt) | | — |

### 1b. Inspiration (HDKO, K40)

HDKO `collection_race_*` tables have a similar idea; not used, the SDK struct defines the columns.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `scenario_id` | `ID` | integer | key; sent to the client as ScenarioId | — | — | no | verified |  |
| `title` | `Title` | text |  | — | — | no | verified |  |
| `duration_seconds` | `DurationSec` | integer |  | sec | — | no | verified |  |
| `maximum_completions` | `MaxCompletions` | integer | completions allowed for the whole server during one run | — | — | no | verified |  |
| `per_user_limit` | `PerUserLimit` | integer | completions allowed per character during one run | — | — | no | verified |  |
| `is_completion_notice` | `CompletionNotice` | boolean | announce a completion | — | — | no | verified |  |
| `count_per_completion` | `CountPerCompletion` | integer |  | — | — | no | verified |  |
| `minimum_level` | `MinLevel` | integer |  | — | — | no | verified |  |
| `maximum_level` | `MaxLevel` | integer |  | — | — | no | verified |  |
| `minimum_awake_level` | `MinAwakeLevel` | integer |  | — | — | no | verified |  |
| `maximum_awake_level` | `MaxAwakeLevel` | integer |  | — | — | no | verified |  |
| `minimum_game_master_level` | `MinGMLevel` | integer |  | — | — | no | guessed | SDK int32 MinGMLevel; probably the authority range allowed to take part; not traced |
| `maximum_game_master_level` | `MaxGMLevel` | integer |  | — | — | no | guessed | as minimum_game_master_level |
| `minimum_gear_score` | `MinGearScore` | integer |  | — | — | no | verified |  |
| `maximum_gear_score` | `MaxGearScore` | integer |  | — | — | no | verified |  |
| `created_by` | `CreatedBy` | integer |  | — | — | no | guessed | SDK int32; guessed operator or account id of the author |
| `created_at` | `CreatedAt` | timestamptz | DateTime in Rise (N-12) | — | — | no | verified |  |
| `updated_at` | `UpdatedAt` | timestamptz |  | — | — | no | verified |  |

### 2a. Guessed columns

- `minimum_game_master_level`: SDK int32 MinGMLevel; probably the authority range allowed to take part; not traced
- `maximum_game_master_level`: as minimum_game_master_level
- `created_by`: SDK int32; guessed operator or account id of the author

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `collection_race_scenario_pkey` | `(scenario_id)` | |
| Check | `collection_race_scenario_level_check` | `minimum_level <= maximum_level` | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `server_owned`: rows are written by the admin panel; no row exists in the client (K46: data entered later with approval). | evidence above | SDK, RPC list |
| 2 | The rule lists of the scenario (KillRules with targets per party size, ConsumeRules, GatherRules, FishRules, RewardRules with item pools, ReqProfessions) become six child tables in Phase 7; listed in the classification document. | evidence above | SDK, RPC list |
| 3 | `DT_CollectionRaceInfo` (content.collection_race) references the older `CollectionRaceAsset`; the live client state (`MMOGameState`, `MMO_Native_Player`) uses this "Plus" scenario system. Both are kept until observation shows which one the official server runs. | evidence above | SDK, RPC list |

**Logout, crash, misuse:** Content, no player data.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of MinGMLevel / MaxGMLevel and CreatedBy. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Constraints:** a second grant or completion for the same key is rejected by the primary key or check.
