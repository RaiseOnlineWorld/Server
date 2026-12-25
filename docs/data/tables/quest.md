# `content.quest` — definition of a quest: conditions, rewards, texts

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset`, `part = "quest"`; input, rules and dropped list in section 7 |
| Rows | 727 assets → 727 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | all 727 quests | verified |
| SDK struct | `Quest : DataAsset` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | 43 scalar fields and 6 lists | verified |
| Live client | `data/quests/live_quests.jsonl` (90 quests) | check of values and defaults | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |
| Enum | `EQuestAreaType`, `EQuestSystemType`, `Nation` in the SDK dump | discrete values | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | our stable quest number; the asset path (`<package>.<name>`, the identity in Rise and on the wire) is kept in content.quest_map | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `name` | `Name` | text | display name; QuestHash follows it one to one (430 names, 430 hashes) | — | — | no | verified |  |
| `text_offered` | `TextOffered` | text | text shown when the quest is offered | — | — | no | verified |  |
| `text_objectives` | `TextObjectives` | text | text shown while the tasks are not finished | — | — | no | verified |  |
| `text_dialog` | `TextDialog` | text | short instruction, used by quests with another turn-in NPC; empty in 710 quests | — | — | no | verified |  |
| `text_remind` | `TextRemind` | text | reminder text; only placeholders in the data (`text2`, `text3`, `5`, `den`) | — | — | no | verified |  |
| `text_completed` | `TextCompleted` | text | text shown at turn-in | — | — | no | verified |  |
| `minimum_level` | `MinLevel` | integer | lowest player level, inclusive; 0 = no limit | — | — | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `maximum_level` | `MaxLevel` | integer | highest player level, inclusive; 0 = no limit | — | — | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `quest_zones` | `QuestZones` | text | zone name for display (`Dorion`, `Death Valley`); `0` in 148 quests; not a reference | — | — | no | verified |  |
| `repeat_hours` | `Hour` | integer | hours until the quest may be taken again: RepeatableDate = now + Hour h; 0 = no time-based repetition | hours | — | no | verified | client code 0x145534110 (MMOUtility.GetQuestProcessDateTime): Hour * 36000000000 ticks |
| `experience` | `exp` | bigint | experience reward without premium; 0 = none | — | — | no | verified | N-16 |
| `experience_with_premium` | `ExpWithPremium` | bigint | experience reward instead of `experience` when the player has an active premium; if it is 0, `experience` is used | — | — | no | verified | N-16; K53 (words written out); client code 0x1455E7060 (Quest.QuestGiveRewardPlusPlayer) |
| `gold` | `Gold` | bigint | gold reward; 0 = none | — | — | no | verified | N-16 |
| `battle_point` | `RP` | bigint | battle point (loyalty) reward; 0 = none | — | — | no | verified | N-16 loyalty; client code 0x1455BCC20 copies RP into QuestLog.RewardBattlePoint, which spells the name out |
| `is_other_npc` | `OtherNpc` | boolean | true: turn-in at another NPC (the quest_type 2 row of content.quest_registration); false: turn-in at the starting NPC. 33 quests; 32 have a type 2 registration, VisitThroktheMiner has none | — | — | no | verified | client code 0x1455C62C0 (QuestSubsystem.GetNpcQuestLists) |
| `other_npc_name` | `OtherNpcName` | text | display name of the turn-in NPC; empty = none | — | — | no | verified |  |
| `owner_npc_name` | `OwnerNpcName` | text | display name of the starting NPC; not a reference | — | — | no | verified |  |
| `is_party` | `IsParty` | boolean | party quest; true for the 20 party wheel quests and 2 unregistered ones | — | — | no | guessed | field and values verified (class default true, constructor 0x1455B1B60); how party kills count is inferred from the name only |
| `is_only_solo` | `IsOnlySolo` | boolean | solo quest; true for the 20 solo wheel quests | — | — | no | guessed | field and values verified; effect inferred from the name only |
| `is_all_item_give` | `AllItemGive` | boolean | true: every reward item of the player's class is given; false: the player selects exactly one (`RewardIndex` of TurnInQuest = `reward_number`) | — | — | no | verified | client code 0x1455CDA00 (Quest.QuestGiveItemPlayer) |
| `lock_quest_id` | `LockQuest` | integer | previous quest that must be completed. The client compares its QuestHash with the completed quests, not the path | — | — | yes | verified | client code 0x1455C8150; foreign key to content.quest_map (K74); resolved through content.quest_map (id_map) |
| `quest_nation` | `QuestNation` | smallint | nation that may take the quest; 0 = both | — | Nation | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel); ByteProperty |
| `is_tutorial` | `IsTutorial` | boolean | tutorial quest; false in all 727 quests of this build | — | — | no | verified |  |
| `is_account_quest` | `IsAccountQuest` | boolean | decides QuestGroup on the wire: 1 = account quest, 2 = character quest; false in all 727 quests | — | — | no | verified | client code 0x145747800 |
| `is_randomize_pool_quest` | `IsRandomizePoolQuest` | boolean | quest belongs to a random pool; false in all 727 quests | — | — | no | verified |  |
| `regional_limit` | `RegionalLimit` | smallint | type of the quest area (MMOQuestAreaRegion) the quest is bound to; 0 = none | — | EQuestAreaType | no | verified | enum name converted by the extractor |
| `quest_system_type` | `QuestSystemType` | smallint | NPC quest (1) or dynamic wheel quest (2) | — | EQuestSystemType | no | verified | enum name converted by the extractor |
| `quest_expiration_minute` | `QuestExpirationMinute` | integer | minutes until an accepted quest expires; 0 = never (240 for the 40 wheel quests) | — | — | no | verified | unit: minutes (client code 0x145534110: * 600000000 ticks); _format.md has no unit value for minutes |
| `is_auto_complete_quest` | `IsAutoCompleteQuest` | boolean | quest can be completed without visiting the NPC (`IsRemote` of TurnInQuest) | — | — | no | verified | 8 remote turn-ins of the recording of 2026-12-22, all of quests with the flag (`docs/phase-5/re-turn-in-answers.md`) |
| `minimum_gear_score` | `MinGearScore` | integer | lowest gear score; 0 = no limit | — | — | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `maximum_gear_score` | `MaxGearScore` | integer | highest gear score; 0 = no limit | — | — | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `minimum_action_points` | `MinActionPoints` | integer | lowest action points; 0 = no limit | — | — | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `maximum_action_points` | `MaxActionPoints` | integer | highest action points; 0 = no limit | — | — | no | verified | client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `minimum_monthly_battle_points` | `MinMonthlyBattlePoints` | bigint | lowest monthly battle points (m_iLoyaltyMonthly); 0 = no limit | — | — | no | verified | N-16 loyalty; client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `maximum_monthly_battle_points` | `MaxMonthlyBattlePoints` | bigint | highest monthly battle points (m_iLoyaltyMonthly); 0 = no limit | — | — | no | verified | N-16 loyalty; client code 0x1455E1D90 (Quest.IsQuestLevel) |
| `is_repeatable_quest` | `IsRepeatableQuest` | boolean | may be taken again although it is completed (18 quests, all with repeat_hours 0) | — | — | no | verified | client code 0x1455C8150 |
| `is_teleportable_slot_quest` | `IsTeleportableSlotQuest` | boolean | player may teleport to a spawn slot of the task (Server_TeleportQuestSlot) | — | — | no | verified |  |
| `slot_teleport_cost_price` | `SlotTeleportCostPrice` | bigint | price of that teleport; 0 in all quests | — | — | no | verified | N-16 price |
| `slot_teleport_item_id` | `SlotTeleportItemNum` | integer | item needed for that teleport; 0 = none (910352000 in the 378 teleportable quests) | — | — | no | verified |  |
| `slot_teleport_add_cooldown` | `SlotTeleportAddCooldown` | integer | cooldown added by that teleport; 30 in all quests (class default) | unresolved | — | no | verified |  |
| `quest_hash` | `QuestHash` | integer | hash shared by all quests with the same name; the client keys accepted and completed quests by it | — | — | no | verified | signed int32; not unique (430 values for 727 quests) |
| `friend_quest_hash` | `FirendQuestHash` | integer | the quest counts as already done when an accepted or completed quest has this hash (client text: "You have already done this quest in the opposite faction."); 0 = none | — | — | no | verified | source typo Firend; client code 0x1455C7AA0 (Quest.IsFirendQuest). Set in 376 quests: 306 own hash, 14 a hash of no quest, 56 another quest (all 40 wheel quests point to 75CelestialKill2Aarvard) |

### 2a. Guessed columns

- `is_party`: field and values verified (class default true, constructor 0x1455B1B60); how party kills count is inferred from the name only.
- `is_only_solo`: field and values verified; effect inferred from the name only.

### 2b. Source columns not imported

| Source column | In the source rows | In schema / struct | Reason |
|---|---|---|---|
| `KillTasks`, `BringTasks`, `RewardsItemList`, `NeedPremiums`, `NeedEquipments`, `NeedZones` | yes | yes | lists; own tables of this group |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_pkey` | `(quest_id)` | one id per asset path; 727 distinct paths in 727 quests |
| Foreign key | `quest_quest_id_fkey` | `quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | every quest has a map row (registry step runs first) |
| Foreign key | `quest_lock_quest_id_fkey` | `lock_quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | user decision K74: the registry keeps removed quests, so a patch that removes a lock quest does not stop the import; the dependent quest stays and the registry report lists the removed lock (`quest_map.md` rule 10). 14 of 14 resolve to a quest with an asset today, no cycle; the longest chain has 7 steps. 5 references point to the quest of the other nation, which works because the client compares hashes |
| Index | `quest_lock_quest_id_idx` | `(lock_quest_id)` | N-28 |
| Index | `quest_quest_hash_idx` | `(quest_hash)` | previous quest and opposite-faction check compare hashes |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Decided by the user (2026-12-07): every table stores our integer `quest_id`; `content.quest_map` maps it to the asset path and the Rise identifiers | Facts that led there: no Rise source has a quest number (`QuestAssetDB.ID` is 0 in all 729 rows); `QuestHash` is not unique (430 values for 727 quests) and cannot be the key; `QUEST_MANAGER.ID` numbers registrations, and taking the start row would leave 138 quests without a number (98 unregistered, 40 wheel quests registered only as type 10 or 11) and give 9 quests two; the asset path is the identity on the wire. The registry rules are in `quest_map.md` | user, DT_QuestAssetDB, QUEST_MANAGER, SDK `QuestStatusCPP` |
| 2 | One typed table per list instead of `content.quest_list(list_kind)` | The lists have different fields (17, 4, 7, 2 fields or a single value). A generic table would need nullable columns for all of them and could have no foreign keys | SDK |
| 3 | Missing properties are stored with the class default | Unreal omits them in the file, but the client works with the default | constructor 0x1455B1B60 |
| 4 | 0 stays 0 ("no limit", "none"), it does not become NULL | 1:1 values; the client code tests for 0 | 0x1455E1D90 |
| 5 | `Hour` → `repeat_hours`, `RP` → `battle_point`, `FirendQuestHash` → `friend_quest_hash` | meaning proven by the client code; unit suffix N-13, spelling N-10 and N-23 | section 2 |
| 6 | Texts are imported although the server does not send them | 727 short rows; useful for admin and logs (QuestLog contains the quest name) | SDK `QuestLog` |
| 7 | `slot_teleport_item_id` has no foreign key, only a checked reference to `content.item(item_id)` | 0 means none and is kept 1:1; the 378 non-zero values are all 910352000 "Monster Tracker Scroll", which exists | data, ro-ramtables ITEMEXT |

### Relation of the quest sources

| | `QUEST_MANAGER` (RAM) | `pak_quest_assets.jsonl` | `quests_joined.jsonl` |
|---|---|---|---|
| Content | which NPC starts or ends which quest, active or not | the quest itself: conditions, tasks, rewards, texts | QUEST_MANAGER plus 5 asset fields |
| Rows | 671 | 727 | 671 |
| Join | `AssetPath` = object path | | already joined |

- Only in QUEST_MANAGER: 1 path (`Haggard/Kesme/DefeatTrollBeasts`, ID 392, disabled).
- Only in the paks: 98 quests without a registration; they cannot be taken from an NPC.
- `quests_joined.jsonl` is derived from the other two by a script and holds no value of its own: all 671 rows equal the projection, its asset fields are 5 of 49. It is **not imported**.
- `pak_quests.jsonl` is not used either: it keeps only the asset name of `LockQuest`, and that name exists for both nations.
- Conflict: `Nation` differs from `QuestNation` in 48 rows. 40 are wheel rows with nation 0. 8 rows say Lunaskar for a Protean quest (ID 202, 577, 604, 611, 613, 615, 669, 1699). For the permission the asset wins (the client checks `QuestNation`); both values are stored.

### Flags for special quests

| Kind of quest | Expressed by | Quests |
|---|---|---|
| repeatable at once | `is_repeatable_quest` | 18 |
| hourly, daily, weekly, monthly | `repeat_hours` (1: 49 quests; 8 to 24: 42; 168: 4; 311 and 360: 4; 720: 8) | 107 |
| wheel, solo / party | `quest_system_type` 2, `is_only_solo` / `is_party`, registration type 10 / 11, `quest_expiration_minute` 240 | 20 / 20 |
| nation | `quest_nation` | 480 |
| class | no class condition on a quest; only rewards (`player_class_type`) and skill quests have one | — |
| premium, equipment, zone | `quest_required_premium`, `quest_required_equipment`, `quest_required_zone` | 56, 8, 4 |
| level | `minimum_level`, `maximum_level` | 724, 409 |
| event (Ramadan, Christmas, sponsors) | no flag; switched by `status` of the registration | — |

### What the data describes and what needs scripts

- Completely in the data: who may take a quest and when, previous quest, kill and item tasks, all rewards, choice of reward, repetition, expiry. Every one of the 727 quests has at least one kill or item task and none has both, so one generic Rust implementation covers all of them.
- Reachable in this build: 476 quests start at an NPC through an active type 1 registration, and 40 come from the wheel (types 10 and 11): 516. The other 211 cannot be started: 113 have only disabled registrations and 98 have none.
- Not in the data, so Luau or server settings: dialog flow at the NPC, which quest the wheel selects, switching event quests on and off. The client does contain the structures of the daily reset and the wheel (`EQuestDailyResetType`, `QuestResetInfo`, `PLAYER_EVENT_TIMING`, console commands `quest.setresettime`, `quest.addresetquesthash`); their persistent state is designed in `quest_progress.md` section 4 and the tables `player_event_timing`, `character_quest_reset`, `account_quest_reset`, `quest_reset_hash`, `quest_disabled_hash`. Only the values (reset time, hash lists, spin rule) are missing.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of `slot_teleport_add_cooldown` (30 everywhere) | quest teleport (Phase 5) | observation or client code of Server_TeleportQuestSlot |
| 2 | Do kills of party members count when `is_party` is true, and what does `is_only_solo` block? | party quests | observation |
| 3 | Does `is_auto_complete_quest` allow turn-in from anywhere? | turn-in check | **answered 2026-12-22: yes** (`docs/phase-5/re-turn-in-answers.md`); a remote request for a quest without the flag was not seen |
| 4 | A patch could set `is_account_quest` on a quest (false in all 727 today). Progress is stored per character; account quests would need an account progress table, and the registry step reports such a change | account quests | report of the registry step; design when it happens |

## 6. Verification

- **Parity:** 727 source rows = 727 DB rows; `ro-import report` diff 0.
- **Sample row:** the quest of path `/Game/MMO/Quests/DeathValleyQuest/Lunaskar/50KillDevelop.50KillDevelop` (quest_id 1 after the first import; minimum_level 74, maximum_level 76, repeat_hours 9, quest_nation 1, regional_limit 1, quest_hash 2003522335, is_party false, is_all_item_give true by default).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value exists in `EQuestAreaType`, `EQuestSystemType`, `Nation` (checked against the SDK dump; the enums must be in the catalog before the import test).

## 7. Extractor `quest_asset`

Used by the 11 imported tables of this group that come from pak assets. One extractor, one output shape per `part`.

**Input:** exactly one file, `data/quests/pak_quest_assets.jsonl` (7.0 MB, 895 records), written by `tools/ro-uexport` and taken into the snapshot from the `uexport` origin (task 14S-2, ruling P66). Each line is `{"path": <pak path>, "exports": [...]}`.

**Parameter:** `part`, required, one of the values in the table below.

**Reading rules**
1. Only exports with `Type` `Quest` or `SkillQuest` are used. Their record has exactly one export, with exactly the keys `Type`, `Name`, `Flags`, `Class`, `Package`, `Properties`.
2. The file holds one record per pak `path` (the exporter resolves base and patch pak itself and writes the current version once). A `path` that occurs twice is an error. (The prototype file of `riseonlinepoc` had every asset twice, 1804 records, and the last record won; the values the extractor reads are equal in both files, task 14S-2 report section 2.)
3. Assets are processed in byte order of `path`, list elements in array order.
4. Object path = `<Package>.<Name>`. For a Quest it must equal the property `AssetPath`.
5. Unreal stores only properties that differ from the class default. A missing property is written with the default of the client constructor (`UQuest` 0x1455B1B60, `USkillQuest` 0x1455A74F0):
   - `IsParty` true, `AllItemGive` true, `QuestSystemType` 1, `SlotTeleportAddCooldown` 30
   - `SkillId` -1, SkillQuest `QuestNation` 0, `QuestClassPlayer` 102, `QuestPlayerLvl` 80
   - `LockQuest` null; every other number 0, every other bool false, every other text empty, every list empty
   - `Name`, `AssetPath` and `SkillId` have no usable default: missing = row error
6. Structs inside lists are always complete; a missing or additional key is a row error.

**Value conversions**

| Source shape | Output |
|---|---|
| text `{Namespace, Key, SourceString, LocalizedString}` | `SourceString` |
| text `{CultureInvariantString: null or string}` | the string; null becomes an empty string |
| enum name `EQuestAreaType::EnemyPlayerKillArea` | integer of that member in the catalog enum (`EQuestAreaType`, `EQuestSystemType`, `EPremiumType`, `Nation`, `EPlayerClass`) |
| object reference `{ObjectName: "Quest'X'", ObjectPath: "/Game/.../X.0"}` (`LockQuest`) | `/Game/.../X.X` |
| int, bool, string | unchanged |

**Output**

| `part` | Rows today | One row per | Fields |
|---|---|---|---|
| `quest` | 727 | Quest | the 43 scalar fields of `UQuest` under their source names |
| `kill_task` | 626 | `KillTasks[i]` | `AssetPath`, `task_number` = i, the 16 fields of `QuestTaskKill` without `SlotName` |
| `kill_task_slot` | 1391 | `KillTasks[i].SlotName[j]` | `AssetPath`, `task_number` = i, `slot_number` = j, `SlotName` |
| `bring_task` | 646 | `BringTasks[i]` | `AssetPath`, `task_number` = i, `ItemToBringItemID`, `AmountToBring`, `NpcName` |
| `bring_task_slot` | 522 | `BringTasks[i].SlotName[j]` | as `kill_task_slot` |
| `reward_item` | 1275 | `RewardsItemList[i]` | `AssetPath`, `reward_number` = i, the 7 fields of `QuestRewardsItem` |
| `required_equipment` | 52 | `NeedEquipments[i]`, slot, item | `AssetPath`, `requirement_number` = i, `EquipmentSlots`, `ItemIDs` (every slot combined with every item) |
| `required_premium` | 224 | `NeedPremiums[i]` | `AssetPath`, `NeedPremiums` |
| `required_zone` | 4 | `NeedZones[i]` | `AssetPath`, `NeedZones` |
| `skill_quest` | 140 | SkillQuest | `AssetPath` (object path), `SkillId`, `QuestNation`, `QuestClassPlayer`, `QuestPlayerLvl`, `GoldReward`, `SecondaryGoldReward` |
| `skill_quest_cost_item` | 280 | `RewardItem[i]`, `SecondaryRewardItem[i]` | `SkillId`, `item_group` = 1 or 2, `item_number` = i, `ItemId`, `Amount` |

`file` is the input file, `location` is `<line>:exports[0].Properties<.List[i]...>`.

**Dropped list**

| Path | Reason |
|---|---|
| `exports[*]` of any other `Type` (4002 exports of 65 types in 28 packages today; the report prints their count) | UI widgets, textures and functions matched by the export filter; the DataTables among them are read from `pak_mmo_datatables.jsonl` by group 14g |
| `exports[].Flags`, `Class` | loader information, the same for every asset (`Type` is read: it selects the asset class) |
| `*.Namespace`, `*.Key` | localization key; the client translates itself |
| `*.LocalizedString` | equal to `SourceString`; checked for every text, a difference is an error |
| `CultureInvariantString` = null | stored as an empty string |

**Errors** (all are row errors with file and location): unknown property or struct key; wrong JSON type; unknown text shape; unknown enum member or enum prefix; `AssetPath` different from the object path; object reference whose name and path disagree; more than one export in a quest package; more than 5 kill tasks (the progress record has only `task1`..`task5`); a `NeedEquipments` entry with an empty slot or item list (the client treats it as fulfilled, which no row could express); missing or unknown `part`; a `LocalizedString` that differs from its `SourceString`; a pak `path` that occurs twice.

**Prototype result (2026-12-07):** all parts run without error. The field lists equal the SDK structs (Quest 49, QuestTaskKill 17, QuestTaskBring 4, QuestRewardsItem 7, SkillQuest 8 fields, no difference). 90 quests were read from the running client: 43 fields each, 3870 of 3870 values equal, defaults included.
