# P9-560 / P9-559 / P9-564 — /who, party roll + autoParty, invite UI + character-shortcuts (static kismet)

Build 3794 (= 17.0.1). **Static / file-based RE only** (no Ghidra, no live, no ue5cedumper). Resolved by
decompiling the BP Kismet bytecode (CUE4Parse `cue4parse-export kismet`, `ReadScriptData=true`, usmap
`RiseOnline-Win64-Shipping-Ingame_1701.usmap`, build-17 PAKs) of:
- `AdvancedSocialSystem/Blueprints/Social/SocialSystemComponent.uasset` (`SocialSystemComponent_C`)
- `Blueprints/MMOPlayerCharacter.uasset` (`MMOPlayerCharacter_C`)
- `Blueprints/MMOPlayerController.uasset` (`MMOPlayerController_C`)
- `Blueprints/UserInterface/KarakterDialogMenu/KarakterMenusuUI.uasset` (`KarakterMenusuUI_C`)
- `Blueprints/UserInterface/PartySekking/SekkingParty.uasset` (`SekkingParty_C`)

**OBSERVED** = read from a bytecode token (function + statement cited). The compiler-flattened
`ExecuteUbergraph_<Class>` handlers were anchored by their unique persistent-frame variable
`K2Node_CustomEvent_<param>` / `K2Node_Event_<param>`; statement indices below are positions in the
dumped top-level `bytecode` array for that function. **INFERRED** = reasoned from the tokens + catalog +
SDK header, not directly in a token. Cross-refs: `re-p6-party-roll-loot.md` (live roll read),
`re-matrix86-parentclass-wire-items.md` (`PartyLootNotification.slot`, already resolved — not redone here),
`re-matrix86-ssc-c2s-nmt-socketio-73-86.md` (#86), catalog `udp/rpcs/*.toml` + `socketio/events.toml`.

Chat-command pipeline note (applies to P9-560/559): the client's command dispatchers
(`ExecuteCommand`, `ChatCommand`, `SystemCommand`, `PartyCommand`, `ServerCommand`) and every
`Command_*` handler are **invoked natively** by the parent `SocialSystemNativeComponet` command parser —
**none** is referenced as a call target by any BP function in the dump (verified: 0 BP callers for all
six). The BP side supplies the handlers; the native component routes a typed chat command (FName) to them.

---

## P9-560 — `ChatWhoResponse(NumberOfPlayers)`: trigger, c2s RPC, where the count shows

**Finding — the client's `/who` is answered client-side and does NOT send a c2s RPC; `ChatWhoResponse`
is a separate, server-pushed online-count line.** Two independent mechanisms:

### (a) `/who` chat command → `Command_Who` (client-local, no RPC)
- **Dispatch (OBSERVED):** `SocialSystemComponent_C::SystemCommand` compares the parsed command FName with
  `EX_EqualEqual_NameName` against the literal set **{`Help`, `Quit`, `Who`, `EmoteList`, `Ping`,
  `MovieMode`, `AutoMove`}** (7 `EqualEqual_NameName` for 7 literals; the `Who` `EX_NameConst` is present).
  `Ping` calls `MMOClinetObjectMng:SendPing` inline; the other six select the matching `Command_*` handler.
  The `/who` verb therefore selects **`Command_Who`** (edge INFERRED from the 1:1 verb→handler name match;
  the actual event fire is native, per the pipeline note).
- **`Command_Who` body (OBSERVED, `SocialSystemComponent_C:Command_Who`):** a loop over the **local
  replicated player array** — `GameplayStatics:GetGameState` → `GameState.PlayerArray`
  (`KismetArrayLibrary:Array_Length`, `Array_Get`), each element cast to `MMOPlayerState_C`, then
  `PlayerState:GetPlayerId` + `PlayerState:GetPlayerName`. Per player it formats the `EX_TextConst`
  **`"ID:{ID} - {Name}"`** and emits it via **`Client_ReceiveSystemMessage`** (a self chat system-line
  function); after the loop it formats **`"Total players online - {count}"`** and emits that too. The
  `{count}` is the local `PlayerArray` length (`Add_IntInt` over the loop counter). **No `Server_*` call,
  no native send, and no reference to `ChatWhoResponse` anywhere in `Command_Who`.**
- **Conclusion:** `/who` lists the players the client already knows (the replicated `GameState.PlayerArray`,
  i.e. the relevant/zone players) as system chat lines, and prints a client-computed total. The count the
  player sees from `/who` = the local `PlayerArray` length.

### (b) `ChatWhoResponse(NumberOfPlayers)` s2c (server-pushed)
- **Signature (OBSERVED):** owning class **`MMOPlayerCharacter_C`** (s2c `NetClient`, flags `0xD000040`).
  Stub `MMOPlayerCharacter_C:ChatWhoResponse` copies the param `NumberOfPlayers` (i32) →
  persistent-frame var `K2Node_CustomEvent_NumberOfPlayers` → `ExecuteUbergraph_MMOPlayerCharacter`
  (entry CodeOffset `11468`). (Type i32 agrees with the live reflection, `re-live-reflection-rpc-params-20261227.md`.)
- **Handler (OBSERVED, `ExecuteUbergraph_MMOPlayerCharacter`, stmts 383-393):** `Conv_IntToText(NumberOfPlayers)`
  (stmt 383) → `MakeStruct FormatArgumentData` (stmts 384-391) → `KismetTextLibrary:Format` with the
  `EX_TextConst` template **`"Characters online: {0}"`** (stmt 392, `{0}` = `NumberOfPlayers`) → cast to
  **`BI_UIEventsInterface_C`** and an interface call passing the formatted text + a white `LinearColor`
  (1,1,1,1) (stmt 393) — i.e. it adds one chat/HUD line **"Characters online: N"**. No branch on the value.
- **Trigger (INFERRED):** there is **no client c2s RPC that requests this**. The 15 social c2s RPCs
  (`Server_CreatePrivateMessage`, `Server_ExecutePartyCommand`, `Server_PartyLeaderGetRoll`,
  `Server_WhereIsPlayer`, `Server_SocialCommand_GetMapCount`, `Server_ExecuteServerCommand`, …) include no
  online-count request, and `Command_Who` does not call one. `ChatWhoResponse` is therefore **server-
  initiated** (a server-wide online-player count line — e.g. a scheduled/login/admin broadcast), not the
  reply to a client `/who`.

**Row answer:** (1) `/who` → `SystemCommand` `"Who"` → `Command_Who`, **no c2s RPC** — the count is built
locally from the replicated `GameState.PlayerArray` and shown as `"ID:{ID} - {Name}"` per player +
`"Total players online - {count}"` via `Client_ReceiveSystemMessage`. (2) `ChatWhoResponse(NumberOfPlayers)`
is an **independent server-pushed** line rendered as **`"Characters online: {N}"`** (white) in the chat HUD
via `BI_UIEventsInterface`; it is not consumed by `/who`. The row's premise that `/who` triggers
`ChatWhoResponse` is not borne out — the two are unrelated. The exact server send-site of `ChatWhoResponse`
is server-side (not in these BPs) and remains the only open sub-part.

---

## P9-559 — party: s2c carrier of `Server_PartyLeaderGetRoll`, and `autoParty()`

### Dice roll — c2s `Server_PartyLeaderGetRoll` → s2c `OnClient_ResultPartyRoll`
- **c2s send (OBSERVED):** `SocialSystemComponent_C::PartyCommand` compares the party command FName with
  `EX_EqualEqual_NameName` against **{`Invite`, `Leave`, `Promote`, `Remove`, `Disband`, `Accept`,
  `Decline`, `Roll`}**; the **`Roll`** branch calls **`SocialSystemNativeComponet:Server_PartyLeaderGetRoll`**
  (confirmed: `Server_PartyLeaderGetRoll` is a call target inside `PartyCommand`). So the chat party-roll
  verb (`/Roll`, party-leader only per PN 2.4.0) sends `Server_PartyLeaderGetRoll(MinValue, MaxValue)`.
- **s2c carrier (OBSERVED) — this is the answer to the row's question:** the result rides
  **`SocialSystemComponent_C::OnClient_ResultPartyRoll`**, params (from the stub's
  `K2Node_Event_*` copies) **`RollerName` FString, `minRollValue` i32, `maxRollValue` i32, `resultValue`
  i32**; stub → `ExecuteUbergraph_SocialSystemComponent` (entry CodeOffset `34542`). This matches the live
  read in `re-p6-party-roll-loot.md`, now **confirmed statically**.
- **Handler (OBSERVED, `ExecuteUbergraph_SocialSystemComponent`, stmts ~1025-1059):** converts
  `resultValue`/`minRollValue`/`maxRollValue` (`Conv_IntToInt64`) and `RollerName` (`Conv_StringToText`)
  into `FormatArgumentData` named args (`resultvalue`, `minvalue`, `maxvalue`, `playername`), then
  `KismetTextLibrary:Format` with the `EX_TextConst` template **`"{playername} rolls #{resultvalue}#
  ({minvalue}-{maxvalue})"`** (stmt 1058) → `Conv_TextToString` → displayed as a chat line (stmt 1059+).
- **Receiver / trigger (INFERRED from the signature + the live doc):** sent to **every party member**
  (each sees `"<name> rolls #<result># (<min>-<max>)"`); trigger = the leader's `/Roll`. So the row's
  "which s2c carries the roll result" = **`OnClient_ResultPartyRoll`**, and the client **renders it as a
  chat line** with that template. `PartyLootNotification.slot` (the other half of P9-559) is already
  resolved in `re-matrix86-parentclass-wire-items.md` (#50: loot-drop-container slot) — not redone here.

### `autoParty()`
- **OBSERVED (absence):** `autoParty` has **no BP function body and no BP caller** in any dumped BP
  (`SocialSystemComponent_C`, `MMOPlayerCharacter_C`, `MMOPlayerController_C`, `SekkingParty_C`,
  `AutomaticAttack_C`): 0 occurrences as a call target. The Party-Matching UI `SekkingParty_C` does its
  browse/register over the **`party-seek` Socket.IO emit** (`SocketIOClientComponent:Emit`, event
  `"party-seek"`, built by `SekkingPartyEmit`/`FucSekList`/…), and carries an **"Auto Match"** button label
  (`ExecuteUbergraph_SekkingParty` text, alongside `"Party Matching (PVE/PVP/Quest/Group Dungeon)"`) — but
  it does **not** call `autoParty`.
- **INFERRED (native — needs Ghidra/live for the body):** `autoParty` is a **native c2s RPC** on the
  parent `PlayerControllerNative` (SDK/catalog: `MMOPlayerController_C.autoParty`, flags `0x4220CC0`,
  `NetReliable|NetServer`; wire-confirmed 1×/session in `re-p7-t14-autoparty-seeking.md` +
  `re-live-reflection-rpc-params-20261227.md`). It is **c2s**, so the client does **not** run a receive
  handler for it — **"what the client does with `autoParty()`" is: it SENDS it** as a parameter-light
  "auto-match me into a party" request (the server picks from the seeking/LFG pool; results arrive via the
  replicated `MMOGameState.PartyFindArray` / party join, not via an `autoParty` reply). The send-site is
  native (the "Auto Match" action), not in BP. SDK-header evidence: `PlayerControllerNative::autoParty` is
  a UFunction, not a struct/field, so it is absent from the type-dump header by design.

---

## P9-564 — `ClinetGuiInviteUI` params + clan-socket `character-shortcuts` emit keys

### `ClinetGuiInviteUI(LeaderName, ClanName)`
- **Params (OBSERVED, `SocialSystemComponent_C:ClinetGuiInviteUI`):** **`LeaderName` FString**,
  **`ClanName` FString** (s2c `NetClient Owning`, flags `0xD000040`; catalog `social_system_component_c.toml`).
  Stub copies both into `K2Node_CustomEvent_LeaderName` / `_ClanName` → `ExecuteUbergraph_SocialSystemComponent`
  (entry CodeOffset `20082`).
- **Handler (OBSERVED, `ExecuteUbergraph_SocialSystemComponent`, stmt 575):** casts to
  **`BI_UIEventsInterface_C`** and calls an interface function passing `LeaderName` + `ClanName` — i.e. it
  **opens/populates the clan-invitation popup** ("`<LeaderName>` invites you to clan `<ClanName>`").
  Distinct from `ClinetPartyInviteUI` (party invite popup, single param `Name`). No branch.
- **Answer:** params are `LeaderName` (inviter's character name) + `ClanName` (the inviting clan), both
  FString; the client shows the clan-invite UI. (Confirms the catalog/row note statically.)

### `character-shortcuts` emit (matrix #86, `clan.c2s.character_shortcuts`)
- **Finding — the emit is `KarakterMenusuUI_C::LoadType`** (the character stats/menu widget), the **only**
  `character-shortcuts` emitter in the dump. It builds a JSON object and emits it on the general player
  (clan) socket; the s2c reply is handled by `MMOPlayerController_C::ClanGenericEvent`, whose event-name
  switch includes the `"character-shortcuts"` literal (confirming the socket).
- **Keys (OBSERVED, `KarakterMenusuUI_C:LoadType`):** `SIOJsonObject:ConstructJsonObject` (stmt 2) then a
  `SetStringField` chain, then `SocketIOClientComponent:Emit`:
  - stmt 8  `SetStringField("action", "stats")`
  - stmt 9  `SetStringField("type",   "load")`
  - stmt 10 `SetStringField("self",   "statsload")`
  - stmt 11 `SetStringField("slot",   Index)`  — the value is the local var `Index` (the preset/page slot,
    sent **as a string**), not a literal.
  - stmt 13 `SocketIOClientComponent:Emit`, event **`"character-shortcuts"`**, namespace `"/"`, payload =
    the JSON object above.
- **Answer:** the `character-shortcuts` emit keys are **`action`, `type`, `self`, `slot`** (all string
  fields). Observed literal values on this path: `action="stats"`, `type="load"`, `self="statsload"`,
  `slot=<Index>`. **Semantics (INFERRED):** this is a **load of a saved character stat/skill-point
  shortcut preset by slot** ("stats load"); `self="statsload"` is the request's correlation tag echoed in
  the reply (`ClanGenericEvent` echoes `self`). Only the `load` path exists in BP; a matching `save`
  (`type="save"`) path was not found as a `character-shortcuts` emit in the dump. This supersedes the
  catalog's "keys are not known" (`socketio/events.toml`: `character_shortcuts` status `guessed`).

---

## Status summary

| Item | Status | Resolution |
|------|--------|-----------|
| **P9-560** | **resolved (static)** | `/who` = client-local `Command_Who` over `GameState.PlayerArray` (`Client_ReceiveSystemMessage` lines `"ID:{ID} - {Name}"` + `"Total players online - {count}"`); **no c2s RPC**. `ChatWhoResponse(NumberOfPlayers)` is a separate server-push rendered as `"Characters online: {N}"` via `BI_UIEventsInterface`. Open sub-part: the server-side send-site of `ChatWhoResponse` (server code, not BP). |
| **P9-559 roll** | **resolved (static)** | c2s `PartyCommand`→`Server_PartyLeaderGetRoll(MinValue,MaxValue)`; s2c **`OnClient_ResultPartyRoll(RollerName,minRollValue,maxRollValue,resultValue)`** → chat line `"{playername} rolls #{resultvalue}# ({minvalue}-{maxvalue})"` to every party member. (`PartyLootNotification.slot` already resolved in `re-matrix86-parentclass-wire-items.md`.) |
| **P9-559 autoParty** | **native — needs Ghidra/live for the body** | No BP body/caller; `PlayerControllerNative.autoParty` is a parameter-light **c2s** RPC the client **sends** (auto-match into a party from the seeking pool). The client runs no receive handler for it; the only BP-visible trigger context is the `SekkingParty` "Auto Match" button, whose send is native. Wire-confirmed in `re-p7-t14` / `re-live-reflection-rpc-params-20261227.md`. |
| **P9-564 invite** | **resolved (static)** | `ClinetGuiInviteUI(LeaderName:FString, ClanName:FString)` → clan-invite popup via `BI_UIEventsInterface` (stmt 575). |
| **P9-564 character-shortcuts** | **resolved (static)** | emit `KarakterMenusuUI_C:LoadType`; keys **`action`,`type`,`self`,`slot`** (strings); values `stats`/`load`/`statsload`/`<slot Index>`; = load a saved stat-shortcut preset by slot on the clan socket. |

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
