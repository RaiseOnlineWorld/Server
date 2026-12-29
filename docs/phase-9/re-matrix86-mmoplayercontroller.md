# Matrix-86 group — MMOPlayerController_C (records #16–#25)

Build 3794. Static, file-based RE. Sources: the `MMOPlayerController_C` BP Kismet dump (CUE4Parse
`kismet` mode, `mmopc-kismet.jsonl`, 1028 functions, `ExecuteUbergraph_MMOPlayerController` =
3913 top-level tokens); the catalog UDP RPC registry
`catalog/udp/rpcs/mmo_player_controller_c.toml` (built from `class-net-field-tables.json`, the c2s
RPC registry and the RPC value matrix, build 2026-12-23); the build-17 SDK header
`docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h`; and the `ModularPlayerCharacter_C` Kismet dump
for one c2s sender. No Ghidra, no live game, no MCP used.

**Class layout.** `MMOPlayerController_C` extends the native `PlayerControllerNative` (itself an
`APlayerController`). So the 10 records split three ways by where the handler/sender actually lives:

1. **Engine `APlayerController` RPCs** (#17 ClientMessage, #19 ClientReturnToMainMenuWithTextReason,
   #20 ClientTeamMessage) — no Rise BP override; the body is stock UE 5.8 engine C++.
2. **Rise-native `PlayerControllerNative` RPCs with no BP body** (#16 AntiCheatMessageToClient,
   #23 ClinetTravelZone, #24 ServerPlayerRocoItem, #25 autoParty) — the UFunction is declared on the
   native class; there is **no** `On<Name>` BP event in `mmopc-kismet.jsonl`. Handler body is native
   C++ → **needs Ghidra/live** for its internals (noted per record with SDK-header / catalog
   evidence). For the two c2s ones the *sender* is BP and is resolved below.
3. **Rise-native `PlayerControllerNative` s2c RPCs handled in the BP** (#18 ClientReceiveMacroReporting,
   #21 ClinetOpenServerRemovePlayer, #22 ClinetOpenServerState) — thin `On<Name>` /
   `<Name>` stub writes its params onto the persistent frame and jumps into
   `ExecuteUbergraph_MMOPlayerController`; the reaction is **fully decoded below** (OBSERVED).

Every s2c record here carries `net NetReliable|NetClient` and is delivered to the **owning
connection** (the player's own PC channel), i.e. it is a per-player client RPC, not a broadcast,
unless stated. Param name/type lists are from the catalog (class-net-field-tables, authoritative for
the wire layout); meanings/branches/triggers marked OBSERVED are from the cited bytecode, the rest
are INFERRED from engine semantics or catalog notes.

---

## #18 `ClientReceiveMacroReporting` (s2c) — **RESOLVED (BP handler decoded)**

- **Handler:** BP `ClientReceiveMacroReporting` (thin stub, 5 tokens: two
  `EX_LetValueOnPersistentFrame` → `EX_LocalFinalFunction ExecuteUbergraph_MMOPlayerController`).
  Persistent-frame targets: `K2Node_CustomEvent_ReporterId` (IntProperty) and
  `K2Node_CustomEvent_IsGMReporter` (BoolProperty). Ubergraph region tokens **[857]–[879]**.
- **Params** (catalog + OBSERVED use):
  - `ReporterId` **i32** — the user/character id of the player who reported this client for macroing.
    OBSERVED: ubergraph [860] `KismetArrayLibrary:Array_Find(MMOInstance.PlayersThatReportedMe,
    ReporterId)`; [867] `Array_AddUnique(PlayersThatReportedMe, ReporterId)`.
    `PlayersThatReportedMe` is `TArray<int32_t>` on the game instance (SDK header line 127705,
    offset 0x5A30; reached via `GetGameInstance → Cast MMOInstance`). Range: any i32 id.
  - `IsGMReporter` **bool** — the reporter is a Game Master. OBSERVED [862]
    `BooleanOR(Array_Find==-1, IsGMReporter)` and [874]/[875] it selects the captcha threshold.
- **Branch values** (OBSERVED, ubergraph [860]–[879]):
  1. [860]–[861] `Array_Find(PlayersThatReportedMe, ReporterId) == -1` → reporter not yet recorded.
  2. [862] gate = `(notRecorded) OR IsGMReporter`; [863] `EX_PopExecutionFlowIfNot` — proceed only
     if a **new** reporter, or **any** GM report.
  3. [867] `Array_AddUnique(PlayersThatReportedMe, ReporterId)` — dedup-insert the reporter id.
  4. [871]–[875] `Array_Length(PlayersThatReportedMe) >= threshold`, where
     `threshold = Select(IsGMReporter ? 0 : 5)` (`EX_IntConst 5` [872], `0` [873], select index =
     IsGMReporter [874]). So **GM report ⇒ threshold 0 (fires immediately); normal reports ⇒ fires
     once 5 distinct players have reported**.
  5. [876] `EX_PopExecutionFlowIfNot`; if met → [877] `WidgetBlueprintLibrary:Create(MacroProtection_C)`
     then [878]/[879] `SetBytePropertyByName(widget, 'captchaType', MakeLiteralByte(2))`.
     `MacroProtection_C.CaptchaType` is `ECaptchaType` (SDK header line 136336, offset 0x0475);
     value **2** is the macro-report captcha reason (ECaptchaType is a 3-bit enum per catalog
     `Client_ForceCaptchaReason.DataType`; the member *name* for 2 needs the enum/locres dump).
- **Receiver:** the reported player (owning NetClient on their own `MMOPlayerController_C`).
- **Trigger:** the server relays a macro report filed against this player (by another player, or a
  GM). INFERRED pairing: the c2s side is `ServerReportMacroPlayer*` /
  `PlayerControllerNative:ServerReportMacroPlayerCallback` (seen at ubergraph [839], a sibling event).
- **never_sent:** No — the handler is wired and reacts; reached whenever this player is reported.

## #21 `ClinetOpenServerRemovePlayer` (s2c) — **RESOLVED (BP handler decoded)**

- **Handler:** BP `OnClinetOpenServerRemovePlayer` (stub → ubergraph). Persistent-frame targets:
  `K2Node_Event_PlayerName` (StrProperty), `K2Node_Event_PlayerCount` (IntProperty). Ubergraph
  region tokens **[3509]–[3516]**.
- **Params:**
  - `PlayerName` **fstring** — the name of the player removed from the "open server" participant
    list. OBSERVED [3515] `KismetTextLibrary:Conv_StringToText(PlayerName)` fed into the UI event.
  - `PlayerCount` **i32** — the participant count after the removal. OBSERVED [3516] passed as the
    second argument of the same UI event.
- **Branch values / reaction** (OBSERVED): [3509]–[3510] fetches a cached `UIBaseWidget` and checks
  `Widget:IsVisible`; [3511]/[3514] `EX_PopExecutionFlowIfNot` gate (act only when the open-server
  panel is already shown); [3512]–[3513] cast to `BI_UIEvents_Interface`; [3516]
  `EX_Context(InterfaceContext) → EX_LocalVirtualFunction(PlayerNameText, PlayerCount)` — pushes the
  (name, new count) into the open-server list widget. No success/error enum; it is a pure list
  refresh.
- **Receiver:** owning NetClient. **Trigger:** a player leaves / is removed from the "open server"
  (dungeon/event registration) roster; the server notifies each registered client so the panel count
  and list update. INFERRED (the "open server" system's meaning — turn index, roster — is a Rise
  feature; catalog still flags its exact semantics unresolved).
- **never_sent:** No structurally — handler wired. Only idle if the open-server event is never run.

## #22 `ClinetOpenServerState` (s2c) — **RESOLVED (BP handler decoded)**

- **Handler:** BP `OnClinetOpenServerState` (stub → ubergraph). Persistent-frame targets:
  `K2Node_Event_NewTrunIndex` (IntProperty), `K2Node_Event_NewRegisterMapName` (StrProperty),
  `K2Node_Event_PlayerCount_1` (IntProperty). Ubergraph region tokens **[3518]–[3558]**. The UI it
  drives is the `DungeonWaitOverlay` on `DialogPopupWidgetler_C` (window name `DialogPopup`), fetched
  via `MMOUIManager:Get → GetWindowAs('DialogPopup', DialogPopupWidgetler_C)` ([3525]/[3526]).
- **Params:**
  - `NewTrunIndex` **i32** — the player's queue/turn position in the open-server registration. (Named
    "Trun" = the game's spelling of "turn".)
  - `NewRegisterMapName` **fstring** — the map/zone the player is registered for (overlay title).
    OBSERVED [3547] `Conv_StringToText(NewRegisterMapName)`.
  - `PlayerCount` **i32** (persistent var `PlayerCount_1`) — the max/total registrants ("… / {N} Max").
    OBSERVED [3539] `Conv_IntToInt64(PlayerCount_1)` → format arg `{2}`.
- **Branch values** (OBSERVED):
  - [3523] `Less_IntInt(NewTrunIndex, 0)`; [3524] `EX_JumpIfNot`.
    - **NewTrunIndex < 0** → [3527]/[3528] set `DungeonWaitOverlay` + widget visibility
      `EX_ByteConst 1` (`ESlateVisibility::Collapsed` → hide), [3529] `UIBase:ExecuteEventByName
      'TimerClear'`. Meaning: the player left / is de-queued → clear and hide the wait overlay.
    - **NewTrunIndex ≥ 0** → [3531] `ExecuteEventByName 'TimerStartEvent'`; [3534]/[3535] set
      visibility `EX_ByteConst 4` (`ESlateVisibility::SelfHitTestInvisible` → show), and [3557]
      `KismetTextLibrary:Format("Your turn :{1} / {2} Max", {1}=NewTrunIndex, {2}=PlayerCount)` →
      [3558] pushed into the overlay with `NewRegisterMapName` as the title. Meaning: show the
      registration wait overlay with the player's turn position and the queue size, running a timer.
  - ByteConst visibility values are the standard `ESlateVisibility` enum (0 Visible, 1 Collapsed,
    2 Hidden, 3 HitTestInvisible, 4 SelfHitTestInvisible).
- **Receiver:** owning NetClient. **Trigger:** the server updates the player's open-server
  (dungeon/event) registration state — on register (turn ≥ 0, shows "Your turn: i / N Max") and on
  cancel/leave (turn < 0, clears). INFERRED beyond the UI reaction.
- **never_sent:** No structurally — handler wired to the open-server flow.

---

## #16 `AntiCheatMessageToClient` (s2c) — **NATIVE (resolved by existing catalog/Ghidra evidence)**

- **Handler:** native on `PlayerControllerNative`; **no BP body** in the dump. Catalog records the
  Ghidra chain: exec thunk `0x14550A4F0` → vtable+0x1238 = `0x1456731E0` → `IOnlineSubsystem::Get("EOS")`
  (string `0x149CFD960`); if non-null → anti-cheat interface (vtable+0x210) → `ReceiveMessage`
  (vtable+0x50) with the TArray. `OnlineSubsystemEOS` is **not linked into this client** (memory
  `eac-gate-structural`), so the subsystem is null and the bytes are **dropped unread**.
- **Param:** `Message` **array:u8** (`TArray<uint8>`: uint16 count + count bytes) — one opaque EOS
  Anti-Cheat server→client protocol message. Range 0..=65535 elements. Values are opaque EAC
  protocol bytes (catalog sample const `[2,0,11,0,245,88,…,33,118,241,128]`, status *guessed*).
- **Branch values:** none on the client — the bytes are forwarded wholesale to the (absent) EOS
  anti-cheat interface; no client-visible switch. **Receiver:** owning NetClient. **Trigger:** the
  official server's EAC backend has a protocol message for this client.
- **never_sent (this build):** effectively yes for *effect* — with EOS unlinked the client consumes
  nothing; a re-hosted server need not send it. The official server does send it when its EAC backend
  produces a message. Internals (if EOS were present) → needs Ghidra/live.

## #23 `ClinetTravelZone` (s2c) — **NATIVE (needs Ghidra/live for body); never_sent in zone-change**

- **Handler:** native on `PlayerControllerNative`; **no BP body** in the dump (no `On*` travel event).
  Internals → needs Ghidra/live.
- **Params** (catalog, authoritative layout):
  - `ZoneNumber` **i32** — target zone id.
  - `ZonePort` **i32** — target zone TCP port.
  - `ZoneHost` **fstring** — target zone host/address.
  - `TravelMyUserId` **i32** — the player's user (account) id to carry across.
  - `TravelMyCharacterId` **i32** — the player's character id to carry across.
  - `TravelSessionKey` **fstring** (`secret = true`) — the one-shot session key authenticating the
    reconnect to the new zone.
- **Branch values:** none exposed in BP (native). INFERRED purpose: hand the client the
  address+credentials to reconnect to another zone server.
- **Receiver:** owning NetClient. **Trigger / never_sent:** per catalog, **never sent in the observed
  zone changes** — the official session-2 walker (Task 16b, R-05) shows no `ClinetTravelZone` across
  three sessions and two changes (Dorion1→Dorion2, Dorion2→Lunaskar1); the real completion path is
  `TeleportUserSucces` → old connection close → fresh login (`0x01` LoginType 2). So this is a
  **never_sent candidate** (an alternative/legacy travel path the live server does not use).

## #24 `ServerPlayerRocoItem` (c2s) — **NATIVE RPC (BP sender is `dialog_C`, outside this dump)**

- **Sender:** native `PlayerControllerNative` server RPC; the client fires it from the confirm button
  of its "use coin" (Roco) dialog. Catalog pins the sender to `dialog_C.FuncRocoItemAcceptButton`,
  opened by a right-click on an item of kind 114 (`Inventoryv2_C.IsRocoItem`). Those BPs are **not**
  in `mmopc-kismet.jsonl` (they live in `dialog_C` / `Inventoryv2_C`), so the send-site bytecode
  could not be read here → **needs the `dialog`/`Inventoryv2` BP dump** to cite the exact node.
- **Params** (catalog):
  - `itemslot` **u8** — the inventory slot of the Roco coin item (status *guessed*; the dump omits a
    ByteProperty's enum, so an enum would make it narrower than 8 bits).
  - `ItemNum` **i32** — the item number of the Roco coin.
- **Branch values:** native, no BP switch. **Receiver:** server (NetServer). **Trigger:** player
  confirms the "use coin" dialog. What the server grants for the coin is unresolved (catalog: logged,
  no effect; take-back = a capture or an item/server rule).
- **never_sent:** No (there is a concrete client send-site), but unexercised in captures.

## #25 `autoParty` (c2s) — **NATIVE RPC; BP sender decoded in `ModularPlayerCharacter_C`**

- **Sender (OBSERVED):** `ExecuteUbergraph_ModularPlayerCharacter` token **[28]**:
  `EX_Context(ObjectExpression = EX_LocalVariable K2Node_DynamicCast_AsMMOPlayer_Controller_5
  [cast to MMOPlayerController_C]) → EX_VirtualFunction Function:"autoParty" Parameters:[]`. I.e. the
  character calls `autoParty()` on its **own** MMOPlayerController. It sits in the post-spawn init
  chain: [22] `PremiumWidgetCheck`, [25] `ExecuteConsoleCommand`, [26] `Delay`, [28] `autoParty`,
  [29] `Connect Socket IOServer`.
- **Params:** **none** (`Parameters: []`, OBSERVED; matches the catalog — no `rpc.params`). It is a
  bare request/toggle, carrying no payload.
- **Branch values:** none (no args, native body). **Receiver:** server (NetServer). **Trigger
  (OBSERVED):** fired once during the client character's startup/initialization sequence (after a
  `Delay`, just before the Socket.IO connect) — the client registers itself for automatic party
  matching on spawn. Native server body (what matching it does) → needs Ghidra/live.
- **never_sent:** No — it is unconditionally sent in the init chain.

---

## #17 `ClientMessage` (s2c) — **NATIVE engine `APlayerController` RPC**

- **Handler:** stock UE 5.8 `APlayerController::ClientMessage_Implementation` (no Rise BP override in
  the dump). Engine behaviour: routes the string to the local HUD/console (`TeamMessage` on the HUD),
  showing a transient system message.
- **Params** (catalog): `S` **fstring** (message text); `TypeValue` **fname** (client name `Type`,
  the message category/MsgType name); `MsgLifeTime` **f32** (seconds the message stays). No meanings
  beyond engine defaults; no branch.
- **Receiver:** owning NetClient. **Trigger:** engine/game code calling `ClientMessage` server-side.
- **never_sent (Rise):** candidate yes — catalog: absent from the reference capture and all live
  sessions; Rise delivers its own system text via `ClinetSendMessageType` (#?), not this engine path.
  Confirmation deferred to the Task-36 wire log.

## #19 `ClientReturnToMainMenuWithTextReason` (s2c) — **NATIVE engine `APlayerController` RPC**

- **Handler:** stock UE 5.8 `APlayerController::ClientReturnToMainMenuWithTextReason_Implementation`
  (no Rise BP override). Engine behaviour: tears down the net connection and returns the client to the
  main menu, surfacing `ReturnReason` as the disconnect message.
- **Param:** `ReturnReason` **FText** (catalog `unresolved:TextProperty`, *guessed* — FText uses its
  own net serializer the catalog has no plain type for; see `re-1701-ftext-rpc-net-serialization.md`).
  No branch (single text).
- **Receiver:** owning NetClient. **Trigger:** server-initiated graceful return-to-menu with a reason.
- **never_sent (Rise):** candidate yes — catalog: no Rise system uses it; absent from captures/live;
  Rise's kick/disconnect uses other paths. Confirm via Task-36 wire log.

## #20 `ClientTeamMessage` (s2c) — **NATIVE engine `APlayerController` RPC**

- **Handler:** stock UE 5.8 `APlayerController::ClientTeamMessage_Implementation` (no Rise BP
  override). Engine behaviour: delivers a team/"say" chat line to the local HUD, attributed to the
  sender player state.
- **Params** (catalog): `SenderPlayerState` **object** (the speaker's PlayerState); `S` **fstring**
  (message text); `TypeValue` **fname** (client name `Type`, chat MsgType, e.g. `Say`/`TeamSay`);
  `MsgLifeTime` **f32** (display seconds). No branch.
- **Receiver:** owning NetClient. **Trigger:** engine chat broadcast via `ClientTeamMessage`.
- **never_sent (Rise):** candidate yes — catalog: no Rise system uses it (Rise chat rides its own
  Socket.IO / `ClinetSendMessageType` paths), absent from captures/live. Confirm via Task-36 wire log.

---

## Status

| # | Record | Dir | Verdict | Evidence |
|---|--------|-----|---------|----------|
| 16 | AntiCheatMessageToClient | s2c | **native (resolved)** — EOS relay, dropped unread (EOS unlinked) | catalog Ghidra chain `0x14550A4F0`→`0x1456731E0`; `eac-gate-structural` |
| 17 | ClientMessage | s2c | **native engine** — never_sent candidate (Rise) | engine `APlayerController::ClientMessage`; catalog |
| 18 | ClientReceiveMacroReporting | s2c | **RESOLVED (BP decoded)** | ubergraph [857]–[879]; `PlayersThatReportedMe` 0x5A30; `MacroProtection_C.CaptchaType`=2 |
| 19 | ClientReturnToMainMenuWithTextReason | s2c | **native engine** — never_sent candidate | engine RPC; FText serializer |
| 20 | ClientTeamMessage | s2c | **native engine** — never_sent candidate | engine `APlayerController::ClientTeamMessage` |
| 21 | ClinetOpenServerRemovePlayer | s2c | **RESOLVED (BP decoded)** | ubergraph [3509]–[3516]; BI_UIEvents list refresh |
| 22 | ClinetOpenServerState | s2c | **RESOLVED (BP decoded)** | ubergraph [3518]–[3558]; DungeonWaitOverlay, "Your turn :{1} / {2} Max" |
| 23 | ClinetTravelZone | s2c | **native (body needs Ghidra)** — never_sent in zone-change | catalog params; official-session R-05 (no call; reconnect path) |
| 24 | ServerPlayerRocoItem | c2s | **native RPC; sender in `dialog_C` (not in this dump)** | catalog `dialog_C.FuncRocoItemAcceptButton`, item kind 114 |
| 25 | autoParty | c2s | **RESOLVED (sender decoded)** | `ExecuteUbergraph_ModularPlayerCharacter` [28] on own MMOPlayerController, 0 params, init chain |

**Remaining follow-ups (not blocking implementation):**
- #18: the `ECaptchaType` member *name* for value `2` (enum/locres dump; definition absent from the
  SDK header — only usages at lines 91078/136336).
- #16/#23: native body internals (Ghidra/live) — layouts are fully known from the catalog.
- #24: the exact send node and the server's coin-grant rule (needs the `dialog_C`/`Inventoryv2_C` BP
  dump and/or a capture).
- #17/#19/#20: Task-36 wire log to confirm the official server never emits these engine RPCs.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
