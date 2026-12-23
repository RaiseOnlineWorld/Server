# Client game-DB tables in RAM: inventory and authority

Status: 2026-12-07, Task 13b. Extracted with `tools/ro-ramtables` (procedure: [ram-tables.md](ram-tables.md)) from both client minidumps of build `2026-12-04` (`RiseOnline_InZone_20261203_173509.dmp` in a zone, `RiseOnline_shipping_20261203_165428.dmp` at character select; module TimeDateStamp 0xCF418050). Output: `C:\rizeonline\tmp\ram-tables\<dump name>\` (git-ignored; one JSONL per table, `inventory.json`, `pages/`). **All 90 extracted tables are byte-identical in the two dumps.** Every game-DB container address is proven by the loader that references the table's SQL text or name (`checks.anchor`, 83 of 83 ok), and rows read equal each container's own count for every table.

**Authority (replaces section 1 of `docs/brainstorm/authoritative-source-map.md` for these tables):** the `ro-ramtables` output is authoritative for every table below. The older `C:\riseonlinepoc\data\sqlite-extracted\live_ram_*.jsonl` and `pcache_*.jsonl` files are superseded: where they are right they are equal to the new output, and several are wrong (see the table). NULL cannot be told apart from 0, 0.0, false or "" in RAM.

## Build 2026-12-17 (17.0.0)

Extracted 2026-12-23 with `tools/ro-ramtables` (build file `builds/2026-12-17.toml`) from **one** minidump, taken in Dorion by the user (`dump2-inzone-official-17.0.0`; kept outside the repository, it holds the login data of its session). Module TimeDateStamp 0x30C48553, SizeOfImage 0x13F42000; engine globals from the type list of the same day. Every table is `extracted` (or `empty` as in 2026-12-04) with its anchor proven; there is no second dump, so the rule "both dumps identical" could not be checked. Output: `C:\rizeonline\tmp\ram-tables\dump2-inzone-17.0.0\`.

- **Addresses:** all tables moved by one amount per region: the sharded maps by 0x1D2090, the maps of the first group by 0x1CBD80 (SPESIFIC_TITLE_BONUS one slot further), those from PREMIUM_ITEM on in the same order but with five new map slots between RANK_REWARDS and COEFFICIENT, the arrays by 0x1D20E0 and from GATHERING_BONUS on by 0x1D23D0. The five new slots (0x50 bytes each) are empty in this dump and not configured: no loader of a known table references them, and the client schema has no new table. Five slots for the five `FISH_*` structs below is a guess; the RE queue has it as C4.
- **Client schema:** the 88 tables are column for column those of 2026-12-04 (`ro-ramtables schema`: 35 read whole, 54 equal to the known text, 0 unreadable).
- **Privacy:** no word of the private list, no e-mail address and no user path in any output file.
- **The `FISH_*` structs** of the new type list (`FISH_AREA`, `FISH_DROP_POOL`, `FISH_INFO`, `FISH_EQUIP`, `FISH_EQUIP_POOL`) have no table in the client's database, no SQL text and no loader in the module: only their reflection names. They are the official server's tables; the client keeps reading fishing from the level actors and the data assets.

| Table | Rows 2026-12-04 | Rows 2026-12-17 | | What changed |
|---|---|---|---|---|
| `ITEMBASE` | 2832 | 2834 | changed | +2: Training Sword 508220000, 800655000 (bingo chip of 2027) |
| `ITEMEXT_0` | 248 | 249 | changed | new rows or changed rows, see below |
| `ITEMEXT_1` | 1152 | 1152 | equal |  |
| `ITEMEXT_2` | 232 | 232 | equal |  |
| `ITEMEXT_3` | 203 | 203 | equal |  |
| `ITEMEXT_4` | 131 | 131 | equal |  |
| `ITEMEXT_5` | 60 | 61 | changed | new rows or changed rows, see below |
| `ITEMEXT_6` | 3197 | 3198 | changed | new rows or changed rows, see below |
| `ITEMEXT_7` | 130 | 130 | equal |  |
| `ITEMEXT_8` | 154 | 155 | changed | new rows or changed rows, see below |
| `ITEMEXT_9` | 185 | 186 | changed | new rows or changed rows, see below |
| `ITEMEXT_10` | 402 | 405 | changed | new rows or changed rows, see below |
| `ITEMEXT_11` | 144 | 144 | equal |  |
| `ITEMEXT_12` | 141 | 142 | changed | new rows or changed rows, see below |
| `ITEMEXT_13` | 1236 | 1236 | equal |  |
| `ITEMEXT_14` | 1236 | 1236 | equal |  |
| `ITEMEXT_15` | 1236 | 1236 | equal |  |
| `ITEMEXT_16` | 1260 | 1260 | equal |  |
| `ITEMEXT_17` | 1256 | 1256 | equal |  |
| `ITEMEXT_18` | 227 | 231 | changed | new rows or changed rows, see below |
| `ITEMEXT_19` | 233 | 237 | changed | new rows or changed rows, see below |
| `ITEMEXT_20` | 227 | 231 | changed | new rows or changed rows, see below |
| `ITEMEXT_21` | 278 | 282 | changed | new rows or changed rows, see below |
| `ITEMEXT_22` | 2769 | 2773 | changed | new rows or changed rows, see below |
| `ITEMEXT_23` | 1370 | 1370 | changed | new rows or changed rows, see below |
| `ITEMEXT_24` | 420 | 420 | changed | new rows or changed rows, see below |
| `ITEMEXT_25` | 252 | 252 | equal |  |
| `ITEMEXT_26` | 315 | 315 | changed | new rows or changed rows, see below |
| `ITEMEXT_27` | 231 | 231 | equal |  |
| `ITEMEXT_28` | 273 | 273 | equal |  |
| `ITEMEXT_29` | 63 | 63 | equal |  |
| `ITEMEXT_30` | 147 | 147 | equal |  |
| `ITEMEXT_31` | 231 | 231 | changed | new rows or changed rows, see below |
| `ITEMEXT_32` | 357 | 357 | changed | new rows or changed rows, see below |
| `ITEMEXT_33` | 336 | 336 | changed | new rows or changed rows, see below |
| `ITEMEXT_34` | 525 | 525 | changed | new rows or changed rows, see below |
| `ITEMEXT_35` | 294 | 294 | changed | new rows or changed rows, see below |
| `ITEMEXT_36` | 399 | 399 | changed | new rows or changed rows, see below |
| `ITEMEXT_37` | 1218 | 1218 | equal |  |
| `ITEMEXT_38` | 1218 | 1218 | equal |  |
| `ITEMEXT_39` | 1218 | 1218 | equal |  |
| `ITEMEXT_40` | 1218 | 1218 | equal |  |
| `ITEMEXT_41` | 1260 | 1260 | equal |  |
| `ITEMEXT_42` | 0 | 0 | equal |  |
| `ITEMEXT_43` | 0 | 0 | equal |  |
| `ITEMEXT_44` | 0 | 0 | equal |  |
| `SET_ITEM` | 5995 | 6045 | changed | +50 |
| `SET_ITEMEXTRA` | 1976 | 1976 | equal |  |
| `MAGIC` | 1891 | 1894 | changed | +3, 3 changed |
| `MAGIC_TYPE1` | 276 | 276 | equal |  |
| `MAGIC_TYPE2` | 86 | 86 | equal |  |
| `MAGIC_TYPE3` | 665 | 665 | equal |  |
| `MAGIC_TYPE4` | 740 | 740 | changed | 4 rows changed |
| `MAGIC_TYPE5` | 26 | 26 | equal |  |
| `MAGIC_TYPE6` | 1 | 1 | equal |  |
| `MAGIC_TYPE7` | 18 | 18 | equal |  |
| `MAGIC_TYPE8` | 33 | 33 | equal |  |
| `MAGIC_TYPE9` | 17 | 17 | equal |  |
| `MAGIC_TYPE18` | 223 | 226 | changed | +3 |
| `MAGIC_TRIGGER` | 24 | 24 | equal |  |
| `LEVEL_UP` | 100 | 100 | equal |  |
| `COEFFICIENT` | 30 | 30 | equal |  |
| `PREMIUM_ITEM` | 9 | 9 | equal |  |
| `PREMIUM_ITEM_EXP` | 31 | 31 | equal |  |
| `CHANGE_ITEM` | 2681 | 2681 | equal |  |
| `EVENTGIFT_MANAGER` | 0 | 0 | equal |  |
| `GATHERING_TOOLS` | 979 | 979 | equal |  |
| `BONUS_MAXLIMIT` | 60 | 60 | changed | 1 row changed |
| `BONUS_CLAMPLIMIT` | 51 | 51 | changed | 1 row changed |
| `RATE_INFO_UPGRADE` | 0 | 0 | equal |  |
| `RATE_INFO_MONSTER` | 3706 | 3189 | changed | -524: the rune pools 11001 to 11003 are no longer dropped (521 monsters lose one row); +7 for Hexcaller 70037; Snowman 62002: bingo chip 800653000 -> 800655000 |
| `RATE_INFO_MONSTER_POOL` | 2949 | 2937 | changed | -12: the rune pools 11001 to 11003 are gone |
| `RATE_INFO_EXCHANGE` | 1695 | 1695 | equal |  |
| `RATE_INFO_EXCHANGE_POOL` | 936 | 936 | equal |  |
| `CLASS_REDUCE` | 4 | 4 | equal |  |
| `RANK_REWARDS` | 10 | 10 | equal |  |
| `SPESIFIC_TITLE_BONUS` | 21 | 21 | equal |  |
| `QUEST_MANAGER` | 671 | 797 | changed | +126 new quests (Lunaskar 60, Protean 60, Haddar 3, Hagard 3); 172 rows switched off, 10 on |
| `SELLINGITEM` | 615 | 615 | equal |  |
| `DMCharacterData` | 48 | 48 | equal |  |
| `GATHERING_BONUS` | 18 | 18 | equal |  |
| `ITEM_RUNEGEARSCORE` | 273 | 273 | equal |  |
| `TB_SHARED_SETTINGS` | 1 | 1 | equal |  |
| `DT_Masks_Slice` | 875 | 875 | equal |  |
| `DT_InputActionList` | 47 | 47 | changed | 3 rows replaced, 1 changed |
| `DT_SettingsTooltipData` | 20 | 20 | equal |  |
| `MMOCraftInfoLevel_ExpLevel` | 900 | 900 | equal |  |
| `MMODeveloperSettings_WorldGlobalSettings` | 13 | 13 | equal |  |
| `WordMovementSettingAsset_MovementSettings` | 4 | 4 | equal |  |
| `GameplayTagsSettings_GameplayTagList` | 35 | 35 | equal |  |

Items: the level requirement of 248 equipment rows drops from 80 to 75 (`ITEMEXT_23`, `_24`, `_26`, `_31` to `_36`) and of 3 rows to 25 (`ITEMEXT_22`), matching the patch notes; `ITEMEXT_18` to `_22` get 4 rows each, single rows elsewhere. Shops (`SELLINGITEM`), experience levels (`LEVEL_UP`), class coefficients and premium are byte for byte the same.

## Every table of the client schema

| Table | Rows | Container (address) | Struct | Older file: result | Authoritative now |
|---|---:|---|---|---|---|
| ITEMBASE | 2832 | ShardedMap 0x14C39FB50 | ITEMTABLEBASE | 2825 rows, all equal; 7 rows fewer (taken in the lobby after a reconnect; the old in-world pass also saw 2832) | `ram-tables/<dump>/ITEMBASE.jsonl` |
| ITEMEXT_0 | 248 | ShardedMap 0x14C3A4B60 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_0.jsonl` |
| ITEMEXT_1 | 1152 | ShardedMap 0x14C3A9B68 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_1.jsonl` |
| ITEMEXT_2 | 232 | ShardedMap 0x14C3AEB70 | ITEMTABLE | equal; `pcache_ITEMEXT_2` 5 rows equal | `ram-tables/<dump>/ITEMEXT_2.jsonl` |
| ITEMEXT_3 | 203 | ShardedMap 0x14C3B3B78 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_3.jsonl` |
| ITEMEXT_4 | 131 | ShardedMap 0x14C3B8B80 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_4.jsonl` |
| ITEMEXT_5 | 60 | ShardedMap 0x14C3BDB88 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_5.jsonl` |
| ITEMEXT_6 | 3197 | ShardedMap 0x14C3C2B90 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_6.jsonl` |
| ITEMEXT_7 | 130 | ShardedMap 0x14C3C7B98 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_7.jsonl` |
| ITEMEXT_8 | 154 | ShardedMap 0x14C3CCBA0 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_8.jsonl` |
| ITEMEXT_9 | 185 | ShardedMap 0x14C3D1BA8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_9.jsonl` |
| ITEMEXT_10 | 402 | ShardedMap 0x14C3D6BB0 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_10.jsonl` |
| ITEMEXT_11 | 144 | ShardedMap 0x14C3DBBB8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_11.jsonl` |
| ITEMEXT_12 | 141 | ShardedMap 0x14C3E0BC0 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_12.jsonl` |
| ITEMEXT_13 | 1236 | ShardedMap 0x14C3E5BC8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_13.jsonl` |
| ITEMEXT_14 | 1236 | ShardedMap 0x14C3EABD0 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_14.jsonl` |
| ITEMEXT_15 | 1236 | ShardedMap 0x14C3EFBD8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_15.jsonl` |
| ITEMEXT_16 | 1260 | ShardedMap 0x14C3F4BE0 | ITEMTABLE | equal; `pcache_ITEMEXT_16` 6 rows equal | `ram-tables/<dump>/ITEMEXT_16.jsonl` |
| ITEMEXT_17 | 1256 | ShardedMap 0x14C3F9BE8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_17.jsonl` |
| ITEMEXT_18 | 227 | ShardedMap 0x14C3FEBF0 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_18.jsonl` |
| ITEMEXT_19 | 233 | ShardedMap 0x14C403BF8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_19.jsonl` |
| ITEMEXT_20 | 227 | ShardedMap 0x14C408C00 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_20.jsonl` |
| ITEMEXT_21 | 278 | ShardedMap 0x14C40DC08 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_21.jsonl` |
| ITEMEXT_22 | 2769 | ShardedMap 0x14C412C10 | ITEMTABLE | none (old: "never loaded"): **new** | `ram-tables/<dump>/ITEMEXT_22.jsonl` |
| ITEMEXT_23 | 1370 | ShardedMap 0x14C417C18 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_23.jsonl` |
| ITEMEXT_24 | 420 | ShardedMap 0x14C41CC20 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_24.jsonl` |
| ITEMEXT_25 | 252 | ShardedMap 0x14C421C28 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_25.jsonl` |
| ITEMEXT_26 | 315 | ShardedMap 0x14C426C30 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_26.jsonl` |
| ITEMEXT_27 | 231 | ShardedMap 0x14C42BC38 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_27.jsonl` |
| ITEMEXT_28 | 273 | ShardedMap 0x14C430C40 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_28.jsonl` |
| ITEMEXT_29 | 63 | ShardedMap 0x14C435C48 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_29.jsonl` |
| ITEMEXT_30 | 147 | ShardedMap 0x14C43AC50 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_30.jsonl` |
| ITEMEXT_31 | 231 | ShardedMap 0x14C43FC58 | ITEMTABLE | only `pcache_ITEMEXT_31` (24 rows, equal); 207 rows **new** | `ram-tables/<dump>/ITEMEXT_31.jsonl` |
| ITEMEXT_32 | 357 | ShardedMap 0x14C444C60 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_32.jsonl` |
| ITEMEXT_33 | 336 | ShardedMap 0x14C449C68 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_33.jsonl` |
| ITEMEXT_34 | 525 | ShardedMap 0x14C44EC70 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_34.jsonl` |
| ITEMEXT_35 | 294 | ShardedMap 0x14C453C78 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_35.jsonl` |
| ITEMEXT_36 | 399 | ShardedMap 0x14C458C80 | ITEMTABLE | equal; `pcache_ITEMEXT_36` 6 rows equal | `ram-tables/<dump>/ITEMEXT_36.jsonl` |
| ITEMEXT_37 | 1218 | ShardedMap 0x14C45DC88 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_37.jsonl` |
| ITEMEXT_38 | 1218 | ShardedMap 0x14C462C90 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_38.jsonl` |
| ITEMEXT_39 | 1218 | ShardedMap 0x14C467C98 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_39.jsonl` |
| ITEMEXT_40 | 1218 | ShardedMap 0x14C46CCA0 | ITEMTABLE | equal | `ram-tables/<dump>/ITEMEXT_40.jsonl` |
| ITEMEXT_41 | 1260 | ShardedMap 0x14C471CA8 | ITEMTABLE | none (old: odd tables "never load"): **new** | `ram-tables/<dump>/ITEMEXT_41.jsonl` |
| ITEMEXT_42 | 0 | ShardedMap 0x14C476CB0 | ITEMTABLE | none | `ram-tables/<dump>/ITEMEXT_42.jsonl` (empty) |
| ITEMEXT_43 | 0 | ShardedMap 0x14C47BCB8 | ITEMTABLE | none | `ram-tables/<dump>/ITEMEXT_43.jsonl` (empty) |
| ITEMEXT_44 | 0 | ShardedMap 0x14C480CC0 | ITEMTABLE | none | `ram-tables/<dump>/ITEMEXT_44.jsonl` (empty) |
| SET_ITEM | 5995 | ShardedMap 0x14C38BB10 | SET_ITEMS | equal (all rows, all columns) | `ram-tables/<dump>/SET_ITEM.jsonl` |
| SET_ITEMEXTRA | 1976 | ShardedMap 0x14C390B20 | SET_ITEMS | equal (all rows, all columns) | `ram-tables/<dump>/SET_ITEMEXTRA.jsonl` |
| MAGIC | 1891 | ShardedMap 0x14C381AF0 | MAGIC_TABLE | `MAGIC_TABLE` same 1891 rows (column `HP` there, `hp` in schema; `RegItem` member has no column) | `ram-tables/<dump>/MAGIC.jsonl` |
| MAGIC_TYPE1 | 276 | ShardedMap 0x14C34AA40 | MAGIC_TYPE1 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE1.jsonl` |
| MAGIC_TYPE2 | 86 | ShardedMap 0x14C34FA50 | MAGIC_TYPE2 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE2.jsonl` |
| MAGIC_TYPE3 | 665 | ShardedMap 0x14C354A60 | MAGIC_TYPE3 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE3.jsonl` |
| MAGIC_TYPE4 | 740 | ShardedMap 0x14C359A70 | MAGIC_TYPE4 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE4.jsonl` |
| MAGIC_TYPE5 | 26 | ShardedMap 0x14C35EA80 | MAGIC_TYPE5 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE5.jsonl` |
| MAGIC_TYPE6 | 1 | ShardedMap 0x14C363A90 | MAGIC_TYPE6 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE6.jsonl` |
| MAGIC_TYPE7 | 18 | ShardedMap 0x14C368AA0 | MAGIC_TYPE7 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE7.jsonl` |
| MAGIC_TYPE8 | 33 | ShardedMap 0x14C36DAB0 | MAGIC_TYPE8 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE8.jsonl` |
| MAGIC_TYPE9 | 17 | ShardedMap 0x14C372AC0 | MAGIC_TYPE9 | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TYPE9.jsonl` |
| MAGIC_TYPE18 | 223 | ShardedMap 0x14C377AD0 | MAGIC_TYPE18 | **wrong stride**: 209 raw slots; 196 keys valid, 13 are text/pointer garbage; values undecoded | `ram-tables/<dump>/MAGIC_TYPE18.jsonl` |
| MAGIC_TRIGGER | 24 | ShardedMap 0x14C37CAE0 | MAGIC_TRIGGER | equal (all rows, all columns) | `ram-tables/<dump>/MAGIC_TRIGGER.jsonl` |
| LEVEL_UP | 100 | Map 0x14BEE45F0 | LEVEL_UP | equal (all rows, all columns) | `ram-tables/<dump>/LEVEL_UP.jsonl` |
| COEFFICIENT | 30 | Map 0x14BEEC2A0 | CLASS_COEFFICIENT | equal (all rows, all columns) | `ram-tables/<dump>/COEFFICIENT.jsonl` |
| PREMIUM_ITEM | 9 | Map 0x14BEEBEE0 | PREMIUM_ITEM | equal (all rows, all columns) | `ram-tables/<dump>/PREMIUM_ITEM.jsonl` |
| PREMIUM_ITEM_EXP | 31 | Map 0x14BEEBF30 | PREMIUM_ITEM_EXP | equal (all rows, all columns) | `ram-tables/<dump>/PREMIUM_ITEM_EXP.jsonl` |
| CHANGE_ITEM | 2681 | Map 0x14BEE4820 | ChangeItemData | **wrong**: 51 raw slots of another structure (stride wrong); 50 keys collide with IDs by chance | `ram-tables/<dump>/CHANGE_ITEM.jsonl` |
| EVENTGIFT_MANAGER | 0 | Map 0x14BEE47D0 | EVENTGIFT_MANAGER | 0 rows (same) | `ram-tables/<dump>/EVENTGIFT_MANAGER.jsonl` (empty) |
| GATHERING_TOOLS | 979 | Map 0x14BEEC020 | GatheringTools | none: **new** | `ram-tables/<dump>/GATHERING_TOOLS.jsonl` |
| BONUS_MAXLIMIT | 60 | Map 0x14BEEBF80 | BONUS_MAXLIMIT | `UNK_14beebf80` (60 raw slots, wrong stride: 40 keys valid): **wrong label** | `ram-tables/<dump>/BONUS_MAXLIMIT.jsonl` |
| BONUS_CLAMPLIMIT | 51 | Map 0x14BEEBFD0 | BONUS_CLAMPLIMIT | none: **new** | `ram-tables/<dump>/BONUS_CLAMPLIMIT.jsonl` |
| RATE_INFO_UPGRADE | 0 | Map 0x14BEEC0C0 | RATE_INFO_UPGRADE | none: **new** | `ram-tables/<dump>/RATE_INFO_UPGRADE.jsonl` (empty) |
| RATE_INFO_MONSTER | 3706 | Map 0x14BEEC110 | RATE_INFO_MONSTER | none: **new** | `ram-tables/<dump>/RATE_INFO_MONSTER.jsonl` |
| RATE_INFO_MONSTER_POOL | 2949 | Map 0x14BEEC160 | RATE_INFO_MONSTER_POOL | none: **new** | `ram-tables/<dump>/RATE_INFO_MONSTER_POOL.jsonl` |
| RATE_INFO_EXCHANGE | 1695 | Map 0x14BEEC1B0 | RATE_INFO_EXCHANGE | none: **new** | `ram-tables/<dump>/RATE_INFO_EXCHANGE.jsonl` |
| RATE_INFO_EXCHANGE_POOL | 936 | Map 0x14BEEC200 | RATE_INFO_EXCHANGE_POOL | none: **new** | `ram-tables/<dump>/RATE_INFO_EXCHANGE_POOL.jsonl` |
| CLASS_REDUCE | 4 | Map 0x14BEEC2F0 | CLASS_REDUCE | none: **new** | `ram-tables/<dump>/CLASS_REDUCE.jsonl`; `Id` only in `pages/CLASS_REDUCE.jsonl` (character-select dump) |
| RANK_REWARDS | 10 | Map 0x14BEEC250 | PlayerRankingRewardInfo | none: **new** | `ram-tables/<dump>/RANK_REWARDS.jsonl`; all 15 columns in `pages/RANK_REWARDS.jsonl` (character-select dump) |
| SPESIFIC_TITLE_BONUS | 21 | Map 5 containers from 0x14BEE5810 | SPESIFIC_TITLE_BONUS | none: **new** | `ram-tables/<dump>/SPESIFIC_TITLE_BONUS.jsonl` |
| QUEST_MANAGER | 671 | Map 7 containers from 0x14BEE4640 | QUEST_MANAGER | 671 rows equal (old `_containers` dropped: derivable from Type/Status/Nation); the 7 per-container files are subsets of it | `ram-tables/<dump>/QUEST_MANAGER.jsonl` |
| SELLINGITEM | 615 | Array 0x14C485DE0 | SELLINGITEM | equal (615 rows incl. 2 exact repeats, which memory holds too) | `ram-tables/<dump>/SELLINGITEM.jsonl` |
| DMCharacterData | 48 | Array 0x14C485DA0 | DeathMatchCharacterData | equal (all rows, all columns) | `ram-tables/<dump>/DMCharacterData.jsonl` |
| GATHERING_BONUS | 18 | Array 0x14C48EB68 | GATHERING_BONUS | none: **new** | `ram-tables/<dump>/GATHERING_BONUS.jsonl` |
| ITEM_RUNEGEARSCORE | 273 | Array 11 containers from 0x14C485DF0 | RuneGearScoreDB | **wrong label and stride**: 10 raw slots that are pieces of other rows (e.g. key 12 with RANK_REWARDS-like bytes) | `ram-tables/<dump>/ITEM_RUNEGEARSCORE.jsonl` |
| TB_SHARED_SETTINGS | 1 | Array 0x14C48ECB0 | SHARED_SETTINGS | none: **new** | `ram-tables/<dump>/TB_SHARED_SETTINGS.jsonl` |
| DT_Masks_Slice | 875 | datatable | ArmorMask | not in the pak export: **new** | `ram-tables/<dump>/DT_Masks_Slice.jsonl` |
| DT_InputActionList | 47 | datatable | SKeyAction | not in the pak export: **new** | `ram-tables/<dump>/DT_InputActionList.jsonl` |
| DT_SettingsTooltipData | 20 | datatable | FSettingsTooltipRow | not in the pak export: **new** | `ram-tables/<dump>/DT_SettingsTooltipData.jsonl` |
| MMOCraftInfoLevel_ExpLevel | 900 | object array | CareerLevelUP | not in the pak export: **new** | `ram-tables/<dump>/MMOCraftInfoLevel_ExpLevel.jsonl` |
| MMODeveloperSettings_WorldGlobalSettings | 13 | object array | WorldGlobalSettings | not in the pak export: **new** | `ram-tables/<dump>/MMODeveloperSettings_WorldGlobalSettings.jsonl` |
| WordMovementSettingAsset_MovementSettings | 4 | object array | WordMovementSetting | not in the pak export: **new** | `ram-tables/<dump>/WordMovementSettingAsset_MovementSettings.jsonl` |
| GameplayTagsSettings_GameplayTagList | 35 | object array | GameplayTagTableRow | not in the pak export: **new** | `ram-tables/<dump>/GameplayTagsSettings_GameplayTagList.jsonl` |
| GATHERING_TOOLBONUS | - | none | - | - | not loaded by the client (no code reference to the name) |
| ItemList | - | none | - | - | not loaded by the client |
| ZONE_BONUS | - | none | - | - | not loaded by the client (no code reference to the name) |
| sqlite_sequence | - | none | - | - | not loaded by the client |
| test | - | none | - | - | not loaded by the client (leftover table) |

Notes on the table:

- **Not loaded** means no code in the module references the table name (ASCII or UTF-16); the client never reads it, so no RAM data exists. Its rows can only come from an offline decryption of the database or from the official server.
- **QUEST_MANAGER**: the loader keeps only Type 1, 2, 10, 11, 12 and splits rows into five maps by Type and two arrays of disabled rows (Status 0) by nation; rows of nation 0 are in both arrays (71 merged). Rows of other types are dropped by the client.
- **SPESIFIC_TITLE_BONUS**: `WHERE status = 1`; four more arrays (one per rank_type) hold the same 21 rows (merged).
- **ITEM_RUNEGEARSCORE**: 11 arrays by ItemClass (4 empty); 273 rows with unique Id.
- **CLASS_REDUCE**: the struct member is `ClassType`, not `Id`, so the loader drops `Id` and `ClassType` stays 0; the TMap key (row position) is written as `_load_index`. The page cache restores `Id` (below).
- **RANK_REWARDS**: `WHERE ItemID > 0 ORDER BY ZoneID, GroupID, RankingIndex, DropRate DESC`; `GroupDescription` and `Status` have no member. The page cache holds the complete table (below).
- **RATE_INFO_UPGRADE**: the container exists (loader `RATE_INFO_UPGRADE`, no filter) and is empty in both dumps: the client database ships this table without rows. Upgrade rates are not in the client.
- **EVENTGIFT_MANAGER**: `WHERE Status = 1`, empty: no active event gift in the database at capture time.
- **SELLINGITEM**: two rows are exact repeats inside the client's array; they are kept (inventory `repeats_within_container = 2`); `ro-import` collapses them with `collapse_identical`.
- **ITEMBASE**: the loader counter says 2835, exactly 3 above the rows the shards hold, in both dumps; declared in the build file (`loader_counter_excess`), any other difference fails. The likely cause (result rows with a repeated Num replacing earlier ones) is not verified. `strNameYeni`, `strDescYeni`, `strFilesYeni` have no member.
- Byte-wide struct members (Kind, Slot, Race, Class, ... in ITEMBASE/ITEMEXT; Type and levels in PREMIUM_ITEM_EXP) are `uint8`: a database value above 255 would arrive truncated. The inventory lists stored type, declared type and range per column.
- References checked on the zone dump with `tools/ro-ramtables/analysis/check_references.py`: SELLINGITEM.ItemNum (613), CHANGE_ITEM RequiredID*/GiveItem* (5444/2681), RANK_REWARDS.ItemID, GATHERING_TOOLS.Id, RATE_INFO_*_POOL.ItemID all exist as ITEMEXT Num values; RATE_INFO_MONSTER.ItemID is an item Num (488) or a RATE_INFO_MONSTER_POOL PoolID (3213), 5 values are neither (11011, 11008 twice each, 55006); RATE_INFO_EXCHANGE.ItemID is an item Num (1582) or an exchange PoolID (113). ITEMBASE.Ext is 0..41 for every row.
- Old files that are not tables: `live_ram_UNK_14bee45a0` (316 int-keyed slots next to LEVEL_UP; no game-DB loader writes it), `UNK_14bef9d20`, `TARRAY_14c485cc8` (raw), `ITEMBASE_FULL` (empty). `pcache_AMBIG_SET_ITEM__SET_ITEMEXTRA` (187 rows) are SET_ITEM rows, all equal to the new SET_ITEM.

## The prototype's files (G-K36-04, G-K36-05)

Until 2026-12-22 a snapshot also held 66 files of the prototype `riseonlinepoc`, and eight tables were imported from them. No tool of this repository could make them from a new client. Now every file of a snapshot is made by `ro-ramtables` or `ro-uexport`. `tools/ro-ramtables/analysis/compare_prototype_files.py` compared old and new for build 2026-12-04: **no value differs.**

| Prototype file | Now | Differences |
|---|---|---|
| `live_ram_LEVEL_UP`, `_DMCharacterData`, `_PREMIUM_ITEM`, `_PREMIUM_ITEM_EXP`, `_SELLINGITEM` | `dump_ram_<TABLE>` | values equal (100, 48, 9, 31, 615 rows); other order of the rows in all but LEVEL_UP |
| `live_ram_COEFFICIENT` | `dump_ram_COEFFICIENT` | 30 rows; seven columns are spelled as in the schema (`club`, `spear`, `bow`, `jamadar`, `hp`, `mp`, `SP` became `Club`, `Spear`, `Bow`, `Jamadar`, `Hp`, `Mp`, `Sp`); 318 numbers are the same 32-bit float written shorter (`0.0026` for `0.0026000000070780516`). The columns are `real`, so the database holds the same; the level-1 HP and MP come out the same |
| `live_ram_QUEST_MANAGER` | `dump_ram_QUEST_MANAGER` | 671 rows equal; the column `_containers`, which was ignored, is gone |
| `data/character-creation-rules.json` | `DT_CharacterGenderDefineGroupDB` and the start actors of `L_Dorion`, both in the `ro-uexport` files | 16 races with nation, class family and stored class equal; both start points equal |
| `data/character-initial-values.json` | parameters of `docs/data/mapping/class_start.toml`; its 28 captured values stand in a test | they are captures of the official server, not client data |
| `signature_scan/sqlite_master_game_db.sql` | `schema/client_schema.sql` (`ro-ramtables schema`) | 88 tables and 1 index with the same root pages and texts. 35 were read whole from the in-zone dump; of the other 54 the dump holds root page, length and beginning, and all three are equal |
| `data/quests/quests_joined.jsonl` | dropped: no mapping reads it | its 671 rows are QUEST_MANAGER with quest names, which `pak_quest_assets.jsonl` has |
| the other `live_ram_*` and `pcache_*` | dropped: no mapping reads them | superseded, see the table above; three undecoded blocks (G-K36-08) stay in the prototype only |

Table documents that name `signature_scan/sqlite_master_game_db.sql` or a `live_ram_*` file as a source describe where the finding was made.

## Table-shaped data outside the game DB

All loaded `UDataTable`s are in `data/database/pak_mmo_datatables.jsonl` (same row counts in RAM) except: `DT_Masks_Slice` (875, armor mask slices), `DT_InputActionList` (47, key bindings), `DT_SettingsTooltipData` (20, settings tooltips) and `MonsterInfoDb` (1104, already exported as `data/database/monster-info.jsonl`, not re-extracted). UObject arrays of `TableRowBase` structs with rows: the crafting career DataAssets (`MMOCraftInfoLevel.ExpLevel`, 18 assets x 50 levels, not in the pak DataTable export), `MMODeveloperSettings.WorldGlobalSettings` (13 worlds), `WordMovementSettingAsset.MovementSettings` (4), `GameplayTagsSettings.GameplayTagList` (35); all extracted. `MMOInstance_C.RegaliaBrushes` (20) is a copy of `DT_RegaliaIcons` (in the pak export). Empty in both dumps: `MyGameInstance.MonsterList` (NpcTable), `MMOGameState.AllZoneInfoArray` (ZoneInfo), `PlayerControllerNative.QuestListDb`, the per-widget caches. No container of NpcTable, NpcTablePos, ZONE_BONUS_PERCENT, PlayerInfoDb or QuestDb rows exists in either dump; no player or account data was extracted.

## Columns and rows the client drops (part 4)

The SQLite page cache of each dump was scanned (`ro-ramtables pages`; zone dump 498 slots, character-select dump 1565 slots; 246 / 461 slots hold damaged or non-table pages). Recovered rows are a lower-status source: `pages/<TABLE>.jsonl` holds only rows equal to a RAM row on every common column; rows without such a match are in `pages/<TABLE>.unmatched.jsonl` and are not data. `complete` marks a table whose whole b-tree was cached. Every page row without an equal RAM row had visibly damaged values (reused slot), so none of them is evidence of a filtered row.

| Table | What the loader drops | Page cache | Result |
|---|---|---|---|
| CLASS_REDUCE | column `Id` (no member) | root page 210, complete, 4 rows, equal to RAM on all kept columns (character-select dump) | **Id recovered**: Warrior 1, Rogue 2, Mage 3, Priest 4 (`pages/CLASS_REDUCE.jsonl`) |
| RANK_REWARDS | `WHERE ItemID > 0`; columns `GroupDescription`, `Status` | root page 220, complete, 10 rows, equal to RAM (character-select dump) | **complete table**: all 15 columns; no row with ItemID <= 0 exists (10 = 10) |
| ITEMBASE | columns `strNameYeni`, `strDescYeni`, `strFilesYeni` | 99 rows on 8 pages (zone dump), equal to RAM | the three columns are **NULL** in all 99 cached rows; nothing more recoverable |
| QUEST_MANAGER | rows with Type not in (1, 2, 10, 11, 12) | 191 rows (shape match, character-select dump), all equal to RAM rows | no dropped row was cached; lost |
| SPESIFIC_TITLE_BONUS | `WHERE status = 1` | no page cached | lost |
| EVENTGIFT_MANAGER | `WHERE Status = 1` | no page cached | lost |
| RATE_INFO_UPGRADE | nothing (empty table) | no page cached | no data in the client |
| ZONE_BONUS, ItemList, GATHERING_TOOLBONUS | never loaded | no page cached | not in the client |
| ITEMEXT_n, SET_ITEM | nothing | many records shorter than the schema (rows written before `ItemSetExtraID`, `Gathering*` columns were added; SQLite reads the DEFAULT) | confirms RAM |

Rates and chances: RATE_INFO_MONSTER (3706), RATE_INFO_MONSTER_POOL (2949), RATE_INFO_EXCHANGE (1695), RATE_INFO_EXCHANGE_POOL (936), CHANGE_ITEM.Rate/BonusRate (2681), RANK_REWARDS.DropRate and ITEM_RUNEGEARSCORE multipliers are complete in RAM. RATE_INFO_UPGRADE is empty and ZONE_BONUS is never loaded: upgrade rates and zone bonus percentages must come from the official server (K33).

## Design observations (kept from the first inventory)

- **Classes:** `MAGIC_TYPE2` columns and `COEFFICIENT.sClassNum` show five class families (Warrior, Rogue, Mage, Priest, Kurian).
- **Large tables:** ITEMEXT_6 (3197), RATE_INFO_MONSTER (3706), SET_ITEM (5995), CHANGE_ITEM (2681): import needs bulk writes.
- **Naming:** KO-style names (`sClassNum`, `byNatoinChange`, `shMonsterNum`) are converted per K17; the original names stay in the mapping files.
