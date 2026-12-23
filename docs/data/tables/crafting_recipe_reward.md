# `content.crafting_recipe_reward` — items a recipe can give (main and extra list)

Mapping: [`../mapping/crafting_recipe_reward.toml`](../mapping/crafting_recipe_reward.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | CraftingExchangeAsset.RewardItemArray / RewardItemExArray (ExchangeRewardItemInfo) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = CraftingExchangeAsset, array = RewardItemArray|RewardItemExArray); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 4,629 + 68 -> 4,697 (33 extra-list rows have item 0 -> NULL) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | RewardItemArray (4,629) and RewardItemExArray (68) of the recipe assets | rewards | verified |
| SDK struct | `ExchangeRewardItemInfo`, `ItemRuinSlot`, `RuinSlotDetails` | types; rune columns named as 14b `item_instance` | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `recipe_asset` | `asset object path` | text | recipe (FK crafting_recipe) | — | — | no | verified | 1484 distinct, 0 NULL |
| `reward_array` | `array name` | text | RewardItemArray (4,629 rows) or RewardItemExArray (68) | — | — | no | verified | 2 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position in that array | — | — | no | verified | 0 .. 10, 11 distinct, 0 NULL |
| `item_id` | `ItemNum` | integer | full item number of the reward; NULL where the asset has 0 (no item) | — | — | yes | verified | 110030041 .. 910256000, 3752 distinct, 33 NULL |
| `amount` | `Amount` | integer | number of items given | — | — | no | verified | 0 .. 720, 20 distinct, 0 NULL |
| `duration` | `Duration` | integer | ExchangeRewardItemInfo.Duration (1 in most rows; same member as 14e exchange_reward_info.duration) | unresolved | — | no | verified | 0 .. 720, 3 distinct, 0 NULL |
| `remaining_rental_time` | `RemainingRentalTime` | integer | rental time of the item (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `expiration_time` | `ExpirationTime` | integer | expiry of the item; 1440, 4320, 10080, 21600, 43200 are 1, 3, 7, 15, 30 days if minutes (guessed) | unresolved | — | no | verified | 0 .. 43200, 6 distinct, 0 NULL |
| `drop_rate` | `Droprate` | integer | chance of this reward; 10000 and 2000 most frequent; scale 1/10000 likely, not proven (N-15) | unresolved | — | no | verified | 200 .. 10000, 24 distinct, 0 NULL |
| `is_rune1_slot_empty` | `RuneDetails.Slot1.isSlotEmpty` | boolean | rune socket 1 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 4697 |
| `is_rune1_slot_open` | `RuneDetails.Slot1.isSlotOpen` | boolean | rune socket 1 is open on the given item | — | — | no | verified | true 154, false 4543 |
| `rune1_type` | `RuneDetails.Slot1.SlotType` | smallint | rune socket 1: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 1, 2 distinct, 0 NULL |
| `rune1_value` | `RuneDetails.Slot1.SlotValue` | integer | rune socket 1: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_limited_slot` | `RuneDetails.Slot1.LimitedSlot` | smallint | rune socket 1: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_flag` | `RuneDetails.Slot1.RuinFlag` | smallint | rune socket 1: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_expiration_time` | `RuneDetails.Slot1.RuinExpirationTime` | integer | rune socket 1: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `is_rune2_slot_empty` | `RuneDetails.Slot2.isSlotEmpty` | boolean | rune socket 2 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 4697 |
| `is_rune2_slot_open` | `RuneDetails.Slot2.isSlotOpen` | boolean | rune socket 2 is open on the given item | — | — | no | verified | true 0, false 4697 |
| `rune2_type` | `RuneDetails.Slot2.SlotType` | smallint | rune socket 2: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_value` | `RuneDetails.Slot2.SlotValue` | integer | rune socket 2: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_limited_slot` | `RuneDetails.Slot2.LimitedSlot` | smallint | rune socket 2: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_flag` | `RuneDetails.Slot2.RuinFlag` | smallint | rune socket 2: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_expiration_time` | `RuneDetails.Slot2.RuinExpirationTime` | integer | rune socket 2: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `is_rune3_slot_empty` | `RuneDetails.Slot3.isSlotEmpty` | boolean | rune socket 3 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 4697 |
| `is_rune3_slot_open` | `RuneDetails.Slot3.isSlotOpen` | boolean | rune socket 3 is open on the given item | — | — | no | verified | true 0, false 4697 |
| `rune3_type` | `RuneDetails.Slot3.SlotType` | smallint | rune socket 3: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_value` | `RuneDetails.Slot3.SlotValue` | integer | rune socket 3: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_limited_slot` | `RuneDetails.Slot3.LimitedSlot` | smallint | rune socket 3: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_flag` | `RuneDetails.Slot3.RuinFlag` | smallint | rune socket 3: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_expiration_time` | `RuneDetails.Slot3.RuinExpirationTime` | integer | rune socket 3: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `is_rune4_slot_empty` | `RuneDetails.Slot4.isSlotEmpty` | boolean | rune socket 4 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 4697 |
| `is_rune4_slot_open` | `RuneDetails.Slot4.isSlotOpen` | boolean | rune socket 4 is open on the given item | — | — | no | verified | true 0, false 4697 |
| `rune4_type` | `RuneDetails.Slot4.SlotType` | smallint | rune socket 4: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_value` | `RuneDetails.Slot4.SlotValue` | integer | rune socket 4: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_limited_slot` | `RuneDetails.Slot4.LimitedSlot` | smallint | rune socket 4: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_flag` | `RuneDetails.Slot4.RuinFlag` | smallint | rune socket 4: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_expiration_time` | `RuneDetails.Slot4.RuinExpirationTime` | integer | rune socket 4: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `item_flag` | `bFlag` | smallint | flag of the item given: the craft's server body passes the byte on to the item (`docs/phase-4/re-professions-server.md`); added by migration `content/0080` (K209 (1)) | — | ItemFlag | no | guessed | 0 in 4,638 rows, 8 in 59 |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `crafting_recipe_reward_pkey` | (recipe_asset, reward_array, position) | 4697 rows, 4697 distinct keys (validated) |
| Foreign key | `crafting_recipe_reward_recipe_asset_fkey` | recipe_asset → content.crafting_recipe(recipe_asset) `ON DELETE RESTRICT` | 0 of 4697 rows violate it |
| Foreign key | `crafting_recipe_reward_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 4664 rows violate it |
| Index | `crafting_recipe_reward_item_id_idx` | (item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Both arrays in one table with `reward_array` | same struct; is_give_all_reward(_extra) on the recipe tells how each list is used | design |
| 2 | Rune sockets as 28 columns | same struct and names as 14b item_instance (one decoder for both) | 14b |
| 3 | item 0 -> NULL | 33 extra-list rows have item 0 (no item) with a rate | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Meaning of `bFlag`~~ `item_flag` since K209 (1) (inferred) | coded, `guessed` | observation of a crafted item's flag |
| 2 | Scale of drop_rate and unit of expiration_time | unit unresolved | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** GaiaBelt (JewelCrafting) RewardItemArray 0: item 340680116, amount 1, duration 1, drop_rate 10000.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
