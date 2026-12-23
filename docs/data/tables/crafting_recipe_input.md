# `content.crafting_recipe_input` — items a recipe consumes

Mapping: [`../mapping/crafting_recipe_input.toml`](../mapping/crafting_recipe_input.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | CraftingExchangeAsset.NeedItemArray (ExchangeNeedItemInfo) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = CraftingExchangeAsset, array = NeedItemArray); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 3,929 elements -> 3,929 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | NeedItemArray of the 1,485 recipe assets | items and amounts | verified |
| SDK struct | `ExchangeNeedItemInfo` {ItemNum, Amount} | types | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `recipe_asset` | `asset object path` | text | recipe (FK crafting_recipe) | — | — | no | verified | 1484 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position in NeedItemArray | — | — | no | verified | 0 .. 13, 14 distinct, 0 NULL |
| `item_id` | `ItemNum` | integer | full item number needed | — | — | no | verified | 110430041 .. 910256000, 1241 distinct, 0 NULL |
| `amount` | `Amount` | integer | number needed (1..) | — | — | no | verified | 1 .. 100, 21 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `recipe scalars` | in crafting_recipe |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `crafting_recipe_input_pkey` | (recipe_asset, position) | 3929 rows, 3929 distinct keys (validated) |
| Foreign key | `crafting_recipe_input_recipe_asset_fkey` | recipe_asset → content.crafting_recipe(recipe_asset) `ON DELETE RESTRICT` | 0 of 3929 rows violate it |
| Foreign key | `crafting_recipe_input_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 3929 rows violate it |
| Index | `crafting_recipe_input_item_id_idx` | (item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Key (recipe, position) | the same item can appear twice in one recipe; the array order is kept | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** MarbleBlock position 0: item 650011030, amount 5.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
