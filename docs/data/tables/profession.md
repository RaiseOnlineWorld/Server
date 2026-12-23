# `content.profession` — the professions (crafting and gathering careers)

Mapping: [`../mapping/profession.toml`](../mapping/profession.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | MMOCraftInfoLevel (19 data assets) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = MMOCraftInfoLevel); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 19 assets -> 19 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | `data/assets/pak_data_assets.jsonl`: 19 `MMOCraftInfoLevel` (`/Game/MMO/MMOObje/CareerDatabase/*`, `FishSystem/FishAsset/FishCrafting`) | Type, CraftGrup, Status, ExpLevel | verified |
| Asset lists | DT_CraftingMenuDB (20 rows: 19 careers + 1 non-career), MMOCraftingAllCareer (18 careers, Others missing) | which careers exist | verified |
| SDK struct | `MMOCraftInfoLevel : DataAsset` | member names and types | verified |
| Enum | `CraftSytemType` (0..19), `CraftSytemGrup` (0, 1) | values | verified |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `profession_asset` | `asset object path` | text | object path of the career asset; recipes and fishing areas reference it (CraftLevelInfo) | — | — | no | verified | 19 distinct, 0 NULL |
| `crafting_type` | `Type` | smallint | profession; unique; Others has MaxCraft (19) | — | CraftSytemType | no | verified | 1 .. 19, 19 distinct, 0 NULL |
| `profession_group` | `CraftGrup` | smallint | 0 Professions (crafting), 1 Gatherings; absent in the 11 crafting assets = native default 0 (memory dump) | — | CraftSytemGrup | no | verified | 0 .. 1, 2 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `Status` | meaning unresolved (true in 17 assets, absent in Others and FishCrafting); R-PROTO-1 |
| `Icon, MainIcon, LifeSkillIcon, IconHover, IconSelected` | client icons |
| `ExpLevel` | imported as profession_level from the RAM rows (same values) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `profession_pkey` | (profession_asset) | 19 rows, 19 distinct keys (validated) |
| Unique | `profession_crafting_type_key` | crafting_type | 19 distinct |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Key = asset path, not crafting_type | recipes and fishing areas reference the asset (CraftLevelInfo); crafting_type is unique too (unique key) | data |
| 2 | Others (Type MaxCraft) is imported | it is a listed career asset (K33); it is not in MMOCraftingAllCareer and has no RAM curve | data |
| 3 | The menu list (DT_CraftingMenuDB) is not a table | its only server use is the list of career files; IsActiveAsset is true in all 20 rows | 14g item 26 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `Status` (true in 17, absent in 2) | column not coded (R-PROTO-1) | observation of the official server; Node peer |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `/Game/MMO/MMOObje/CareerDatabase/Mining.Mining`: crafting_type 4 (MineCraft), profession_group 1.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
