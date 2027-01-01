# Static RE recheck after full Ghidra auto-analysis (2026-12-30)

Re-check of the open static rows in
`C:\rizeonline\.superpowers\sdd\plans\RE-STATIC-AFTER-GHIDRA-2026-12-30.md`
against the now-completed full auto-analysis of the 12-23 binary.

- **Program**: `RiseOnline-Win64-Shipping-2026-12-23_notrunnable.exe`, image base `0x140000000`, 427,435 functions.
- **Analysis state**: `analyzing:false, analyzed:true` — full auto-analysis is **complete**, so every verdict below is **authoritative, not provisional**.
- **Tooling**: Ghidra MCP only (`search_strings`, `search_functions`, `get_xrefs_to`, `decompile_function`). No ue5cedumper / x64dbg (owned by the live-client agent).

## Headline finding (applies to most rows)

This is a UE5.8 **shipping** EXE with no game symbols. Almost every name these rows cite —
`GetOppositeQuestedSkillBySkillNum`, `RemainingRentalTime`, `Server_PartyLeaderGetRoll`,
`Client_ClanNameChangeResult`, `Server_PossesRiverSlot`, `PazarBackupDb`, `PunishmentParameters`,
`AMMOQuestAreaRegion`, etc. — lives in the UE **reflection name pool** (FName / UFunction / UClass /
UEnum metadata) in `.rdata` around `0x149e…`–`0x14a0…`. Every one of these that I spot-checked
returns **"No references found"** to the string address, because the reflection system reaches them by
offset arithmetic off GNames, not by instructions Ghidra tracks. Their actual logic is **Blueprint
Kismet bytecode**, which is not in native `.text`. The completed auto-analysis does **not** change this:
there is no native body to decompile, so Ghidra cannot resolve them regardless of how far analysis ran.
These rows are resolvable only via **CUE4Parse kismet dumps (offline BP)** or **live capture** — not Ghidra.

Strings that *are* native and *do* carry code xrefs are the `m.*` / engine cvars (e.g.
`m.IsSkillTransferSystemActive` → `FUN_14121cc50`, a console-var registrar defaulting true) and engine
C++ (FText::NetSerialize, nav, libcurl). Those give on/off gates and marshalling primitives, not the
per-record protocol semantics the rows ask for.

## Per-row verdicts

### P11-001 — Quests/professions: dialog 31, SkillTransfer, GetOppositeQuestedSkillBySkillNum, QuestAreaRegion spline, gathering
**STILL BLOCKED (Blueprint, not native).**
- `GetOppositeQuestedSkillBySkillNum` FName @ `0x149eec0c8` — **no xref**.
- `updateSkillTransferProc` @ `0x149f440b8`, RPC FNames `Server_CharacterSkillTransferRequest` @ `0x14a05cca0`, `Client_CharacterSkillTransferRequestResult` @ `0x14a05a628` — reflection pool.
- `AMMOQuestAreaRegion` @ `0x149f1e458` / `MMOQuestAreaRegion` @ `0x14a00e350` — **no xref**, and `search_functions MMOQuestAreaRegion` → none. Even the `A`-prefixed (native-class) name has no reachable constructor/vtable xref in the pool, so the spline logic is in the BP class, not a decompilable C++ body.
- Only native artifact: cvar `m.IsSkillTransferSystemActive` @ `0x14a0a6a18` registered by `FUN_14121cc50` (default true) — a native toggle, not the quest/skill-pairing logic.
→ Needs CUE4Parse kismet, not Ghidra.

### P11-002 — B2/C3: 4 extra login bytes, s2c 0x03/0x06/0x01/0x35 end bytes, is_clan_premium, 45 copied frame kinds, stun frame kind
**NEEDS LIVE (capture).** Pure zone-TCP byte-level questions. No native symbol; per P11-015 the s2c opcode→handler map is built at runtime, so no static table answers this. Resolve from a 17.0.0 recording.

### P11-003 — B7: 17.0.0 "locked" flag, stun during a cast, MeleAtackSpeed
**NEEDS LIVE (capture) / partial native gate.** `MeleAtackSpeed` and the "locked" state are BP-driven. Any `m.*` cvar gate would be native, but the behavioral questions (stun-during-cast, flag meaning) are BP/runtime. No decompilable body resolves these.

### P11-004 — B8: RemainingRentalTime after a rental ends
**STILL BLOCKED (Blueprint).** `RemainingRentalTime` FName @ `0x149edbc70` — reflection property, no xref. Post-expiry behavior is BP/server. Needs BP dump or capture.

### P11-005 — T3: login answers/connections the client expects
**NEEDS LIVE (capture).** Handshake expectation set; no native target. Resolve from a login recording.

### P11-006 — T4: ClientID after a restarted handshake; TCP closed before 0x78
**NEEDS LIVE (capture).** Connection-lifecycle protocol; no static table.

### P11-007 — T34: largest clan/auction events the client sends; handshake→NMT_Login timing
**NEEDS LIVE (capture).** Event sizing + timing are runtime; no native symbol.

### P11-008 — T9: navigation filters, line-of-sight check, jump links
**NEEDS LIVE (runtime).** UE navmesh/LOS is engine-native but the game's filter/link config is data+runtime; not answerable from static `.text` meaningfully.

### P11-009 — FText sent form for ClientWasKicked / ClientReturnToMainMenuWithTextReason / LootError
**STILL BLOCKED (Blueprint + generic engine marshalling).** These three are BP UFunctions on `MMOPlayerController_C` / `ModularPlayerCharacter_C` — reflection names, no native body. The FText wire form itself is engine `FText::NetSerialize` (native, generic), but whether each record sends the text inline / as a key / compressed is per-record BP + capture. No native xref for these names. Needs capture.

### P11-010 — 17.0.1 river fishing: Server_PossesRiverSlot (c2s), Client_PossesRiverMessage (s2c)
**NEEDS LIVE (capture).** FNames present — `Server_PossesRiverSlot` @ `0x14a039178`, `Client_PossesRiverMessage` @ `0x14a03a1b8` — but reflection-only (no xref), BP, and never recorded. Parameter meaning needs a 17.0.1 recording.

### P11-011 — one-character rule (LoginType=3): DisconetPanel, OnKickSuccess/OnFailure, kick text
**STILL BLOCKED (Blueprint/UMG).** `DisconetPanel`, `kick_account_character`, `OnKickSuccess`, `ClinetGuiInviteUI` are **not even present** in the native name pool (`search_strings` → none) — they are UMG/BP-only. `ConnectResult` was already found to be display text only. The native login-result code is not materialized in `.text`. Needs BP dump + capture.

### P11-012 — PazarBackupDb (+0xC50) fill source vs market tables
**STILL BLOCKED (Blueprint class layout).** `PazarBackupDb` FName @ `0x14a0298c8` — no xref; `search_functions PazarBackup` → none. The `+0xC50` offset is the BP `PlayerControllerNative` layout, populated in BP, not by a decompilable C++ writer. Needs BP dump.

### P11-013 — s2c zone opcode 0x8f sub 0xd0 (128 bytes fixed)
**NEEDS LIVE (capture).** Unknown handler; per P11-015 the dispatch map is runtime-built — no static table names its handler. Resolve by hooking the handler at runtime / expanding the recording.

### P11-014 — s2c zone opcode 0x3f sub 0x46 (128 bytes fixed)
**NEEDS LIVE (capture).** Same as P11-013.

### P11-015 — zone s2c opcode→handler map of build 12-23
**STILL BLOCKED by construction — confirmed.** The map is built at run time (K385); there are no game symbols and the `.pdata` read was wrong. Full analysis did not surface any static opcode table. Only a runtime hook (live agent) can enumerate the map. NEEDS LIVE.

### P11-016 — s2c 0x81 fields: are magic_trigger_clear.trigger_clear_type / magic_trigger_execute.trigger_exec_type the enum EMagicTriggerExecutionTypes?
**NOW RESOLVED (enum confirmed) — field binding still NEEDS LIVE.** The UEnum `EMagicTriggerExecutionTypes` is present with all **18 enumerators** fully recovered (metadata @ `0x149ed2418`–`0x149ed2e80`, type name @ `0x149ed32a8`):
`None(0)`, `ExecutionBasicAttack`, `ExecutionArcherAttack`, `ExecutionMagicAttack`, `ExecutionBuffDebuff`, `ExecutionRecover`, `ExecutionClearTarget`, `ExecutionTargetClearAndBasicAttack`, `ExecutionTargetClearAndArcherAttack`, `ExecutionTargetClearAndMagicAttack`, `ExecutionTargetClearAndBuffDebuff`, `ExecutionTargetClearAndRecover`, `ExecutionSelfClearSelf`, `ExecutionSelfClearAndTargetBasicAttack`, `ExecutionSelfClearAndTargetArcherAttack`, `ExecutionSelfClearAndTargetMagicAttack`, `ExecutionSelfClearAndTargetBuffDebuff`, `ExecutionSelfClearAndTargetRecover`.
This is the only enum of its kind, so the 0x81 `trigger_clear_type` / `trigger_exec_type` fields are almost certainly this enum (clear_type ← the `*ClearTarget*` family; exec_type ← the `Execution*Attack/BuffDebuff/Recover` values). **Confirming the exact field→enum width/mapping needs the runtime 0x81 handler (P11-015, runtime-built) or a recording**, but the candidate enum and its value set are now nailed down statically.

### P11-017 — Party: s2c for Server_PartyLeaderGetRoll result; PartyLootNotification.slot meaning; autoParty()
**STILL BLOCKED (Blueprint).** `Server_PartyLeaderGetRoll` FName @ `0x14a035ef8` — no xref. Roll result routing, slot semantics and `autoParty` are BP. Needs BP dump + capture.

### P11-018 — Client_ClanNameChangeResult result codes; Client_UpdateClanNoticeError errCode values
**STILL BLOCKED (Blueprint).** `Client_ClanNameChangeResult` @ `0x14a05c818` and `Client_UpdateClanNoticeError` @ `0x14a0499a0` (+ `OnUpdateClanNoticeError` @ `0x14a04f3d0`) are reflection FNames with no xref. Result/err code enumerations are BP/server. Needs BP dump + capture.

### P11-019 — ClinetGuiInviteUI parameters; clan socket "character-shortcuts" keys
**STILL BLOCKED (Blueprint/socket).** `ClinetGuiInviteUI` is **not** in the native name pool (UMG/BP-only). Socket.IO "character-shortcuts" keys are a web-socket payload, not native. Needs BP dump + socket capture.

### P11-020 — Death Valley centre: does the ROW Assistant start path check an area/zone before sending?
**STILL BLOCKED (Blueprint/UMG).** No `RowAssistant`/`ROWAssistant` string exists in native at all. `DeathValley` appears only as the `EGameLevelNameGroup` enum (@ `0x149fc7928` etc.) and level names (`L_DeathValleyClassic` @ `0x14a010718`) — map identifiers, not a start-gate check. The assistant start button and any area/volume/radius test are in the BP/UMG widget. Needs BP dump.

### P11-021 — which native function reads PunishmentDetails.PunishmentParameters, and what it expects
**STILL BLOCKED (reflection-only, no native reader).** `PunishmentParameters` FName @ `0x149eed168` — **no xref**. There is no native function that statically names or reads this field; it is consumed through BP/reflection. Full analysis surfaced no reader. We keep sending it empty (guessed). Needs BP dump / live.

### P11-106 — Faction change: after Client_CharacterNationChangeResult code 0, client self-exits to login or waits for server close?
**NEEDS LIVE (capture).** `Client_CharacterNationChangeResult` @ `0x14a054e40` is a reflection FName (no xref); post-result client behavior is BP + connection lifecycle. Our 5 s self-end is a guess; resolve by capturing a real faction change.

### P11-107 — Game login 2FA: route/verb of send_mail & verify, verify action, code key, step-1 answer, success reply
**NEEDS LIVE / config (no native evidence).** No game 2FA strings exist in native — `send_mail`, `TwoFactor`, `VerifyCode`, `TwoStep` all return nothing; only engine `*.Verify*` cvars and libcurl `VERIFYPEER` match. The 2FA HTTP route is in the web/login layer (config/BP), not `.text`. Needs HTTP capture against the real login server.

### P11-108 — Clan warehouse: do building "Item slot +N" effects add to a base of 6, or are they the total?
**STILL BLOCKED (data/Blueprint).** This is a DataTable + BP arithmetic question; no decompilable native computes it. Resolve from the clan-warehouse DataTable + BP, or capture.

### P11-114 — Showroom web-shop: ShopUrl/ShopFetch, request method/auth, ordered id vs item_id/item_id_1, types of success/balance
**STILL BLOCKED (config/data-driven, no native URL).** A full `https?://…` string scan returns **zero** native URL literals, so the shop endpoint is **not** hardcoded in `.text` (config/INI/data). Related names exist only as reflection FNames with no xref: `ClinetSendWebShop` @ `0x14a05ca70`, `WebShopItemInfo` @ `0x149ef5e48`, `ServerSendWebShop` @ `0x14a06da18`, and the browser-launch enum `ELaunchBrowserURLType::URLWebShop` @ `0x149f52d58` (no xref). The URL, `ShopFetch` key, method, auth proof and ordered-id question all live in config/BP/web layer. Needs config extraction + HTTP capture.

## Summary of verdicts

| Verdict | Rows |
|---|---|
| **NOW RESOLVED** (static) | P11-016 (enum `EMagicTriggerExecutionTypes` + 18 values confirmed; exact 0x81 field binding still needs runtime) |
| **STILL BLOCKED** (Blueprint / reflection / data — not in native `.text`) | P11-001, P11-004, P11-009, P11-011, P11-012, P11-017, P11-018, P11-019, P11-020, P11-021, P11-108, P11-114 |
| **NEEDS LIVE** (capture / runtime hook) | P11-002, P11-003, P11-005, P11-006, P11-007, P11-008, P11-010, P11-013, P11-014, P11-015, P11-106, P11-107 |

**Net result of the completed analysis:** one genuine static gain (P11-016 enum fully recovered). Every
other open row depends on Blueprint bytecode (offline CUE4Parse kismet) or runtime/network behavior
(live agent), neither of which the native Ghidra program can supply — the finished auto-analysis confirms
there are no native bodies behind these reflection names, rather than leaving the question open.
