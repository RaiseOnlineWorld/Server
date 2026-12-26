# Handoff — client-side RE questions from the 4 research groups (2026-12-25)

A fresh session continues from here. Context: the 4 server-research groups (A/B/C/D, on `phase-4-item`:
`docs/phase-9/research-server-*.md`) each left **client-side** questions for the RE peer (this lane). Work them
**client-code only** (BP kismet, Ghidra, PAKs, the 17.0.0 object dump, catalog), **one commit per row** on
`phase-4/re`, no pids / no live `0x7F…` addresses (run the standard pre-commit leak-check — the grep for
dotted-quad IPs and the NIC-GUID prefix — and require it to find nothing, exit 1), send commit ids to the
controller session `rizeonline-ca`. Memory rules:
[[no-live-addrs-in-docs]], [[socketio-trace-setfield-chain]], [[no-real-names-in-docs]].

## Tools / sources (all local)
- cue4parse-export: `tools/cue4parse-export/bin/Release/net10.0/cue4parse-export.exe {export|kismet|list} <name>
  <out.jsonl>`, env `RO_USMAP=C:/riseonlinepoc/docs/RiseOnline-Win64-Shipping-Ingame_17.usmap`. `kismet` =
  decompiled BP bytecode (request keys = per-emit SetField chain, NOT pooled strings).
- Client object dump (enums/offsets): `docs/RiseOnline-Win64-Shipping-dump-Ingame_17-*.jsonl`.
- SDK header: `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h`. Catalog (dev17):
  `C:/rizeonline/.superpowers/release/dev17-41655f58b/tree/catalog/{udp/rpcs,tcp/opcodes,socketio,enums}`.

> **Session-3 update (2026-12-25) — the "4 remaining" below are now closed.** C-5/P9-272 DONE
> `da3842620` (NPC 62019 = "Ayaz Ata" New-Year event NPC, class BP_NPC_Base_C, meshRotation Yaw 270;
> server-spawned, gated by `DL_DorionNewYear` data layer — absent at normal play because the event
> layer is inactive, not a static placement). R10/P9-142 DONE `69fc764d2` (12 PlayerTown_C in
> L_IsleOfConquest_Revize; root CollisionCapsule RelativeRotation.Yaw per-town, extracted from the
> cooked level via cue4parse `export`). **R4/P9-150, R11/P9-180, C-7 are SERVER-SIDE** (peer-confirmed):
> the client only reacts — R11 dismount is a server choice (client reads IsMount @0xCB8 via Init Mount
> Player / SetMountEnabled, no client pre-check), R4's reason-2-vs-3 pick on s2c 0x38 is the server's,
> C-7's code-13 refusal is the server's answer the client only displays. Settle each by a recording,
> not a client decompile. **Net: the client-question queue is drained.** Also this session: the
> 17.0.1 (2026-12-23 exe) build update — shim re-deployed, DataTables/filelist re-extracted (see
> memory [[shim-state]]); and the old-vs-new map/data-layer server-serving gap (`re-map-version-serving-gap.md`, routed to Phase 7).
- Filelist: `exports/build17-filelist.txt`. Decrypted DBs: `data/database/sqlite-tables-game/*.jsonl`.
- Ghidra MCP on `RiseOnline-Win64-Shipping-2026-12-17_unpacked_crcH4.exe` (image base 0x140000000).

## DONE this session (don't redo)
R12/P9-301 (f47bf2469, catalog right for anvil — anvil inverts enum), P9-120 (7ba6baaca, EEVTRoomType value
map), P9-163 (9b0c16efa, multicast audience = relevancy set), research-C corrections (f603b2a15). Plus the
earlier open-list/U-list/protocol-stub batch (P9-066/068/078/087/341, U1-U16, stubs).

## Session-2 FINAL status (2026-12-25) — read this first

**24 rows solved** this run. The **4 remaining** (R4, R11, C-5, R10) need the character
**logged into the world** (the game is currently at char-select — no `MMO_Native_Player`
instance): R4/R11 are native combat-damage internals that can only be pinned via the live
exec-thunk map once the pawn exists; C-5 needs the char in `L_Dorion`, R10 in DeathValley
(`L_IsleOfConquest_Revize`). Hooks below.

- **D-5 / P9-153** — DONE `8401dd4ef` (mushroom actor `lifreTime 10.0s` [MAGIC_TYPE18];
  poison `Duration 20` half-sec = 10s [MAGIC_TYPE3]; player-cast point-placed skill).
- **R2 / P9-139** — DONE `acc237357` (`*_Expirated` = per-slot timed-rune bonus catalogs;
  socket refreshes to the `(Expirated)` RuinStoneInfo record; timed runes NOT right-hand
  only — every slot incl. TwoHand/Shield has an `_Expirated` table).
- **R7 / P9-179** — DONE `949def8de` (`EmoteInfoDT` has no end/duration field; emote end is
  montage-driven, loop vs one-shot).
- **R2 / P9-139** (rune `*_Expirated` / Arcstone socket refresh / timed-rune hand) — hooks
  found (raw dump strings): `RuneStoneInfoExpiratedInit` (the refresh fn after expiry),
  `IsExpiratedRuneGradeUpdateScroll` (expiry flag), **`isARCStone`** (ARC-stone marker),
  DB table `ITEMEXT_22`, rune slots = `ItemRuinSlot{Slot1..4}` (not hand-specific; the hand
  is the weapon slot). `RuneStoneInfoExpiratedInit` did NOT surface as a BP function → it is
  **native**, so this is a Ghidra decompile of that function (pin its address via the live
  client's exec-thunk map when the game is reopened), not a BP export.
- **R4 / P9-150** (town-return damage kind, reason 2 vs 3) — Ghidra combat; needs a
  whole-program xref/instruction search, which times out on the 417k-fn image (no
  background scans). Needs a pinned town-return function address first.
- **R7 / P9-179** (emote with no end) — no dedicated emote WBP/struct surfaced; server-
  research framing. Needs the emote data table / social-action path.
- **R11 / P9-180** (mount dismount on damage) — no mount pawn BP (mount is a native state
  on the player); needs Ghidra combat damage-handler decompile.
- **D-5 / P9-153** (Poisonous Mushroom 29951238 lifetime) — MAGIC has desc "poisoned 10
  seconds", MAGIC_TYPE4 `BuffType 40, Duration 5`; the placed-actor lifetime + the "Duration
  20" reconciliation need the mushroom placed-actor BP (export) — deferred under disk cap.
- **C-5 / P9-272** (NPC 62019 rotation in L_Dorion) & **R10 / P9-142** (PlayerTown yaw in
  L_IsleOfConquest_Revize) — need World-Partition level-actor transform extraction from the
  cooked `.umap` cells (not live: NPC 62019 had no live instance; game dumper now closed).

Resource notes: the temp volume is SHARED with the build queue — it hit 0 MB at ~08:10
(my kismet exports + their builds). Keep exports to one asset, delete after each row, and
**do not start a cue4parse export when free space < 20 GB**. Ghidra whole-program searches
time out on this image and a background scan JAMS the bridge for the whole session — use
only pinpoint decompiles of known addresses. The game dumper is disconnected (no live
reads); reopen the game for any live-only row.

Done this run (commits on phase-4/re):
- **R9/P9-263** `b6238e054` — cast gate = `m_bCanUseSkills` (+0x15C5), toggled only by
  effect-type 152; BuffType 40 = SPEED2, not a skill lock.
- **P9-120 CORRECTION** `dc8327cc3` — ClientEventStartNotify wire enum is the **3-bit
  category `RoomType`** (not EEVTRoomType); fed by `MMOEventRoom.RoomType_0` (@0x2CC,
  live CDO default = Event 0). EEVTRoomType is the internal `EventRoomType` @0x899.
- **P9-068 CORRECTION** `7025cd35c` — server pushes NO spawn set on 0x03/0x0a; answer is
  s2c 0x13/0x02, client pulls actors via its own c2s 0x03/0x05 (recordings win).
- **R3/P9-148** `2a0f9580d` — shop error code→text (Select index = raw ErrorCode).
- **P9-152** `c37e1e342` — teleport block = buff/effect **218** + the server RPC, not a
  party option; reads `m_bBlockTeleportSkillsUsage` @0xA9F.
- **C-2/P9-128** `f1ecbc3fb` — bingo coupon s2c = Client_GetBingoTicketData + full
  EBingoRetCodeFromNodeServer enum.
- **K319** `3bdb99556` — item-recovery + Gift-of-Reclamation six-question socket contract.
- **B-1/P9-267** `648425bc4` — no client founder-level gate on clan create.
- **B-5/P9-189** `e97eea108` — item-show "Region" = iChatType (EChatChannel).
- **D-4/P9-275** `cef7d8579` — client shows server times in UTC; no unix→local helper.

Blocked / needs a user action:
- **P9-140** (VerifyRank/punishment) — SOLVED (DT_VerifyIcons indexed by raw VerifyRank via
  `InitVerifiedRankBrushesFromAssetDB`; `GetPunishmentMessage` shows `PunishmentEndAt>0` as
  a UTC end-time, `==0` = permanent; `PunishmentParameters` FString @0x10 has no BP reader =
  native-only). Doc write was refused by the Claude Code auto-mode classifier (false
  positive on the ban-message content) — pending a retry the user allows.
- **P9-192** (mount cast gate), **R1/P9-138** (cape 0x29 reader), **R4/P9-150** (combat
  damage-kind): need the native decompiler. The **Ghidra MCP bridge is jammed** by an
  orphaned `run_script_inline` scan I launched (cancel is fire-and-forget; even
  `list_open_programs` times out). **Restart the Ghidra MCP bridge** to unblock these.
  P9-192 partial: `IsSkillSlotEnabled` + MountSlot exist; UseStanding is 0 for all 1894
  MAGIC rows (not the gate); need the native cast-path IsMount read.

Still remaining (BP/dump/catalog — no Ghidra needed): R2, R5, R6, R7, R8, R10, R11, C-3,
C-4, C-5, C-6, D-1, D-5. Partial: **D-5** Poisonous Mushroom 29951238 — MAGIC desc "poisoned
10 seconds"; MAGIC_TYPE4 BuffType 40, Duration 5 (reconcile the "Duration 20"/placed-actor
lifetime via the mushroom placed-actor BP).

## Front-load order (controller's priority) — remaining
1. **R9 / P9-263** — does the client refuse a cast while `BuffType 40` (pin/root) is active? → find the cast-path
   gate in the player cast BP / `MMO_Native_Player` cast function; look for a BuffType==40 check that blocks the
   cast. Ghidra or the cast WBP kismet. (Enum: find BuffType 40's name in the dump/SDK.)
2. **P9-192** — client block a cast while mounted? Look for an `IsMount` / `+0xCB8` read in the cast path, or a
   `MAGIC UseStanding` check; which message shows when an area skill is refused on a mount. Cast BP / Ghidra.
3. **R3 / P9-148** — BuyingError/SellingError code→text map. Widget = `NpcSellTablo` (`MMO/Blueprints/
   UserInterface/NPCSelling/NpcSellTablo`), event `ShopError`/`NpcSellingUIShopError`→`NpcSellTablo.ShopError`.
   Codes: BuyingErrorCode {1,3,4,5,6,7,111,112} verified from client body (catalog note). The text is **FText
   from a string table** (not inline EX_StringConst) — kismet shows the code switch; resolve the FText
   namespace/key → text (string-table export or the localization asset). PARTIAL started: NpcSellTablo kismet
   has the Confirm/Sell strings but the per-code error text is FText-keyed.
4. **P9-152** — `Client_TeleportBlockStatusRep(bStatus)`: party "Block teleport" option or the TP-Block buff
   (218)? Look at readers of `IsBlockedTeleportUsage` and the sender of the party option. Ghidra/BP.
5. **R1 / P9-138** — does any client request after spawn get answered by the cape-slot `0x29/0x02` push? 0x29 =
   `equip_item` (tcp/opcodes/inventory.toml); sub 0x02 = cape/cloak slot. Is it an unsolicited push after
   spawn, or a reply to a request? Check the 0x29 reader + whether a c2s request precedes it.
6. **P9-140** — login values: does `Set Verify Image` index `DT_VerifyIcons` by raw `VerifyRank`? How does
   `GetPunishmentMessage` show `PunishmentEndAt==0`, and what reads `PunishmentParameters`? → the login/verify
   WBP kismet + `DT_VerifyIcons` DataTable.
7. **C-2 / P9-128** — which s2c answers `Server_RegisterBingoNumberCoupon`, and which result codes does its
   handler branch on? → the bingo WBP kismet (Phase-7 bingo) + catalog. (See `re-p9-bingo-coupon-register.md`
   if present.)

## Remaining (after the front-load)
- **R2 / P9-139**: readers of `*_Expirated` rune tables; which record refreshes a socket after an Arcstone ends;
  is a timed rune right-hand only? (DataTables + the rune BP.)
- **R4 / P9-150**: which damage kind each 3.0 s town-return threshold reads (reason 2 vs 3). (Ghidra combat.)
- **R5 / P9-172**: the property/record that marks a sleeping monster (`BuffType::SLEEP` type-7 lock). (SDK/dump.)
- **R6 / P9-173/174**: the s2c 0x03 spawn of a skill actor; Mark the Weakling's mark record. (tcp 0x03 + BP.)
- **R7 / P9-179**: how the client shows an emote entry with no end. (emote WBP.)
- **R8 / P9-186**: are name/nation/race/class changes replicated to observers? (ModularPlayerCharacter rep
  props / multicasts.)
- **R10 / P9-142**: root yaw of each `PlayerTown_C` in `L_IsleOfConquest_Revize` (DeathValley). (level export.)
- **R11 / P9-180**: does any mount BP dismount on damage? (mount BP kismet.)
- **C-3 / P9-131**: client handlers for lucky-draw `join` and `winners` socket replies — field names/types.
  (socketio + the lucky-draw WBP `on` handlers.)
- **C-4 / P9-270**: does the event room keep a per-player join record with a level (beside `SavedGearScore`),
  written at join? (MMOEventRoom BP/native.)
- **C-5 / P9-272**: rotation of NPC `62019`'s placement in `L_Dorion`. (level export / worldmap POIs.)
- **C-6 / P9-132**: any client text of the king-title bonuses (KingWD tooltips, title widget strings).
  (`ExternalTitleBonuses` struct + KingWD WBP.)
- **D-1 / P9-276**: does the Export-Character "Conditions" panel (NFT_WD / NftCharacherInfo) name a wait between
  exports/transfers? (export WBP.)
- **D-4 / P9-275**: does the client convert `PunishmentEndAt` (`GetPunishmentMessage`) and sign-in times from
  UTC to local? (login/punishment BP.)
- **D-5 / P9-153**: who casts Poisonous Mushroom `29951238` (placed actor, lifetime 10)? 10 s text vs Duration
  20 — which? (MAGIC table + the placed-actor BP.)
- **B-1 / P9-267**: does `ClanCreate.CreateClanEmitServer` / native `ServerCreateClan` / clan socket check the
  founder's level vs a fixed number? (ClanSubSystem kismet — level-30 check.)
- **B-3 / P9-264**: which table do the tool tooltip + profession window read for the gather bonus
  (`GATHERING_TOOLBONUS`)? Does the client compute the gather bar duration itself? (gather WBP + DataTable.)
- **B-5 / P9-189**: what does `Region` in `Server_UserItemShowWithRegion` hold, and does the receiver filter by
  it? (catalog + the chat/item-show BP.)

## Notes
- Many "recordings/guessed" rows are **server values** (official stats) — NOT client-settleable; those go to the
  research groups + captures, not here. The client gives the STRUCTURE (mostly already in the catalog).
- P9-089 (GM trial) needs the game open — controller asks the user via questions.md at 12:00.
- Deep login rows P9-026/062/063/064 (login byte layout, ClientID-after-restart, handshake timing) are
  client-code (Ghidra on the login path) but deep — do them with fresh context, after the question queue.

## Controller note (2026-12-25 06:25): P9-120 contradiction to settle first
Phase 7 checked 7ba6baaca against the catalog. `ClientEventStartNotify.RoomType` is typed `enum:RoomType` in the 17.0.0 class-net field tables: the 3-bit enum (None 0, PvP 1, PartyvsParty 2, ClanvsClan 3, Dungeon 4), which the earlier P7-R1 answer also matched. A value such as 201 (`EEVTRoomType::ClanBoss`) cannot fit that field. Read the RPC parameter's real property type (the function's param FProperty and its enum) and the per-class defaults live, then say which enum the wire carries. Until then Phase 7 keeps sending the zone's `room_type` (guessed).
