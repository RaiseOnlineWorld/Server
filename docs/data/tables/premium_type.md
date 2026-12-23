# `content.premium_type` — effects of each premium kind

Mapping: [`../mapping/premium_type.toml`](../mapping/premium_type.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 9 → 9 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `PREMIUM_ITEM` | declared columns and types | verified |
| Client memory | `dump_ram_PREMIUM_ITEM.jsonl` (9 rows) | row data | verified |
| SDK struct | `PREMIUM_ITEM : TableRowBase`, enums `EPremiumType`, `PremiumPropertyOpCodes` | shape | verified |
| Client code | `GetPremiumNonDatabaseProperties` labels, `GetPremiumPropertyBP`, `GetPremiumTag` (E-7) | meaning and unit of each column | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `premium_type` | `Type` | smallint | Premium kind: 0 none, 1 Elite, 2 Royal, 3 Farm, 4 XP, 5 Battle, 6 Craft (EPremiumType); 200 "Old Premium", 201 "Old Elite Premium" (client function GetPremiumTag) | — | — | no | verified |
| `experience_restore_percent` | `ExpRestorePercent` | integer | "EXP Loss Reduce": share of the experience lost at death that is not lost | percent_x1 | — | no | verified |
| `noah_percent` | `NoahPercent` | integer | "Gold Bonus" | percent_x1 | — | no | verified |
| `drop_percent` | `DropPercent` | integer | "Item Drop Rate Bonus" | percent_x1 | — | no | verified |
| `bonus_loyalty` | `BonusLoyalty` | bigint | "Battle Points per Kill": absolute number of extra points | — | — | no | verified |
| `repair_discount_percent` | `RepairDiscountPercent` | integer | "Repair Cost Reduction". The repair takes this percentage off the cost (resolved question 1) | percent_x1 | — | no | verified |
| `item_sell_percent` | `ItemSellPercent` | integer | "Vendor Sell Bonus": added to the price an NPC pays | percent_x1 | — | no | verified |
| `upgrade_cost_discount_percent` | `UpgradeCostDiscountPercent` | integer | "Upgrade Cost Reduction" | percent_x1 | — | no | verified |
| `teleport_cost_discount_percent` | `TeleportCostDiscountPercent` | integer | "Teleport Cost Reduction" | percent_x1 | — | no | verified |
| `rune_cost_discount_percent` | `RuneCostDiscountPercent` | integer | "Rune Upgrade Cost Reduction" | percent_x1 | — | no | verified |
| `crafting_cost_discount_percent` | `CraftingCostDiscountPercent` | integer | "Crafting Cost Reduction" | percent_x1 | — | no | verified |
| `free_stat_redistribution` | `FreeStatRedistribution` | integer | "Free Stat Reset" (0 or 1 in the data) | — | — | no | verified |
| `free_skill_redistribution` | `FreeSkillRedistribution` | integer | "Free Skill Reset" (0 or 1 in the data) | — | — | no | verified |
| `maximum_weight_bonus_percent` | `MaxWeightBonusPercent` | integer | "Weight Bonus" | percent_x1 | — | no | verified |
| `auction_house_usage_limit` | `AuctionHouseUsageLimit` | integer | "Auction Listing Slots" | — | — | no | verified |
| `auction_house_expiration_hours` | `AuctionHouseExpirationHours` | integer | "Auction Listing Duration (hours)"; 0 in all rows | hours | — | no | verified |
| `daily_row_assistant_gift_hours` | `DailyROWAssistGiftHours` | integer | "Daily ROW Assistant Gift (hours)"; 0 in all rows | hours | — | no | verified |
| `solace_item_bonus_percent` | `SolaceItemBonusPercent` | integer | "Solace Item Bonus" | percent_x1 | — | no | verified |
| `crafting_mix_speed_bonus_percent` | `CraftingMixSpeedBonusPercent` | integer | "Crafting Speed Bonus" | percent_x1 | — | no | verified |
| `crafting_mix_experience_bonus_percent` | `CraftingMixExpBonusPercent` | integer | "Crafting XP Bonus" | percent_x1 | — | no | verified |
| `gathering_turn_rate_bonus_percent` | `GatheringTurnRateBonus` | integer | "Gathering Speed Bonus"; the character window adds it to the percent values of tool and class | percent_x1 | — | no | verified |
| `gathering_experience_percent_bonus` | `GatheringXPPercentBonus` | integer | "Gathering XP Bonus" | percent_x1 | — | no | verified |
| `gathering_different_tick_rate_seconds` | `GatheringDifferentTickRate` | integer | "Gathering Cooldown on Different Objects (sec)" | sec | — | no | verified |
| `gathering_teleport_skill_tick_rate_seconds` | `GatheringTeleportSkillTickRate` | integer | "Gathering Cooldown After Teleport (sec)" | sec | — | no | verified |
| `gathering_channel_change_tick_rate_seconds` | `GatheringChannelChangeTickRate` | integer | "Gathering Cooldown After Channel Change (sec)" | sec | — | no | verified |
| `crafting_cooldown_reduce_percent` | `CraftingCDReducePercent` | integer | "Crafting Cooldown Reduction" | percent_x1 | — | no | verified |
| `fishing_speed_rate_bonus_percent` | `FishingSpeedRateBonus` | integer | "Fishing Speed Bonus" | percent_x1 | — | no | verified |
| `fishing_experience_bonus_percent` | `FishingXPBonus` | integer | "Fishing XP Bonus" | percent_x1 | — | no | verified |
| `fishing_success_rate_bonus_percent` | `FishingSuccessRateBonus` | integer | "Fishing Catch Rate Bonus" | percent_x1 | — | no | verified |
| `gathering_double_drop_rate_bonus_percent` | `GatheringDoubleDropRateBonus` | integer | "Gathering 2x Drop Chance" and "Fishing 2x Drop Chance" | percent_x1 | — | no | verified |
| `gathering_double_experience_rate_bonus_percent` | `GatheringDoubleXPRateBonus` | integer | "Gathering 2x XP Chance" and "Fishing 2x XP Chance" | percent_x1 | — | no | verified |
| `crafting_double_experience_rate_bonus_percent` | `CraftingDoubleXPRateBonus` | integer | "Double Crafting XP Chance" | percent_x1 | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

### 2c. Override (decided: separate override tables)

**Created by migration `content/0050` (Phase 4 Task 14, K189).** When a premium value is changed, the change goes into `content.premium_type_override`, never into this table. Shape: key `premium_type` (no foreign key: the migration writes its rows before the first import fills this table; a row without its imported kind stops the boot, with both keys in the error), every other column of this table with the same name and type but nullable; NULL = use the imported value; plus `source`, who decided the value and from what. The content loader reads both tables together. Checks that protect the economy:

| Check | Definition | Reason |
|---|---|---|
| `premium_type_override_item_sell_percent_check` | `item_sell_percent BETWEEN 0 AND 400` | above 400 an NPC would pay more than the shop charges (`npc_shop_item` 2d) |
| one check per column, `premium_type_override_<column>_check` | **0..100** (share of a cost or loss): `experience_restore_percent`, `repair_discount_percent`, `upgrade_cost_discount_percent`, `teleport_cost_discount_percent`, `rune_cost_discount_percent`, `crafting_cost_discount_percent`, `crafting_cooldown_reduce_percent`, and the chances `fishing_success_rate_bonus_percent`, `gathering_double_drop_rate_bonus_percent`, `gathering_double_experience_rate_bonus_percent`, `crafting_double_experience_rate_bonus_percent`. **0..1** (switch): `free_stat_redistribution`, `free_skill_redistribution`. **>= 0** (bonus or count): `noah_percent`, `drop_percent`, `bonus_loyalty`, `maximum_weight_bonus_percent`, `auction_house_usage_limit`, `auction_house_expiration_hours`, `daily_row_assistant_gift_hours`, `solace_item_bonus_percent`, `crafting_mix_speed_bonus_percent`, `crafting_mix_experience_bonus_percent`, `gathering_turn_rate_bonus_percent`, `gathering_experience_percent_bonus`, `fishing_speed_rate_bonus_percent`, `fishing_experience_bonus_percent`. **> 0** (seconds): the three `gathering_*_tick_rate_seconds` | a discount above 100 % would pay the player; a chance above 100 % has no meaning; a negative bonus takes something away |

The names of the seven longest checks drop `_bonus_percent`, `_percent` or `_seconds` (63 characters, the limit of PostgreSQL).

| `premium_type` | Column | Imported | Override | Source |
|---|---|---|---|---|
| 6 Craft | `auction_house_usage_limit` | 16 | **20** | K189: official shop text of 2026-12-19 and the fan site |

The client keeps showing its own values.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `premium_type_pkey` | `(premium_type)` | 9 rows, 9 distinct types |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `Type` keeps the domain name `premium_type` | Natural key, not a running number (N-9) | naming standard |
| 2 | Suffix `_seconds` on the three TickRate columns (N-13 unit, written out per K53) | The client label says "(sec)" | E-7 |
| 3 | `unit = percent_x1` also on columns without `Percent` in the name | The client formats them with "%"; the names stay as converted | E-7 |
| 4 | No `enum` in the mapping | Values 200 and 201 are not in `EPremiumType`; the catalog test would fail. The catalog needs its own enum for these 9 values | data; E-7 |
| 5 | Changes go into an override table, never into the imported rows | User decision (round 1); spec 11.1.1 | task-14e approval paper |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Repair: does the official server charge value % or (100 - value) % of the cost?~~ **Resolved (Phase 4 Task 14):** (100 - value) %: the repair body `0x1457CA7F0` takes the percent off; the multiplying form is only the window's text | — | `docs/phase-4/re-premium.md` |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** premium_type 2 equals the source row column by column.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
