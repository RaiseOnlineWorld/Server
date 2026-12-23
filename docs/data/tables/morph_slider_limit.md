# `content.morph_slider_limit` — minimum and maximum of every face and body slider (MorfArray validation)

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/morph_slider_limit.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 2 tables x 112 rows -> 224 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Character/DT_MorphSliderGroupDB_00` (one record per path, P66) | rows | verified |
| SDK struct | `MorpshSliderGroup` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Character/DT_MorphSliderGroupDB_01` (one record per path, P66) | rows | verified |
| SDK struct | `MorpshSliderGroup` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Enum | `EMorfKey` (123 members), `EMorphSlider` in the SDK dump | byte position, slider id | verified |
| Creation rules | `character-creation-rules.json` `appearance.MorfArray` | byte = trunc(slider * 10) as int8; both tables quoted per key | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `morph_table` | `_table` | text | which of the two bound sets | — | — | no | verified | DT_MorphSliderGroupDB_00 or DT_MorphSliderGroupDB_01; which races use which set is open (table document 5) |
| `morph_key` | `_row` | text | slider key (EMorfKey name) | — | — | no | verified | row key, an EMorfKey member name |
| `morph_index` | `_row_enum` | smallint | byte position in MorfArray | — | EMorfKey | no | verified | integer value of the EMorfKey member = byte position in MorfArray (0..122) |
| `morph_slider` | `MorphSlider` | smallint | EMorphSlider value of the row | — | EMorphSlider | no | guessed | EnumProperty (uint8) in the SDK; differs from the row key in 109 of 112 rows of each table (27 rows say Abdomen_Depth), so its use is unknown |
| `minimum_value` | `MinValue` | real | lowest slider value | — | — | no | verified | slider minimum (float); MorfArray stores trunc(slider * 10) as int8 |
| `maximum_value` | `MaxValue` | real | highest slider value | — | — | no | verified |  |
| `default_value` | `DefauldValue` | real | default slider value | — | — | no | verified | source misspelled (N-23); 0.0 in every row |
| `is_active` | `Status` | boolean | Status flag of the slider | — | — | no | guessed | SDK bool Status; false for 26 (_00) and 27 (_01) rows; meaning (slider shown or bound enforced) not traced in the client |

### 2a. Guessed columns

- `morph_slider`: EnumProperty (uint8) in the SDK; differs from the row key in 109 of 112 rows of each table (27 rows say Abdomen_Depth), so its use is unknown
- `is_active`: SDK bool Status; false for 26 (_00) and 27 (_01) rows; meaning (slider shown or bound enforced) not traced in the client

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `morph_slider_limit_pkey` | `(morph_table, morph_key)` | 224 rows, 224 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The two tables become one with `morph_table` (N-4: same struct, distinct members); values differ in 82 of 112 keys. | data | DataTable, SDK |
| 2 | `Groups` (creator tabs) is dropped as UI. | data | DataTable, SDK |
| 3 | 11 EMorfKey members (`Tip1`..`Tip10` and `_MAX`) have no row; bytes 112..122 of MorfArray have no limit in the client data. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Blocks the Phase 1 creation check.~~ The creation check uses the union of both sets (user decision K105, Task 20), so it no longer depends on this. Which set applies to which gender or race is unknown. Lead (guessed): `_00` = male, `_01` = female, because the client random-button tables match them (male random 64 of 100 keys equal to `_00`, female random 72 of 100 equal to `_01`). | nothing in Phase 0 | observation (K33) |
| 2 | 11 of the 123 MorfArray bytes (`Tip1`..`Tip10` and the `_MAX` slot) have no bounds anywhere. | nothing in Phase 0 | observation (K33) |
| 3 | ~~The random-button tables exceed the slider bounds; whether they exceed the union was not checked.~~ **Resolved (Phase 2 Task 38, G-P2-21):** they do (male random 25 keys, female random 12, `DT_MaleMorf` 18, the preset defaults of `DT_StrongFemale_RandomMorphSliderBaseDB` 9); the user widened the accepted union to them (2026-12-10, guessed): `content.morph_random_limit` | — | — |
| 4 | Meaning of `Status` and of `MorphSlider` (differs from the key in 109 of 112 rows). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key ('DT_MorphSliderGroupDB_00', 'Abdomen_Depth'): index 0, min -0.1, max 0.6.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
