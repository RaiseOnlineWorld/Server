# `content.profession_level` — experience range and rank name of every profession level

Mapping: [`../mapping/profession_level.toml`](../mapping/profession_level.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | MMOCraftInfoLevel.ExpLevel (CareerLevelUP) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | none |
| Rows | 900 -> 900 (18 careers x 50; Others has 40 levels in the pak but the client never loads it: not imported, open question) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client memory | `dump_ram_MMOCraftInfoLevel_ExpLevel.jsonl` (900 rows, two dumps byte-identical; Task 13b) | row data, decoded FName text | verified |
| Data asset | ExpLevel arrays of the 19 career assets (940 elements) | cross-check: the 900 RAM rows are equal in every number | verified |
| SDK struct | `CareerLevelUP : TableRowBase` {CraftLevel int32, MinXp int64, MaxXp int64, CraftingGroup FName} | types | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `profession_asset` | `_object (asset path)` | text | career asset (FK profession) | — | — | no | verified | 18 distinct, 0 NULL |
| `level` | `CraftLevel` | integer | profession level 1..50 | — | — | no | verified | 1 .. 50, 50 distinct, 0 NULL |
| `minimum_experience` | `MinXp` | bigint | lowest profession experience of the level (int64) | — | — | no | verified | 0 .. 274618001, 192 distinct, 0 NULL |
| `maximum_experience` | `MaxXp` | bigint | highest profession experience of the level (int64) | — | — | no | verified | 3000 .. 299988000, 195 distinct, 0 NULL |
| `crafting_group` | `CraftingGroup` | text | rank name of the level band: Çırak 1-10, Acemi 11-20, Usta 21-30, Profesyonel 31-40, Efsane 41-50 (FName) | — | — | no | verified | 5 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `_index` | array position = level - 1 in all 900 rows; redundant |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `profession_level_pkey` | (profession_asset, level) | 900 rows, 900 distinct keys (validated) |
| Foreign key | `profession_level_profession_asset_fkey` | profession_asset → content.profession(profession_asset) `ON DELETE RESTRICT` | 0 of 900 rows violate it |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Source = RAM rows, not the pak asset | the prototype exporter loses the non-ASCII FName `Çırak`; the RAM rows carry it correctly and equal the asset in all numbers | data |
| 2 | Four curves (191,202,000 / 101,451,000 / 299,988,000 / 224,991,000 total) | imported as they are, per profession (K33) | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Import the 40-level curve of `Others` from the pak (once the extractor decodes FNames)? | nothing today: no recipe or area uses Others | user (approval paper) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** (Mining, 1): minimum_experience 0, maximum_experience 3000, crafting_group Çırak; (WeaponSmithing, 50) maximum_experience 299,988,000.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
