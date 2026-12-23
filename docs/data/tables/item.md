# `content.item` — every concrete item with its stats; owner of `item_id`

Mapping: `docs/data/mapping/item.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14b |
| Table status | guessed (6 of 70 columns) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none: plain JSONL, written into the snapshot by the permanent RAM table extraction tool (Task 13b), which reads a full client process dump on every client patch |
| Rows | 27682 → 27682 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `ITEMEXT_0` … `ITEMEXT_44` | the same 70 columns in the tables that have rows | verified |
| RAM rows | `dump_ram_ITEMEXT_0.jsonl` … `dump_ram_ITEMEXT_44.jsonl`, `ram-table-extraction` (memory dump of the client) | 27682 rows in tables 0..41; 42, 43 and 44 are empty in the client | verified |
| Live RAM rows | 19 `live_ram_ITEMEXT_n.jsonl` (even numbers without 22, 12327 rows) | cross-check only, identical | verified |
| Partial cache | `pcache_ITEMEXT_31.jsonl` (24 raw SQLite rows) | cross-check only, identical (it lacks `ItemSetExtraID`) | observed |
| SDK struct | `ITEMTABLE : TableRowBase` | member names and widths | verified |
| pcap | TCP 0x31 and 0x03: 380 item records | meaning of `slot`, `duration`, `given_item_flag` | observed |
| Enum | `EItemClassQuality`, `ItemFlag`, `ClassRace` | discrete values | verified |

The plan assumed that the odd tables are never loaded and that `ITEMEXT_31` exists only as 24 cached rows. That was a gap in the earlier memory scanner: its list of containers named only the even tables (and not 22), although every table from 0 to 44 has its container 0x5008 bytes after the previous one. 256 of the 380 observed items are in tables that were missing.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Figures, basis |
|---|---|---|---|---|---|---|---|---|
| `item_id` | `Num` | integer | concrete item id: the id in inventories, shops, drops, quests and on the wire | — | — | no | verified | 110010041..1913121021, 27682 distinct |
| `extension_number` | `Ext` | integer | number of the ITEMEXT_n table the row came from; equals item_base.extension_number of the base | — | — | no | verified | 0..41, 42 distinct, 248 zero |
| `name` | `strName` | text | item name with the upgrade level, e.g. "Basic Knife (+1)" | — | — | no | verified | 0 empty, longest 87 |
| `description` | `strDesc` | text | item description | — | — | no | verified | 16 empty, longest 408 |
| `icon_id` | `IconID` | integer | client icon number | — | — | no | verified | 11001000..800654000, 3105 distinct |
| `kind` | `Kind` | integer | item kind; EItemClass where the value exists there (11 dagger, 21 sword, 91 earring, 97 potion, 98 scroll, 210/220/230/240 armor per class); 20 values are not in that enum, so no enum is bound | — | — | no | verified | 0..255, 60 distinct, 173 zero |
| `slot` | `Slot` | integer | equip position code; NOT EquipmentType. Observed mapping to equipment slots in section 4 of this document | — | — | no | observed | 0..127, 39 distinct, 2655 zero. 334 worn items of other players (TCP 0x03) give the equipment slot for 34 of the 39 codes |
| `race` | `Race` | integer | 0 = any; 10..26 = ClassRace value + 10 (12 = Human_Rogue_Female, 13 = Human_Rogue_Male) | — | — | no | observed | 0..26, 17 distinct, 27103 zero. 17 values 10..26 against the 17 ClassRace members 0..16; the (Female)/(Male) names of the costume rows agree |
| `class` | `Class` | integer | class that may use the item; 0 = any; other values are ClassType (0 is not a ClassType member, so no enum is bound) | — | — | no | verified | 0..12, 9 distinct, 9606 zero |
| `damage` | `Damage` | integer | attack power | — | — | no | verified | 0..268, 264 distinct, 19952 zero |
| `delay` | `Delay` | integer | attack delay: the base of the swing interval, `clamp(Delay × 0.01, 1.0, 2.0)` seconds divided by the attack-speed factor, at least 0.2 s (`GetRAttackInterval` `0x14578D300`, `formulas-attack-defence.md` §6, Phase 3 Task 24); one value per weapon kind (dagger 109, sword 114, staff 200) except kinds 22, 31, 42 and one test row of kind 11 | hundredths of a second | — | no | verified | 0..200, 12 distinct, 1666 zero |
| `range` | `Range` | integer | attack range: the client's reach gate adds it to 10 as metres (`isInAttackRange` `0x1457CBCA0`, `formulas-skill-damage.md` §9, Phase 3 Task 24); mostly one value per weapon kind (dagger 10, spear 25), several for kinds 32, 42 and bows (320 to 420: for arrows the client's gate is effectively always true) | metres (in the client's gate) | — | no | verified | 0..420, 13 distinct, 19194 zero |
| `weight` | `Weight` | integer | carried weight, same scale as the 0x12 weight packet (scale not proven) | — | — | no | verified | 0..320, 113 distinct, 2829 zero |
| `duration` | `Duration` | integer | maximum of game.item_instance.duration: durability of gear, number of uses of scrolls and potion packs, hours of time-limited bags and costumes. For `Kind` 255 a use is taken from it, not from the pieces (the official consume `0x1457AF1B0`; `udp.item.uses_kind`, `ro_content::ItemDef::counts_uses`) | unresolved | — | no | verified | 0..50000, 389 distinct, 944 zero |
| `buy_price` | `BuyPrice` | bigint | price in coins when bought from an NPC | — | — | no | verified | 0..2000000000, 1968 distinct, 455 zero |
| `sell_price` | `SellPrice` | bigint | 0 in 27663 rows; the real sell price is not this column | — | — | no | guessed | 0..2, 3 distinct, 27663 zero. values are 0, 1 or 2 only; a flag or an unused column |
| `defense` | `Ac` | integer | physical defense | — | — | no | verified | -50..500, 331 distinct, 10547 zero |
| `countable` | `Countable` | integer | 0 = single item, 1 = stackable, 2 = currency or point pseudo item (Coin, EXP, Battle Point; 12 rows) | — | — | no | verified | 0..2, 3 distinct, 26483 zero |
| `effect1` | `Effect1` | integer | magic_id (content.magic) for usable items (469 rows), otherwise mostly an item id (11235 rows, e.g. the original of a regenerated item) | — | — | no | guessed | 0..890454050, 2419 distinct, 14577 zero. 1401 further values resolve to neither; which rule selects the meaning is not proven |
| `effect2` | `Effect2` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | -355..808410001, 308 distinct, 17954 zero. -355..40000 as small numbers on gear, item ids in 128 costume rows |
| `required_level` | `ReqLevel` | integer | minimum character level | — | — | no | verified | 0..80, 13 distinct, 16438 zero |
| `required_maximum_level` | `ReqLevelMax` | integer | maximum character level: the usable test `0x14579EDD0` needs `ReqLevel ≤ level ≤ ReqLevelMax` (`formulas-attack-defence.md` §1.2) | — | — | no | verified | 40..100, 10 distinct |
| `required_rank` | `ReqRank` | integer | required rank: the usable test needs `ReqRank ≤ rank` (`formulas-attack-defence.md` §1.2); not used (1 row) | — | — | no | verified | 0..1, 2 distinct, 27681 zero |
| `required_title` | `ReqTitle` | integer | required title: the usable test needs `ReqTitle ≤ Title` (`formulas-attack-defence.md` §1.2); not used (1 row) | — | — | no | verified | 0..1, 2 distinct, 27681 zero |
| `required_strength` | `ReqStr` | integer | required strength | — | — | no | verified | 0..251, 204 distinct, 17285 zero |
| `required_stamina` | `ReqSta` | integer | required stamina | — | — | no | verified | 0..170, 81 distinct, 21884 zero |
| `required_dexterity` | `ReqDex` | integer | required dexterity | — | — | no | verified | 0..244, 166 distinct, 23425 zero |
| `required_intelligence` | `ReqIntel` | integer | required intelligence | — | — | no | verified | 0..176, 127 distinct, 19211 zero |
| `required_charisma` | `ReqCha` | integer | required charisma | — | — | no | verified | 0..156, 89 distinct, 23069 zero |
| `selling_group` | `SellingGroup` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..255, 6 distinct, 24274 zero. values 0, 4, 203, 253, 254, 255; only 253..255 also occur as SELLINGITEM.SellingGroup |
| `item_type` | `ItemType` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..20, 6 distinct, 5905 zero. 0 common or usable, 1 and 4 unique and jewelry, 5 upgradeable gear, 8, 20 gathering tools; no client enum fits |
| `hit_rate` | `Hitrate` | integer | hit rate: added to the item hit rate `m_sItemHitrate`, which starts at 100 before the sums and scales `m_fTotalHitrate` (`formulas-attack-defence.md` §1.2, §1.7) | percent points over 100 | — | no | verified | 0..140, 7 distinct, 17145 zero |
| `evasion_rate` | `Evasionrate` | integer | evasion rate: added to `m_sItemEvasionrate` (starts at 100), which scales `m_fTotalEvasionrate` (`formulas-attack-defence.md` §1.2, §1.7); not used (1 row) | percent points over 100 | — | no | verified | 0..1, 2 distinct, 27681 zero |
| `dagger_defense` | `DaggerAc` | integer | defense against daggers: summed into `m_sDaggerR`, row 0 of the weapon-kind block that `GetACDamage` subtracts by the attacker's weapon kind; bounded by `bonus_max_limit` 55 (`formulas-attack-defence.md` §1.2, §1.3, §3) | — | — | no | verified | 0..30, 31 distinct, 23838 zero |
| `sword_defense` | `SwordAc` | integer | defense against swords: `m_sSwordR`, as `dagger_defense` (`formulas-attack-defence.md` §1.2) | — | — | no | verified | 0..35, 36 distinct, 24247 zero |
| `mace_defense` | `MaceAc` | integer | defense against maces: `m_sMaceR`, as `dagger_defense` (the item struct stores mace before axe; the body crosses them correctly, `formulas-attack-defence.md` §1.2) | — | — | no | verified | 0..35, 36 distinct, 24123 zero |
| `axe_defense` | `AxeAc` | integer | defense against axes: `m_sAxeR`, as `dagger_defense` (`formulas-attack-defence.md` §1.2) | — | — | no | verified | 0..35, 36 distinct, 24247 zero |
| `spear_defense` | `SpearAc` | integer | defense against spears: `m_sSpearR`, as `dagger_defense` (`formulas-attack-defence.md` §1.2) | — | — | no | verified | 0..35, 36 distinct, 24036 zero |
| `bow_defense` | `BowAc` | integer | defense against bows: `m_sBowR`, as `dagger_defense` (`formulas-attack-defence.md` §1.2) | — | — | no | verified | 0..35, 36 distinct, 24057 zero |
| `jamadar_defense` | `JamadarAC` | integer | defense against jamadars: `m_sJamadarR`, the one field of row 0 that `bonus_max_limit` 55 does not bound (`formulas-attack-defence.md` §1.2, §1.3); not used (1 row) | — | — | no | verified | 0..1, 2 distinct, 27681 zero |
| `fire_damage` | `FireDamage` | integer | added fire damage: bonus kind 1 of `GetMagicDamage` against the target's fire resistance (`formulas-skill-damage.md` §4.3; the amount = this column is the O-1 guess, §4.7) | points | — | no | verified | 0..180, 144 distinct, 26317 zero |
| `ice_damage` | `IceDamage` | integer | added ice damage: bonus kind 2 against the cold resistance (§4.3, O-1 guess) | points | — | no | verified | 0..160, 124 distinct, 26757 zero |
| `lightning_damage` | `LightningDamage` | integer | added lightning damage: bonus kind 3 against the lightning resistance (§4.3, O-1 guess) | points | — | no | verified | 0..160, 127 distinct, 26486 zero |
| `poison_damage` | `PoisonDamage` | integer | added poison damage: bonus kind 4 against the poison resistance (§4.3, O-1 guess; the captured clubs carry 42 and 70) | points | — | no | verified | 0..137, 119 distinct, 24076 zero |
| `health_drain` | `HPDrain` | integer | HP drained on a hit: bonus kind 5, a percent of the final damage the attacker heals when the slot's `HPLeechSuccessRate` roll succeeds (`formulas-skill-damage.md` §4.3, §7.5; O-1 guess) | percent of the hit | — | no | verified | 0..15, 8 distinct, 24388 zero |
| `mana_damage` | `MPDamage` | integer | MP burned on a hit: bonus kind 6, a percent of the final damage taken from a player target's MP (§4.3, §7.5; O-1 guess) | percent of the hit | — | no | verified | 0..7, 7 distinct, 24501 zero |
| `mana_drain` | `MPDrain` | integer | MP drained on a hit: bonus kind 7, a percent of the final damage the attacker gains as MP (§4.3, §7.5; O-1 guess) | percent of the hit | — | no | verified | 0..15, 9 distinct, 27368 zero |
| `mirror_damage` | `MirrorDamage` | integer | damage reflected: bonus kind 8; the target's total over its worn items is a percent of the final damage reflected on a player attacker (`formulas-skill-damage.md` §4.4, §7.5; O-1 guess) | percent of the hit | — | no | verified | 0..22, 11 distinct, 27588 zero |
| `drop_rate` | `Droprate` | integer | meaning not shown by the sources; values are the source values (open question) | — | — | no | guessed | 0..1, 2 distinct, 14743 zero. 0 or 1 only, so not a rate |
| `strength_bonus` | `StrB` | integer | strength bonus | — | — | no | verified | 0..46, 41 distinct, 22292 zero |
| `stamina_bonus` | `StaB` | integer | stamina bonus | — | — | no | verified | -10..40, 51 distinct, 20507 zero |
| `dexterity_bonus` | `DexB` | integer | dexterity bonus | — | — | no | verified | 0..46, 40 distinct, 24129 zero |
| `intelligence_bonus` | `IntelB` | integer | intelligence bonus | — | — | no | verified | 0..34, 35 distinct, 25528 zero |
| `charisma_bonus` | `ChaB` | integer | charisma bonus | — | — | no | verified | 0..44, 42 distinct, 24490 zero |
| `maximum_health_bonus` | `MaxHpB` | integer | maximum HP bonus | — | — | no | verified | -300..1350, 290 distinct, 24284 zero |
| `maximum_mana_bonus` | `MaxMpB` | integer | maximum MP bonus | — | — | no | verified | 0..1350, 203 distinct, 24577 zero |
| `fire_resistance` | `FireR` | integer | fire resistance | — | — | no | verified | 0..130, 97 distinct, 25814 zero |
| `cold_resistance` | `ColdR` | integer | ice resistance | — | — | no | verified | 0..130, 97 distinct, 25882 zero |
| `lightning_resistance` | `LightningR` | integer | lightning resistance | — | — | no | verified | 0..130, 108 distinct, 25784 zero |
| `magic_resistance` | `MagicR` | integer | magic resistance | — | — | no | verified | 0..60, 48 distinct, 27330 zero |
| `poison_resistance` | `PoisonR` | integer | poison resistance | — | — | no | verified | 0..60, 57 distinct, 26898 zero |
| `curse_resistance` | `CurseR` | integer | curse resistance | — | — | no | verified | 0..60, 48 distinct, 27254 zero |
| `item_class` | `ItemClass` | integer | quality class (common, rare, epic, unique, legendary, mythic, ancient) | — | EItemClassQuality | no | verified | 0..100, 12 distinct, 6059 zero |
| `set_number` | `ItemSetID` | integer | set number used to build content.item_set.item_set_id; 0 = no set; not a foreign key | — | — | no | verified | 0..212, 51 distinct, 21641 zero |
| `given_item_flag` | `GiveItem` | integer | item flag a new item receives; 0 = none | — | ItemFlag | no | observed | 0..21, 9 distinct, 24566 zero. all 9 values are ItemFlag members; 18 of 23 observed items with a value carry that flag (or its sealed form +100), 3 of the others are stacks |
| `gear_score_warrior` | `GearScoreWarrior` | integer | gear score for a warrior | — | — | no | verified | 0..2215, 1339 distinct, 18518 zero |
| `gear_score_rogue` | `GearScoreRogue` | integer | gear score for a rogue | — | — | no | verified | 0..2532, 871 distinct, 20636 zero |
| `gear_score_mage` | `GearScoreMage` | integer | gear score for a mage | — | — | no | verified | 0..3135, 742 distinct, 20335 zero |
| `gear_score_priest` | `GearScorePriest` | integer | gear score for a priest | — | — | no | verified | 0..2385, 1392 distinct, 17519 zero |
| `set_extra_number` | `ItemSetExtraID` | integer | set number used to build content.item_set_extra.item_set_extra_id; 0 = none; not a foreign key | — | — | no | verified | 0..191, 13 distinct, 26282 zero |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `slot` | observed | 334 worn items of other players (TCP 0x03) give the equipment slot for 34 of the 39 codes |
| `race` | observed | 17 values 10..26 against the 17 ClassRace members 0..16; the (Female)/(Male) names of the costume rows agree |
| `sell_price` | guessed | values are 0, 1 or 2 only; a flag or an unused column |
| `effect1` | guessed | 1401 further values resolve to neither; which rule selects the meaning is not proven |
| `effect2` | guessed | -355..40000 as small numbers on gear, item ids in 128 costume rows |
| `selling_group` | guessed | values 0, 4, 203, 253, 254, 255; only 253..255 also occur as SELLINGITEM.SellingGroup |
| `item_type` | guessed | 0 common or usable, 1 and 4 unique and jewelry, 5 upgradeable gear, 8, 20 gathering tools; no client enum fits |
| `drop_rate` | guessed | 0 or 1 only, so not a rate |
| `given_item_flag` | observed | all 9 values are ItemFlag members; 18 of 23 observed items with a value carry that flag (or its sealed form +100), 3 of the others are stacks |

### 2b. Source columns not imported

none. `pcache_*` and `live_ram_ITEMEXT_*` files are not used; their rows are contained in the source.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_pkey` | `(item_id)` | 27682 rows, 27682 distinct values over all tables. The plan's composite key (ext number, id) is not needed, and other tables need a single column to reference an item |
| Foreign key | none to `content.item_base` |  | the base is computed; 42 rows have no matching base |
| Index | none |  | content is loaded completely at start |

## 4. Decisions

### How a full item number resolves (binding for every group)

`item_id` is the **full item number**: the number on the wire, in shops, quests, drops, exchanges, recipes and inventories. The client looks it up like this (function at 0x1455DB440 in the client image, read from its machine code):

1. `item_base_id = item_id / 1000 * 1000` (integer division).
2. Find `item_base_id` in ITEMBASE. Not found: no such item.
3. Take `Ext` of that base row (0..44).
4. Find the **full** `item_id` in `ITEMEXT_<Ext>`. Not found: no such item.

So `item_id = item_base_id + index`, index 0..999. The ext number is **not** part of the number; it is a property of the base. What an index means depends on the ext table: 41..50 is mostly +1..+10, 1..21 in tables 24..41 is +7.1..+10 of regenerated items, 0 is an item without levels (1202 bases have such a row, for example stackable potions: 389020000 "Great mana potion" in table 22). Unique items (table 23) use indexes such as 201..250. The upgrade level is therefore read from the row, never computed from the index. Single and stackable items resolve the same way; whether an item stacks is `countable` in its row.

Examples: 110010041 → base 110010000 "Basic Knife", `Ext` 0 → ITEMEXT_0 row "Basic Knife (+1)". 389020000 → base 389020000, `Ext` 22 → ITEMEXT_22 row 389020000.

**Can two ext tables hold the same number?** No. 27682 rows, 27682 distinct numbers over all 42 tables, and the `Ext` of each row equals its table number. So `item_id` alone is the primary key of `content.item`, and every other table references an item with a single-column foreign key `item_id → content.item(item_id)`.

**Forms that occur:**

| Form | Count | Rule |
|---|---|---|
| Full number with ext row and matching base | 27640 of 27682 rows | normal case; the only form any source uses, apart from the next line |
| Ext row whose base is missing or names another ext table | 42 rows: 136160041..50, 136170041..50, 136180041..50 (base points to table 8, row is in table 4), 179129291..300 and 379122000, 910351000 (no base) | the client cannot show these; the row is imported unchanged. 4 drop references use 136160041 |
| Base without a reachable item | 71 multiples of 1000 (68 without any ext row, 3 whose rows are in another table) and 55 numbers that are not multiples of 1000 (10 of them are full item numbers as well) | no source references them as bases; they are imported, nothing points to them |
| Base number that is also a full number | 1202 | the row of index 0 in the ext table; the same number in both tables is not a conflict |

**Proof over all numbers in the data** (every reference of the sources available to this design; `resolve` = found by the client lookup):

| Source and column | Refs | Distinct | Resolve | Do not resolve |
|---|---|---|---|---|
| SELLINGITEM.ItemNum | 615 | 613 | 615 | 0 |
| quests RewardsItemList.ItemId | 1275 | 430 | 1275 | 0 |
| quests BringTasks.ItemToBringItemID | 646 | 532 | 645 | 1 unknown — 120110001 |
| quests SlotTeleportItemNum | 378 | 1 | 378 | 0 |
| quests NeedEquipments.ItemIDs | 52 | 9 | 52 | 0 |
| skill quests RewardItem/SecondaryRewardItem | 280 | 2 | 280 | 0 |
| RATE_INFO_MONSTER.ItemID (>= 1000000) | 488 | 148 | 488 | 0 |
| RATE_INFO_MONSTER_POOL.ItemID (>= 1000000) | 2949 | 1397 | 2948 | 1 ext row, client lookup fails — 136160041 |
| RATE_INFO_EXCHANGE.ItemID (>= 1000000) | 1582 | 590 | 1579 | 3 ext row, client lookup fails — 136160041 |
| RATE_INFO_EXCHANGE_POOL.ItemID (>= 1000000) | 936 | 336 | 936 | 0 |
| RATE_INFO_EXCHANGE.ExchangeID | 1695 | 48 | 1695 | 0 |
| RANK_REWARDS.ItemID | 10 | 10 | 10 | 0 |
| GATHERING_TOOLS.Id | 979 | 979 | 979 | 0 |
| CHANGE_ITEM required/give/recover | 8269 | 3365 | 8269 | 0 |
| SET_ITEM.SetIndex (item rows) | 4321 | 4321 | 4254 | 67 unknown — 119126201, 119126202, 119126203, 119126204, 119126205, 119126206 … |
| DMCharacterData InventorySlots/EquipSlot | 1563 | 196 | 1563 | 0 |
| pcap TCP 0x31/0x03 item records | 380 | 286 | 380 | 0 |
| pak DT_CharacterSelectionSkinArmorInfoDB/weaponLeftItemNum | 1 | 1 | 1 | 0 |
| pak DT_DungeonInfoDB/DungeonDropItems_Grade1[] | 416 | 226 | 416 | 0 |
| pak DT_DungeonInfoDB/DungeonDropItems_Grade2[] | 136 | 105 | 136 | 0 |
| pak DT_DungeonInfoDB/DungeonDropItems_Grade3[] | 136 | 105 | 136 | 0 |
| pak DT_DungeonInfoDB/DungeonDropItems_Grade4[] | 136 | 105 | 136 | 0 |
| pak DT_DungeonInfoDB/DungeonDropItems_Grade5[] | 204 | 132 | 204 | 0 |
| pak DT_DungeonInfoDB/DungeonDropItems_Grade6[] | 73 | 73 | 73 | 0 |
| pak DT_EmoteInfo/ItemNum | 22 | 22 | 22 | 0 |
| pak DT_EventCalender/RewardDraw/GiftInfo[]/ItemId | 5 | 1 | 5 | 0 |
| pak DT_EventCalender/RewardLose/GiftInfo[]/ItemId | 8 | 2 | 8 | 0 |
| pak DT_EventCalender/RewardWinner/GiftInfo[]/ItemId | 38 | 6 | 38 | 0 |
| pak DT_ItemNFTInfoDB/ItemId | 91 | 91 | 91 | 0 |
| pak DT_MountInfoDB/ItemNum | 48 | 48 | 48 | 0 |
| pak DT_PetInfoDB/ItemNum | 90 | 45 | 90 | 0 |
| pak DT_PlayerAwakening/CharacterAwakeData/RequiredItemList[]/ItemNum | 320 | 8 | 320 | 0 |
| pak DT_RegaliaIcons/ItemId | 20 | 20 | 20 | 0 |
| pak DT_SpesificItemBonusDB/CouponItemNum | 4 | 4 | 4 | 0 |
| `RATE_INFO_MONSTER.ItemID` below 1000000 (pool ids) | 3218 | — | 3213 found as `RATE_INFO_MONSTER_POOL.PoolID` | 5 refs to pools 11008, 11011, 55006, which do not exist |
| `RATE_INFO_EXCHANGE.ItemID` below 1000000 (pool ids) | 113 | — | 113 found as `RATE_INFO_EXCHANGE_POOL.PoolID` | 0 |

Not checked: the item lists inside the crafting, dismantle and item changer assets that the pak DataTables only point to (group 14g), and the 67 `SET_ITEM` rows above, which are bonus rows of items that no longer exist (not references to be followed).

**Do not resolve, all sources** (what the other groups must expect):

| Source | Numbers | Count |
|---|---|---|
| quests `BringTasks.ItemToBringItemID` | 120110001 (no ext row, no base) | 1 ref |
| `RATE_INFO_MONSTER_POOL.ItemID` | 136160041 (ext row, base points elsewhere) | 1 ref |
| `RATE_INFO_EXCHANGE.ItemID` | 136160041 | 3 refs |
| `RATE_INFO_MONSTER.ItemID` used as pool id | 11008, 11011, 55006 (no such pool) | 5 refs |
| `SET_ITEM.SetIndex` | 67 numbers of removed items (119126201..10, 169121231..40, 502573488..92, 1121116001..21, 1171411001..21) | 67 rows |

**Names.** The ITEMEXT table is what every group references as "the item", so it is called **`content.item`** with key `item_id`; ITEMBASE becomes **`content.item_base`** with key `item_base_id` (coordinator ruling; the contract's owner `content.item_base` is replaced). This differs from the examples in naming standard N-2 and N-9 (`ITEMBASE` → `content.item_base`, `item_base_id`) and in the plan; the user decides with the approval paper.

**Meaning of `slot`** (334 worn items, no contradiction):

| `slot` code | Equipment slot (`EquipmentType`) | Observed |
|---|---|---|
| 0 | 6 WeaponRight or 8 WeaponLeft (one-handed, either hand) | 14 |
| 1 / 3 | 6 WeaponRight (right hand only / two-handed) | 2 / 4 |
| 2 / 4 | 8 WeaponLeft (left hand only / two-handed) | 3 / 2 |
| 5, 6, 7, 8, 9 | 4 Torso, 10 Legs, 1 Head, 12 Hands, 13 Feet | 13, 14, 12, 14, 14 |
| 10 | 0 Rightear or 2 Leftear | 28 |
| 11, 13, 14 | 3 Neck, 5 Shoulder, 7 Waist | 13, 6, 14 |
| 12 | 9 Rightring or 11 Leftring | 29 |
| 17 | 19, 20, 23, 36 (COSP_BAG1 to COSP_BAG4) | 20 |
| 100 | 16 or 17 (COSP_GLOVE, COSP_GLOVE2) | 8 |
| 105, 107, 110, 111, 112 | 18 breast, 15 helmet, 14 wings, 21 fairy, 22 tattoo | 6, 7, 4, 5, 5 |
| 113 to 119 | 24 to 30 (gathering tools) | 71 |
| 121 to 125 | 32 and 33 badges, 34 foot bangle, 35 hand bangle, 37 gorget | 26 |
| 15, 16, 120, 126, 127 | not observed; 15 and 16 are items that are not worn | 0 |

The tools of codes 113 to 119 and the fishing rods (code 3) are the 979 items of kind 150 to 157. In the captures each of the seven other kinds has one slot (71 worn tools): 24 harvesting (154), 25 herbalism (157), 26 skinning (156), 27 archaeology (155), 28 mining (150), 29 quarrying (152), 30 woodcutting (151); the names of the slots do not match. **A fishing rod (kind 153) goes into the right hand** (6, two-handed, 8 reserved; guessed, no worn rod was captured). The client names no slot, the server chooses it by the kind (`docs/phase-4/re-fishing-rod-equip-slot.md`; corrected 2026-12-22). The earlier reading was that the client sends the tools to 24 to 30 through `IsCraftingEquipment` (`0x145542AD0`) by their kind, while `ItemEquipmentType` sends the codes 113 to 119 themselves to `WeaponRight` (Phase 3 E2E-A, `docs/phase-3/task-e2e-a-shop-inventory-equip.md` Q4; the server's rules: `ro_game::equipment::rules`).

**Repeated groups** (kept as columns, the table stays faithful to the source): requirements (`required_*`), defense per weapon type (`*_defense`), elemental damage, stat bonuses, resistances, gear score per class. There is no gear score column for the fifth class.

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One table for all `ITEMEXT_n`, number in `extension_number` | same columns everywhere | N-4 |
| 2 | `Num` → `item_id` | this is the id every other table and packet uses | id rule |
| 3 | `ItemSetID` → `set_number`, `ItemSetExtraID` → `set_extra_number` | they are parts of a computed key, not ids of rows; `item_set_id` is the primary key of `content.item_set` | `item_set.md` |
| 4 | `StrB` → `strength_bonus`, `FireR` → `fire_resistance`, `ReqStr` → `required_strength`, `Ac` → `defense`, `MaxHpB` → `maximum_health_bonus` and so on | all column names are fully written English words; `SET_ITEM` spells several of them out (`StrengthBonus`, `FlameResistance`) | K53 |
| 5 | `buy_price`, `sell_price` are `bigint` | prices | N-16 |
| 6 | The server refuses to create an instance of the 42 rows that the client lookup cannot reach | the client could neither show nor use such an item; the rows stay in the table (K33), the item repository checks | id rule |
| 7 | No `row_status` column | there is one source block; the weaker pcache block of the trial mapping (Task 12) is gone | `_format.md` 2 |

`COMMENT` on every column: `Rise: <original>`, plus unit and enum (N-24).

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `effect1` (rule), `effect2`, `item_type`, `drop_rate`, `selling_group`, `sell_price` | use effects and upgrades (Phase 4) | client code that reads the member, observation |
| 1a | One use of `effect2` is resolved: the client's item sums (`0x1457BF640`) add it to the gear score of every class unless it is above 9999 (Phase 4 Task 12; loaded as `ItemGear::score_bonus`). What the item ids of the costume rows are for stays open | – | client code |
| 2 | 42 rows cannot be reached by the client lookup: 136160041..50, 136170041..50, 136180041..50 (the base names another ext table), 179129291..300, 379122000, 910351000 (no base) | nothing; gap list | leftovers are expected |
| 3 | Scale of `delay`, `range`, `weight`, drains (`hit_rate` and `evasion_rate` are resolved by the stat recalc, `formulas-attack-defence.md` §1.7, Phase 3 Task 22) | combat (Phase 3) | observation (K33) |
| 4 | 29 columns are bytes in RAM: a database value above 255 would appear modulo 256. There is no sign of it (largest value that could be affected: 251, no jump between neighbouring levels), but only the encrypted client database could exclude it | nothing today | decrypted client database |
| 5 | The maximum stack size is not in this table | stacking (Phase 4) | client code, observation (largest seen: 1434 on the wire, 9999 in a deathmatch preset) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `item_id = 110010041` ("Basic Knife (+1)", table 0) and `item_id = 389020000` ("Great mana potion", table 22)
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns`.
- **Enum values:** every value of `item_class` and `given_item_flag` exists in the enum.
- **Done in the design step (throwaway validator, all rows and columns):** coverage, types, ranges, key uniqueness and enum values pass.
