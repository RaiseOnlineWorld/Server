# `content.crafting_recipe` — crafting recipes and non-career exchanges: conditions, time, cost, experience

Mapping: [`../mapping/crafting_recipe.toml`](../mapping/crafting_recipe.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | CraftingExchangeAsset (1,485 data assets) |
| Table status | guessed |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = CraftingExchangeAsset); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 1,485 -> 1,485 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | `data/assets/pak_data_assets.jsonl`: 1,485 `CraftingExchangeAsset` (Exchanging/WeaponSmithing 178, Other 272, HalHal 629, ...) | all members | verified |
| SDK struct | `CraftingExchangeAsset : DataAsset` | member names and declared types | verified |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |
| Recipe lists | 6 CraftExchangeList DataTables (crafting_recipe_list) | every one of the 1,485 assets is listed at least once | verified |
| Fan guide | riserehberi.sql, 113 recipe rows (P55) | cross-check of meanings only (time, cooldown, cost, levels) | guessed |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `recipe_asset` | `asset object path` | text | object path of the recipe; the client sends it in Server_RunCraftingExchange | — | — | no | verified | 1485 distinct, 0 NULL |
| `asset_hash` | `AssetHash` | bigint | Rise asset hash (int64), unique in all 1,485 | — | — | no | verified | 3342200649883326 .. 9217310309396160583, 1485 distinct, 0 NULL |
| `is_active` | `bIsActive` | boolean | recipe usable; false in 44, absent in 1,441 = native default true (memory dump) | — | — | no | verified | true 1441, false 44 |
| `crafting_type` | `cType` | smallint | career of the recipe; 0 = non-career exchange (896 assets) | — | CraftSytemType | no | verified | 0 .. 17, 11 distinct, 0 NULL |
| `profession_asset` | `CraftLevelInfo` | text | career asset whose level applies (FK profession); NULL for the non-career exchanges | — | — | yes | verified | 10 distinct, 896 NULL |
| `required_weight` | `NeedWeight` | integer | free carrying weight needed (33 assets omit it) | — | — | no | verified | 0 .. 321, 89 distinct, 0 NULL |
| `minimum_crafting_level` | `MinCraftLevel` | integer | lowest profession level; absent = native default 1 | — | — | no | verified | 1 .. 50, 26 distinct, 0 NULL |
| `success_time` | `SuccesTime` | real | production time; absent = native default 1.0; riserehberi shows these numbers as seconds (Marble Block 15, Gaia Belt 60) | unresolved | — | no | verified | 1.0 .. 720.0, 39 distinct, 0 NULL |
| `time_minutes` | `TimeMinutes` | integer | minutes by the Rise name; riserehberi calls it the cooldown (Gaia Belt 20 min) | minutes | — | no | guessed | 0 .. 300, 22 distinct, 0 NULL |
| `is_give_all_reward` | `bGiveAllReward` | boolean | give every reward instead of one (never set: false in all) | — | — | no | verified | true 0, false 1485 |
| `gain_crafting_experience` | `GainCraftingExp` | bigint | profession experience gained (int32 in Rise, bigint by N-16) | — | — | no | verified | 0 .. 1120000, 90 distinct, 0 NULL |
| `lose_crafting_experience` | `LoseCraftingExp` | bigint | profession experience lost (set in 1 asset) | — | — | no | verified | 0 .. 1600, 2 distinct, 0 NULL |
| `lose_crafting_type` | `cLoseType` | smallint | profession that loses experience (never set) | — | CraftSytemType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `lose_gold` | `LoseGold` | bigint | gold taken; riserehberi shows it as the cost (Marble Block 120) | — | — | no | verified | 0 .. 5000000, 94 distinct, 0 NULL |
| `non_career_type` | `cNonCareeringType` | smallint | non-career menu (2 Other in 903 assets) | — | CraftSytemTypeNonCareering | no | verified | 0 .. 2, 2 distinct, 0 NULL |
| `is_give_all_reward_extra` | `bGiveAllRewardEx` | boolean | the same for the extra reward list (never set) | — | — | no | verified | true 0, false 1485 |
| `required_level` | `NeedReqLevel` | smallint | character level needed (riserehberi: Marble Block 70, Granite 75, Onyx 80, Gaia Belt 70 match) | — | — | no | guessed | 0 .. 85, 7 distinct, 0 NULL |
| `main_item_id` | `NeedMainItemNum` | integer | item shown as the product; equals a reward item in 1,472 of 1,484 assets; NULL in the 1 asset without it | — | — | yes | verified | 110030041 .. 820631000, 1214 distinct, 1 NULL |

### 2a. Guessed columns

- `time_minutes`: unit from the Rise name; cooldown meaning from riserehberi (P55); native default 0 (memory dump)
- `required_level`: strong: stored values are 1 (629 assets) and 60..85, above the profession maximum 50, so it is not a profession level; riserehberi shows the same character level for Marble Block 70, Granite 75, Onyx 80, Gaia Belt 70; never observed on the server; native default 0 (memory dump)

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `Description, FilterText, CategoryText` | client UI texts |
| `Level` | meaning unresolved: equals MinCraftLevel in 1,458 of 1,485 assets, differs in 27 (R-PROTO-1) |
| `NeedItemArray, NeedCraftTypeAndXPInfo, RewardItemArray, RewardItemExArray` | exploded into the child tables |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `crafting_recipe_pkey` | (recipe_asset) | 1485 rows, 1485 distinct keys (validated) |
| Unique | `crafting_recipe_asset_hash_key` | asset_hash | 1,485 distinct |
| Foreign key | `crafting_recipe_profession_asset_fkey` | profession_asset → content.profession(profession_asset) `ON DELETE RESTRICT` | 0 of 589 rows violate it |
| Index | `crafting_recipe_profession_asset_idx` | (profession_asset) | foreign key column |
| Foreign key | `crafting_recipe_main_item_id_fkey` | main_item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 1484 rows violate it |
| Index | `crafting_recipe_main_item_id_idx` | (main_item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Absent members take the native class default, read from the memory dump | UE stores only values that differ from the class default object; Default__CraftingExchangeAsset: bIsActive true, MinCraftLevel 1, SuccesTime 1.0, Level 1, all others 0 | memory dump |
| 2 | main_item_id 0 -> NULL | 0 means no item; a NULL keeps the item foreign key valid | data |
| 3 | Converted Rise names where the meaning is only guessed (lose_gold, time_minutes, success_time) | the name must not claim a meaning the sources do not prove (riserehberi: cost, cooldown, seconds) | R-PROTO-10 |
| 4 | UI texts dropped | Description, FilterText, CategoryText are client display | design |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `Level` (equals MinCraftLevel in 1,458 of 1,485) | not coded | observation; Node peer |
| 2 | Unit of success_time (seconds?) and meaning of time_minutes (cooldown?) | guessed | crafting capture on the official server |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `/Game/MMO/MMOObje/Exchanging/Stonemasonry/MarbleBlock.MarbleBlock`: crafting_type 6, minimum_crafting_level 20, success_time 15, gain_crafting_experience 600, lose_gold 120, required_level 70, main_item_id 650012110.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
