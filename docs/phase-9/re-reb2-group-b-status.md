# RE-BATCH-2026-12-27b group B — status/triage of the remaining native rows (2026-12-27)

Honest status for the group-B rows whose **params are resolved** (live reflection, see
`[[re-live-reflection-rpc-params-20261227]]`) but whose **caller / timing / semantics** are either
server-authoritative or blocked by the 12-23 DB limitation (UE reflection name-strings have **no code
xrefs**, so "who natively calls X" is not statically pinnable; and native UFunctions have no BP bytecode).
Each is routed. No player data.

- **4. TownForce caller:** params = none (live). `read_find_refs` (full 273k-object scan) found **no UObject
  caller** — only its own `CharacterHelperSystem` Children/NetFields (`[[re-townforce-helper-recall]]`). The
  native invoker is not pinnable offline (no name-string xref). → needs Ghidra decompile of
  `CharacterHelperSystem` by control-flow, or a live breakpoint (user approval). **Blocked offline.**
- **5. CompeteMatchReward:** owner (`MMO_Native_Player`), `rewardList = TArray<EventCompleteMatchReward>`,
  `EventCompleteMatchReward = {PlayerName FText, rewardList TArray<ExchangeRewardItemInfo>}`, and
  `ExchangeRewardItemInfo` fields are all **done** (`[[re-g1-2-competematchreward-eventgift]]`). `PlayerName`
  = per-winner (each entry is one winner). **Sender/when** (the compete-match end) → pending the
  event-result widget bp-dump (in flight) / `OnGiveResultEventCompleteMatchReward` handler.
- **6. Spin-board start c2s:** answered by `Client_SpinBoardSuccessResult/FailResult`. The start RPC is
  native on `SocialSystemNativeComponet` / the spin widget; no name xref in Ghidra. → **blocked offline**
  (live read or breakpoint).
- **8. Client_UpdateSkillCooldownReduceOrAdd(SkillGroupID, Amount):** params done (both int32). The **server
  action that sends it** and the **unit/sign of `Amount`** are server-side (no dedicated-server source
  here); `Amount` is a signed int32 (negative plausibly = reduce). **Server-authoritative — not client-RE.**
- **9. Party:** `Server_PartyLeaderGetRoll(MinValue, MaxValue int32)` done; the **s2c that carries the roll
  result** is a separate party RPC to identify in a capture (**recording**). `PartyLootNotification.slot` =
  int32 (type alone doesn't disambiguate loot-box vs inventory; the mapping is a usage/server detail).
  `autoParty()` = no params; what the client does with it is a client toggle handler (BP) — minor.
- **10. ServerPlayerRocoItem(itemslot u8, ItemNum int32):** params done. Whether `ItemNum` is a count or an
  item id, and what the coin gives (K210(5)), is **server-side** item logic (the roco/coin exchange runs on
  the server). Client only sends slot+number.
- **11. River fishing:** `Server_PossesRiverSlot(PossesObject: MMORiverArea*)` + `Client_PossesRiverMessage
  (MessageRiver FText)` done. The **flow** (when the client sends PossesRiverSlot) is a river-area
  interaction gated by the server; the trigger is a world interaction (**recording** / river BP).
- **12. ChatWhoResponse(NumberOfPlayers int32):** s2c done. Triggered by a client **/who** chat command
  (a c2s chat request); the exact c2s is the chat-command path (**recording** / chat BP).
- **13. ModularPlayerCharacter_C.playerAt():** no params, no BP caller (established). Any native caller has
  no name xref → **blocked offline**; purpose is likely a presence/position ping — needs Ghidra CFG or a
  breakpoint.
- **16. Client_ClanNameChangeResult result codes / Client_UpdateClanNoticeError errCode (handler found,
  values partial):** the codes are **raw ints, no backing enum** — `Client_ClanNameChangeResult.iResultCode`
  = **i32**, `Client_UpdateClanNoticeError.errCode` = **u8** (catalog). The client handler is in the
  catch-all **`WBP_Event_Reward`** via its `KarakterMenusu` (character-menu) clan functions:
  `KarakterMenusuUIInitClanNameChange`, `...InitNewClanName`, `...GetClanNoticeText`,
  `...UpdateClanNoticeTab`, `...UpdateNewClanNoticeText` — but these are **display setters**, not the
  result-code switch. **Update (bp-dumped 7 clan/event widgets: WBP_Event_Reward, ClanManage, ClanOverview,
  ClanCreate, ClanDescriptions, ClanManageStatus, ClanOverviewPlayerInfo):** `iResultCode` appears in **none**
  of them (0 refs), and the `EX_SwitchValue` nodes present switch on `ClanID` / `PlayerClanYetki` (authority)
  / combo-box application type / `SocketIOClient_Clan` — **not** the result/error code. So the
  `Client_ClanNameChangeResult.iResultCode` / `Client_UpdateClanNoticeError.errCode` → message handling is
  **native (SocialSystemNativeComponet) and/or socket-driven, not in any client BP**. → the concrete case
  values need native RE (minidump) or the locres code→text mapping. **Not offline-BP-decodable.**
- **17. ClinetGuiInviteUI params + character-shortcuts socket keys (shortcuts widget found):** the character
  skill-shortcut bar is **`SkillBarWidget`** (`/Game/MMO/Blueprints/UserInterface/SkillBarWidget`) with
  `GetPlayerShortCutSkillNo`, `GetSkillSlotSkill`, `LoadColummSkiller`, `NewSkillEkle`/`RemoveSkill`,
  `MoveSkillIcon`, `SetSlotCastTime`, `SlotBosmu` — it manages the shortcut slots, reading the layout from
  the native **`SKILLSHOTCUT`** class (the PC-side shortcut data, cf. @PC+0xC70) via `GetPlayerShortCutSkillNo`
  / `LoadColummSkiller`. It has **no socket emit** of its own, so the character-shortcut **socket save keys
  are NOT in this BP** — persistence runs through the native/social-socket path (needs a social-socket
  capture or native RE, blocked offline). The **invite UI** (`ClinetGuiInviteUI`) widget was still not
  cleanly isolated (party invite lives under `PartySekking`).

  **UPDATE (live reflection, build 3794, read-only): invite UI RESOLVED.** `ClinetGuiInviteUI` is a
  UFunction on **`SocialSystemComponent_C`** with params **`LeaderName: FString, ClanName: FString`** — the
  clan/guild invite popup = "`{LeaderName}` invites you to `{ClanName}`". The character-shortcut **socket
  keys** remain native `SKILLSHOTCUT` / social — still open.

**Net:** params for the live-reflectable rows are all captured; the residue is (a) **server-authoritative**
semantics (8, 10, part of 9/11) that aren't client-RE, (b) **native-caller rows with no code xref** (4, 6,
13) needing Ghidra CFG or a user-approved breakpoint, and (c) **specific handler BPs to pin** (16, 17, and
row 5's sender) via further bp-dumps. Nothing else is client-reflection-reachable.

---

## Addendum (2026-12-28, live build 3794) — row 4 TownForce body resolved (caller still blocked)

Resolved the TownForce *body* via live vtable (caller question unchanged):
- Exec thunk FUN_1455c49c0 takes **no params** and tail-calls **vtable+0x538** on the
  CharacterHelperSystem instance.
- vtable+0x538 resolves to **0x1412B8B10** — the **same return-only ICF stub** that R16's
  `Client_UpdateSkillCooldownReduceOrAdd` impl folds onto (`[[re-r16-p9008-c7-6-native]]`).
- i.e. TownForce's native `_Implementation` is an **empty no-op**. The function does nothing
  on its own; any "force to town/recall" effect is elsewhere (server-authoritative or a
  separate path). Combined with the earlier "no UObject caller found", TownForce is a
  **reflection-callable no-op native UFunction** on this build.

General note: **0x1412B8B10** is UE's shared empty-virtual body (identical-code-folded with
~15 asio/io_context symbols). Any client RPC whose `_Implementation` vtable slot points here
has an empty native body (so far: R16 impl, TownForce impl, P9-465 earlier). A quick way to
classify "is this native RPC a no-op": resolve its impl vtable slot and compare to 0x1412B8B10.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
