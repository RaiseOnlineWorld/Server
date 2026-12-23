# `content.dismantle_rule_reward` — possible results of a dismantle

Mapping: [`../mapping/dismantle_rule_reward.toml`](../mapping/dismantle_rule_reward.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | DismantleExchangeAsset.RewardItemArray (ExchangeRewardItemInfo) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = DismantleExchangeAsset, array = RewardItemArray); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 25 -> 25 (the rates of one asset sum to 10,000) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | RewardItemArray of the 9 dismantle assets (25 elements) | results with rates | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `dismantle_asset` | `asset object path` | text | dismantle rule (FK dismantle_rule) | — | — | no | verified | 9 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position | — | — | no | verified | 0 .. 3, 4 distinct, 0 NULL |
| `item_id` | `ItemNum` | integer | full item number of the reward; NULL where the asset has 0 (no item) | — | — | yes | verified | 370014000 .. 370022000, 9 distinct, 0 NULL |
| `amount` | `Amount` | integer | number of items given | — | — | no | verified | 1 .. 4, 4 distinct, 0 NULL |
| `duration` | `Duration` | integer | ExchangeRewardItemInfo.Duration (1 in most rows; same member as 14e exchange_reward_info.duration) | unresolved | — | no | verified | 1 .. 1, 1 distinct, 0 NULL |
| `remaining_rental_time` | `RemainingRentalTime` | integer | rental time of the item (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `expiration_time` | `ExpirationTime` | integer | expiry of the item; 1440, 4320, 10080, 21600, 43200 are 1, 3, 7, 15, 30 days if minutes (guessed) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `drop_rate` | `Droprate` | integer | chance of this reward; 10000 and 2000 most frequent; scale 1/10000 likely, not proven (N-15) | unresolved | — | no | verified | 500 .. 9000, 10 distinct, 0 NULL |
| `is_rune1_slot_empty` | `RuneDetails.Slot1.isSlotEmpty` | boolean | rune socket 1 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 25 |
| `is_rune1_slot_open` | `RuneDetails.Slot1.isSlotOpen` | boolean | rune socket 1 is open on the given item | — | — | no | verified | true 0, false 25 |
| `rune1_type` | `RuneDetails.Slot1.SlotType` | smallint | rune socket 1: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_value` | `RuneDetails.Slot1.SlotValue` | integer | rune socket 1: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_limited_slot` | `RuneDetails.Slot1.LimitedSlot` | smallint | rune socket 1: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_flag` | `RuneDetails.Slot1.RuinFlag` | smallint | rune socket 1: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune1_expiration_time` | `RuneDetails.Slot1.RuinExpirationTime` | integer | rune socket 1: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `is_rune2_slot_empty` | `RuneDetails.Slot2.isSlotEmpty` | boolean | rune socket 2 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 25 |
| `is_rune2_slot_open` | `RuneDetails.Slot2.isSlotOpen` | boolean | rune socket 2 is open on the given item | — | — | no | verified | true 0, false 25 |
| `rune2_type` | `RuneDetails.Slot2.SlotType` | smallint | rune socket 2: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_value` | `RuneDetails.Slot2.SlotValue` | integer | rune socket 2: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_limited_slot` | `RuneDetails.Slot2.LimitedSlot` | smallint | rune socket 2: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_flag` | `RuneDetails.Slot2.RuinFlag` | smallint | rune socket 2: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune2_expiration_time` | `RuneDetails.Slot2.RuinExpirationTime` | integer | rune socket 2: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `is_rune3_slot_empty` | `RuneDetails.Slot3.isSlotEmpty` | boolean | rune socket 3 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 25 |
| `is_rune3_slot_open` | `RuneDetails.Slot3.isSlotOpen` | boolean | rune socket 3 is open on the given item | — | — | no | verified | true 0, false 25 |
| `rune3_type` | `RuneDetails.Slot3.SlotType` | smallint | rune socket 3: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_value` | `RuneDetails.Slot3.SlotValue` | integer | rune socket 3: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_limited_slot` | `RuneDetails.Slot3.LimitedSlot` | smallint | rune socket 3: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_flag` | `RuneDetails.Slot3.RuinFlag` | smallint | rune socket 3: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune3_expiration_time` | `RuneDetails.Slot3.RuinExpirationTime` | integer | rune socket 3: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `is_rune4_slot_empty` | `RuneDetails.Slot4.isSlotEmpty` | boolean | rune socket 4 of the given item: isSlotEmpty (as 14b item_instance) | — | — | no | verified | true 0, false 25 |
| `is_rune4_slot_open` | `RuneDetails.Slot4.isSlotOpen` | boolean | rune socket 4 is open on the given item | — | — | no | verified | true 0, false 25 |
| `rune4_type` | `RuneDetails.Slot4.SlotType` | smallint | rune socket 4: 0 locked, 1 open, 2+ bonus type | — | ERuinType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_value` | `RuneDetails.Slot4.SlotValue` | integer | rune socket 4: bonus value | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_limited_slot` | `RuneDetails.Slot4.LimitedSlot` | smallint | rune socket 4: equipment position the rune is limited to | — | ERuinLimitedSlotType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_flag` | `RuneDetails.Slot4.RuinFlag` | smallint | rune socket 4: rune flag | — | ERuinFlagType | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rune4_expiration_time` | `RuneDetails.Slot4.RuinExpirationTime` | integer | rune socket 4: end of the rune bonus as stored (0 in every row) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `bFlag` | meaning unresolved (0 in all 25); R-PROTO-1 |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dismantle_rule_reward_pkey` | (dismantle_asset, position) | 25 rows, 25 distinct keys (validated) |
| Foreign key | `dismantle_rule_reward_dismantle_asset_fkey` | dismantle_asset → content.dismantle_rule(dismantle_asset) `ON DELETE RESTRICT` | 0 of 25 rows violate it |
| Foreign key | `dismantle_rule_reward_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 25 rows violate it |
| Index | `dismantle_rule_reward_item_id_idx` | (item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | drop_rate of one asset sums to exactly 10,000 | checked for all 9 assets: one draw over the list; supports the 1/10000 scale without proving it | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** RareWeapon position 0: item 370017000, amount 1, drop_rate 5000.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
