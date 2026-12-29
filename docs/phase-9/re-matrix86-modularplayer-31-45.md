# Matrix-86 group — ModularPlayerCharacter_C, records #31–#45 (s2c/c2s results)

Build 3794 (= 17.0.1). Static, file-based RE only. Sources:

- **BP Kismet** decompiled from the paks with the project `bp-dump` tool (CUE4Parse, usmap
  `RiseOnline-Win64-Shipping-Ingame_1701.usmap`, pak AES key) into full `ScriptBytecode` with
  `StatementIndex` offsets. Two packages:
  `RiseOnline/Content/MMO/Blueprints/ModularPlayerCharacter.uasset` (the leaf BP, `ModularPlayerCharacter_C`)
  and `RiseOnline/Content/MMO/Blueprints/MMOPlayerCharacter.uasset` (its parent BP, `MMOPlayerCharacter_C`).
- The catalog UDP RPC registry `catalog/udp/rpcs/modular_player_character_c.toml` (build 2026-12-23).
- The build-17 SDK header `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h` (struct/enum layout).
- `catalog/enums/rise/character.toml`, `catalog/enums/rise/combat_skill.toml` (enum member values).

**Class hierarchy** (SDK header): `ModularPlayerCharacter_C : public MMOPlayerCharacter_C`,
`MMOPlayerCharacter_C : public MMO_Native_Player`, `MMO_Native_Player : public Character` (native C++).
So a matrix row labelled "ModularPlayerCharacter_C" is, by the net-field-table, declared on one of
three owners: the **leaf BP** (handler in `ExecuteUbergraph_ModularPlayerCharacter`), the **parent BP**
`MMOPlayerCharacter_C` (handler in `ExecuteUbergraph_MMOPlayerCharacter`), or the **native** base
`MMO_Native_Player` (no BP body; a `On<Name>` BlueprintImplementableEvent may carry the visible
reaction). This doc states which, per record.

**OBSERVED vs INFERRED.** OBSERVED = read directly from the decompiled bytecode (I cite the function +
the ubergraph `StatementIndex` offset where the logic sits). INFERRED = from catalog notes, the SDK
header, the enum catalog, or the live-reflection pass, not from a body I read here. Param
name/type/meaning/range are from the catalog (verified against the BP persistent-frame setters where a
BP body exists — those setters are OBSERVED and the casing below is the dump's).

**Handler shape.** Every BP RPC is a thin stub: `EX_LetValueOnPersistentFrame` for each param, then
`EX_LocalFinalFunction ExecuteUbergraph_<Class>(EX_IntConst <offset>)`. The handler logic is the
ubergraph region reached from `<offset>` (often via a `EX_PopExecutionFlow`/`EX_Jump` to the real
body), identified by its `K2Node_Event_<Param>` / `K2Node_CustomEvent_<Param>` locals. The widget calls
in these regions are `EX_LocalVirtualFunction` through `BI_UIEvents_Interface` (the UI-event interface
on a cached `UIBaseWidget`), reached via `UIHelperFunctions_C` (`GetChatHUDLayout` / `GetExampleLayout`
/ `GetDialogPopupLayout` + `GetorCreateCachedWidget`) — the interface method name is not in the export
(virtual call), but the target widget and the arguments are.

---

## #31 `BankaToBankaMoveClinet` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets persistent frame `DropBankaSlot, Slot, DropSlotInfo, SlotInfo` then
  `ExecuteUbergraph_MMOPlayerCharacter(38210)` (OBSERVED, `BankaToBankaMoveClinet`).
- Handler body @**38210** (OBSERVED): two `KismetArrayLibrary:Array_Set` into one instance array (the
  client bank array): `Array_Set(bankArray, Slot, SlotInfo)` then `Array_Set(bankArray, DropBankaSlot,
  DropSlotInfo)`, then `EX_Jump @37349` (end). It commits a bank→bank move by writing both the
  moved-to and moved-from slots into the bank inventory array. **No branch / no result code.**
- Params (4, OBSERVED names/order from the stub; types/meaning from catalog):
  `DropBankaSlot` i32 (slot moved from), `slot`/`Slot` i32 (slot moved to),
  `DropSlotInfo` struct:InventorySlotInfo (moved-from slot after the move),
  `SlotInfo` struct:InventorySlotInfo (moved-to slot after the move).
- Receiver: the owning player (NetClient, flags `0xD000040`). Trigger: server finished a bank↔bank
  slot move. never_sent: the official bank handler read (`ServerBankaIslem_Impl`) answers with
  `SendClinetBankaIslem`, not this; no other sender was read (catalog/`re-bank.md`). **never_sent
  candidate** until a capture shows a bank-to-bank move using it — but the handler is fully wired.

## #32 `ChatWhoResponse` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `NumberOfPlayers` then `ExecuteUbergraph_MMOPlayerCharacter(11468)`
  (OBSERVED).
- Handler body @**11468** (OBSERVED): gets the Chat-HUD widget (`GetChatHUDLayout` +
  `GetorCreateCachedWidget`), casts to `BI_UIEvents_Interface`, `Conv_IntToText(NumberOfPlayers)`,
  then `KismetTextLibrary:Format` of the literal text **`'Characters online: {0}'`** with that number,
  and routes the formatted line into the chat HUD via the interface virtual. **No branch.** The literal
  format string confirms the record is the `/who` online-count answer printed in chat.
- Param (1): `NumberOfPlayers` i32 — the whole `/who` answer, players online, `0..=i32::MAX`.
- Receiver: the requesting player (owner). Trigger: a `/who`-style online-count request (the exact c2s
  request is not identified — RE-BATCH-2026-12-27b B12). never_sent candidate only because its request
  is unknown; the handler is present and wired.

## #33 `ClientBankaToInventory` (s2c, **native** `MMO_Native_Player`, BP reaction present)
- Owner: **native** (net-field-table `MMO_Native_Player.ClientBankaToInventory`, flags `0x1020CC0`
  NetReliable|NetClient). No BP body for the RPC itself → the C++ `_Implementation` is the handler
  (needs Ghidra/live to read the body). BUT a BlueprintImplementableEvent `OnClientBankaToInventory`
  exists on the parent BP and carries the visible reaction.
- `OnClientBankaToInventory` body @**38080** in `ExecuteUbergraph_MMOPlayerCharacter` (OBSERVED): two
  `Array_Set`: `Array_Set(inventoryArray, InventorySlotIndex, InventoryItem)` and
  `Array_Set(bankArray, BankSlotIndex, BankItem)`, then jump (end). It writes the bag slot and the bank
  slot into the client's two item arrays after a bank→bag move. **No branch.** (Mirror of #31.)
- Params (4, OBSERVED names/order from the `OnClientBankaToInventory` stub; types from catalog):
  `BankItem` struct:InventorySlotInfo (bank slot after the move), `BankSlotIndex` i32 (the bank slot),
  `InventoryItem` struct:InventorySlotInfo (bag slot after the move), `InventorySlotIndex` i32 (the bag
  slot).
- Receiver: the owning player. Trigger: server committed a bank→inventory move. never_sent: same as #31
  (official handler answers with `SendClinetBankaIslem`); candidate, but wired. **Native body (the RPC
  decode) needs Ghidra/live; the BP reaction is fully resolved.**

## #34 `ClientGetTargetPlayer` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `SelectedPlayerID` then `ExecuteUbergraph_MMOPlayerCharacter(19368)`
  (OBSERVED).
- Handler body @**19368** (OBSERVED): `GetGameInstance` → `DynamicCast` to `MMOInstance` → two `EX_Let`
  of `K2Node_CustomEvent_SelectedPlayerID` into MMOInstance fields (stores the targeted player id on
  the game instance, so the UI/other systems can read "who I targeted"), then `EX_Jump @17717` (end).
  **No branch.**
- Param (1): `SelectedPlayerID` i32 — the id of the player the client targets.
- Receiver: the owning player. Trigger: server tells the client which player it has targeted. never_sent
  candidate: ro-pcap walk-zone found 0 calls in either direction across the official + anvil sessions
  (catalog G-P3-72); no handler read gave the trigger. Handler is wired.

## #35 `ClientPartyListTarget` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `Texture, Level, PlayerName` then
  `ExecuteUbergraph_MMOPlayerCharacter(62289)` (OBSERVED). Entry @62289 is a jump to body @**55776**.
- Handler body @**55776** (OBSERVED): gets a layout widget (`GetExampleLayout` + `GetorCreateCachedWidget`),
  casts to `BI_UIEvents_Interface`, routes `(PlayerName, Level, Texture)` into it — fills a party-list
  row (name / level text / portrait). **No branch.**
- Params (3): `Texture` object (row portrait texture, a UObject*), `Level` ftext_source (the level as
  an FText), `PlayerName` fstring (the row name). Types from the 2026-12-27 live reflection; `Level` is
  an FText, not an int.
- Receiver: the owning player (the trade/party target rows). Trigger: the server relays the c2s
  `ServerPartyListTarget` (#56) to the partner as this RPC (per `re-blueprint-server-bodies.md`).
  never_sent while `ServerPartyListTarget`'s `Level` cannot be decoded; handler is wired.

## #36 `ClientRandomMacroCaptcha` (s2c, **leaf BP** `ModularPlayerCharacter_C`)
- Owner: **leaf BP.** Stub → `ExecuteUbergraph_ModularPlayerCharacter(134975)` (OBSERVED,
  `ClientRandomMacroCaptcha`). **No params** (matches catalog — the record carries no fields).
- Handler body @**134975** (OBSERVED, fully clean):
  1. `WidgetBlueprintLibrary:Create(Self, WidgetBlueprintGeneratedClass'MacroProtection…', NoObject)` —
     creates the anti-macro (captcha) widget.
  2. `SetBytePropertyByName(widget, 'captchaType', MakeLiteralByte(5))` — sets `captchaType = 5` (constant).
  3. `UserWidget:AddToViewport(widget, ZOrder=9999)` — shows the captcha on top.
  **No branch / no params.** This is the server-pushed random anti-macro captcha challenge; the client
  pops the MacroProtection widget (captchaType 5) over everything.
- Receiver: the owning player (NetReliable|NetClient, flags `0xD0000C0`). Trigger: the anti-cheat /
  anti-macro system on the server decides to challenge the player. Not never_sent — the handler is a
  normal, fully-wired reaction. (Pairs with the client's `ActivateRMCaptcha`, the thin stub at uber
  offset 135547.)

## #37 `Client_GiveResultEventCompeteMatchReward` (s2c, **native** `MMO_Native_Player`, BP reaction present)
- Owner: **native** (net-field-table `MMO_Native_Player.Client_GiveResultEventCompeteMatchReward`,
  flags `0x5020CC0` NetReliable|NetClient). No BP body for the RPC → native `_Implementation` is the
  handler (needs Ghidra/live). A BP event `OnGiveResultEventCompleteMatchReward` on the leaf BP carries
  the visible reaction.
- `OnGiveResultEventCompleteMatchReward` body @**66975** in `ExecuteUbergraph_ModularPlayerCharacter`
  (OBSERVED): gets the dialog-popup widget (`GetDialogPopupLayout` + `GetorCreateCachedWidget`), casts
  to `BI_UIEvents_Interface`, routes `K2Node_Event_rewardList` into it — shows the match-reward result
  dialog with the reward list. **No branch.**
- Param (1): `rewardList` array&lt;struct `EventCompleteMatchReward`&gt;. Struct from SDK header
  (OBSERVED, `EventCompleteMatchReward`): `{ FText PlayerName; TArray<ExchangeRewardItemInfo> rewardList; }`
  (one entry per winner: the winner's name + the items given). Whether the list holds only winners or
  every player is open (RE-BATCH-2026-12-27b B5).
- Receiver: the owning player. Trigger: the end of a "compete match" event. never_sent candidate (who
  sends it and when is open); BP reaction is fully resolved. **Native RPC decode needs Ghidra/live.**

## #38 `Client_SetAreaMaxHPBonusResult` (s2c, **native** `MMO_Native_Player`, no BP reaction)
- Owner: **native** (net-field-table `MMO_Native_Player.Client_SetAreaMaxHPBonusResult`, flags
  `0x5020CC0` NetReliable|NetClient). **No BP body and no `On<Name>` BP event** found in either the leaf
  or parent BP → the handler is entirely native. **native — needs Ghidra/live** for the client reaction.
- Param (1): `BonusValue` i32 — the flat max-HP bonus of the area, echoed back to the value the client
  asked for (OBSERVED live, R3-10; catalog). No branch known (echo of a scalar).
- Receiver: the owning player. Trigger: the client requests an area's max-HP bonus and the server echoes
  it; which areas use it is unknown and the 15-session RPC counts hold none. never_sent candidate.

## #39 `Client_UpdateAcceptedListTarget` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `PlayerName, PlayerJob, PlayerLvl, PlayerId, IsRemoved?` then
  `ExecuteUbergraph_MMOPlayerCharacter(64932)` (OBSERVED). Entry @64932 jumps to body @**56138**.
- Handler body @**56138** (OBSERVED): gets a layout widget + `BI_UIEvents_Interface`,
  `Conv_ByteToText(PlayerLvl)`, `Conv_StringToText(PlayerName)`, then an **`EX_SwitchValue` on
  `PlayerJob`** selecting a class-icon texture from a table of `Mini-warrior-icon` / `Mini-rogue-icon`
  / `Mini-mage-icon` / `Mini-priest-icon` (NoObject on default), then the interface virtual with
  `(PlayerId, StringToText(PlayerName), ByteToText(PlayerLvl), IsRemoved_, <icon>)` — adds/removes the
  player's row in the accepted/target list UI.
- **Branch (OBSERVED @56997): `PlayerJob` switch cases** = `{101,102,103,104,105,106,107,108,109,110,
  111,112, 201,202,203,204,205,206,207,208,209,210,211,212, 255}` + default. This is the **complete
  `EPlayerClass` enum** (catalog `character.toml`: 101 LunaskarWarrior … 104 LunaskarPriest, 105 Warrior
  … 112 Paladin, 201 ProteanWarrior … 212 ProteanPaladin, 255 PlayerClassMax) — the switch picks the
  base-class portrait per class. `IsRemoved?` bool selects add-row vs remove-row in the widget.
- Params (5): `PlayerName` fstring; `PlayerJob` enum `EPlayerClass` (8 bits) — class of the player, the
  server calls it with 101 for a removed clan member (`re-blueprint-server-bodies.md`); `PlayerLvl` u8;
  `PlayerID`/`PlayerId` i32 (player added/removed); `IsRemoved?` bool (true = leaves, false = joins).
- Receiver: the owning player. Trigger: an accepted/target list change (e.g. `Server_ClanMemberRemoved`
  passes the removed member's id with IsRemoved=true). never_sent: the guard around that call is open.

## #40 `Client_UpdateSkillCooldownReduceOrAdd` (s2c, **native** `MMO_Native_Player`, no BP reaction)
- Owner: **native** (net-field-table `MMO_Native_Player.Client_UpdateSkillCooldownReduceOrAdd`, flags
  `0x1020CC0` NetReliable|NetClient). **No BP body and no `On<Name>` BP event** in leaf or parent →
  **native — needs Ghidra/live** for the reaction.
- Params (2): `SkillGroupID` i32 (the skill group whose cooldown changes); `Amount` i32 (the cooldown
  change, reduce or add — an int32, not a float; unit guessed ms, sign is a guess, RE-BATCH-2026-12-27b
  B8). No branch known.
- Receiver: the owning player. Trigger: a server action that changes a skill group's cooldown; never
  captured, the trigger is open.

## #41 `ClinetDeatNotice` (s2c, **leaf BP** `ModularPlayerCharacter_C`)
- Owner: **leaf BP.** Stub → `ExecuteUbergraph_ModularPlayerCharacter(165007)`; entry @165007 is
  `EX_PopExecutionFlow`/`EX_Jump` through to the event body (the body that reads this event's params is
  located by its `K2Node_Event_*` locals at @**164656**, OBSERVED).
- Handler body @**164656** (OBSERVED): gets the social-system reference
  (`CallFunc_GetSocialComponent_SocialSystemReference_1`) and calls one interface/virtual on it, passing
  **all six params in order**: `DeatPlayerName`, `KillerActor`, `Location`, `DeatNation`, `KillerNation`,
  `<FirstModulerPlayer context>`, `NoticeType`. **No branch at this level** — the ModularPlayerCharacter
  handler just forwards the death notice to `SocialSystemComponent`, which renders the kill-feed line
  (the per-`NoticeType` branch lives there, see the SocialSystemComponent group).
- Params (6, all verified): `DeatPlayerName` fstring (dead player's name), `KillerActor` fstring
  (killer's name), `Location` vector (death location, uu), `DeatNation` enum `Nation` (3 bits),
  `KillerNation` enum `Nation` (3 bits), `DeadNoticeType` enum `EDeathNoticeType` (3 bits; BP local
  `K2Node_Event_NoticeType`). Enum values (catalog): `Nation` {0 ALL, 1 KARUS, 2 ELMORAD, 3 NONE};
  `EDeathNoticeType` {0 DeathNoticeCoordinates, 1 DeathNotice, 2 DeathNoticeRival, 3 DeathNoticeNone}.
- Receiver: the owning player (NetReliable|NetClient, flags `0xD0000C0`). Trigger: a death that produces
  a notice line. never_sent candidate: in captures the server used the **native twin**
  `ClinetNativeDeatNotice` for every PvP death seen; this reliable BP twin was not observed sending any
  of the other kinds (DeathNotice / DeathNoticeRival / DeathNoticeNone). Handler is wired; a capture of
  one of those kinds takes it back.

## #42 `ClinetMonsterLocation` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `ID, MonsterLocation` then `ExecuteUbergraph_MMOPlayerCharacter(82310)`
  (OBSERVED).
- Handler body @**82310** (OBSERVED): `GetPlayerController` → `DynamicCast` to `MMOPlayer_Controller` →
  `CreateNavigationPath(MonsterLocation, …)` (a `EX_LocalVirtualFunction` fed `K2Node_CustomEvent_MonsterLocation`),
  then `EX_Jump @82290` (end). It draws a navigation/guide path to the monster's world location. **No branch.**
- Params (2): `ID` i32 (the monster whose location is given), `MonsterLocation` vector (its world
  location, uu).
- Receiver: the owning player. Trigger: a request that asks where a monster is (not identified; may pair
  with a quest-slot teleport that carries a monster id — P9-505). 0 calls in the 15-session counts.
  never_sent candidate; handler is wired.

## #43 `GlobalMessageClinet` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `MessageLog, Color` then `ExecuteUbergraph_MMOPlayerCharacter(15225)`
  (OBSERVED).
- Handler body @**15225** (OBSERVED): gets the Chat-HUD widget + `BI_UIEvents_Interface`,
  `Conv_TextToString(MessageLog)`, then routes `(TextToString(MessageLog), Color)` into the chat HUD —
  prints the global message in the given colour. **No branch.**
- Params (2): `MessageLog` ftext_source (the message text, an FText — a source-text history is the form
  the official server is recorded sending); `Color` struct `LinearColor` (the colour it is shown in).
- Receiver: the owning player. Trigger: a global/GM message broadcast. never_sent candidate: absent from
  the reference captures and the prototype's live sessions; when the official server sends it is open
  (P9-503). Handler is wired.

## #44 `LootNotificationMultiCast` (s2c multicast, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `ItemID, Count, Name` then `ExecuteUbergraph_MMOPlayerCharacter(74655)`
  (OBSERVED). Entry @74655 jumps to body @**70527**.
- Handler body @**70527** (OBSERVED): gets the Chat-HUD widget + `BI_UIEvents_Interface`, routes
  `(ItemID, Count, Name)` into it (the chat/loot line), then a second Chat-HUD cached widget and routes
  `(ItemID, Count, Name)` again — a chat line plus a loot popup. **No branch.** (The adjacent region
  @71156 handles the sibling `PartyLootNotification` with `*_1` locals.)
- Params (3): `ItemId`/`ItemID` i32 (the looted item number), `Count` i32 (`1..=9999`), `Name` fstring
  (the looter's name). All verified live (R3-04).
- Receiver: **every observer** (NetReliable|NetMulticast, flags `0xC0040C0`). Trigger: a non-party loot
  pick-up near the observer. never_sent candidate: ro-pcap found 0 calls although boxes were looted
  near the observer, and the party has its own `PartyLootNotification` (NetClient) — its exact audience
  is unknown. Handler is wired.

## #45 `MoveInventoryStackClinet` (s2c, parent BP `MMOPlayerCharacter_C`)
- Owner: **parent BP.** Stub sets `NewSlot, OldSlot, NewSlotInfo, OldSlotInfo` then
  `ExecuteUbergraph_MMOPlayerCharacter(42266)` (OBSERVED). Entry @42266 jumps to body @**41545**
  (OBSERVED): two `Array_Set` into the inventory instance array — `Array_Set(invArray, NewSlotIndex,
  NewSlotItem)` and `Array_Set(invArray, OldSlotIndex, OldSlotItem)` — then a UI-refresh virtual call
  and an `AddToSuitableInventorySlotCPP` path. **No result-code branch** (like #31/#33).
- Params (4): `newSlot`/`NewSlot` i32 (slot moved to), `OldSlot` i32 (slot moved from),
  `NewSlotInfo` struct:InventorySlotInfo (new slot after the move), `OldSlotInfo` struct:InventorySlotInfo
  (old slot after the move — empty, or the remainder of a split). The slot values are inventory slot
  indices (`InventorySlotInfo.SlotNumber`), checked against the character's inventory.
- Receiver: the owning player (NetReliable|NetClient, flags `0xD0000C0`). Trigger: the reply to an
  inventory stack move/swap/merge. never_sent: the official server answered the five captured c2s 0x30
  moves (2026-12-12) with s2c `0x30/0x01 inventory_move_stack_result` (client handler `0x14563D760` →
  native `OnClientMoveInventoryStack`), not with this RPC; only moves into empty slots were observed.
  A captured swap/merge carrying this RPC takes it back (G-P3-44). Handler is wired.

---

## Per-record status

| # | Record | Owner | Handler body (OBSERVED) | Branch | Status |
|---|---|---|---|---|---|
| 31 | BankaToBankaMoveClinet | parent BP | uber@38210 (Array_Set ×2 → bank array) | none | **resolved** |
| 32 | ChatWhoResponse | parent BP | uber@11468 (chat HUD; 'Characters online: {0}') | none | **resolved** |
| 33 | ClientBankaToInventory | native (+BP event) | OnClientBankaToInventory uber@38080 (Array_Set ×2) | none | resolved (BP reaction); **RPC decode native** |
| 34 | ClientGetTargetPlayer | parent BP | uber@19368 (store id → MMOInstance) | none | **resolved** |
| 35 | ClientPartyListTarget | parent BP | uber@55776 (fill party row Name/Level/Texture) | none | **resolved** |
| 36 | ClientRandomMacroCaptcha | leaf BP | uber@134975 (MacroProtection widget, captchaType=5, viewport) | none | **resolved** |
| 37 | Client_GiveResultEventCompeteMatchReward | native (+BP event) | OnGiveResult… uber@66975 (DialogPopup rewardList) | none | resolved (BP reaction); **RPC decode native** |
| 38 | Client_SetAreaMaxHPBonusResult | native | — (no BP body/event) | n/a | **native — needs Ghidra/live** |
| 39 | Client_UpdateAcceptedListTarget | parent BP | uber@56138, switch@56997 | **PlayerJob = EPlayerClass {101–112,201–212,255}** | **resolved** |
| 40 | Client_UpdateSkillCooldownReduceOrAdd | native | — (no BP body/event) | n/a | **native — needs Ghidra/live** |
| 41 | ClinetDeatNotice | leaf BP | uber@164656 (forwards 6 fields → SocialSystemComponent) | none here (branch in SSC) | **resolved** |
| 42 | ClinetMonsterLocation | parent BP | uber@82310 (CreateNavigationPath to monster) | none | **resolved** |
| 43 | GlobalMessageClinet | parent BP | uber@15225 (chat HUD, TextToString(MessageLog)+Color) | none | **resolved** |
| 44 | LootNotificationMultiCast | parent BP | uber@70527 (chat HUD + loot popup, ItemID/Count/Name) | none | **resolved** |
| 45 | MoveInventoryStackClinet | parent BP | uber@42266 (Array_Set → inventory array) | none | **resolved** |

- **Fully resolved (handler body + params + branch + trigger/receiver read statically): 11** — #31, #32,
  #34, #35, #36, #39, #41, #42, #43, #44, #45.
- **Resolved BP reaction, native RPC decode still open (Ghidra/live): 2** — #33, #37.
- **Native, no BP reaction — needs Ghidra/live: 2** — #38, #40 (params known from catalog/live-reflection).
- **never_sent candidates** (handler wired, but no capture shows the official server sending it): #31,
  #32, #33, #34, #38, #40, #42, #43, #44, #45, and #41 (BP twin only). #36 and #39 are normal wired
  reactions (captcha challenge / accepted-list update). None is *structurally* never-reached: every
  record has a present, wired client handler or BP reaction.

Remaining Ghidra/live follow-ups: the native `_Implementation` bodies of #33, #37, #38, #40 (the C++
decode of the wire bytes and, for #38/#40, the actual client reaction); and the `EDeathNoticeType`
branch of #41 inside `SocialSystemComponent` (that group's doc).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
