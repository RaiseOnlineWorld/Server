# `content.awake_level_bonus` — stat bonuses granted per awake level, for all classes or one class

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/awake_level_bonus.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 206 elements (levels 1..10 only) -> 206 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Gameplay/DT_PlayerAwakening` (one record per path, P66) | rows | verified |
| SDK struct | `CharacterAwakeLevelDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Enum | `ERuinType` (SDK dump) | bonus kinds | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `awake_level` | `^CharacterAwakeData.AwakeCharacterLevel` | integer | awake level | — | — | no | verified |  |
| `bonus_list` | `_array` | text | all classes or one class | — | — | no | verified | struct member path: CharacterAwakeData.BonusData (all classes) or CharacterAwakeData.WarriorBonusData / RogueBonusData / MageBonusData / PriestBonusData |
| `position` | `_index` | integer | order | — | — | no | verified |  |
| `bonus_type` | `BonusType` | smallint | bonus kind | — | ERuinType | no | verified | EnumProperty (uint8) |
| `bonus_value` | `BonusValue` | integer | bonus amount | — | — | no | verified | 1..50; unit depends on bonus_type (resistance, stat points, ...) |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `awake_level_bonus_pkey` | `(awake_level, bonus_list, position)` | 206 distinct |
| Foreign key | `awake_level_bonus_awake_level_fkey` | -> `content.awake_level` | 0 violations |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The five arrays become one table with `bonus_list` = the struct member path (N-4 style); no class mapping is invented. | data | DataTable, SDK |
| 2 | Whether the bonus of a level adds to the lower levels is a formula question for Phase 3, not a column. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Cumulative or not~~ **Answered:** not cumulative: the client's recalc step `0x145777DA0` adds the row of the current awake level only (`BonusData`, then the class list), at the row's character level (`formulas-progression-loot.md`, verified); ported in Phase 4 Task 27 (`ro_game::player::stats`, step 8). | – | – |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (1, 'CharacterAwakeData.BonusData', 0): FLAMERESISTANCE 10.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
