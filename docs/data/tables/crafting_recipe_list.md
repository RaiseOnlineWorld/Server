# `content.crafting_recipe_list` — recipe lists: the five server-profile lists and the non-career list (K65 27-A: all imported with their list name; the server's number picks the active profile list, K374)

Mapping: [`../mapping/crafting_recipe_list.toml`](../mapping/crafting_recipe_list.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | DT_CraftExchange_{AArvad,Default,Galantis,TestServer,Tournament}DB, DT_NonCareer_Craft_ExchangeDB (CraftExchangeList) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_datatable` (row_struct CraftExchangeList; 14g contract `pak-datatable-extractor.md`) |
| Rows | 522+459+522+442+458+906 = 3,309 -> 3,309 (non-career list: 903 distinct recipes, 2 listed twice, 1 empty row) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `data/database/pak_mmo_datatables.jsonl`: 6 tables, row struct `CraftExchangeList` | list rows | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

### 1c. Which list a player sees

Read in the cooked Blueprint `Blueprints/UserInterface/Crafting/Crafting` (build 2026-12-04), Phase 4 Task 20:

- `Set_DBInfo` takes the list by a number: 0 `Default`, 1 `AArvad`, 2 `Tournament`, 3 `TestServer`, 4 to 7 `Galantis`. Any other number leaves the window empty.
- The number is `MMOInstance_C.ServerId` in the shipped client (`IsEditorOnlyDataBP` is false there; the editor takes the channel index). `IstanceServerEnter` sets it from the server the player chose: the `ID` of `/servers`, which is our `game.game_server.game_server_id`.
- `Set_DBInfo_NonCareering` shows `DT_NonCareer_Craft_ExchangeDB` on every server.
- Both skip a recipe whose `bIsActive` is false: 1 in each profile list, 43 in the non-career list.

So a player on our server number 1 sees the AArvad list: 521 active recipes and 860 non-career ones. The server offers the list of its own number (`game.game_server.game_server_id`, the config key `server_id`) and refuses every other recipe (K65 27-A; G-P8-63). One server may offer another number's list: its row's `game.game_server.crafting_recipe_list` (K374 (4), game 0561; NULL = its own number), which replaces the setting `CraftingRecipeListServer` that all servers of one database shared (removed by content 0554). Such an override refuses recipes the player's window shows, since the client still picks the list by the server's `ID`.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `list_table` | `DataTable name` | text | DataTable name = server profile list | — | — | no | verified | 6 distinct, 0 NULL |
| `row_name` | `row key` | text | row key | — | — | no | verified | 1486 distinct, 0 NULL |
| `recipe_asset` | `CraftExchangeInfo` | text | recipe (FK crafting_recipe); NULL in 1 row (NewRow_810 of the non-career list is empty) | — | — | yes | verified | 1485 distinct, 1 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `crafting_recipe_list_pkey` | (list_table, row_name) | 3309 rows, 3309 distinct keys (validated) |
| Foreign key | `crafting_recipe_list_recipe_asset_fkey` | recipe_asset → content.crafting_recipe(recipe_asset) `ON DELETE RESTRICT` | 0 of 3308 rows violate it |
| Index | `crafting_recipe_list_recipe_asset_idx` | (recipe_asset) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | All five profile lists imported with their list name; a server setting picks the active one | decided by the user for 14g (K65 27-A) | K65 |
| 2 | The non-career list DT_NonCareer_Craft_ExchangeDB imported in the same table | it is not a profile alternative: it lists the 903 non-career exchanges, which every profile offers | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Default value of the server setting~~ **Answered (Phase 4 Task 20):** the client chooses the list by the server number, section 1c | – | – |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** (DT_NonCareer_Craft_ExchangeDB, RareEnhancedWoodAxe1) -> /Game/MMO/MMOObje/Exchanging/Other/RareEnhancedWoodAxe+1.RareEnhancedWoodAxe+1.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
