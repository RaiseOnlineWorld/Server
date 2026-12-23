# Cooked-Blueprint server-RPC body scan

**Goal:** settle the c2s **server** RPC meanings that reflection and the client exec-thunks cannot (see [[re-rpc-field-index-pass]]). A **Blueprint-declared** Server RPC keeps its implementation as BP bytecode in the cooked `.uexp`, and that body IS the authoritative server logic — so these are readable where the native server handlers are not.

**Method:** `kismet/bp.py dis <BPAsset> <Func>` gives the thin event body, which `push`es params then `ExecuteUbergraph_<BP>(offset)`. The real logic is the ubergraph at that **hex** offset (the event's arg is decimal; `m<hexoffset>` in the ubergraph dis). Dump the ubergraph once, slice at the offset. **Skip RPCs whose body only forwards to native code** (ROWA/professions/char-services are native — not here). Order: party, clan, quests → events, GM.

**Scope of BP-bodied c2s server RPCs found** (source = a `_C` Blueprint class in `class-net-field-tables.json`, not a native class):
- `MMOPlayerCharacter_C` (36): quests, trade, loot, clan-invite, party-list, dungeon reg, shop.
- `ModularPlayerCharacter_C` (24): pazar/market, repair, hide-armor/helmet/wing, movement, GM spawn.
- `SocialSystemComponent_C` (20): party commands, seeking-party, channel, rank, chat/emote/PM, job change.

---

## Quests (MMOPlayerCharacter_C) — DONE 2026-12-22
Real BP server bodies (ubergraph `ExecuteUbergraph_MMOPlayerCharacter`), not native forwards. Param names are from the event signatures; semantics from the ubergraph logic.

### `AcceptQuest(Quest, QuestNpc)` — accept a quest from an NPC (offset 0x14F94)
Server validation chain, each step aborts (`popIfNot`) on failure:
1. `IsAcceptQuest(Quest)` — quest is currently acceptable (level/nation/prerequisite gates).
2. `HasQuest(Quest)` — must NOT already hold it.
3. if `Quest.LockQuest` is valid → `HasFinishQuestLock(Quest.LockQuest)` — the prerequisite ("lock") quest must be finished.
4. `HasFinishQuest(Quest)` — must not have already finished it (non-repeatable).
5. if `Quest.OtherNpc` → `QuestAcceptSucces(Quest)` — extra NPC-side acceptance check.
Then it builds a fresh **`QuestTaskStatus`** (all counters 0) and timestamps it: `completed=0`, `task1..task5=0`, plus sub-counters `task{1..5}_mg_sh`, `task{1..5}_mg_st`, `task{1..5}_rg_ar` all 0; `AccepDate = Now()`; uses `GetQuestProcessDateTime(Quest,1)` and `Quest.IsAccountQuest`. The record is appended to `self.AcceptedQuests`.
→ **Param meaning:** `Quest` = the quest asset/id; `QuestNpc` = the giver NPC object (checked via `OtherNpc`). The `QuestTaskStatus` sub-fields `_mg_sh`/`_mg_st`/`_rg_ar` are per-task sub-progress slots (monster/gather/region task kinds), zeroed at accept.

### `TurnInQuest(Quest, RewardIndex, QuestNpc, IsRemote)` — hand in a quest (offset 0x14184)
1. `IsValid(Quest)`; if `IsRemote` → requires `Quest.IsAutoCompleteQuest` (remote/auto turn-in only for auto-complete quests).
2. `HasQuest(Quest)` → `QuestTurnIsSucces(found)` — completion validated.
3. **`Quest.QuestGiveItemPlayer(RewardIndex, QuestNpc, self, out TurnStatus)`** — grants the chosen reward. → **`RewardIndex` = which of the quest's reward options the player picked.**
4. If `Quest.IsRepeatableQuest` → `Array_Remove` from `AcceptedQuests` (so it can be re-accepted); else bump the stored `TaskProgress.count` by 1, set `ComplateDate = Now()`, keep `AccepDate`. → repeatable quests track a per-character **completion count**.
→ **Param meaning:** `IsRemote` = turn-in without being at the NPC (auto-complete quests only); `RewardIndex` = selected reward slot; `QuestNpc` = turn-in NPC.

### `ServerGiveQuest(Quest)` — ABANDON / give-up a quest (offset 0x13F2B)
Despite the name, the body is the **abandon** path: `HasQuest(Quest)` → `Array_Remove(AcceptedQuests, index)` → `Quest.QuestCancelAndAddLog(2, self, None)` (log reason **2 = cancelled/abandoned**) → `ClinetGiveQuest(index)` (notify client to drop the row) → `RefreshQuestAll` → `GetQuestSubsystem().NotifyQuestAccepted(...)` to resync. → **`Quest` = the held quest to drop.** (Name is misleading; function = abandon.)

### `GetServerQuest()` (offset 0x13BDD) — small dispatch/refresh entry (no params); forwards into the shared quest-refresh path.

**Cross-ref:** confirms the `QuestTaskStatus` layout in [[re-quest-awake-structs]] and the quest flow in [[re-quests]] — adds the accept-validation chain, the `_mg_sh/_mg_st/_rg_ar` sub-counters, `RewardIndex`/`IsRemote` meanings, and that repeatable quests keep a completion `count` with `AccepDate`/`ComplateDate`.

---

## Clan (MMOPlayerCharacter_C) — DONE 2026-12-22
Real BP bodies. (`ClanAtanPlayerId`: `Atan` = Turkish "the inviter/sender" → the player who sent the clan invite.)

### `Server_InviteClanMember(TargetId)` — invite a player to the clan (offset 0xEFD3)
1. cast `self.PlayerState` → `MMOPlayerState_C`; **`popIfNot isPlayerClanLeader`** → only the clan leader may invite.
2. `GetPlayerStateFromClanList(TargetId)` → `IsValid`; cast target's `PawnPrivate` → `MMOPlayerCharacter_C`.
3. **`target.Client_ClanInvite(self.GetPlayerId(), self.GetPlayerName())`** — pushes the invite popup to the target's client with the inviter's id + name.
→ **`TargetId`** = the invited player's id; caller must be clan leader.

### `Server_ClanInviteAccepted(ClanAtanPlayerId)` — accept a clan invite (offset 0xF94B)
`GetPlayerStateFromClanList(ClanAtanPlayerId)` → cast inviter's `PawnPrivate` → `MMOPlayerCharacter_C` → **`inviter.Client_AtanPlayerNotify(self.GetPlayerId(), true)`** (notify the inviter that id X accepted). → **`ClanAtanPlayerId`** = the inviter's player id.

### `Server_ClanInviteRejected(ClanAtanPlayerId)` — reject a clan invite (offset 0xFCE2)
Same as accepted but **`inviter.Client_AtanPlayerNotify(self.GetPlayerId(), false)`** (the trailing bool = accepted?). → `ClanAtanPlayerId` = inviter's id.

### `Server_ClanMemberRemoved(RemovedPlayerId)` (offset 0xF8E0 → 0xF821) — reaches `Client_UpdateAcceptedListTarget('', 101, 0, RemovedPlayerId, true)` (list-update opcode **101** with the removed id). NOTE: 0xF821 is a flattened block shared with trade-target code (`GetTradeTarget`), so the exact guard around the removal is uncertain from the static graph; the notify sink (code 101 + `RemovedPlayerId`) is clear. `RemovedPlayerId` = the member being removed.

Cross-ref [[re-clan]].

## Party (MMOPlayerCharacter_C + SocialSystemComponent_C) — PENDING next batch
`ServerPartyListTarget(1 param)`, `Server_ExecutePartyCommand`, `Server_RefreshSeekingPartyByFilter`, `Server_RemoveSeekingParty`, `ServerGroupDungeonPoolReg(1)`, `Server_RegisterIntoDungeonMap(2)`.

## Events / GM — PENDING (after party/clan)
`GMMonsterSpawn(9 params)` (ModularPlayerCharacter_C) + event-room commands (mostly native, verify before scanning).

**Verify-before-scan rule:** before documenting any PENDING RPC, decompile its body and confirm it has real ubergraph logic (not a bare forward to a native `SocialSystemNativeComponet`/`MMO_Native_Player` call); skip pure forwards.

## Party + Dungeon + seeking-party + channel (MMOPlayerCharacter_C / SocialSystemComponent_C) — DONE 2026-12-22
Real BP bodies vs native forwards (MMOPlayerState_C / SocialGameState_C have NO BP body for these names → native on their C++ parent = needs Ghidra for the server effect):
- `ServerPartyListTarget(Texture, Level, PlayerName)` — **real BP**: `GetTradeTarget()`→cast→`target.ClientPartyListTarget(Texture,Level,PlayerName)`. Pushes the party-list row to the **trade partner's** client (party-invite preview rides the trade target).
- `ServerGroupDungeonPoolReg(DungeonPort, DungeonDifficulty, PlayersCount)` — **real BP branch**: if `PlayerState.PlayerPartId <= 0` → `MMOPlayerState_C.GroupDungeonMatching(port,diff,count)` (solo) else `GroupDungeonPartyMatching(...)` (party). Both callees **native**.
- `Server_RegisterIntoDungeonMap(DungeonPort, DungeonType, DungeonDifficulty, PlayersCounter)` — **native forward** → `MMOPlayerState_C.ServerRegisterIntoDungeonMap`.
- `ServerResetGroupDungeon()` — **native forward** → `MMOPlayerState_C.ResetGroupDungeon()`.
- `ServerGetDungoenRemainingEntrance(DungeonPort)` — **real BP**: native `GetDungoenRemainingEntrance(port)` → if ≥0 `self.ClientGetDungoenRemainingEntrance(true, count)` else `(false, 0)`.
- `Server_PvpEscape()` — **native forward** → `MMOPlayerState_C.PvpEscape()`.
- `Server_TeleportQuestSlot(QuestData:Quest*, QuestIndex:int, MonsterId:int)` — **real BP** ("Quest Slot Teleportation"): gate `Now() >= dtTeleportQuestCooldown`; `IsValid(Quest)` + `Quest.IsTeleportableSlotQuest`; `MonsterId>0 && KillTasks[QuestIndex]` valid; reads `KillTasks[QuestIndex].SlotName`; if `SlotTeleportCostPrice>0` → gold check + `GoldLoseBP(price,15,…)`; `GetMonsterSlotLocation(slotNames)` → teleport; writes the cooldown on `NativePlayerState`.
- `Server_ExecutePartyCommand(Command:name, Message:string)` — **real BP**: `PartyCommand(Command,Message)` = a name-switch (Invite/Leave/Promote/…).
- `Server_RefreshSeekingPartyByFilter(FilterDetails:struct, bGetServerList:bool)` — **native forward** → `SocialGameState_C.SendRefreshSeekingPartyByFilter(playerState, FilterDetails, bGetServerList)` (native).
- `Server_RemoveSeekingParty()` — **native forward** → `SocialGameState_C.SendRemoveSeekingPartyInfo(playerState)` (native).
- `Server_JoinChannelID(ChannelType:enum, ChannelID:int)` — **real BP**: `SwitchEnum(ChannelType 0/1)` → `JoinGlobalChannel(ChannelID)` (`GetGlobalChannelInfoByID` + SChannel handling).
→ Native forwards above are server-authoritative (dungeon matchmaking/registration, pvp-escape, seeking-party) — their rule needs Ghidra on the native leaf or a capture.

## PvP + GM + cosmetics + repair (ModularPlayerCharacter_C / MMOPlayerCharacter_C) — DONE 2026-12-22
- **`GMMonsterSpawn(GMName, ProtoID, Count, Radius, IsMapMonster, BoxDeathTime, MonsterRespawnTime, MaxMonsterRespawnTime, SlotRadiou)`** — **real BP, GM-gated** (`isGMBp()` guard). Loop `i=1..Count`, each iteration `BeginDeferredActorSpawnFromClass(monsterClass, randomLoc+Z100)` then sets actor UPROPERTYs: `SpawnSSid`=**ProtoID** (prototype id), `MapNpc`=**IsMapMonster**, `DisappearTime`=**BoxDeathTime**, `RegTime`=**MonsterRespawnTime**, `MaxRegTime`=**MaxMonsterRespawnTime**, `SlotRadiou`=**SlotRadiou** (clamped ≥20); **Radius** = `GetRandomLocation(center,Radius)` scatter AND if `>7000` sets `IsDisableSlotDonus=true`; `SlotName=Format("GMRuntime_{unix}_{ProtoID}_{i}")`; `FinishSpawningActor`. After loop: `SpawnMonsterMessage(...)` + chat-HUD announce `{count}/{gmname}`. (This resolves the 9 "guessed" GMMonsterSpawn params.)
- `ServerChangeLocamatif(Type)` → NetMulticast `MultiChangeLocamatif(Type)`; `serverSetMovementMode(NewMovementMode)` → `multiCastSetMovementMode`; `serverRunMontage(animationMontage)` → `multiCastRunMontage` — all **BP NetMulticast** (locomotion/animation replication to all clients).
- `ServerUprageItemBp(Type, ItemSlot, SlotScrollArray, AnvilActor, PriceType, PriceValue, ExBoosterPercentage)` — calls **native `ItemUprageServer(...out NewItemNum, SuccesCode, RuinDetails)`** then dispatches `Client_UpgradeResultCallback` via `EGameUpgradeErrorCodes` → **native forward** (anvil upgrade logic server-side).
- `ServerHideArmor(ItemID, SlotItem)` / `ServerHideHelmet` / `ServerhideWing` / `HelmetHidingEquip_Server` → validate → **NetMulticast** (`MultiCastHideArmor`/`…Helmet`/`…Wing`/`HelmetHidingEquip_Multicast`): the multicast body does `ChangeLookItem(SlotItem, {ItemNum=ItemID, Duration=1000})` to show, or `ChangeLookItem(18, {0,0})` + set `IsArmorHiddden`/`IsWingsHiddden` to hide (cosmetic look swap, all clients). **This answers F5** (HideWing → `IsWingsHiddden` via the mirror int to `ChangeLookItem`).
- `HizliKalk()` — **real BP** ("quick stand up"): re-evaluates `MovementLocked` after a knockdown/res (`if MoveSkillLocked && m_bResHpType==0 → MovementLocked = IsMoveStop`).
- `EquipItemRepair(equipSlotIndex, Npc)` / `InventoryRepair(SlotIndex, Npc)` — `IsValid(Npc)` + `distance(self,Npc)<1000` gate → **native `ItemRepair(slot, type)`** (type **2**=equipped, **1**=inventory) → out ItemID + newDurability. Native forward.
- `TestRandomizeQuestPool(IsAccept)` — **real BP, GM-gated**: `IsAccept ? AcceptRandomizeQuestPool() : CompleteRandomizeQuestPool()` (GM quest-pool reroll test).

## Social: chat/emote/PM + status + rank/guild + GM-debug (SocialSystemComponent_C) — DONE 2026-12-22
All 13 scanned have **real BP bodies** (none are pure native pass-throughs at the BP layer). `isGMBp()` is the native GM gate throughout.
- `Server_CreateEmoteMessage(Message)` → BP `Server_EmoteMessage` builds an `SMessage` and delivers via Client RPC **`Client_ReceiveNetworkMessage(SMessage)`** + `ServerChatLogs('Emote',…)`. Chat/emote are **built & routed in BP**, not native chat.
- `Server_CreatePrivateMessage(ToPlayerID, Message)` → BP `Server_PrivateMessage`: resolve target by id, `SMessage` → **`Client_ReceivePMMessage(SMessage,false,false)`**; if offline → **`Client_ReceiveSystemMessage(6, 'Player is not online')`**.
- `Server_ExecuteServerCommand(Command:name, Message)` → BP `ServerCommand` (large ~25 KB server-side **command parser**: `ServerChatLogs('servercommand',…)` then a long `Name`-switch starting at `'Time'` dispatching GM/admin commands). Real BP; a dedicated pass is needed only if the full command set matters.
- `Server_SetStatus(IsAway)` → sets the **replicated bool `IsAway` (RepIndex 2)** + `MarkPropertyDirtyFromRepIndex` (pure flag setter, no forward).
- `Server_SocialCommand_GetMapCount()` — GM-gated: `GetAllActorsOfClass(ChatArea_Base_C)` → per-map population count (GM map-pop counter).
- `Server_RankReset(bPremiumType, iPremiumTime, PremiumInfoAll, PremiumInfoEx)` — GM-gated → native **`MMOGameState.ResetPlayerRank()`** then writes the PlayerFirst premium fields (m_bPremiumType/m_iPremiumTime/PremiumInfoAll/Ex).
- **`ServerGetPlayerRank()`** (ranking) — branches: PkZone/TeamId>0 vs normal (m_bNation); calls `SocialGameState_C.GetPlayerRankSortArray(playerId, nation, false, out Human[], out Orc[], out NextRefreshTime)` → Client RPC **`ClinetGetPlayerRank(Human, Orc, myRank, nextRefresh)`**. (Rank computed in SocialGameState, sent to client.)
- **`ServerGetGuildMemberInfo()`** (clan) — `PlayerClanId>-1` + valid ClanObject → `ClanObject.GetClanSendClinetInfo(out Point, ClanFound, ClanFlag, out ClinetClanMember[])` → **`ClinetGetGuildMemberInfo(members, point, found, flag)`**.
- `ServerPing()` — GM: native `ClinetPing()`, round-trip = `Now − self.PingDate` ms, shows "Ping: <ms>", native `ServerPing()`.
- `JobChangeRequest(iJobIndex)` — `GetClassByJobChange(curClass, iJobIndex)` (BP helper) → native **`Server_CharacterJobChangeRequest(newClass)`**; a client callback formats "Job change error ({err})".
- `Server_RaceTestCallback(Race)` — GM-gated → native `MMOCharacter.RaceTest(Race)`.
- `DumpAIKillArr()` / `DumpCheckExistsAIKillArr(MonsterID)` — GM debug dumps over native `GetAutoKillAIArray()` / `IsInAutoAIKillArray(MonsterID)` (prints 'Var'/'Yok').
→ Native leaves needing Ghidra for the server effect: `MMOGameState.ResetPlayerRank`, `SocialGameState.GetPlayerRankSortArray`, `ClanObject.GetClanSendClinetInfo`, `Server_CharacterJobChangeRequest`, `MMOCharacter.RaceTest`, `GetAutoKillAIArray`/`IsInAutoAIKillArray`, `isGMBp`, the ServerPing/ClinetPing transport.

## Stall (pazar) + auction + NPC shop + player trade (ModularPlayerCharacter_C / MMOPlayerCharacter_C) — DONE 2026-12-22 (+F10)
**Pazar (player market stall):**
- `AskServerIfPazarCreationAllowed()` — native `ServerIfPazarCreationAllowed()`; false → `ClientPazarCreationNotAllowed()`, true → location-based placement. (native forward)
- `GetPazarOflineServer(TargetPazarPlayer)` / `GetPazarPlayerServer(TargetPazarPlayer)` — open an OFFLINE / ONLINE stall for viewing: owner/`m_bMerchantState==1` checks, native `ServerPazarKurKontrol(PazarArray)` (offline), bind both players via `SetMerchantingPreparing`, push items with `SetPazarPlayerClinet(target.PazarItemler, offline?)` (BP client RPC) + `target.PazaraBakiyor(PlayerName, true)`. (real BP + native `ServerPazarKurKontrol`)
- `ServerGetPazarItem()` — inline reply `ClinetPazarItemRecv(self.PazarItemler)` (send own stall items).
- `CloseMerhantBakan()` — the VIEWER stops looking: `owner.SetMerchantingPreparing(None)` + `owner.PazaraBakiyor(self, false)`.
- `CloseMerhantKuran()` — the OWNER tears the stall down: tell buyer `PazarItemlerBittiSatinAlan()`, `PazarCloseItemIade()` (refund unsold to inventory), `PazarItemlerBitti()`, inventory refresh; switch on `PazarType(2/3)`.
- `NotifyAuctionHouseUser(NotifyName)` — post-purchase: `ServerGetAuctionMyOrders(true)` (refresh orders) + `NativePlayerState.ClinetWriteLogFromServer(16, 'Buying item operation completed successfully.', 6)`.

**NPC shop:** `SendServerShopBuying(BuyingPacket, ShopNpc)` / `SendServerShopSelling(SellingPacket, ShopNpc)` — BP does only `IsValid(ShopNpc)` + nation gate (`ShopNpc.m_bNation==0 || self.m_bNation==ShopNpc.m_bNation`), then forwards wholesale to native **`ServerBuyingItemNative(pkt, ShopNpc.GetSellingGrup(), out ErrorCode, out SellGoldLost, ShopNpc)`** / **`ServerSellinItemNative(pkt, out ErrorCode, out SellGoldGain, ShopNpc)`** (gold+inventory mutation is native); on failure `BuyingError`/`SellingError(ErrorCode)`.

**Player trade handshake:**
- `SendServerTradeBLock(isTradeBlock)` — sets `MMOPlayerState_C.PlayerTradeRequestHasBlocked` (ignore-trade-requests toggle).
- `SendServerTradeTarget(TradeTargetPlayer, TradeType)` — the REQUEST (real BP): `TradeType==1`→`canUse1v1Request()`; validates not already trading, `GetDistanceTo(target)<1000`, both alive, not hostile, target not `PlayerTradeRequestHasBlocked` ("Trade request has been blocked."), neither `isRegisteredToPvP/Event` ("…registered to event, solo or group dungeon maps."). On success sets `self.m_sExchangeUser=target, m_TradeStatus=1`; `target.m_sExchangeUser=self, m_TradeStatus=2`; **`target.TradeKabulPencere(self, TradeType)`** opens the accept window on the target.
- `ServerTradeReady(TradeType)` → native `TradeReady`. 
- `ServerTradeAgree(TradeType)` → `isDead3()` guard; `TradeType==0` reads `GetExchangeTargetGold(...)` then native **`ExchangeAgree(TradeType)`**.
- `ServerTradeDecide(TradeType, PlayersCount)` → switch: type 1/2 → `GetExchangeTargetGold`+`PvpGoldChecker`+native **`ExchangeDecidePvP(TradeType)`**; type 3 (party) → `GetPartyVsCount()-2` vs `PlayersCount` + `SocialControllerInterface.UITradeMessageVisible(1, TradeType, …)`.
- `ServerTradeCancel()` → native `ExchangeCancel(false)` + `TradeUIKapat(1)`; `ServerTradeCancelWait()` → native `ExchangeWaitCancel()` + `TradeUIKapat(1)`.

**F10 (ExchangeAgree/ExchangeDecide bodies + the Type the partner gets):** `ExchangeAgree`, `ExchangeDecidePvP`, `ExchangeCancel`, `ExchangeWaitCancel`, `TradeReady` are **native** (MMO_Native_Player) → their bodies need Ghidra. **The `Type` the partner gets** = the same `TradeType` the requester passed: `SendServerTradeTarget` mirrors it to the target via `target.TradeKabulPencere(self, TradeType)` (and sets the pair's `m_TradeStatus` 1 requester / 2 target). TradeType values seen: **0 = normal item/gold trade, 1 = 1v1 (canUse1v1Request), 2 = (pvp/combat gold), 3 = party**. So the client-side handshake + the TradeType propagation are proven; the exchange *effect* (item/gold swap) is the native Exchange* verbs → needs Ghidra/capture.
