# `content.race_appearance_option` — choosable skin colours, eye textures and hair styles per race (character creation)

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/race_appearance_option.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 17 DataTable rows; race 1 (Human_Warrior_Male, not creatable) has empty lists -> 632 rows (200 Skin_Color, 160 Eye_Texture, 136 Hair_Mesh, 136 Hair_Texture) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/SkinSystem/CharacterSkins/DT_CharacterSkinMaterial` (one record per path, P66) | rows | verified |
| SDK struct | `CharacterSkinMaterialRow` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Creation rules | `data/character-creation-rules.json` `appearance` | which request field indexes which list | verified (client bytecode quoted there) |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `race` | `_row` | smallint | race the list belongs to | — | ClassRace | no | verified | row key; the extractor checks it equals the enum value of Race (key_field); ClassRace is a ByteProperty |
| `option_list` | `_array` | text | which creator list | — | — | no | verified | Rise struct member the option comes from: Skin_Color, Eye_Texture, Hair_Mesh, Hair_Texture |
| `position` | `_index` | integer | index the client sends in create-character | — | — | no | verified | 0-based position in the list = the index the client sends (SkinColorIndex, EyeIndex, HairIndex) |
| `color_red` | `R` | real | red of the skin colour (linear) | — | — | yes | verified | LinearColor.R (float); only for Skin_Color |
| `color_green` | `G` | real | green | — | — | yes | verified | LinearColor.G |
| `color_blue` | `B` | real | blue | — | — | yes | verified | LinearColor.B |
| `color_alpha` | `A` | real | alpha (1.0 everywhere) | — | — | yes | verified | LinearColor.A |
| `asset_path` | `_value` | text | texture or mesh of the option | — | — | yes | verified | soft object path of the texture or mesh; only for Eye_Texture, Hair_Mesh, Hair_Texture |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `race_appearance_option_pkey` | `(race, option_list, position)` | 632 rows, 632 distinct |
| Check | none | | the counts per race and list are what create-character validates: `SkinColorIndex < count(Skin_Color)`, `EyeIndex < count(Eye_Texture)`, `HairIndex < count(Hair_Mesh)` (rules file) |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One table for the four lists of one Rise row: the server needs only "does index n exist for race r and list l"; the list name is kept verbatim in `option_list`. | data | DataTable, SDK |
| 2 | `Hex` is not imported: the SDK struct `LinearColor` has only R, G, B, A; CUE4Parse computes `Hex`. | data | DataTable, SDK |
| 3 | Meshes, materials and templates are dropped (rendering); `Template_Hair_Mesh` and `Templates_Tattoo_Idx` are asserted empty. | data | DataTable, SDK |
| 4 | Counts agree with `character-creation-rules.json` for all 16 creatable races (14a). | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | `Hair_Mesh` has 8 or 9 entries, `Hair_Texture` the same; the rules file says the stored index must exist in `Hair_Mesh`. Kept both. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (0, 'Skin_Color', 0): R = G = B = 0.590619, A = 1.0.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
