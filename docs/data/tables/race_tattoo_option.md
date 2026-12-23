# `content.race_tattoo_option` — choosable head tattoos per race (character creation)

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/race_tattoo_option.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 16 DataTable rows -> 162 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Character/DT_TattooImageInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `TattooImageInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Creation rules | `character-creation-rules.json` `appearance.TattoImageIdxHead` | 255 = no tattoo, else index into this list | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `race` | `_row` | smallint | race | — | ClassRace | no | verified | row key; equals CharacterRace (key_field) |
| `position` | `_index` | integer | index the client sends as TattoImageIdxHead | — | — | no | verified | 0-based position = TattoImageIdxHead; 255 means no tattoo and has no row |
| `base_color_image` | `BaseColor_Image` | text | tattoo texture | — | — | no | verified | soft object path of the tattoo texture; 160 distinct in 162 rows (two races share a texture), so the position, not the texture, is the key |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `race_tattoo_option_pkey` | `(race, position)` | 162 rows, 162 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Only the base colour texture is kept to identify the option; the icon and render textures are dropped. | data | DataTable, SDK |
| 2 | Race 1 has no row in the source. | data | DataTable, SDK |
| 3 | Two races share one texture (160 distinct in 162 rows): the key is the position, not the texture. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (0, 10) exists, (2, 10) does not.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
