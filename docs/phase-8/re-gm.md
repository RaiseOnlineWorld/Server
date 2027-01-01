# Phase 8 — GM calls + upgrade captcha / macro (full GM pass)

Static kismet. No PII.

## GM panel (GameRAP)
GM functions live in the **`WBP_RAP_*` GameRAP** widgets (`UserInterface/Emre/GameRAP/*`, e.g. `WBP_RAP_MonsterPage`, `WBP_RAP_SelfPage`, `WBP_RAP_SkillEditor`). They are gated by account authority (GM, see the GM-authority memo). Example seen in item-services: a `WBP_RAP_SelfPage` button sends `Server_RecoverItem(0, 121210047, SoulBoundRecoverySystem)` (GM-only). The GM monster page uses `GMMonsterSpawn(MonsterRespawnTime, MaxMonsterRespawnTime, …)`.

## Full GM pass (T26, 2026-12-21) — every GM RPC with params + meaning

Enumerated by scanning the `WBP_RAP_*` GameRAP page name tables for the `Server_*` RPCs they call; parameter layouts from the catalog net-field tables (`catalog/udp/rpcs/*.toml`, classes `social_system_component_c` / `modular_player_character_c`). All are **GM-authority gated** (account authority 0 = GM; see the GM-authority memo). Players are targeted **by character name** (`strPlayerName:fstring`), which is why the panel needs no live object. `fstring` = UE string (u16 length + UTF-8).

### Player administration (target by name) — `WBP_RAP_SelfPage` / user pages
| RPC | Params | Meaning |
|---|---|---|
| `Server_GmGetUserInfo` | `strPlayerName` | fetch a player's info card |
| `Server_GmGetUserInventory` | `strPlayerName` | fetch a player's inventory |
| `Server_GmChangeClass` | `strPlayerName, ClassIndex:i32` | change class |
| `Server_GmChangeRace` | `strPlayerName, RaceIndex:i32` | change race |
| `Server_GmChangeNation` | `strPlayerName, NewNation:enum Nation` (1 Karus / 2 Elmorad) | change nation |
| `Server_GmChangeLevel` | `strPlayerName, NewLevel:u8, NewAwakeLevel:u8` | set level + awake level |
| `Server_GmResetPlayerStatSkill` | `strPlayerName, bIsStat:bool` | reset stats (`bIsStat` true) or skills |
| `Server_GmUpdatePlayerAuthority` | `strPlayerName, NewAuthority:enum AuthorityTypes` | set account authority (GM/limited/player/penalty) |
| `Server_GmKillPlayer` | `strPlayerName` | kill the player |
| `Server_GmDisconnectPlayer` | `strPlayerName` | kick the player offline |
| `Server_GmTeleport` | `strPlayerName, isSummon:bool` | teleport to / summon the player (`isSummon`) |
| `Server_GmSummonParty` | `strPlayerName` | summon that player's whole party |
| `Server_GmUpdateUserPositionByValue` | `strPlayerName, position:vector` | move a player to a world position |
| `Server_GmGiveRewardItem` | `strPlayerName, ItemId:i32, iRewardCount:i32, RuneSlotData:struct ItemRuinSlot` | give an item (with rune sockets) |
| `Server_GmGiveRewardEx` | `strPlayerName, iRewardType:u8, iRewardCount:i64` | give a reward of a type (coin/NP/etc.) |
| `Server_GmQuestOperation` | `strPlayerName, OpType:enum EQuestOperationType` | force a quest op (grant/complete/reset) |
| `Server_RecastSavedMagic` | `strPlayerName, BuffType:i32` | re-apply a saved buff set |
| `Server_UpdateForceDamageGMEvent` | `TargetUserName:fstring, nDamage:i32` | force a damage value onto a target |
| `Server_UpdateForceAttackDamageGMEvent` | `TargetUserName:fstring, nAddAttackDamage:i32` | add attack damage to a target |

### Self / account — `WBP_RAP_SelfPage`
| RPC | Params | Meaning |
|---|---|---|
| `Server_GmChangeGmMode` | `NewGmMode:enum EGmModeType` | toggle the caller's GM mode (visibility/invuln set) |
| `Server_RecoverItem` | `itemslot:i32, ItemId:i32, RecoverItemAsset:object` | restore an item (SoulBound recovery) |
| `Server_ClearMyInventoryRequest` | — | wipe the caller's inventory |

### Monster — `WBP_RAP_MonsterPage`
| RPC | Params | Meaning |
|---|---|---|
| `Server_GmSpawnMonster` | `ProtoID:i32, Count:i32, Radius:f32, IsMapMonster:bool` | spawn N of a monster proto in a radius (map monster vs event) |
| `Server_GmKillNpc` | `pTarget:object, ForceKill:bool, AllSsid:bool` | kill the targeted NPC (all instances if `AllSsid`) |
| `GMMonsterSpawn` | `MonsterRespawnTime, MaxMonsterRespawnTime, …` | the monster-page spawn-timing helper (BP) |

### World / server — `WBP_RAP_ServerPage`
| RPC | Params | Meaning |
|---|---|---|
| `Server_GmNotice` | `Message:fstring, ShowTopNotice:bool` | zone notice (top banner if set) |
| `Server_GmNoticeGlobal` | `Message:fstring, ShowTopNotice:bool` | server-wide notice |
| `Server_GmGetActiveZoneList` | `ProcessIndex:i32` | list active zones of a process |
| `Server_GmGetGameTime` | — | read server game time |
| `Server_GmActiveGameBonusEvent` | `eBonusType:enum GMBonusEventTypes, iBonusRate:i32, iMinuteDelay:i32` | start a zone bonus event (xp/drop rate) |
| `Server_GmGlobalActiveGameBonusEvent` | same | the server-wide bonus event |
| `Server_RankReset` | — | reset the ranking tables |
| `Server_ReloadPremiumFromDB` | `pUser:object` | reload a user's premium state from DB |
| `Server_StartSurrenderVote` | — | start a surrender vote (event) |

### Data editors — `WBP_RAP_ItemPage` / `SetItem` / `MonsterDrop` / `MagicTriggerEditor` / `SkillEditor`
| RPC | Params | Meaning |
|---|---|---|
| `Server_GetItemDataOnServer` | `ItemId:i32` | read an `ITEMTABLE` row |
| `Server_SetItemDataOnServer` | `NewItemTable:struct ITEMTABLE` | write an item row (live item-DB edit) |
| `Server_GetSetItemDataOnServer` / `Server_SetSetItemDataOnServer` | (set-item row) | read/write a set-item row |
| `Server_GetItemDropInfoOnServer` | `sIndex:i32` | read a monster's drop table |
| `Server_SetItemDropInfoOnServer` | `sIndex:i32, iItem:[]i32, sPercent:[]i32, RuinType:[]i32` (element types: `docs/phase-4/re-live-batch2-20261223.md` B11) | write a drop table (item ids + percents + rune types) |
| `Server_UpdateMagicTrigger` | `pMagicTrigger:struct MAGIC_TRIGGER` | edit a magic trigger row |
| `Server_UpdateSkillMain` | `pSkillInfo:struct MAGIC_TABLE` | edit the main skill/magic row |
| `Server_UpdateSkillType1`…`Type9`, `Type18` | (per-type skill struct) | the per-magic-type skill editors (type 1–9 + 18 summon); same RPCs the live client uses for type-6 transform etc. |
| `Server_CraftingXPManupulation` | `cType:enum CraftSytemType, xpAmount:i64, ManupulationType:u8` | set crafting XP |
| `Server_DropTestRequest` | `pTarget:object, DamegeHigger:object, TestCount:i32, bClearInventoryBefore:bool` | run a drop-rate test N times |

### Event manager — `WBP_RAP_EventManagerPage` (+ SubCR / SubDWQ / SubLucky)
| RPC | Params | Meaning |
|---|---|---|
| `Server_StartCollectionRaceEvent` / `Server_CloseCollectionRaceEvent` | — | start/close the collection-race event |
| `Server_GetDailySignInRewardData` | — | read the daily sign-in (length not proven) reward config |
| `Server_GetBingoTicketInformation` / `Server_BuyDrawTicketAfterBingo` | — | bingo ticket state / buy a draw ticket |
| `Server_GetSpinboardGroups` | — | read the spin-board reward groups |
| `Server_ScanRuneRates` | — | read the rune success-rate table |
| `Server_LuckyDrawOpen` / `Close` / `Session` / `CleanSession` | — | drive the lucky-draw `subevent` socket (see `re-daily`) |

(Enums referenced — `Nation`, `AuthorityTypes`, `EGmModeType`, `GMBonusEventTypes`, `EQuestOperationType`, `CraftSytemType` — are in `catalog/enums/rise/`. Structs `ITEMTABLE`, `MAGIC_TABLE`, `MAGIC_TRIGGER`, `ItemRuinSlot` in `catalog/udp/structs.toml`.)

## Upgrade captcha + macro detection (G-P4-62; belongs to re-upgrade.md)
The anti-macro / upgrade-captcha client events (`MMOPlayerController`):
- **`OnClientForceUpgradeCaptcha`** (E310, s2c Event) — the server forces an **upgrade captcha** (the "prove you're not a bot before you keep upgrading" gate — the G-P4-62 upgrade captcha).
- **`ForceMacroCaptcha`** (E104) + **`OnClientRandomMacroCaptchaBP`** (E312) — a random anti-macro captcha challenge.
- **`OnClientMacroDetected`** (E311, s2c Event) — the server flags macro use.
These tie to the anti-cheat surface (the EXE's own macro detection, see the anti-cheat memo) and to `BP_ActionManager`'s `MacroDetected` dispatcher.

**Rare-item announcement (G-P4-62):** the server-wide rare-drop/upgrade announcement is carried on the clan/notice socket shouts (`ShoutItemInfoClanSocket`, `NoticeGenericEvent`) — see re-clan.md / re-events.md.

**Gaps (full pass, → re-upgrade.md):** the captcha challenge/answer records (what `OnClientForceUpgradeCaptcha` carries and the client's answer RPC), and the rare-item-announce payload. Documented here at foundational depth to avoid editing `re-upgrade.md` cross-branch; move into `re-upgrade.md` E4 when that file is the active target.

## GM enums — live-verified values (2026-12-22, `docs/phase-4/re-rpc-enums.md`)
Read live from the loaded UEnum objects:
- **`AuthorityTypes`**: AUTHORITY_GAME_MASTER 0, AUTHORITY_PLAYER 1, AUTHORITY_MUTED 11, AUTHORITY_ATTACK_DISABLED 12, AUTHORITY_LIMITED_GAME_MASTER 250, AUTHORITY_BANNED 255 (MAX 256). (Account-level, cf. `gm-authority` memo; MUTED/ATTACK_DISABLED are the penalty states.)
- **`EGmModeType`**: NoGmMode 0, HideGmMode 1, FxGmMode 2, GmMode 3.
- **`GMBonusEventTypes`**: NONE 0, EXPERIENCE 1, COIN 2, BATTLEPOINT 3, GATHERINGXP 4, CRAFTINGXP 5 (the GM-startable bonus-event kinds).
- **`EQuestOperationType`**: None 0, UpdateKillCounters 1, ResetQuests 2.
- **`CraftSytemType`**: None 0 … Herbalism 18, MaxCraft 19 (+ `CraftSytemTypeNonCareering` {None,XMas,Other}, `CraftSytemGrup` {Professions,Gatherings}).
- `Server_ScanRuneRates` (`SocialSystemNativeComponet`) is a GM/undefined rune-rate scan (re-remaining-rows Q10); `Server_GmChangeClass/Nation/Race` are the GM character-change variants (re-character-services) — GM bypasses the paying-item/eligibility gates.

## P6-R6 — Five-Clan crystal + action_point + punishment/jail/teleport-block (static, 2026-12-22)
**SetFiveClanCrystalClass(CrystalClass:object)** — s2c on ModularPlayerCharacter_C/NPC_C (native MMO_Native_Player, NetReliable|NetClient); binds the player/NPC to its Five-Clan (CrystalFortress) crystal actor. Owner tracked by `SocialGameState_C.m_iHearthOfCrystalOwnerClan`(h26)/`m_iHearthOfCrystalOwnerClanAlliance`(h27); `FiveClanCrystalVisability`(h69); crystal AI = `AI/ATeam_Kristal`; event = `FiveClanGameMode` (Balrog 21005).
**Kill → action_point: YES.** `npc_stat.action_point` (`m_sActionPoint`; actor `AICharacter_C.LootActionPoints`) is a reward input of native **`RecvUserExpServer`** (alongside exp + loyalty), credited on kill, persisted to `game.character.action_points` (wire 0x31/0x03); reset by `EPointResetType` (ranking cycle). Award amount = server-side (capture).
**Punishment:** `PunishmentDetails` (element of `PlayerInfoDb.PlayerPunishmentArray`/`MMO_Native_Player.PlayerPunishmentArray` → `game.character_punishment`): `PunishmentType`(EPunishmentTypes), `PunishmentStartAt`(i32 unix), `PunishmentEndAt`(i32 unix, absent=no end), **`PunishmentParameters`(text)**, `PunishmentGroup`(**EPunishmentGroups** None0/Account1/Character2). **`EPunishmentTypes` 0..31** (verified): 0 None, **1 LoginPunishment(=ban)**, 2 Chat, 3 ChatWhisper, 4 ChatWithoutWhisper, 5 AttackAndSkill, 6 TradeAndMerchant, 7 Trade, 8 Merchant, **9 Teleport**, 10 Gathering, 11 Fishing, 12 Drop, 13 CraftingExchange, 14 Upgrade, 15 NPCItemSell, 16 NPCItemBuy, 17 ItemExchange, 18 EarnXP, 19 EarnBP, 20 EarnEventGift, 21 JoinOrCreateParty, 22 Dismantle, 23 Spin, 24 All, 25 SoloDungeon, 26 GroupDungeon, 27 CastleDefenseWar, 28 TitanWar, 29 SevenFold, 30 WarehouseBlock, 31 Max. `PunishmentParameters` content = guessed (empty '') → needs a capture of a punished char.
**VerifyRank** = `EPlayerRankingGroups::VerifyRank` (value 5; siblings None0/PrimaryBPRanking1/SecondaryBPRanking2/ClanRanking3/GrandmasterTitle4); persisted `character.verify_rank`; **admin-assigned** (0 in every capture; 0x03 `verifyRank`; badge `Ranking/DT_VerifyIcons` 0..3) → what sets it needs a capture.
**Jail** = dedicated MAP **zone 5500 "Exile Island"/`L_JailIsland`** (no world map/spawner); release c2s **`MMOPlayerController_C.JailEscape(EscapeObje:object)`** (NetServer, unreliable); jail-SET trigger server-side (capture). **Teleport-block:** (1) `EPunishmentTypes::TeleportPunishment(9)`; (2) runtime s2c `ModularPlayerCharacter_C.Client_TeleportBlockStatusRep(bStatus:bool)` → client `IsBlockedTeleportUsage` (combat/blocked-area); setter observed 0/15 sessions → capture.

## RE8-6 / RE8-7 / RE8-8 / RE8-19 / RE8-20 (static, 2026-12-22)

### RE8-6 — GM panel params + Server_GmGiveRewardEx
All `SocialSystemComponent_C` RPCs, GM-authority(0) gated.
- **`isSummon`** = param of `Server_GmTeleport(strPlayerName, isSummon:bool)`: true → target summoned TO the GM; false → GM teleports to target. No dedicated ack (rides 0x05/0x03 self-transform + 0x02 broadcast).
- **`ShowTopNotice`** = param of `Server_GmNotice(Message:fstring, ShowTopNotice:bool)` / `Server_GmNoticeGlobal(...)`: true → render as top banner, false → normal notice. GmNotice=zone scope, Global=server-wide.
- **`ForceKill` / `AllSsid`** = params of `Server_GmKillNpc(pTarget:object, ForceKill:bool, AllSsid:bool)`: ForceKill = force-kill the targeted NPC; **AllSsid = kill EVERY instance (all server-side ids/spawns)** of that NPC, not just the targeted one.
- **`Server_GmGiveRewardEx(strPlayerName:fstring, iRewardType:u8, iRewardCount:i64)`** — **iRewardType UNRESOLVED (needs-capture)**: raw ByteProperty, NO enum pointer; gives a typed numeric reward (sibling Server_GmGiveRewardItem gives items). Plausibly a currency kind (gold/coin/NP/BP/event-point) by analogy to GMBonusEventTypes, but NOT read.
  **Resolved later (RE 7b6631e44, `docs/phase-9/re-p9-190-522-c8-gm-hide.md`):** the panel sends 1 experience, 2 gold, 3 RP (battle points), 4 ACP (action points); served by `ro_game::gm::reward` (P11-024).

### RE8-7 — reply params, command allow-list, spy/zblock/target
- **`Client_OutputUserInfoDetails`** (s2c): UserName:fstring, PlayerClass:EPlayerClass, PlayerRace:ClassRace, PlayerNation:Nation — a player info-card; candidate reply to Server_GmGetUserInfo but ABSENT from all captures → needs-capture. `ClientGetUserInfo`/`ClientGetUserInfoFailed` are server-to-portal beacon calls, not the reply (`docs/phase-2/blockers.md` C-5 and R-14 row 5).
- **`Client_Client_GetActiveZoneList`** (s2c): `ZoneList:array<ZoneNetWorkOnlineServer>` (80-B element = zone/channel + load) + `ProcessIndex:i32` (echoes request). Reply to `Server_GmGetActiveZoneList(ProcessIndex:i32)`. Element members still open.
- **`Server_ExecuteServerCommand(Command:fname, Message:fstring)`** → BP `ServerCommand` (E190, Command-name switch, every branch re-checks isGMBp). **Full 37-name allow-list (dispatch order):** Time, GiveItem, RobItem, RaceChange, MapCount, ReLoadMagic, ChangePlayerClass, AllSkillPointChange, AllPointChange, ResetPlayerLvl, LevelJump, NationChange, Goto, zonechange, Teleport, ch, PartyTeleport, Mute, UnMute, DisableAttack, UnDisableAttack, Banned, UnBanned, Hide, UnHide, NpcKill, whisper, where, spy, zblock, zcpvp, PauseEvent, ForceCloseEvent, ModifyEventTime, ModifyEventScore, RebaseUsers, SpawnMonster. (args via GetFirstWordFromMessage; logs servercommand via ServerChatLogs.)
- **`Server_GmGetGameTime()`** → server game time GetGameTimeInSeconds (R-14); exact Client_* reply not decoded (needs-capture).
- **`Server_SocialCommand_GetMapCount()`** → GM-gated; BP does GetAllActorsOfClass(ChatArea_Base_C) = per-map population count; reply carrier open (needs-capture). (Distinct from the `MapCount` chat command → CommandMapCount.)
- **`ClientSpyMod(GMID:i32)`** (s2c reliable) — triggered by the GM `spy` branch (MMOPlayerState.GM_Spy): puts target into GM spy/observe under GM `GMID`.
- **`ClientZblock()`** (s2c reliable, no params) — GM `zblock` branch (GM_Zblock): notifies the client of a zone-block state. (`zcpvp` is a separate GM toggle.)
- **`ClientGetTargetPlayer(SelectedPlayerID:i32)`** (s2c unreliable) — named a target-selection push but NO capture either direction, no handler read → unproven (needs-capture). (The GM locator is `where`→Server_WhereIsPlayer, not this.)

### RE8-8 — editor pages (Load/Update pattern)
Editor pattern = two buttons: **Load** sends `Server_Get*` → reply `Client_Get*` fills the form; **Update** sends a one-way `Server_Set*` **write with NO reply**.
| Editor | Load → reply | Write (no echo) |
|---|---|---|
| Item | `Server_GetItemDataOnServer(ItemId:i32)` → `Client_GetItemDataOnServer` (ITEMTABLE) | `Server_SetItemDataOnServer(NewItemTable:ITEMTABLE)` |
| Set-item | `Server_GetSetItemDataOnServer` → `Client_GetSetItemDataOnServer` | `Server_SetSetItemDataOnServer(NewSetItemTable:SET_ITEMS, IsSetExtra:bool)` |
| Monster drop | `Server_GetItemDropInfoOnServer(sIndex:i32)` → `Client_GetItemDropInfoOnServer(IsFounded:bool, MonsterItemTable:KMONSTERITEMTABLE)` | `Server_SetItemDropInfoOnServer(sIndex, iItem[], sPercent[], RuinType[])` |
| Magic trigger | — | `Server_UpdateMagicTrigger(MAGIC_TRIGGER)` → `Client_UpdateMagicTrigger` **echo** |
| Skill | — | `Server_UpdateSkillMain(MAGIC_TABLE)` → `Client_UpdateSkillMain` echo; `Server_UpdateSkillType1..9,18` |
- **`sPercent` unit** = per-item drop CHANCE (one i32/entry, parallel to iItem[i]/RuinType[i] in `KMONSTERITEMTABLE` 56B: sIndex@0, TArray<i32> iItem@8/sPercent@24/RuinType@40). **Numeric base NOT pinned** (catalog element guessed; candidate 10000 by analogy to upgrade SuccessRate, unconfirmed). Normal-player RATE_INFO_MONSTER has no percent column — chances live only in this GM path → needs-capture.
- **Immediate apply? NO.** Server_Set* writes have NO Client_Set* reply (none exist); the editor does not auto-refresh — the GM re-presses Load. Client_UpdateMagicTrigger/UpdateSkillMain are echo/broadcast (live clients re-read those rows), but item/set/drop editors are one-way writes + manual re-Load.

### RE8-19 — G-X-08 struct members a Phase-8 record fills (SDK header)
- **`GameNftInfo`** (0x20, Phase-8/K114, fills MMO_Native_Player.PlayerNft): CollectionId:i32@0, TokenId:i64@8, Grup:u8@0x10 (NFT group), Expired:i64@0x18 (unix expiry).
- **`InventorySlotInfo`** (0x68, GM inventory reply + item editors): ItemNum:i32@0, Amount:i32@4, SlotNumber:i32@8, Duration:i32@0x0C, RemainingRentalTime:i32@0x10, ExpirationTime:i32@0x14, Ruin:ItemRuinSlot@0x18 (0x40), SerialNum:i64@0x58, bFlag:u8@0x60.
- **`ItemRuinSlot`** (0x40): Slot1..Slot4 each a 0x10 RuinSlotDetails @0/0x10/0x20/0x30.
- **`RuinSlotDetails`** (0x10): isSlotEmpty:bool@0, isSlotOpen:bool@1, SlotType:ERuinType@2, SlotValue:i32@4, LimitedSlot:ERuinLimitedSlotType@8, RuinFlag:ERuinFlagType@9 (1=timed, flips to 2 Reforgeable on expiry), RuinExpirationTime:i32@0x0C.
- (For completeness `CharacterAnimals` @0x18, Phase-4 pet record: ItemId:i32@0, SkillId:i32@4, Level:i32@8, Type:u8@0x0C, UnixExprationTime:i32@0x10, Flag:u8@0x14 = the G-P1-05 ItemFlag.)

### RE8-20 — RobBagExpansionSlots + Server_ScanRuneRates
- **`RobBagExpansionSlots(iBagIndex:i32)`** (c2s, MMO_Native_Player @0x14555A9E0 vtable+0xDE0): claim/unlock the expansion slots of bag iBagIndex ("Rob"=this codebase's grab prefix, cf. RobItem=loot). **Correction (T35): its ONLY BP caller is the GM self page `WBP_RAP_SelfPage`** → it is a **GM action** (grant bag-expansion slots), NOT a player purchase. Server impl currently a stub (G-P3-41 residual). (Bag model: 4 bags, tabs 0–3, 25 slots each; addressed by (tab, 0-based slot).)
- **`Server_ScanRuneRates()`** (c2s, SocialSystemNativeComponet @0x1455EC900, flags 0x4220CC0): thunk only, NO body in the client image. By name = a GM/debug rune-rate scan (dump the rune socket/upgrade success-rate table). **Reply RPC name + struct UNRESOLVED** — rune-upgrade rates are server-side (DB RATE_INFO_UPGRADE Rate/BoostedRate, 0 rows in dumps; client PAK holds only DT_*RuneValue socket-VALUE tables, not chances). To get rates: trigger on a GM account + capture the reply, or capture `Client_ResultUpgradeRequiredDatas` (SuccessRate+BoosterRate+TaxPrice) at an anvil. → needs-capture.

## RE8-5 — AntiCheatMessageToServer: bytes vs text, caller, frequency (static, 2026-12-22)
`AntiCheatMessageToServer` exec-thunk @ **0x14550A5B0** (PlayerControllerNative). The thunk deserializes the param into a **16-byte `{Data,Num,Max}` stack struct** and, after dispatching to the _Implementation (vtable+0x1240), frees the heap buffer `if Data != 0` (FUN_1413516c0). A 16-byte heap-backed buffer freed after use = a **`TArray<uint8>` (array:u8)** payload — **confirms the catalog `array:u8` type and corrects the earlier "FString" note.** (An FString would also be 16 bytes, but the catalog reflection dump — read from the UFunction's FProperty — authoritatively types it ByteProperty-array, and the thunk is consistent with that.)
- **Caller / direction:** c2s (client→server). The sender is the **client anti-cheat / performance subsystem** (UMMOPerformanceEngineSubsystem per docs/phase-4/anticheat-surface.md, which already documents the report mechanism as c2s RPC 95). The s2c twin is `AntiCheatMessageToClient` @ **0x14550A4F0**.
- **Frequency:** the send cadence lives in the AC subsystem body (periodic scan report / on-detection), not in the RPC thunk → **needs a deeper caller trace or a capture** (0 observed in our 15 sessions). The server accept cap (≤1024 bytes, guessed) is server-side. The payload is logged by length + hash, never content (it can name a player's programs — PII).

## RE8-1 — the net form of an FText (G-X-01) (static, 2026-12-22)
**Mechanism (resolved):** the FText-param s2c RPCs — `ClientReturnToMainMenuWithTextReason`, `ClientWasKicked`, and the loot-error `LootError(ELootErrorCodes, FText)` — are **Blueprint events with NO per-RPC native exec thunk.** Their UFunctions are built by Z_Construct getters registered in a `.rdata` function table at **0x1495e61e8** (entry: {Z_Construct getter 0x1430d2d10, name-string 0x1495ee490, …}; the getter lazy-constructs the UFunction from the params blob at 0x14be42170). Because there is no hand-written `exec…` for these, the FText parameter is deserialized by the **engine-generic RPC param path — `FTextProperty::NetSerializeItem` → `FText::NetSerialize`** — which is identical for every FText parameter, not per-RPC. So there is no RPC-specific FText code to read; the wire form is the single UE5.8 `FText::NetSerialize` format.
**Wire form (UE5.8 FText::NetSerialize, engine-standard):** a validity/flags indicator, then an **int8 `ETextHistoryType`**, then per-history-type data — for simple server strings this is either HistoryType `None` (empty text) or `Base` (Namespace, Key, SourceString as length-prefixed FStrings). **The EXACT history-type + flags + strings each of LootError.Failed / the two disconnect texts carries are chosen by the SERVER at send time and are NOT baked into the client statically** → to pin the precise bytes: read `FText::NetSerialize` in the EXE by signature (findable; not yet pinned — the engine function has no symbol and many callers), or **capture** one error/disconnect packet. **Status: mechanism DONE, exact byte values needs-focused-Ghidra-or-capture.**
Anchors banked: `ELootErrorCodes` enum (RE8-14 feed) = LootError, LootSoloCoin, LootPartyCoinDistribution, LootPartyNotification, LootPartyItemGivenAway, LootPartyItemGivenToUs, LootNoRoom, LootPartyAll.

## RE8-26 + corrections (static, 2026-12-22)
### (a) GM reward types — still UNRESOLVED (see RE8-6)
`Server_GmGiveRewardEx(strPlayerName:fstring, iRewardType:u8, iRewardCount:i64)` — `iRewardType` is a raw ByteProperty with **no enum pointer** in the dump; what each value gives is not in the client → needs a live `read_functions` enum read or a capture of the panel. (Plausibly a currency kind by analogy to GMBonusEventTypes, but unproven.)
### (b) RobBagExpansionSlots — GIVES slots
`RobBagExpansionSlots(iBagIndex:i32)` @0x14555A9E0 **grants/unlocks** the expansion slots of bag iBagIndex (it adds slots, does not take them). GM-only (sole caller WBP_RAP_SelfPage); server impl a stub. (RE8-20.)
### (e) rare-drop announcement — TWO paths for TWO cases (reconciles RE8-21 vs re-gm/re-clan)
- **A player LINKING/shouting a rare item in chat** (the clickable item link): c2s `Server_UserItemShowWithRegion` (iType 17) → **TCP 0x27 chat_item_link** broadcast to the channel + the detail popup `Client_GetItemInfoShoutMsg`. (RE8-21.)
- **The server-wide rare-DROP / upgrade AUTO announcement** (G-P4-62): the **clan/notice socket shouts** — `shout-iteminfo` (`ShoutItemInfoClanSocket`; frame `shout_type, target_name, item_num, zone_id/zone_name, dir, ts, sid, proc_idx, room_type`) + the `notice-message` top banner (`NoticeGenericEvent`). `ShoutMonsterSpawnInfoClanSocket` is the boss-spawn variant.
So **both** exist, for different cases: a user's own item-link uses the chat TCP 0x27 path; the automatic rare-drop/upgrade broadcast uses the clan `shout-iteminfo` socket (+ notice banner). Neither replaces the other.
### RE8-7 CORRECTION — the portal beacon is server→portal, not the GM user-info reply
`Client_RecvFromPortal_KingAllTitleOwners` (and the other `*RecvFromPortal*`/beacon calls) are **server→portal beacon** traffic, NOT the reply to `Server_GmGetUserInfo`. `ClientGetUserInfo`/`ClientGetUserInfoFailed` belong to the same server-to-portal beacon (`docs/phase-2/blockers.md` C-5 and R-14 row 5); the candidate for the reply to the GM is `Client_OutputUserInfoDetails`, which never appears in captures. (Our server opens no beacon — the beacon replies stay refused, K136.)

### (c) what CanCheckForLoot and SkinUsedBonusType gate
- **`CanCheckForLoot`** (pawn bool @+0x3410 / 13328): **gates the client's automatic magic-loot sweep** — when true the client runs the periodic DropBox loot scan (range 2000 cm, ITEMTABLE Slot code 13) and sends the magic-loot request `TyLooatMagic`; when false it does not auto-loot. The bool is native-only (zero BP references, RE8-25); the exact native reader (the auto-loot tick that tests +0x3410 before the TyLooatMagic send) is not statically pinned → focused-read/needs-live.
- **`ChangeCapeSkinBonusType` / `SkinUsedBonusType`** (0/1/2): the setter @0x14550CE80 is an exec-thunk that deserializes the byte and writes `SkinUsedBonusType` via its _Implementation (vtable+0xC40). The value **gates which bonus SOURCE the equipped cape contributes in the stat recalc: 0 = item bonus, 1 = skin bonus, 2 = king bonus** (the BP picks/persists 0/1/2 from WBP_RAP_SelfPage / EquipHidingSave.SelectedSkinType). The exact native reader (the recalc branch on SkinUsedBonusType) is behind the vtable slot, not statically pinned → focused-read/needs-live.
### (d) G-P3-55 — writers of player +0xF41 and controller +0x13B2
The READERS are known: `IsBuyingSucces @0x145798D70` and `IsSellinSucces @0x14579ADA0` test byte player+0xF41 (answer 112) and controller+0x13B2 (answer 111) — the shop buy/sell gates (`shop::player_busy_flag`, `shop::owner_controller_blocked`). The **WRITERS** of those two bytes are NOT resolvable by static xref (struct-field byte accesses leave no symbolic cross-reference; an instruction-level disp32 scan for `[reg+0xF41]`/`[reg+0x13B2]` is noisy and was not run to ground here). Semantics: +0xF41 sits beside `Player::is_busy` (merchant stall / gathering / pending exchange), so its writer is the player busy-state transition path; +0x13B2 is an owner-controller block flag. **NOT RESOLVED statically → focused-read (disp32 writer scan) or a live watch of the two bytes during a stall/gather/exchange.** (Both stay neutral `false` in our port, no behaviour hangs on them — G-P3-55.)
