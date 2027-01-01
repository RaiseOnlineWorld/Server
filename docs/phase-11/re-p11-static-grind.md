# P11 static-row grind (2026-12-31, offline RE) — one line per row

Verdict key: **settled** / **partly** (what's missing) / **needs recording** / **needs build**.

## Batch 1 (P11-016..019)
- **P11-016** magic_trigger clear/exec type: **partly.** MAGIC_TRIGGER table columns are
  `BaseNum, BaseType, NeedChargeCount, ChargeCooldown, ResetChargeAfterDead, ChargeType, TriggerSuccessRate,
  ExecuteType, ExecuteMagicNum, ChargeLifeTime`. **`BaseType` is `EMagicTriggerBaseType`** (the only
  EMagicTrigger* enum in the SDK). `ChargeType` and `ExecuteType` are plain ints (ExecuteType sample = 100, a
  large action code, not a small enum). So there is **no `EMagicTriggerExecutionTypes` enum** — the s2c 0x81
  `trigger_clear_type`/`trigger_exec_type` carry the table's int type codes (ExecuteType etc.), not a named
  execution enum. Missing: a capture tying the 0x81 field byte to a specific column (needs recording).
- **P11-017** party: **settled (core).** `Server_PartyLeaderGetRoll(Min,Max)` result comes back as s2c
  **`OnClient_ResultPartyRoll(RollerName:Str, minRollValue:Int, maxRollValue:Int, resultValue:Int)`**.
  `autoParty` = `PlayerControllerNative.autoParty`, a **c2s NetServer RPC** (0 bits, recorded 3× on 2026-12-22)
  — the client toggles/requests automatic party matching. `PartyLootNotification` = a **NetClient** (party-only)
  loot notice on ModularPlayerCharacter_C, distinct from the NetMulticast `LootNotificationMultiCast` (to all
  observers). **Partly:** whether `PartyLootNotification.slot` is a loot-box slot or an inventory slot needs its
  param detail / a recording.
- **P11-018** clan result codes: **partly.** Shapes RE'd:
  `OnClanNameChangeResult(iResultCode:Int, NewClanName:Str, UsedCouponSlot:Int)` and
  `OnUpdateClanNoticeError(errCode:Byte)`. The specific `iResultCode`/`errCode` value meanings need the clan
  widget's code→localized-text mapping or a recording (needs recording).
- **P11-019** ClinetGuiInviteUI: **settled (params).** `ClinetGuiInviteUI(LeaderName:Str, ClanName:Str)` (the
  clan-invite UI showing leader + clan name); sibling `ClinetPartyInviteUI(Name:Str)`. **Partly** on the clan
  socket's `character-shortcuts` keys — those are socket-record keys that need a clan-socket capture (needs
  recording).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Batch 2 (P11-001..015, 020, 021)
- **P11-001** quests/professions: **partly.** `MMOQuestAreaRegion` is a placed Actor (the QuestAreaRegion
  spline region); `SkillTransfer`/`GetOppositeQuestedSkillBySkillNum` exist as BP logic (log struct
  `LogSkillTransferInfo`). Dialog-31 flow and the gathering answers need a quest capture → **needs recording**
  for the dialog/answer specifics.
- **P11-002** B2/C3 login/0x03/0x06 bytes, is_clan_premium, frame kinds: **needs recording** (pure
  protocol-byte proof; the 17.0.0 recordings didn't cover these).
- **P11-003** B7 "locked" flag, stun-during-cast, MeleAtackSpeed: **needs recording / measurement.**
- **P11-004** B8 RemainingRentalTime after rental end: **needs recording.**
- **P11-005** T3 login answers/connections: **needs recording.**
- **P11-006** T4 ClientID after a restarted handshake; TCP closed before 0x78: **needs recording.**
- **P11-007** T34 largest clan/auction events; handshake→NMT_Login time: **needs recording.**
- **P11-008** T9 nav filters / line-of-sight / jump links: **needs recording** (runtime nav behaviour; the
  RecastNavMesh params are static but the filter/LoS/jump-link behaviour needs observation).
- **P11-009** FText in kick/loot records: **needs recording.** Kismet client-shape = each of
  `ClientWasKicked(Text)`, `ClientReturnToMainMenuWithTextReason(Text)`, `ModularPlayerCharacter_C.LootError(Text)`
  carries exactly ONE FText param; the open part is the **wire serialization form of FText** (R-PROTO-1) — a
  capture of a kick/loot-refusal is needed to see the bytes.
- **P11-010** river fishing (17.0.1): **partly.** Client-expected s2c shape IS known from kismet:
  **`OnPossesRiverMessage(MessageRiver:Str)`** (sibling `OnPossesFishMessage(MessageFish:Str)`) — a single
  FString message. The c2s `Server_PossesRiverSlot` params + the gameplay meaning are **needs recording** (the
  records are new in 17.0.1, never captured).
- **P11-011** one-character rule server answers / DisconetPanel: **needs recording.**
- **P11-012** PazarBackupDb (+0xC50): **settled (negative).** No catalogued record writes it; the 0x31 sync
  writes `BagsListDb` (+0xC40 — inventory + bank), not the market, and PazarBackupDb's fields map to no market
  table — so nothing fills it on our side and none needs to.
- **P11-013** s2c 0x8f/0xd0 (128 bytes fixed, once): **needs recording** (unnamed opcode, no source;
  runtime-dispatched so not static).
- **P11-014** s2c 0x3f/0x46 (128 bytes fixed, once): **needs recording** (same).
- **P11-015** zone opcode→handler map: **needs build/live.** It is built at run time (the .pdata read was
  wrong); no static table names the handlers — a live read-only breakpoint session (recv dispatch) is the only
  way, NOT static RE.
- **P11-020** DV-centre ROW-Assistant start check: **partly** — needs the helper-start BP (CharacterHelperComponent /
  the start button) checked for an area/zone/radius gate vs leaving the refusal to the server (a focused BP dump).
- **P11-021** native reader of PunishmentDetails.PunishmentParameters: **partly (low)** — a Ghidra trace of the
  FString reader; not yet done, low priority, we send it empty (guessed).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Batch 3 (P11-106..116)
- **P11-106** faction change (after Client_CharacterNationChangeResult code 0, go-to-login vs wait):
  **partly.** The client carries FactionChange log fields (LogPlayerFactionChange, FPlayerLogPlayerFactionChangeOpen)
  but the result-RPC handler's post-success behaviour (self OpenLevel to login vs wait for server close) needs
  the nation-change controller/UI BP kismet — not in the SDK, no dedicated widget in the filelist. Our 5 s
  session-end is a guess; **needs a focused BP dump** of the handler.
- **P11-107** game-login 2FA (send_mail/verify routes, verb, code key, step-1 trigger): **needs recording /
  web.** This is the login web/HTTP flow (launcher/web layer), not in the game-client BP; the routes/verbs need
  the web-login capture. Nothing of the step is built.
- **P11-108** clan warehouse "Item slot +N" additive vs total: **partly.** Not resolvable from the SDK
  (generic ItemSlot structs only); needs the clan-building-effect data / the warehouse BP to see if +N adds to
  the base 6 or is the total. **needs a BP/data dump.**
- **P11-109** Dragon's Lair timed doors (min 8-48): **needs build.** RE A6 confirmed there is NO door actor;
  the "doors" are the dungeon room's timed spawner unlocks — a server/event-director feature, not a client
  actor to RE.
- **P11-110** Sevenfold contested slot (EventSevenfoldContestMs 60000): **needs build.** The rule exists in
  ro_game::event::sevenfold::slot but is not wired (as Sevenfold itself isn't); RE A7 already gave the slot
  areas. Build task.
- **P11-111** assistant stops on Mage Recall: **needs build.** No party Recall-to-town exists in our build;
  nothing to RE on the client — a build feature.
- **P11-113** New Year broken-items pool: **needs build / official.** Guessed values from the official texts
  (patch 17.0.0); the exact pool rules need the official spec; a build task once confirmed.
- **P11-114** showroom purchase/URL: **settled** — the CEF loads external shop.riseonlineworld.com (type 4);
  resolved + the shim now redirects it (re-p11-showroom-url-RESOLVED.md, commit 164aff34c; shim v2.60).
- **P11-115** Sevenfold gate get_info reply: **partly.** The request keys are RE'd (clanname, factionname,
  factioncolortag, firstinterval, secondinterval, thirdinterval; phase-11 batch18g); the **reply event** (likely
  s2c event-action, not proven) and factioncolortag's type/form **need a recording**.
- **P11-116** CDW tax history type values: **settled/partly** — reads done (re-p11-116; all GetStringField,
  type/value/created_at as text, client doesn't label 1/2 — the withdrawal/collection meaning is server-defined).

### Summary of the static block
Settled: P11-012, P11-017(core), P11-019, P11-114, P11-116, + section-A (InitNpcClinet.NpcType, showroom,
meteor/notify). Partly (shape/field RE'd, value/behaviour needs capture or a focused dump): P11-001, P11-009,
P11-010, P11-015(live), P11-016, P11-018, P11-020, P11-021, P11-106, P11-108, P11-115. Needs recording:
P11-002..008, P11-011, P11-013, P11-014, P11-107. Needs build: P11-109, P11-110, P11-111, P11-113.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Batch 4 — recording rows (P11-028..075, 113) + other gaps (P11-089..111): category triage
For recording rows, "shape known" = the client-expected record/params are already in the catalog/kismet, so
we can answer the shape before the capture; only the live VALUES/cadence need the recording.

### Already answered (settled, per their own RE notes)
- **P11-028** RoomType per room — settled (RE dc8327cc3: 3-bit category RoomType).
- **P11-032** lucky-draw join/winners — settled (join={action,id,items}, winners=winnersData[{name,deposit,rewards}]).
- **P11-046** sleeping monster — settled (AI behaviour SleepNpc(12), not replicated; no client record).
- **P11-080** Phase-7 event settings — settled/registered (12 match; Inferno keeps 3000).
- **P11-114** showroom — settled (external shop + shim hosts-routing).

### Needs official recording — SHAPE KNOWN (client record/params catalogued; only live values/cadence missing)
- **P11-037** cape slot s2c 0x29/0x02 (equip slot 22) — shape known; needs a capture of the cape-arrive push.
- **P11-038** whisper s2c — shape known (s2c `chatMessage` type 6 to the target; no sender echo); needs capture.
- **P11-043** action-points-from-kills `SendClientActionPointsChange` — shape known; needs a kill capture.
- **P11-061** 7 combat records (0x25 stun, 0x81 magic_trigger update/clear/execute, SkillCooldownReduceOrAdd,
  ClinetMonsterLocation) — shapes catalogued; need the combat captures.
- **P11-062** item records (ReceiveLoot, MoveItemFailed, ServerPlayerRocoItem) — shapes catalogued; need captures.
- **P11-064** ClinetroomTargetMaster — params catalogued (5f26ae9fd); needs the event capture.
- **P11-067** clan shout keys (ai_hpturn, ai_hpturnmax, respawn_type) — keys known; needs a shout capture.
- **P11-068** LuckyDrawInterplay/Rolling results — shapes known (SSC); need the send-trigger capture.
- **P11-115** Sevenfold get_info — request keys known; reply event + factioncolortag form need a capture.
- **P11-035/0x11 end records, P11-052 death 0x11** — the 0x11 buff-end shape is known; need the death captures.

### Needs official recording — shape NOT fully known (capture needed for shape too)
- **P11-029** market flows, **P11-030** party/trade flows, **P11-031** event-zone wire numbers, **P11-033**
  matrix re-checks, **P11-034** clan bank, **P11-036** HTTP goldens, **P11-039** zone numbers/0x35,
  **P11-040** connection-drop tests, **P11-041** teleport-block buff, **P11-042** SendMyInfo/SendSkillPoint
  trigger, **P11-044** special-box/magic loot, **P11-045** saved-magic recast, **P11-047** placed-actor gate,
  **P11-048** monster-summon list, **P11-049/074** frozen http fixture (source lost → keep), **P11-050**
  running assistant, **P11-051** stale observer info, **P11-053** exchange ResultCode, **P11-054** dungeon
  levels (15000/15500), **P11-055** king/castle, **P11-056** costume rune, **P11-057** fishing rod slot,
  **P11-058** AntiCheatMessageToClient cadence, **P11-059** stat calls, **P11-060** Task-28b list, **P11-063**
  zone 0x35/exile gate, **P11-065** GM party, **P11-066** MulticastAgreeReSpawmEmit, **P11-069** chat item-link,
  **P11-070** snowman cast window, **P11-071** DV spawns, **P11-072** PawnAtack rows, **P11-073** ServerHideArmor,
  **P11-075** awake-xp/level-cap, **P11-113** New Year pool. → **all needs official recording.**

### Other gaps — mostly build/test/server (an RE fact rarely unblocks these)
- **needs build**: P11-089 (play fixes replay), P11-090 (unplayed play rows), P11-091 (unhandled clan socket
  events), P11-093 (ChangeDamageOverride switch), P11-094 (dungeon progress records), P11-095/096/097/098/099
  (Phase-8 test/review/load-tool tasks), P11-100 (castle-war director), P11-101 (Five-Clan crystal rules),
  P11-104 (castle tax share), P11-109/110/111 (Dragon's-Lair doors / Sevenfold slot / Mage-Recall assistant).
- **P11-092** gate GUID resolution: **partly** — an RE/data task (verify every 2026-12-23 gate GUID resolves;
  log unknowns); the offline level-actors have the gate GUIDs, so this is a build+data check, not a capture.
- **P11-102/103** byte-window goldens / BP_NPC property converter: **needs official recording** (byte goldens).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Batch 5 — focused BP dumps on the "partly" rows (per-row)
- **P11-106** faction/nation change (K411: server closes the session): **settled — the client does NOT close
  the session or go to login itself.** Handler = `SocialSystemComponent_C.OnCharacterNationChangeResult(
  iResultCode:Int, NewCharacterNation, NewCharacterRace, NewCharacterClass, UsedCouponSlot:Int)` →
  ExecuteUbergraph → a local `NationChangeTest` block only. The entire SocialSystemComponent ubergraph has
  **no `OpenLevel` / `QuitGame` / `ClientTravel` / `ClientReturnToMainMenu` / `RestartLevel`** call — so on
  code 0 the client just updates locally and **waits for the server to close the connection** (returning to
  login via the normal disconnect path). This matches K411 (server closes the session); our 5 s delay is a
  server-side timing choice, not something the client requires or triggers. No client-side self-navigation.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
- **P11-108** clan warehouse "Item slot +N" (K415 max(N,6), guessed): **needs official / server-side — the
  client cannot settle it.** The `ClanWareHouse` widget just renders the warehouse inventory the server sends
  (a BagsListDb-style sync); its ubergraph slot math is grid indexing (Add/Subtract, 0/1/4), with **no base-6
  constant and no Max/Min** computing a slot count. There is **no clan-building / warehouse-slot table in the
  client DB-PAK** either. So whether a building's "+N" is additive to a base of 6 or is the total is decided
  **server-side** and is not visible in the client — K415's `max(N,6)` stays a server choice; confirming it
  needs the official clan-building effect spec or a recording of a warehouse with a building bonus active.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
- **P11-020** DV-centre ROW-Assistant start check: **settled — no client-side area/zone gate; the refusal is
  left to the server.** The start path is `CharacterHelperComponent.StartHelperBP`/`OnStartHelper` (→ ubergraph)
  driven by the `WBP_RowaPanel` UI. Neither carries any `Zone`/`Area`/`Radius`/`Distance`/`Overlap`/`SafeTown`/
  region check before the start (WBP_RowaPanel's only "owning"-match was GetOwningPlayer, not a geofence). So
  the client sends the start unconditionally and the DV-centre refusal is enforced **server-side** — the client
  does not pre-check a volume/area/radius.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
- **P11-021** PunishmentDetails.PunishmentParameters reader (low): **partly (low).** The field is now pinned:
  `struct PunishmentDetails { EPunishmentGroups PunishmentGroup@0x0; EPunishmentTypes PunishmentType@0x1;
  int PunishmentStartAt@0x4; int PunishmentEndAt@0x8; bool AffectIP@0xC; bool AffectHardware@0xD;
  FString PunishmentParameters@0x10 }` (size 0x20), carried per entry in `PlayerPunishmentArray` (the login
  punishment record). So PunishmentParameters is a **per-punishment extra-parameter string** keyed by
  PunishmentType. **Open:** which native consumes it + the expected format — it is read by offset
  (array_base + idx*0x20 + 0x10) with no string anchor, so finding the specific PunishmentType that parses it
  needs a native trace of the punishment-apply path; low priority (we send it empty and the client tolerates
  that for the common types). **needs live/native trace** to finish.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
- **P11-018** clan result codes: **partly — shapes settled; code *values* are server-defined / need a
  recording.** `OnClanNameChangeResult(iResultCode:Int, NewClanName:Str, UsedCouponSlot:Int)` and
  `OnUpdateClanNoticeError(errCode:Byte)` both just forward iResultCode/errCode into the ubergraph; there is
  **no readable per-code→text switch** in the kismet (the messages come via localization StringTable keys /
  a generic display, not literals), so the specific meaning of each iResultCode/errCode value is defined
  server-side. Finishing it needs the server's code enumeration or a recording that shows each code's message.
- **P11-016** magic_trigger clear/exec type: **settled (as far as the client goes).** Re-confirmed: no
  `EMagicTriggerExecutionTypes` enum exists (only `EMagicTriggerBaseType` for the `BaseType` column);
  `ExecuteType`/`ChargeType` are plain ints from MAGIC_TRIGGER (ExecuteType sample 100). So s2c 0x81's
  `trigger_clear_type`/`trigger_exec_type` carry int type codes, not a named execution enum — the only thing
  a recording would add is which 0x81 field byte maps to which column (not an enum question).
- **P11-009** FText in kick/loot records: **at RE limit — needs a recording.** Confirmed the three records each
  take exactly one FText (`ClientWasKicked(Text)`, `ClientReturnToMainMenuWithTextReason(Text)`, `LootError(Text)`);
  the only open part is the on-wire FText serialization form (R-PROTO-1), which is a capture, not a BP fact.
- **P11-010** river fishing: **at RE limit — s2c shape settled, c2s + meaning need a recording.** The client
  receive is `OnPossesRiverMessage(MessageRiver:Str)` (sibling `OnPossesFishMessage(MessageFish:Str)`) — a
  single FString. The c2s `Server_PossesRiverSlot` and the gameplay meaning (slot semantics) are new in 17.0.1,
  never captured → needs a recording.
- **P11-115** Sevenfold get_info: **at RE limit — request keys settled, reply event needs a recording.** The
  request keys (clanname, factionname, factioncolortag, firstinterval, secondinterval, thirdinterval) are RE'd;
  the reply's Socket.IO event name (likely s2c event-action) and factioncolortag's type/form need a capture.

### Batch-5 summary (the nine "partly" rows)
Settled by BP dump: **P11-106** (client doesn't self-navigate on nation change; server closes — matches K411),
**P11-020** (no client area/zone gate; DV-centre refusal is server-side), **P11-016** (no execution enum).
Resolved to "server-side, not client-confirmable": **P11-108** (warehouse slots server-granted; K415 max(N,6)
is a server choice), **P11-018** (clan code *values* server-defined). At RE limit, remaining piece needs a
recording: **P11-009, P11-010, P11-115**. Needs a native by-offset trace (low): **P11-021** (field pinned).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Batch 6 (BATCH22 follow-ups)
- **P11-001** GetOppositeQuestedSkillBySkillNum (FUN_1457d9450): **settled** — full 72-pair symmetric table
  committed separately (re-p11-001-skilltransfer-pairs.md).
- **P11-091** item-recovery reply key: **settled.** The item-recovery widget (`Item-recovery_C`) reads the
  reply as **`results[]`** (GetObjectArrayField), each entry with: **`itemId`** (number), **`amount`** (string),
  **`buy_price`** (number), **`type`** (string), **`buy_index`** (number), **`buy_id`** (string),
  **`is_claimed`** (number). The recovery cost — the "item-recovery points" the client shows/charges per entry
  — is **`buy_price`** (number). There is no separate top-level points-balance key in the reply reads; the
  per-item cost is `buy_price`, the item is `itemId`, quantity `amount`, and `is_claimed` flags an
  already-recovered row. (The client sends `item-recovery {action:list}`; our server ignores it, so to answer
  it we return `results[]` with those keys.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
- **P11-018 (BATCH22 re-check)** clan rename code 1 vs 3: **not settleable offline — needs the locres or a
  recording.** The request/display widget is `WBP_MasterHLM` (owns btnClanNameChange). Its ubergraph DOES
  switch the clan-name-change result on a code with int consts **0,1,2,3,4,5** (so there are up to 6 result
  codes — more than the 1/3 we assumed), but **every per-code message is a pure localization-table reference**
  with NO inline SourceString or readable Key in the bytecode (0 clan-ish TextConst blocks), and the
  SocialSystemComponent handler has no per-code switch at all. So the client maps each code to a localized
  string, but which code → which text (our 1=length/3=taken vs the reverse) **cannot be read from the BP** —
  it needs the resolved GamePlayLocalization locres (not extracted here) or a recording that shows each code's
  on-screen message. Structural note: there are ~6 codes, so treating only 1 and 3 is incomplete regardless.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
