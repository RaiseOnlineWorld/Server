# `content.crafting_recipe_profession` — profession experience a recipe requires

Mapping: [`../mapping/crafting_recipe_profession.toml`](../mapping/crafting_recipe_profession.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | CraftingExchangeAsset.NeedCraftTypeAndXPInfo (PlayerCraftInfo) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = CraftingExchangeAsset, array = NeedCraftTypeAndXPInfo); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 951 -> 951 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | NeedCraftTypeAndXPInfo of the recipe assets (951 elements) | profession and experience | verified |
| SDK struct | `PlayerCraftInfo` {cType, cXP int64, TimeDuration int64} | types | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `recipe_asset` | `asset object path` | text | recipe (FK crafting_recipe) | — | — | no | verified | 727 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position | — | — | no | verified | 0 .. 1, 2 distinct, 0 NULL |
| `crafting_type` | `cType` | smallint | profession whose experience is checked | — | CraftSytemType | no | verified | 2 .. 18, 16 distinct, 0 NULL |
| `required_experience` | `cXP` | bigint | experience needed; values are level thresholds (1,407,001 = MinXp of level 20 on the 101,451,000 curve; riserehberi Marble Block: Quarrying level 20) | — | — | no | verified | 1 .. 172542001, 62 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `TimeDuration` | meaning unresolved: 0 in 949 rows, 10 and 2 once (R-PROTO-1) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `crafting_recipe_profession_pkey` | (recipe_asset, position) | 951 rows, 951 distinct keys (validated) |
| Foreign key | `crafting_recipe_profession_recipe_asset_fkey` | recipe_asset → content.crafting_recipe(recipe_asset) `ON DELETE RESTRICT` | 0 of 951 rows violate it |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| — | none beyond the column table | | |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `TimeDuration` in a requirement (10 and 2 once, else 0) | not coded | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** MarbleBlock position 0: crafting_type 3 (FarmCraft = Quarrying), required_experience 1,407,001.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
