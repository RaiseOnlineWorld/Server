# Does the official server have ready tables for our own designs? (K240 (1))

Read on 2026-12-22, from files only. Compared: the designs on `phase-6-ahead`, `phase-7-ahead` and `phase-8-ahead`. Table documents named here are on those branches until they are merged.

**Short answer.** No official table definition was found for any of these designs: the only complete SQL schema we have is the client's static game database. But the client also ships the *signatures* of the official server's database functions and the structs they fill. They confirm most of our designs, and the client build of 2026-12-17 shows a Clan Bank that **behaves** differently from ours.

## 1. Where was looked

| Short name | Source | What it can prove |
|---|---|---|
| SQL | `riseonlinepoc/data/sqlite-extracted/signature_scan/sqlite_master_game_db.sql`, 88 tables | tables of the client's game database; all static data, **no** table of a player, clan, market or log |
| SDK | `riseonlinepoc/docs/RiseOnline-Win64-Shipping_SDK-Ingame.h` (build 2026-12-04), line numbers below | field names and types |
| DB functions | class `GameManeger` (123 functions) in `riseonlinepoc/docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`, with parameters | what the official server asks its database for, and by which key. Not the tables or columns behind it |
| Logs | SDK 92176 to 93150, `Log…` structs | what the official server logs |
| Build 17 | `riseonlinepoc/exports/build17-net/build17-net-classes.jsonl` (build 2026-12-17): functions and parameters, **no bytecode** | names and types of the new Clan Bank |

Certainty used below: **read** = the name and type stand in the source; **inferred** = our reading of them. A name alone never makes a meaning verified (R-PROTO-1).

`UserId` in `GameManeger` is read as the *character*: `IsTeleportSessionLogOut(AccounID, UserId, …)` has both, and `InserClanMemmber(ClanID, UserId, MemberName)` takes a member (inferred). In the `Log…` structs `UserId` stands beside `CharacterId` and is the account.

The official server stores the items of an owner as one list (`UpdateUserBankaDataJson(AccoundID, InventoryList, BankaMoney)`, `UpdateUserInventoryJson(character_id, InventoryList, EquipList, BagsList)`). Our one row per item stays: it is what makes "an item is in one place" a key.

## 2. Result

| Design | Official counterpart | Recommendation |
|---|---|---|
| Clan Bank items: `inventory_slot.clan_id`, place 103 (game/0510) | no table; client calls of build 17 (3.1) | keep the table; **change the behaviour before it is wired** |
| Clan Bank coins: `clan.bank_gold` (game/0511) | a balance of its own is confirmed (3.1) | build it as planned |
| `clan_building`, `clan_material`, `clan_log` | static `ClanBuildingInfoDT` only; state is in the clan socket service | keep; `clan_log` waits for one answer (3.1) |
| `market_claim`, with game/0520 | "offline inventory": `OfflineInventorySlot`, `Updateofflineinventory` (3.2) | keep; **loosen one check of game/0520** |
| `market_listing`, `market_stall` | `PazarAIinfo`, `PazarSlotInfo`, `SetPazarAIinfo` (3.2) | keep; add the official list of items without buy orders |
| `account_dungeon_entry` (game/0375) | `Dungeon_Characters_Info`, `DUNGEON_INFO` (3.3) | keep |
| `character_event_ban.banned_after_run_id` (game/0540) | `Events_Ban` (3.4) | keep; `ban_count` stays guessed |
| `pending_reward` (game/0360) | none found (3.5) | keep |
| `king_title`, `king_title_bonus`, `king_title_holder` | `TitleSystemInfo`, `KingSystemTitleBonusKeyValueInfoDB`, `LoadAllKingTitles` (3.6) | keep, same form |
| `account_event` | none; single log structs (3.7) | keep |
| `account_hardware` | none; address and hardware in every log record and in `GetPunishments` (3.7) | keep |
| `cash_shop_order.refused_at` (game/0442) | none; `GetShopItem` knows no refusal (3.7) | keep |
| `account_panel` listener (game/0443) | none, our own service | keep |
| `content_edit.reason` (game/0452) | none (3.7) | keep |

## 3. Per design

### 3.1 Clan Bank

Build 2026-12-04 has nothing of it. Build 2026-12-17 has, on `MMO_Native_Player` (overridden in `MMOPlayerCharacter`), **read**:

| Function of the client | Parameters |
|---|---|
| `OnClientClanBankaList` | `bCanWithdraw` bool, `bClanPremium` bool, `NewClanBankaGold` text, `SessionRemainingSeconds` int |
| `OnClientClanBankaInUse` | `LockHolderName` text |
| `OnClientClanBankaClosedByServer` | `Reason` `EClanBankaCloseReason` |
| `OnClientClanBankaIslemResult` | `Type` `EBankaServer`, `bSuccess` bool, `Result` `EClanBankaPortalResult` |
| `OnClientClanBankaGoldIslem` | `bType` byte, `NewClanBankaGold` text, `NewInventoryGold` text |
| `OnClientClanBankaChanged`, `OnClientClanBankaIslemRev` | none |

On `MMOPlayerController`: `ClanBankSocketUpdate(Payload)`, which calls `CB_IsDuplicateEvent`; `ClanBankSocketLog(Payload)`; `LocalClanBankData` (out `Seq` int, `Data` object); `ClanBankItemName(ItemNo, Duration)`. Widgets in the new pak: `UserInterface/Banka/` `ClanBankasi`, `WBP_ClanBankLog`, `WBP_ClanBankLogRow`.

What follows, and what ours does:

| Point | Official | Ours today | Change |
|---|---|---|---|
| **One user at a time** | the bank is locked: a second member is told who holds it; a session has a time limit and the server can close it (inferred from three functions) | everybody at once | a lock with an end in the clan's memory. No column: a restart ends every session |
| **Moves** | the result names `EBankaServer`: bank to bag 0, **bank to bank 1**, bag to bank 2. The personal bank uses the same enum with slot, target slot and amount (`ServerBankaIslem`). So chosen slots, moves inside the bank and parts of a stack are likely (inferred) | whole stacks, into the lowest free slot | plan for all three. The table allows it: its key is deferrable, a split makes a new item row |
| **Rights** | sent with the list: may withdraw, has premium | same rule | none |
| **Coins** | their own number, changed beside the bag's gold | proposed `bank_gold` | **confirmed: build game/0511** |
| **Slots** | no number in this source; 5 pages of 32 come from the patch note's picture | setting 160, check to 255 | none |
| **Log** | arrives by the clan socket; the reader takes three texts and three numbers and names the item by number **and duration** | `clan_log` has the item and the pieces, no duration | wait for the payload; perhaps one nullable column `item_duration` |

**The calls (type list of the running client, 2026-12-23), wired the same day** (records in `catalog/udp/rpcs/modular_player_character_c.toml`, their numbers in the layer of 2026-12-17; `ro-game` `social/clan/bank_desk.rs`):

| Call | Parameters |
|---|---|
| `Server_ClanBankaOpen`, `Server_ClanBankaClose` | none: no NPC is named |
| `Server_ClanBankaIslem` | `Type` `EBankaServer`, `BankSlotIndex`, `TargetSlot`, `Amount` |
| `Server_ClanBankaGoldIslem` | `bType` byte, `Amount` int64 |
| `Client_SendClanBankaList` | `NewClanBankaArray`, `NewClanBankaGold` int64, `bCanWithdraw`, `bClanPremium`, `SessionRemainingSeconds` |
| `Client_SendClanBankaIslem` | `Type`, `BankSlotIndex`, `TargetSlot`, `BankItem`, `TargetItem` |
| `Client_SendClanBankaGoldIslem` | `bType`, `NewClanBankaGold`, `NewInvGold` |
| `Client_ClanBankaIslemResult` | `Type`, `bSuccess`, `Result` `EClanBankaPortalResult` |
| `Client_ClanBankaInUse`, `Client_ClanBankaClosedByServer` | `LockHolderName`; `Reason` `EClanBankaCloseReason` |
| `Client_ClanBankaChanged` | `SlotIndexes`, `Slots`, `NewClanBankaGold` |

Between two official servers (`MMOOnlineBeaconClientServer`, never to a client) the order carries `TxId`, `ExpectedItemNum`, `ExpectedSerialNum`, `bStackable`, and there are `RollbackItem` and `RollbackGold`. So the official bank also compares the item the window saw, and takes a half-done move back; ours does both sides in one transaction. The answer carries `LockHolderId`, `LockHolderName` and `SessionRemainingSeconds`: **the lock with a time limit is proven.**

The numbers of the official log (`EClanBankaLogOpType`) name denied tries for taking an item, **moving one** and taking gold, none for putting in. So a plain member may not move stacks inside the bank; ours follows since 2026-12-23. The server writes the number in its log line; `game.clan_log` keeps its own codes.

The Warehouse of building materials is a different thing and unchanged. `ClanBuildingInfoDT` (SDK 89383) has levels and requirements, no costs and no state.

### 3.2 Market

| Official | Source | Ours |
|---|---|---|
| `Updateofflineinventory(UserId, item InventorySlotInfo, MerchantType int, Info text)`, `Getofflineinventory(UserId)`, `GetOfflineInventorySlotItem(UserId, slot, out item, out MerchantType)` | DB functions | `market_claim`, per character: same key |
| `OfflineInventorySlot` {`IvnItem`, `ShopType` byte, `UnixTime` int, `Info` text} | SDK 87927 | item in place 101; `sold_item_id`, `sold_amount`, `partner_name` hold what `Info` carries as `ITN`, `CNT`, `BUY`; `PRC` comes from `gold` and `tax` |
| `PazarAIinfo` {items, `OwnerPlayerID`, `SpawnLocation`, name, `UnixTime`}; `PazarSlotInfo` {`Price` text, item}; `SetPazarAIinfo(ZoneID, info, IsCreate)` | SDK 88642, 88635 | `market_stall` and `market_listing`: same content, one row per line |
| `UpdateUserSlotBackupJson(character_id, items)`, `LogPazarRecovery` | DB functions, SDK 92730 | not needed: the goods of an attended stall never leave the bag |
| `GetBuyPazarBlackList`, `SetBuyPazarBlacklist`; clan socket `buy-market-blacklist` answers `item_ids[]` | `SqlLiteBlueprintFunctionLibrary`; recorded socket (`re-clan.md`) | only the message is in the catalog, nothing uses it |

- **Check of game/0520.** `market_claim_sold_check` allows `partner_name` only for the gold of a sale. The client's box has a form for `ShopType` 3 that shows `Info` as a plain name, and its texts are "Sold", "Retrieved item", "Name :". So an entry that is an *item* can carry a name. Allow `partner_name` on an item entry; `sold_item_id` and `sold_amount` stay tied to gold. It costs nothing while the table is empty.
- **Buy order blacklist.** The official server names items nobody may order. The recorded list can be a server-owned setting or a small content table; a new table needs the user's approval.
- **Is the box more than a market box?** The log of taking something out (`LogPlayerOfflinePazarItemGet`, SDK 92548) types `MerchantType` as `EGiveItemType`, whose values include event reward 15, auction house 20, lucky draw winner 21 and cancelled 22, clan refund 23. That would make it the general box for owed goods. It does not fit `ShopType` 1 = sold (`EGiveItemType` 1 is a GM command), so it is **not proven**. Our clan refund already waits there.
- Limits: `PREMIUM_ITEM.AuctionHouseUsageLimit` and `AuctionHouseExpirationHours` are imported (`premium_type`).

### 3.3 Dungeon entries

- `Dungeon_Characters_Info` {`ZonePort`, `counter`} (SDK 87209) is a list on the player's controller (`DungeonCharacterInfoDb`, SDK 33500). It has no owner and no date.
- `DUNGEON_INFO` {`ZonePort`, `DailyLimit`, `daily_limit_reset_day`, …} (SDK 87194).
- **Account or character:** the struct's name says character, the official answer of January 2024 says account. The struct only shows what is loaded for the player, so it does not contradict K229 (1). The official server knows both kinds side by side elsewhere: `PLAYER_EVENT_TIMING` (SDK 90449) has `character_id`, `account_id` and a data type character 1 or account 2.
- Our `counted_day` replaces an official reset job; the result for the player is the same.
- **A reset item exists:** `Server_Dungeon_Reset_Item(ItemId)` and the answer `Client_Dungeon_Reset_Item(ItemId)`. `re-dungeons.md` 7-06 says "no params"; the dump and our catalog have `ItemId`. The table can serve it (lower `entry_count`); which items do it is unknown, so refusing stays right.

### 3.4 Event ban

`Events_Ban` {`map_port`, `escape_count`, `ban_count`, `last_operation_time`, `last_escape_time`} (SDK 87234), a list on the controller (SDK 33501). There is **no end time**, which fits the official text: a ban counts events, not minutes.

- `ban_count` can be "bans received", as our document says, or "**events still barred**", counted down at each event with `last_operation_time` as the time of the last step. The second reading would explain why the struct needs no other field. No function that reads it was found, so neither is proven.
- Our `banned_after_run_id` gives the same rule (two leaves in a week, three events) without a write per event. Keep it, and do not send or show `ban_count` until the question is answered.
- Separate from this: `EPunishmentTypes` 25 to 29 bar a player from solo dungeon, group dungeon, castle war, Titan War and Sevenfold for a *time*, and 20 stops event gifts. `character_punishment` stores them and `punished_action.rs` (Phase 8) names them.

### 3.5 Rewards that could not be paid

**None found.** Looked for: mail, inbox, gift and reward names in the SQL, SDK, DB functions and build 17.

- `EVENTGIFT_MANAGER` (SQL line 77) and `RANK_REWARDS` (SQL line 592) say *what* is given. Neither has a receiver or a state.
- An event pays directly: `MMOEventRoom.GiftVerCpp(TeamNumber, GiftsArray, …)`, `GiveRewardItemWithType(…)` returns only yes or no. What happens on "no" is server code we do not have.
- The daily sign-in **refuses** instead of keeping: `SEQ_NEED_EMPTY_SLOT_OR_WEIGHT`. The day stays open (`SequentialRewardData.StatusFlag`), kept per account (`GetUserDailySignStatus(AccountID)`).
- The only official box for goods that wait is the one in 3.2.

Keep `pending_reward`: it loses nothing and pays once, and nothing official contradicts it. Its item columns already are the official ones (`EventGift`, SDK 87125: item, count, duration, expiration time, flag).

### 3.6 Titles of the king

| Official | Source | Ours |
|---|---|---|
| `KingSystemTitleInfo`: two `TitleSystemInfo`, each 16 character numbers from King to Foolish | SDK 88934, 88913 | `king_title_holder` (`nation`, `title_id`) |
| `LoadAllKingTitles(out KingSystemTitleInfo)`, `getMyKingTitleId(out title, CharacterId)` | DB functions | one title per character: same |
| `KingSystemTitleBonusKeyValueInfoDB` {list of `ExtraBonusInfo` {`Tag`, `Value`, `IsPercent`}} | SDK 88797, 88780 | `king_title_bonus`: the same three columns |
| `EExternalTitleTag` 1 to 15; Foolish has a holder place and no tag | dump | `king_title`, 16 rows |

No class or gender condition, no giver and no time were found; ours are additions and may stay empty.

**Not part of the approved designs, for Phase 7 Task 36:** the bonuses a king buys for the *nation* are a store of their own. `getExternalNationalBonuses(out Lunaskar, out Protean)` fills the bonuses of each nation from `ExtraBonusInfoWithCooldown`: the same three fields plus `StartDate` and `EndDate` (`EExternalBonusGroup` calls the group `NationalKingBonus`; that these are the bought ones is inferred). The king's tax is kept per nation as `KingSystemTaxInfo` {total, repair, gate, NPC purchase} (SDK 88771).

`SPESIFIC_TITLE_BONUS` (SQL line 939) belongs to the ranking titles and is already `content.specific_title_bonus`.

### 3.7 Accounts, shop, editing

- **`account_event`.** The official server writes log records to a service, one struct per kind: `LogLoginPlayer`, `LoginPlayerFailed`, `KickPlayer` (with `KickType`), `LogPlayerGmCommands`, `PlayerGameReportBase`, `LogSecurity`. No table of account events. A failed login is a kind of its own there and is missing in ours; it is of use to the owner of an account, but it can be written by strangers without limit, so it would need a cap. Not recommended now.
- **GM actions.** `LogPlayerGmCommands` (SDK 92446) has the target, `EGMCommandType` (26 kinds), a free text `Options` and the items before and after. Ours has actor, target and `detail`, and `economy_log` has the items. No official kind edits an item, a drop or a skill.
- **`account_hardware`.** Every log record carries `MacAddress` and `PlayerHardwareID`. `GetPunishments(AccountID, CharacterId, ClanID, PlayerNetworkAddr, PlayerMacAddr, PlayerHardwareHash)` takes them all, so punishments are looked up by address and machine too, probably at the login (inferred). A machine ban then needs the hash of the punished account at hand: `account_hardware` gives it. The call also takes a `ClanID`, although `EPunishmentGroups` knows only account and character.
- **`cash_shop_order`.** `GetShopItem(AccoundID, shopID, Hash, out WebShopItemInfo, out ErrorCode)` fetches one bought item by its number; `LogShoppingMall` logs it. Gifts and refusals belong to the web shop, whose database nobody has seen.
- **`content_edit`.** The official monster and item values are loaded from its database (`GetsMonsterTablePos`, `SaveSlotSpawn`); no history and no reason field exist in what we can read.

## 4. What should change before something is built

1. **Clan Bank: a lock with a time limit, and moves by slot and amount.** The tables game/0510 and game/0511 can be built as they are; `social/clan/item_bank.rs` cannot stay as it is.
2. **game/0520: allow `partner_name` on an item entry.**
3. **Buy orders: refuse the items of the official blacklist.**

No design should be replaced by an official form.

## 5. Questions for the RE peer

| # | Question | Blocks |
|---|---|---|
| 1 | **Answered 2026-12-23** (type list of the running client): the eleven calls and their parameters, 3.1. Open: the inner types of three arrays (taken for `InventorySlotInfo` and `int`), and how the window behaves on `Client_ClanBankaIslemResult` with success | nothing |
| 2 | **Answered 2026-12-23:** all values, 3.1. The meaning of `bType` is still taken from the personal bank (1 out, 2 in) | nothing |
| 3 | The keys of the payloads of `ClanBankSocketUpdate` and `ClanBankSocketLog`; what `Seq` counts; whether the log shows a duration | `clan_log.item_duration` |
| 4 | Length of a bank session, and whether it is renewed by use | the lock |
| 5 | `Events_Ban.ban_count`: bans received or events still barred; what `last_operation_time` marks | showing it |
| 6 | `OfflineInventorySlot.ShopType` and `MerchantType`: all values; whether event rewards or refunds come this way | the last part of 3.2 |
| 7 | `DUNGEON_INFO.daily_limit_reset_day`: a weekday, a day number or a length | nothing |
| 8 | Which items `Server_Dungeon_Reset_Item` accepts | the reset item |
| 9 | `ClanID` in `GetPunishments`: can a clan be punished | nothing |
