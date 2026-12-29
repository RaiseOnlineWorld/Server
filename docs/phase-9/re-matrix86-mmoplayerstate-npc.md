# Matrix-86 groups — MMOPlayerState_C (#26–30) and NPC_C (#60–64)

Build 3794 / catalog build 2026-12-23, SDK header build 17.0.1. Static RE only (Bash/Read/Grep +
CUE4Parse Kismet decompile; no Ghidra, no live client). Sources:

- BP Kismet (CUE4Parse `kismet` mode, usmap `…-Ingame_1701.usmap`): `MMOPlayerState.uasset`,
  `MyCharacter.uasset`, `AIBehaviorToolkit/Blueprints/BP_NPC_Base.uasset`, `AI/NPC.uasset`.
- Catalog UDP RPC registry `catalog/udp/rpcs/mmo_player_state_c.toml`, `…/npc_c.toml` (param layouts +
  flags + direction + phase triage).
- Catalog enums `catalog/enums/rise/{event,combat_skill}.toml`; SDK header
  `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h` (struct/enum layouts).

Each record below gives: handler (the BP function that reacts), params (name/type/meaning/range), branch
values, trigger + receiver, and a never_sent assessment. **OBSERVED** facts cite the function + bytecode
token; **INFERRED** facts say so. Per-token `offsets` in this dump are all null (as expected for these
assets); ubergraph regions were located by the unique event-param local vars (`K2Node_Event_<Param>`)
the entry copies in, so token indices are positions in `ExecuteUbergraph_*` bytecode, not byte offsets.

---

## Group MMOPlayerState_C (#26–30)

All five are **s2c `NetReliable|NetClient` RPCs** whose UFunction entry is owned by the native
`NativePlayerState` base, but whose client reaction is a **Blueprint `On<Name>` event** in
`MMOPlayerState_C`. Each `On<Name>` is a thin stub (reads the native params into the persistent frame,
then `EX_LocalFinalFunction ExecuteUbergraph_MMOPlayerState` at an int offset); the real UI logic is in
`ExecuteUbergraph_MMOPlayerState` (1446 top tokens). Receiver for all five = the owning connection
(the player's own PlayerState), so each goes to one player, not a broadcast.

### #26 `ClientGiftsWidget` (s2c) — RESOLVED
- **Handler:** `OnClientGiftWidget` (stub → `ExecuteUbergraph_MMOPlayerState` @ int 19438). OBSERVED.
- **Params** (catalog `mmo_player_state_c.toml`; array element INFERRED from SDK header):
  - `GiftsArray` **array** — the reward list shown in the popup. The dump leaves the element type
    unresolved; **INFERRED** `ExchangeRewardItemInfo` (SDK header `MatchCompleteGiftsArray` is
    `TArray<ExchangeRewardItemInfo>`; same event-reward family). `ExchangeRewardItemInfo` = `ItemNum`
    i32, `Amount` i32, `Duration` i32, `RemainingRentalTime` i32, `ExpirationTime` i32, `bFlag` u8,
    `RuneDetails` struct `ItemRuinSlot`, `Droprate` i32.
  - `WinnerText` **fstring** — the winner's name/label text.
  - `Description` **fstring** — the reward description text.
  - `MyRoomType` **enum `RoomType` (3 bits)** — which room/event the gift belongs to.
    Values (`catalog/enums/rise/event.toml`): `Event`=0, `PvP`=1, `PartyvsParty`=2, `ClanvsClan`=3,
    `Dungeon`=4, `None`=5.
- **Client reaction (OBSERVED):** ubergraph tok 719 loads widget class
  `/Game/MMO/Blueprints/UserInterface/Event/GiftWidget.GiftWidget_C` via `UIHelperFunctions_C`, then tok
  723 reads `K2Node_Event_GiftsArray`; the same event region also touches `LapProgress_C` (tok 725) and
  `EventDialogWait_C` (tok 754) — the event-result UI cluster. No switch on `MyRoomType`; it is a label/
  routing value passed to the widget.
- **Branch values:** none (no `EX_SwitchValue` in the region); `MyRoomType` is data.
- **Trigger / receiver:** the server awards an event/room gift (winner + reward list); sent to the
  winning/owning player. never_sent: handler wired → **receivable, not never_sent.**

### #27 `ClientShowMatchMakingWidget` (s2c) — RESOLVED
- **Handler:** `OnClientShowMatchMakingWidget` (stub → ubergraph @ int 30294). OBSERVED.
- **Param:** `Msg` **fstring** — the matchmaking status message to display (free text; server-supplied).
- **Client reaction (OBSERVED):** ubergraph tok 1029 `KismetTextLibrary:Conv_StringToText(Msg)`; tok
  1037/1041 `RiseUIStateSubsystem:SetWindowVisibility` on `PartFrameMain_C`,
  `WBP_DamageContribution_C` and `DungeonPlayerWait_C`; tok 1043 `GetAllWidgetsOfClass PvPWaitting_C`.
  i.e. it shows `Msg` on the PvP/dungeon matchmaking wait screen and toggles the related windows.
- **Branch values:** none (no switch); `Msg` is a display string.
- **Trigger / receiver:** the server updates the player's matchmaking-queue state (searching / found /
  cancelled etc.); sent to the queued/owning player. never_sent: wired → **receivable.**

### #28 `ClinetSendGameMasterParty` (s2c) — RESOLVED
- **Handler:** `OnClinetSendGameMasterParty` (stub → ubergraph @ int 38737). OBSERVED.
- **Params** (catalog; array element INFERRED):
  - `TeamID` **u8** — the team index/id (`TEnumAsByte`; the dump drops the enum, so on the wire it is
    narrower than 8 bits — the enum member set is not in the dump).
  - `TeamName` **fstring** — the team's display name.
  - `PartyFrame` **array** — the team roster. Element type unresolved in the dump; **INFERRED**
    `MMOPartyFrame` (SDK header has `TArray<MMOPartyFrame> PartList`, and the sibling party-frame RPCs
    `ClinetSendPartFrame`/`ClinetSendInsertPartFrame` use `MMOPartyFrame`). `MMOPartyFrame` = `PlayerName`
    fstring, `PlayerId` i32, `PlayerClass` i32, `PlayerLevel` i32, `MaxHp` i32, `hp` i32, `MaxMP` i32,
    `mp` i32, `RepID` i64, `NeedEquipRepair` bool, `NeedWeaponRepair` bool, `PlayerAwakeLevel` i32.
- **Client reaction (OBSERVED):** the region (tok ~1250–1275) calls
  `CharacterHelperSystem:CreatePartyFrame` / `InsertPartyFrame` (party-frame builders) and contains a
  2-case `EX_SwitchValue` (tok 1250 and 1271). i.e. it (re)builds the GM/tournament team party-frame UI
  from the roster.
- **Branch values:** a **2-case** switch in the region — e.g. frame-exists→insert vs create, or team
  A/B. The exact case meaning is not resolved statically (both cases call the party-frame path); flagged.
- **Trigger / receiver:** a GM sends/updates a tournament team roster to the player; owning player.
  never_sent: wired → **receivable.**

### #29 `ClinetSendUserStatusUpdate` (s2c) — RESOLVED
- **Handler:** `OnClinetSendUserStatusUpdate` (stub → ubergraph @ int 43722). OBSERVED.
- **Params** (catalog; enums resolved from `catalog/enums/rise/combat_skill.toml`):
  - `ID` **i32** — the user/character id the status change applies to.
  - `UserStatus` (BP/client name `Type`) **enum `UserStatus` (3 bits)** — which status effect:
    `USER_STATUS_DOT`=0, `USER_STATUS_POISON`=1, `USER_STATUS_SPEED`=2, `USER_STATUS_BLIND`=3,
    `USER_STATUS_BLACK`=4, `USER_STATUS_MAX`=5.
  - `Status` **enum `UserStatusBehaviour` (3 bits)** — the behaviour applied: `USER_STATUS_CURE`=0,
    `USER_STATUS_CURE_ALL`=1, `USER_STATUS_CURE_TYPE4`=2, `USER_STATUS_INFLICT`=3, `USER_STATUS_MAX`=4.
- **Client reaction (OBSERVED):** ubergraph tok 269 and tok 1401 read `K2Node_Event_status` and resolve
  the subject via `GameplayStatics:GetPlayerCharacter` / `Actor:GetOwner` — i.e. it applies/clears the
  status-effect (debuff) state on the referenced user's frame/pawn.
- **Branch values:** the two enums above **are** the full branch sets (`Type` = which effect, `Status`
  = inflict vs cure/cure-all). No additional `EX_SwitchValue` in the scanned region — the values are
  consumed as data (`USER_STATUS_INFLICT`=3 applies, `USER_STATUS_CURE*`=0/1/2 clear).
- **Trigger / receiver:** the server inflicts or cures a status effect (poison / speed / blind / …) on a
  user; sent to the owning player so their UI shows/clears the icon. never_sent: wired → **receivable.**

### #30 `ClinetroomTargetMaster` (s2c) — RESOLVED
- **Handler:** `OnClinetroomTargetMaster` (stub → ubergraph @ int 27065). OBSERVED.
- **Params** (catalog):
  - `AIName` **fstring** — the room/tournament target (boss) name.
  - `DefenseString` **fstring** — the target's defense display text.
  - `MaxHp` **i32** — the target's max HP.
  - `hp` **i32** — the target's current HP.
  - `Mage_SSID` **i32** — the target's server-session id (used to match the correct target slot).
- **Client reaction (OBSERVED):** the region (tok 931–978) drives widget
  `/Game/MMO/AdvancedSocialSystem/UI/Blueprints/PartyTournamentTargetHP.PartyTournamentTargetHP_C`:
  `Mage_SSID` compared with `KismetMathLibrary:EqualEqual_IntInt` (tok 935) to pick the slot,
  `Conv_IntToString(Mage_SSID)` (tok 943), `Conv_StringToText` for name/defense, and
  `RiseUIStateSubsystem:SetWindowVisibility` on that widget (tok 978). i.e. it shows the party-tournament
  target's HP bar with name/defense/HP.
- **Branch values:** no enum switch; `Mage_SSID` equality (tok 935) selects which displayed target the
  HP update belongs to.
- **Trigger / receiver:** the server pushes a room/tournament target-boss HP update to the owning player.
  never_sent: wired → **receivable.**

---

## Group NPC_C (#60–64)

None of these five is an **own** NPC_C BP function — every one is an inherited multicast declared on a
parent class (verified: absent from the `NPC_C` Kismet dump and from the SDK header's NPC section). Four
have decompilable **Blueprint** bodies on their owning parent BP; one is native. The catalog's triage is
consistent: across three captures (official session 2026-12-12, S3, D6B) there were 681 monster-channel
opens and 666 property updates, and **only `DeathNotify` ever travelled on a monster channel**
(`official-session-mining.md` §14). So for #60–63 there is **no capture evidence the official server
sends them on an NPC/monster channel** — an evidence gap, not a proven structural never_sent, because the
BP bodies exist and would react if sent. These are all visual-only (play montage / sound / spawn VFX).

### #60 `Multi_PlayMontage` (s2c, multicast) — RESOLVED (BP body)
- **Owner / handler:** `MyCharacter_C.Multi_PlayMontage` (BP). Stub → `ExecuteUbergraph_MyCharacter`
  @ int 2611. OBSERVED.
- **Param:** `Montage` **object** (an `AnimMontage`) — the montage all observers play.
- **Client reaction (OBSERVED):** ubergraph tok 101 `KismetSystemLibrary:IsValid(Montage)`, then tok
  103/105 invoke a **virtual** call that consumes `Montage` (an anim-montage play on the pawn's mesh);
  the dump did not serialize the virtual function's name, so the exact play node is **INFERRED** from the
  name + param (standard replicated montage play). Visual-only.
- **Branch values:** none. **Trigger / receiver:** server plays an animation on the actor to all nearby
  observers (relevant NetConnections). never_sent for NPC: evidence gap (see group note); the BP body is
  wired, so receivable if the server ever multicasts it on an NPC channel.

### #61 `Multi_PlaySound` (s2c, multicast) — RESOLVED (BP body)
- **Owner / handler:** `MyCharacter_C.Multi_PlaySound` (BP). Stub → `ExecuteUbergraph_MyCharacter`
  @ int 2738. OBSERVED.
- **Param:** `Sound` **object** (a `SoundBase`) — the sound all observers play.
- **Client reaction (OBSERVED):** ubergraph tok 107 `Actor:K2_GetActorLocation`, tok 108
  `GameplayStatics:PlaySoundAtLocation(Sound, <actor location>)` — plays the sound at the pawn's world
  location for all observers. Visual/audio-only.
- **Branch values:** none. **Trigger / receiver:** server plays a one-shot sound on the actor to nearby
  observers. never_sent for NPC: evidence gap (group note); BP body wired → receivable.

### #62 `MulticastAgreeReSpawmEmit` (s2c, multicast) — RESOLVED (BP body)
- **Owner / handler:** `BP_NPC_Base_C.MulticastAgreeReSpawmEmit` (BP). Stub →
  `ExecuteUbergraph_BP_NPC_Base` @ int 16092. OBSERVED.
- **Params** (catalog `npc_c.toml`): `Tringer Notityf Fx` **object** (a Cascade `ParticleSystem`
  template), `ArenaLocation` **vector** (single point).
- **Client reaction (OBSERVED):** `ExecuteUbergraph_BP_NPC_Base` spawns a Cascade emitter via
  `GameplayStatics:SpawnEmitterAtLocation` (tok 101/112) from the FX template at the given location — the
  "agree mode" (scripted boss turn) respawn VFX. Note: offsets are null; the sibling `MultiCastAlan*`
  multicasts read `ArenaLocation` as an **array** (`KismetArrayLibrary:Array_Get/Array_Length`), whereas
  this ReSpawm pair takes a **single** vector, so the single-vector `SpawnEmitterAtLocation` path is this
  one. The exact token-to-event binding is the only ambiguity; the reaction kind (Cascade emitter at the
  point) is confirmed.
- **Branch values:** none. **Trigger / receiver:** the boss "agree mode" / scripted respawn turn
  (`npc_agree_mode`, catalog phase 7) multicasts the respawn particle to all observers. never_sent:
  evidence gap (group note) + inert until the agree-mode/boss-turn system is implemented; BP body wired.

### #63 `MulticastAgreeReSpawmNiagara` (s2c, multicast) — RESOLVED (BP body)
- **Owner / handler:** `BP_NPC_Base_C.MulticastAgreeReSpawmNiagara` (BP). Stub →
  `ExecuteUbergraph_BP_NPC_Base` @ int 15230. OBSERVED.
- **Params:** `Tringer Notityf Fx` **object** (a `NiagaraSystem`), `ArenaLocation` **vector** (single
  point).
- **Client reaction (OBSERVED):** the ubergraph spawns a Niagara system via
  `NiagaraFunctionLibrary:SpawnSystemAtLocation` (tok 454/585) from the FX at the location — the Niagara
  variant of #62's respawn VFX. Same offset-null caveat as #62 (single-vector path, not the array-based
  `MultiCastAlanNiagra` sibling).
- **Branch values:** none. **Trigger / receiver:** same as #62 (agree-mode/boss respawn turn), Niagara
  effect. never_sent: evidence gap + inert until boss-turn system; BP body wired.

### #64 `MulticatCommandModeStop` (s2c, multicast) — NATIVE — needs Ghidra/live
- **Owner:** `MMO_Native_Player.MulticatCommandModeStop` (flags `0x24C40`, `NetMulticast`). **No BP
  body** — absent from the NPC_C, MyCharacter_C and BP_NPC_Base_C Kismet dumps and from the SDK header's
  method list. The reaction lives in the native UFunction; resolving its body + the behaviour needs
  Ghidra (or a live read).
- **Params** (catalog `npc_c.toml`): `WinnerPlayer` **object**, `LostPlayer` **object**,
  `WinnerMode` **enum `DualWinnerMode` (2 bits)**. `DualWinnerMode` (`catalog/enums/rise/event.toml`):
  `Logout`=0, `HP`=1, `DistanceDual`=2, `DualWinnerMode_MAX`=3.
- **Semantics (INFERRED from name + params):** ends a 1v1 "command mode" (duel) and declares the
  winner/loser; `WinnerMode` says how the duel ended (opponent logged out / reached 0 HP / went out of
  range). Receiver: a multicast to observers of the duel.
- **never_sent (NPC):** this is a **player-duel** multicast inherited onto the shared pawn base; an NPC_C
  has no duel flow and no owning connection, so it is **not sent on an NPC channel** (structural — matches
  the catalog's rule-2/rule-3 triage). The player's duel path is the `ModularPlayerCharacter_C` copy.
- **To finish this record:** Ghidra decode of `MMO_Native_Player::MulticatCommandModeStop` (does it close
  a duel UI / stop the command-mode state?) and a confirm of the `DualWinnerMode` member meanings against
  the native switch.

---

## Status summary

| # | Record | Direction | Outcome |
|---|--------|-----------|---------|
| 26 | `MMOPlayerState_C.ClientGiftsWidget` | s2c | **Resolved** — `OnClientGiftWidget` → `GiftWidget_C`; params + `RoomType` enum done; `GiftsArray` elem inferred `ExchangeRewardItemInfo` |
| 27 | `MMOPlayerState_C.ClientShowMatchMakingWidget` | s2c | **Resolved** — `OnClientShowMatchMakingWidget` → PvP/dungeon wait screen; `Msg` fstring |
| 28 | `MMOPlayerState_C.ClinetSendGameMasterParty` | s2c | **Resolved** — `OnClinetSendGameMasterParty` → party-frame build; `PartyFrame` elem inferred `MMOPartyFrame`; 2-case switch meaning flagged |
| 29 | `MMOPlayerState_C.ClinetSendUserStatusUpdate` | s2c | **Resolved** — `OnClinetSendUserStatusUpdate`; `UserStatus`/`UserStatusBehaviour` enums are the branch sets |
| 30 | `MMOPlayerState_C.ClinetroomTargetMaster` | s2c | **Resolved** — `OnClinetroomTargetMaster` → `PartyTournamentTargetHP_C` target HP bar |
| 60 | `NPC_C.Multi_PlayMontage` | s2c | **Resolved (BP)** — inherited `MyCharacter_C` body; validates + plays montage; play-node name not serialized |
| 61 | `NPC_C.Multi_PlaySound` | s2c | **Resolved (BP)** — inherited `MyCharacter_C` body; `PlaySoundAtLocation` at actor |
| 62 | `NPC_C.MulticastAgreeReSpawmEmit` | s2c | **Resolved (BP)** — inherited `BP_NPC_Base_C` body; `SpawnEmitterAtLocation` (Cascade) at single vector |
| 63 | `NPC_C.MulticastAgreeReSpawmNiagara` | s2c | **Resolved (BP)** — inherited `BP_NPC_Base_C` body; `SpawnSystemAtLocation` (Niagara) at single vector |
| 64 | `NPC_C.MulticatCommandModeStop` | s2c | **Native — needs Ghidra/live** — `MMO_Native_Player`; params + `DualWinnerMode` enum known; structurally never_sent on an NPC channel |

**Open / follow-up:**
- #28: the 2-case switch's exact case meaning (insert-vs-update, or team A/B) — needs a live widget trace.
- #60: the virtual montage-play node name (dump left it null) — cosmetic; semantics are clear.
- #62/#63: exact ubergraph token ↔ event binding (offsets null) — reaction kind confirmed.
- #64: native body decode + `DualWinnerMode` native-switch confirmation (Ghidra, the other session).
- #26/#28 array element types are header-inferred (`ExchangeRewardItemInfo` / `MMOPartyFrame`); confirm
  against a live `read_functions` param-type read if a client comes up.

Intermediate Kismet dumps: `…/scratchpad/mmoplayerstate-kismet.jsonl`, `…/scratchpad/npc-kismet.jsonl`,
`…/scratchpad/mycharacter-kismet.jsonl`, `…/scratchpad/bpnpcbase-kismet.jsonl`.

## Addendum — #64 `MulticatCommandModeStop` native thunk (Ghidra + live, resolved)

`MulticatCommandModeStop` is a native UFunction on `MMO_Native_Player`; its exec thunk
(`FUN_1455a04e0`, build 2026-12-23) decompiles to: read three VM-stack params — `WinnerPlayer`
(object), `LostPlayer` (object), `WinnerMode` (byte / `DualWinnerMode`) — then dispatch the real
handler through the object vtable at **+0xF90**:
`(**(code**)(*this + 0xF90))(this, WinnerPlayer, LostPlayer, WinnerMode)`. So the param order and
types are confirmed (WinnerPlayer, LostPlayer, WinnerMode:DualWinnerMode {Logout=0, HP=1,
DistanceDual=2, MAX=3}), and the client's reaction is the virtual at `MMO_Native_Player` vtable
slot `+0xF90` (a duel/"command-mode" end: it declares winner vs loser and tears down the 1v1).
The only remaining sliver is the per-`DualWinnerMode` branch inside that virtual (the visual/UI
teardown differences per end-reason), which needs decompiling vtable[+0xF90]; the record's wire
shape (who/what/params) is settled. Structurally it is a player-duel multicast, so it is
never_sent on an NPC channel.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
