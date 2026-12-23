# `content.awake_level` — awake levels: experience to fill, active flag

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/awake_level.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 30 -> 30 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Gameplay/DT_PlayerAwakening` (one record per path, P66) | rows | verified |
| SDK struct | `CharacterAwakeLevelDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Duplicate | `GamePlay/DT_PlayerAwakening` | identical 30 rows; not imported | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `awake_level` | `CharacterAwakeData.AwakeCharacterLevel` | integer | awake level | — | — | no | verified | 1..30, unique |
| `awake_key` | `_row` | text | row key | — | — | no | verified | row key Awake_I .. Awake_XXX |
| `description` | `DescriptionText` | text | label | — | — | no | verified | FString label 'Awake Level n' |
| `main_character_level` | `CharacterAwakeData.MainCharacterLevel` | integer | character level required | — | — | no | verified | 85 in every row; character level the awake level needs |
| `need_maximum_experience` | `CharacterAwakeData.NeedMaxXP` | bigint | experience of this awake level | — | — | no | verified | int64 in the SDK; experience to fill this awake level (8,865,804,244 .. 813,141,370,606) |
| `is_active` | `CharacterAwakeData.IsActive` | boolean | level can be reached | — | — | no | verified | true for levels 1..10 |
| `is_reset_quest` | `CharacterAwakeData.IsResetQuest` | boolean | IsResetQuest flag | — | — | no | guessed | SDK bool; false in all 30 rows; effect not traced |

### 2a. Guessed columns

- `is_reset_quest`: SDK bool; false in all 30 rows; effect not traced

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `awake_level_pkey` | `(awake_level)` | 30 distinct |
| Unique | `awake_level_awake_key_key` | `(awake_key)` | 30 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `NeedMaxXP` -> `need_maximum_experience` (fully written, K53); bigint (int64, experience N-16). | data | DataTable, SDK |
| 2 | The `Gameplay` path is imported; the `GamePlay` path is the same table under another case. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Is `need_maximum_experience` the experience bar of the awake level~~ **Answered:** yes, the client's `InitMaxExpValue` reads it as the maximum of a level-85 character of that awake level (`formulas-progression-loot.md` §1.4, verified); the awakening (Phase 4 Task 27, `ro_game::awake`) asks for a full bar. What the official server does with the experience after an awakening is guessed (`docs/phase-3/guessed-values.md`, P4 T27). | – | – |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 1: need_maximum_experience 8865804244, active.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
