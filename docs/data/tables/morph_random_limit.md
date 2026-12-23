# `content.morph_random_limit` — values of the character creator's random and preset buttons

Mapping: `docs/data/mapping/morph_random_limit.toml`. Companion of `content.morph_slider_limit`
(the slider bounds); together they give the bytes a creation request may carry in `MorfArray`
(K105 as widened by the user's G-P2-21 answer, 2026-12-10).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g (added by Phase 2 Task 38) |
| Table status | guessed (which button reads which table, and whether the client clamps a rolled value to the slider bounds, is not traced) |
| Approval | 2026-12-10 (K46; user, 2026-12-10, via AskUserQuestion; `docs/data/tables/_approvals.md`), after the user's G-P2-21 answer (widen the accepted morph union, guessed) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md) |
| Rows | 4 tables: 100 + 100 + 112 + 112 = 424 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Character/DT_Male_RandomMorphSliderBaseDB` (100 rows), `DT_Female_RandomMorphSliderBaseDB` (100), `DT_StrongFemale_RandomMorphSliderBaseDB` (112), `DT_MaleMorf` (112) | rows | verified |
| SDK struct | `MorpshSliderValueBaseDT` (`MorphSlider`, `MaxValue`, `MinValue`, `DefaultValue`) | field types | verified |
| Widget | `/Game/UI/CharacterCreatorUmg/UI/UMG_MorphMain` imports all five creator tables (incl. the empty `DT_StrongMale_RandomMorphSliderBaseDB`) with `DT_MorphSliderGroupDB_00/_01`; buttons `BRandomMale`, `BRandomFemale`, `BStrongMale`, `BStrongFemale`; calls `RandomFloatInRange` | the tables are inputs of character creation | verified (imports and names); which button reads which table: not traced |
| Enum | `EMorfKey`, `EMorphSlider` in the SDK dump | byte position, slider id | verified |

`DT_StrongMale_RandomMorphSliderBaseDB` has no rows (not listed in the mapping; a patch that fills it
needs a mapping change, the import check names the path).

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `morph_table` | `_table` | text | which creator table | — | — | no | verified | one of the four table names |
| `morph_key` | `_row` | text | slider key (EMorfKey name) | — | — | no | verified | row key |
| `morph_index` | `_row_enum` | smallint | byte position in MorfArray | — | EMorfKey | no | verified | 0..111 |
| `morph_slider` | `MorphSlider` | smallint | EMorphSlider value of the row | — | EMorphSlider | no | guessed | use unknown, as in `morph_slider_limit` |
| `minimum_value` | `MinValue` | real | lowest value the random button rolls | — | — | no | verified | |
| `maximum_value` | `MaxValue` | real | highest value the random button rolls | — | — | no | verified | |
| `default_value` | `DefaultValue` | real | value a preset button sets (guessed) | — | — | no | guessed | non-zero only in `DT_StrongFemale_RandomMorphSliderBaseDB` (28 rows) |

### 2a. Guessed columns

- `morph_slider`: use unknown.
- `default_value`: taken as the preset value (Min = Max = 0 in most rows of the preset table).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `morph_random_limit_pkey` | `(morph_table, morph_key)` | 424 rows, 424 distinct |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The creation check (`ro_content::creation`) accepts a `MorfArray` byte when it lies within the union, per position, of the slider bounds (`morph_slider_limit`, both sets) and of these tables' `trunc(min * 10)..=trunc(max * 10)` and `trunc(default * 10)` | a client using its own random or preset button must not be refused: the random tables exceed the bound union in 25 (male) and 12 (female) keys, `DT_MaleMorf` in 18, the preset defaults of `DT_StrongFemale_RandomMorphSliderBaseDB` in 9 (offline check, Task 38) | user answer G-P2-21 (widen), guessed |
| 2 | A separate table, not more rows of `morph_slider_limit` | another row struct (no `Status`, no `Groups`, `DefaultValue` spelled correctly) | data, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which button reads which table (`DT_MaleMorf` is imported by the creator widget, its button is not traced) and whether the client clamps a rolled value to the slider set's bounds before it stores the byte (then the widening is never needed, but harmless) | nothing | Blueprint RE of `UMG_MorphMain` (`GetValidValue`, `UpdateSlider`) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key ('DT_Male_RandomMorphSliderBaseDB', 'Body_Tone'): min -1.0, max 1.0.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Creation check:** with the real snapshot imported, the minimum and maximum byte (and the preset default) of every row of every creator table is accepted (`ro-content::creation_db`).
