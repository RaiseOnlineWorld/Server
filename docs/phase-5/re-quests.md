# Phase 5 — quests & NPC dialogue (full per-record pass)

Static kismet (`zendecoded/Content/MMO`) + native map + a Ghidra decompile — the quest **system structure and every record to param/field-name level** (full pass; the sections 1–5 below are the original foundational overview, the "Full per-record pass" section is the depth). Remaining byte-offset internals of two structs are flagged. No PII, no official address. The quest RPCs live on **`MMOPlayerCharacter`** (not the controller); the controller holds the **dynamic/random** quest layer. Data = `QUEST_MANAGER` (671 rows) + the `Content/MMO/Quests/**` assets + `ConvertQuestDbStruct`.

## Records (direction + UE reliability from the function flags)

| Phase | Record | Dir | Notes |
|---|---|---|---|
| Accept | **`AcceptQuest`** (E2) | c2s, Server Reliable | request to accept; local success path `Quest Accept Succes` (E150). |
| Accept | **`GetServerQuest`** (E63) / **`ServerGiveQuest`** (E185) | c2s, Server Reliable | fetch/give a quest from the server. |
| Accept echo | **`ClinetNewAcceptQuest`** (E36), **`ClinetCoplateAcceptQuest`** (E33), **`ClinetGiveQuest`** (E34) | s2c, Client Reliable | server confirms the accept and hands the quest to the client log. |
| Progress | **`OnSendClinetUpdateQuestTask`** (E135, Event) + **`ClinetUpdateAcceptedQuest`** (E41) | s2c | task counter updates (kill / collect / talk / skill-quest). The task-type encoding inside is not yet decoded (see gaps). |
| Turn-in | **`TurnInQuest`** (E206) | c2s, Server Reliable | hand in; local success `Quest Turn Is Succes` (E152). |
| Turn-in echo | **`UpdateCompletedQuestInfo`** (E212), **`UpdateAcceptedCompletedQuests`** (E209) | s2c, Client (Reliable) | mark completed / refresh the accepted+completed sets. |
| Teleport | **`Server_TeleportQuestSlot`** (E183) | c2s, Server | the quest teleport (jump to a quest objective/NPC). |
| Random / dynamic | **`AcceptRandomizeQuestPool`** (E3), **`CompleteRandomizeQuestPool`** (E42), **`Get Randomize Quest with Pool Data`** (E57), **`RandomizeQuestAccept_Client`** (E155, s2c), **`TestRandomizeQuestPool`** (E198, c2s SR) | mixed | the random/rotating quest pool (the "spin"). Controller side: `AddAcceptedQuestDynamic`, `DynamicQuestEvent_Client`/`_Server`, `Get Quest Asset for Dynamic System`, `OnGetRandomDynamicQuest` (Event), `OnCanSpinRandomDynamicQuestStatus` (Event). |

**Local predicates / helpers (no wire):** `HasQuest` (E71), `HasFinishQuest` (E69), `Has Finish Quest Lock` (E68), `IsAcceptQuest` (E76), `GetStatusQuestUI` (E66), `ScanCompletedQuestsTime` (E171), `IsHourlyQuestsAndTurnableQuest` (E79), `Get Quest Max Num by Index` (E56), `ConvertQuestDbStruct` (E43, DB-struct → client struct).

**UI:** `WBP_QuestListMain` (the quest log), `WBP_QuestDetails`, `WBP_QuestButton`, `WBP_QuestPopap`, `WBP_QuestNeedItemText`; world markers `QuestPoint` / `QuestRegionLocation`.

## Flow (foundational)
1. **Accept:** talk to NPC → quest offered (from `QUEST_MANAGER`/`Quests/` data) → `AcceptQuest` (c2s) → server → `ClinetNewAcceptQuest`/`ClinetCoplateAcceptQuest`/`ClinetGiveQuest` (s2c) add it to the log; local `Quest Accept Succes`.
2. **Progress:** as the player kills/collects/talks, the server sends `OnSendClinetUpdateQuestTask` / `ClinetUpdateAcceptedQuest` to bump the task counters.
3. **Turn-in:** at the NPC → `TurnInQuest` (c2s) → `UpdateCompletedQuestInfo`/`UpdateAcceptedCompletedQuests` (s2c) + `Quest Turn Is Succes`; reward granted server-side.
4. **Teleport:** `Server_TeleportQuestSlot` jumps to the objective.
5. **Random/dynamic:** a separate pool system (spin → `OnGetRandomDynamicQuest` → `AcceptRandomizeQuestPool`/`RandomizeQuestAccept_Client`).

## Where texts / conditions / rewards live
- **`QUEST_MANAGER`** (671 rows, extracted — see the project data memo) + the per-quest `Content/MMO/Quests/**` assets hold the quest text, objectives/conditions and rewards. `ConvertQuestDbStruct` maps the server/DB quest struct to the client struct the UI reads.
- Quests were extracted live (90 `UQuest` + NPC map) and offline (CUE4Parse 727+140) per the SQLite-RAM memo.

## Full per-record pass (2026-12-21)

Param lists are from each record's BP preamble; native addresses from `data/ufunction-native-map.json`; the task wire from a Ghidra decompile. **Direction/reliability** from the UFunction flags (0x200000 Server, 0x1000000 Client, 0x80 Reliable, 0x800 Event). Struct field **byte offsets** still need a live `read_class` of the quest structs or a capture (game was closed at write time) — flagged per record; the *field set* and *shape* below are confirmed.

### c2s (on `MMOPlayerCharacter`, Server Reliable)

| Record | Params (names confirmed) | Meaning / shape | Server checks implied | Answer (s2c) |
|---|---|---|---|---|
| **`AcceptQuest`** (E2) | `(Quest, QuestNpc)` | `Quest` = the quest (id/struct from `QUEST_MANAGER`); `QuestNpc` = the giver NPC ref | NPC offers this quest & in range; player meets prereqs (level, prior-quest chain via `HasFinishQuest`), not already accepted (`IsAcceptQuest`) or completed (`HasFinishQuest`), log not full (`Get Quest Max Num by Index`) | `ClinetNewAcceptQuest` / `ClinetGiveQuest` / `ClinetCoplateAcceptQuest` |
| **`ServerGiveQuest`** (E185) | `(Quest)` | scripted grant of a quest (no NPC) | server decides (event/chain grant) | `ClinetGiveQuest` |
| **`GetServerQuest`** (E63) | *(none in preamble)* | fetch/refresh the player's quests from the server | — | the accept/update echoes |
| **`TurnInQuest`** (E206) | `(Quest, RewardIndex, QuestNpc, IsRemote)` | `RewardIndex` = chosen reward option; `IsRemote` = remote hand-in (no NPC proximity) | `QuestSubsystem.PlayerCanTurnInQuest` @0x1455E5C40 (all tasks done) + `HasTurnInQuest` @0x1455E0700; at `QuestNpc` unless `IsRemote`; `RewardIndex` valid for the quest | `UpdateCompletedQuestInfo` / `UpdateAcceptedCompletedQuests` + server-side reward grant |
| **`Server_TeleportQuestSlot`** (E183) | `(QuestData, QuestIndex, MonsterId)` | teleport to the quest objective; `MonsterId` = the target mob of that slot | quest accepted; teleport allowed (zone/cost); the slot/monster belongs to the quest | pawn move + the normal teleport records |

### s2c (Client Reliable unless noted)

| Record | Params | Meaning |
|---|---|---|
| **`ClinetNewAcceptQuest`** (E36) | `(NewQuestDurum)` | the newly-accepted quest **state struct** ("Durum" = state: quest id + per-task counters) added to the log |
| **`ClinetGiveQuest`** (E34) | `(Index)` | quest `Index` handed to the client log |
| **`ClinetCoplateAcceptQuest`** (E33) | `(Index)` | accept-complete by `Index` |
| **`ClinetUpdateAcceptedQuest`** (E41) | `(Index, NewQuestDurum)` | replace one accepted quest's state at `Index` with `NewQuestDurum` |
| **`OnSendClinetUpdateQuestTask`** (E135, Event) | native `SendClinetUpdateQuestTask(int questIndex, QuestTaskStatus)` @0x14555DA30 | task-counter update. The native exec-thunk reads an **int `questIndex`** + a **`QuestTaskStatus` struct ≈ 164 bytes** (stack block −0xb8…−0x14), then calls the real send via vtable `+0xE30`. |
| **`UpdateCompletedQuestInfo`** (E212) | `(CompletedQuestsData)` | the completed-quest set (array) |
| **`UpdateAcceptedCompletedQuests`** (E209) | — | refresh both the accepted and completed sets |

### Task types (what the ≈164 B `QuestTaskStatus` discriminates)

Kill tasks have dedicated native builders — **`MMOUtility.MakeKillQuestTaskStatusCPP`** @0x14554DAD0 and **`GetQuestTaskKillMaxNumByIndexCPP`** @0x1455342C0 (kill-count max per task index) — so a **kill** task is a distinct encoded type carrying {monster id, current, max}. **Collect / talk / skill-quest** tasks share the same `QuestTaskStatus` with a different type discriminator + target id. The exact discriminator byte + per-type fields are inside the ≈164 B struct (flagged — live `read_class` of `QuestTaskStatus` / a capture).

### Client-side predicates & native helpers (the "answers" the client computes)

- `Quest.IsAcceptQuestLocalPlayer` @0x1455E0810 — is the quest accepted by the local player.
- `QuestSubsystem.PlayerCanTurnInQuest` @0x1455E5C40 / `HasTurnInQuest` @0x1455E0700 — turn-in gating.
- `QuestSubsystem.NotifyQuestTaskUpdated` @0x1455E5210 — fires the UI refresh on a task update.
- `MMO_Native_Player.CompleteQuestTaskRemote` @0x14497B650 — complete a task remotely (the `IsRemote` path).
- `MMO_Native_Player.ClearCompletedQuests` @0x14550E3E0 — clears the completed set (e.g. on reset).
- Local BP predicates (no wire): `HasQuest` (E71), `HasFinishQuest` (E69), `Has Finish Quest Lock` (E68), `IsAcceptQuest` (E76), `GetStatusQuestUI` (E66), `ScanCompletedQuestsTime` (E171), `IsHourlyQuestsAndTurnableQuest` (E79), `Get Quest Max Num by Index` (E56), `ConvertQuestDbStruct` (E43).

### Resolved gaps
- **Abandon/cancel:** confirmed **no `AbandonQuest`/`CancelQuest`/`DeleteQuest` RPC** anywhere in `MMOPlayerCharacter` — quest abandon is **not a client feature** (no record). `ClearCompletedQuests` is a reset of the *completed* set, not an abandon of an accepted one.
- **Per-record params:** all resolved to field-name level (tables above); the task wire is `(int index, ~164 B QuestTaskStatus)`.

### Resolved 2026-12-22 — `QuestTaskStatus` layout + wire shape
- **`QuestTaskStatus` field offsets decoded** (Ghidra, `docs/phase-4/re-quest-awake-structs.md`): from `MakeKillQuestTaskStatusCPP` @0x14554DAD0 copying the built struct field-by-field — **26×int32 @0x08–0x6c**, int64 @0x70, int64 @0x78, int32 @0x80, int64 @0x88, int64 @0x90, int32 @0x98, byte @0x9c; size ≈ **0xA0 (160 B)** (the first 8 B are a header/first field not copied). A **kill** task status is built from `(questId, questInfo, int, int)`.
- **Wire shape confirmed:** `SendClinetUpdateQuestTask` sends **`int questId` + the `QuestTaskStatus` struct** (both an int id AND the struct), not an int alone. So `Quest` on the task-update wire = int id + struct.
- **`NewQuestDurum`**: not a reflectable UObject/struct in the build (only `QuestDurumImage` UI); it is the quest-state param name — the per-quest state carried in `ClinetNewAcceptQuest`/`ClinetUpdateAcceptedQuest` (quest id + per-task counters); its offsets ride the same quest-state struct.

### Still open (server side)
- **Collection race** (shared collectible objective concurrency) — server-side rule, not in the client.
- **Which `QUEST_MANAGER` rows are not in our snapshot** — data-pass cross-check (row count vs loaded set).

## Q1 — quest slot button: AUTO-WALK vs TELEPORT (static, 2026-12-22)
Owned by `Blueprints/UserInterface/widgetsDialog/Quest_Dialog` (the only UI referencing `Server_TeleportQuestSlot`; the Emre/QuestWindow widgets only drive the minimap). The dialog has **two buttons + OK**, and this is the "walk vs teleport" answer — **both affordances exist, selected by tab + OK** (`okBtn` → `SwitchInteger(self.Type)`):
- **`Quest_DialogBtn` (Type 0) = client-side AUTO-WALK** (what the user remembers): `QuestLocation(IsIndex,ItemID,MonsterID)` via `GameFunctionLibrary.GetMonsterSlotLocation` → if `ReturnActorTag` non-empty, spawn a **`QuestRegionLocation_C`** actor with `GotoActorTag=ReturnActorTag[0]` (the character auto-runs/pathfinds there); else `ClinetMonsterLocation(0, location)` (minimap marker only). **Never touches `slot_teleport_*`.**
- **`Walk_dialogBtn` (Type 1) = SLOT-TELEPORT** (its on-screen text is set to **"Teleport (Coin)"** if `SlotTeleportCostPrice>0` else **"Teleport (Item)"**; shown only when `IsTeleportableSlotQuest`). Client gate: ITEM mode (`SlotTeleportItemNum>0`) → `CheckExistItem(SlotTeleportItemNum,1)` else warn; COIN mode (`SlotTeleportCostPrice>0`) → `hasCoinsString(...)` else warn; on pass → `MMOPlayerCharacter.Server_TeleportQuestSlot(OwnerQuest, IsIndex, MonsterID)`.

**Server body `Quest Slot Teleportation` (MMOPlayerCharacter_C E151, real BP):** reject if `Now() < dtTeleportQuestCooldown` (msg "...wait for {CooldownSecond} sec."); `GetMonsterSlotLocation(slotNames,self,self)`; if `SlotTeleportCostPrice>0` → `GoldLoseBP(Int64(price), 15, true, '')` (charge coin, reason 15); if `SlotTeleportItemNum>0` → `RobItemItemID(SlotTeleportItemNum,1,true,true,2)` (consume item); **`UpdateRandomPosition(location, 5.0)` = the actual TELEPORT** (hard position set + 5-unit spread, NOT pathfinding); then `dtTeleportQuestCooldown = Now() + FromSeconds(SlotTeleportAddCooldown)`.
**Cooldown UNIT = SECONDS** (`FromSeconds`, corroborated by the "{CooldownSecond} sec" message + `GetTotalSeconds`): `slot_teleport_add_cooldown=30` → **30 seconds**. All of Q1 is real BP (no Ghidra needed).

### Q1 read again in the bytecode (Phase 5 Task 18, 2026-12-22)

Read in the cooked blueprints of build 2026-12-04 (`Quest_Dialog`, `MMOPlayerCharacter` E151 `Quest Slot Teleportation`, `GameFunctionLibrary` E9 `GetMonsterSlotLocation`). It confirms Q1 and adds:

- **The labels** are "Walk", "Teleport (Item)" and "Teleport (Coins)". The item 910352000 says the same: "Instantly teleports you to the nearest location of quest-related monsters." The second button is a teleport, and the first one sends nothing.
- **Bring quests have the button too.** When `MonsterId` is not above 0, or `KillTasks` has no `QuestIndex`, the body reads `BringTasks[QuestIndex].SlotName`. Of the 378 quests with the button 110 bring items.
- **Which slot:** the nearest actor of class `BP_SpawnerSlot_C` in the level whose `SlotName` is in the task's list, by 3D distance from the player, below a start value of 1,000,000 cm. So the names are slot names, no longer a guess: every name that exists in a level belongs to that class.
- **No slot found:** the body ends. Nothing is taken, no text.
- **Order:** cooldown, button, names, coins, slot, coins taken (`GoldLoseBP` reason 15), item taken (`RobItemItemID` reason 2), position, cooldown set.
- **The wait text:** "You have teleported to different area recently. Please wait for {CooldownSecond} sec.", whole seconds cut off, `ClinetWriteLogFromServer(16, text, 2, false, 0)`.
- **How far the data reaches:** for 309 of the 378 quests at least one task has a slot in a level of the build; for 69 none (gap G-P5-05).
- **The name of a slot** (read 2026-12-22 in the same build; every instruction decoded). `GetMonsterSlotLocation` hands the actor's `SlotName` to `FidTxtArray`, which turns both texts into strings and compares them with `EqualEqual_StrStr`: letter by letter, upper and lower case apart (`FCString::Strcmp` in the engine source). **The actor's own name is never looked at.** One place in `BP_SpawnerSlot_C` copies the actor's name into `SlotName`: the event `SaveDb`, a tool of the level editor. Neither `ReceiveBeginPlay` nor the construction script does it, so in the game the stored name counts. Not read: whether anything calls `SaveDb` in a running game, and the functions of build 2026-12-17.
- **So a wrong name in the data finds nothing on the official server either.** Eight wheel quests (4 and 10, both nations, solo and party) name `Tyrant_0`, `Tyrant2_1` to `Tyrant5_4`, which are actor names of Tyrant slots in Death Valley. They have no teleport button (`IsTeleportableSlotQuest` false), and their target is Manti Claw (61001), not the Tyrant. Lepicorn Threat names one actor name (`Lepicorn7`) among twelve; the other eleven are found.

## Q6 — quest wire structs field-by-field (static, 2026-12-22)
**`QuestStatusCPP`** (the top-level wire struct for every quest-state RPC, `udp.md:1804`): `{ Quest: object ref (UQuest*), TaskProgress: QuestTaskStatus }`.
**`QuestTaskStatus`** (33 members, size **0xA0/160 B**; SDK names `udp.md:1813` + Ghidra offsets `MakeKillQuestTaskStatusCPP @0x14554DAD0`; an 8-byte header precedes `completed`):
| off | field | type |
|---|---|---|
| +0x08 | `completed` | i32 (0 accepted / 1 completed) |
| +0x0c..+0x1c | `task1..task5` | 5× i32 (kill/collect counters) |
| +0x20..+0x30 | `task1_mg_sh..task5_mg_sh` | 5× i32 |
| +0x34..+0x44 | `task1_mg_st..task5_mg_st` | 5× i32 |
| +0x48..+0x58 | `task1_rg_ar..task5_rg_ar` | 5× i32 |
| +0x5c..+0x6c | `task1_rg_as..task5_rg_as` | 5× i32 |
| +0x70 | `AccepDate` | FDateTime (int64 ticks) |
| +0x78 | `ComplateDate` | FDateTime |
| +0x80 | `Count` | i32 |
| +0x88 | `RepeatableDate` | FDateTime |
| +0x90 | `QuestExpirationDate` | FDateTime |
| +0x98 | `QuestHash` | i32 |
| +0x9c | `QuestGroup` | u8 |
(= the 26×i32 block @0x08-0x6c + 2 FDateTime + i32 Count + 2 FDateTime + i32 QuestHash + u8 QuestGroup; matches the `QuestTaskStatus{0×26, DateTime, DateTime, 0, DateTime, DateTime, 0, 0}` literal in `Update Kill Quest Player`. The five task rows each carry 5 sub-counters: `mg_sh`/`mg_st` = monster-group show/start, `rg_ar`/`rg_as` = region arrive/assist — the per-task-kind progress slots.)
**`NewQuestDurum`** is NOT a distinct struct — it is only an RPC **param name** ("Durum"=state); its wire form **= `QuestStatusCPP`**. **`CompletedQuests`/`CompletedQuestsData`** = `array<QuestStatusCPP>`.
Carriers: `SendClinetUpdateQuestTask`(idx135: `Index:i32` + `QuestStatusCPP`), `ClinetNewAcceptQuest(QuestStatusCPP)`, `ClinetUpdateAcceptedQuest`(idx201: `Index:i32` + `QuestStatusCPP`), `UpdateAcceptedCompletedQuests`(idx254: `array<QuestStatusCPP> Accepted` + `array<QuestStatusCPP> Completed`), `UpdateCompletedQuestInfo`(idx255: `array<QuestStatusCPP>`, reflected guessed).

## Q2 — quest progress by task kind + the predicate bodies (static, 2026-12-22)
**Where they live:** the predicates are **real BP bodies on `MMOPlayerCharacter_C`**; the `Quest.*` methods have no `.uasset` → `Quest` is a **native `UQuest`** and its methods are **native (Ghidra)**. `AcceptQuest`/`TurnInQuest` are thin stubs into the ubergraph (§re-mount-pet §19).

**Sub-counter correction:** each task slot has **FOUR** sub-counters, not three — `taskN_mg_sh`, `taskN_mg_st` (**mg = monster-group**: group show/start) and `taskN_rg_ar`, `taskN_rg_as` (**rg = region**: region arrive/arrive-state). So QuestTaskStatus = `completed` + `task1..5` + (5×4 sub) = 26 i32 @0x08-0x6c, then the dates (matches Q6). BP only zero-inits/copies them; **the native kill path rebuilds the whole struct** (`MakeKillQuestTaskStatusCPP @0x14554DAD0`) — the actual tallying is native. (Exact mg/rg gloss pending a Ghidra read of MakeKillQuestTaskStatusCPP / `GetQuestTaskKillMaxNumByIndexCPP @0x1455342C0`.)

**Progress by kind:**
- **KILL** → `Update Kill Quest Player` (E208, real BP): loops AcceptedQuests × `Quest.KillTasks` (≤5 slots; honours `Quest.IsParty`), matches killed mob `Nation == KillTask.CharacterToKillID`, compares `GetQuestTaskKillMaxNumByIndexCPP(idx,TaskProgress,self)` vs required `GetQuestNumberOfKills(killTask, job, wpnL, wpnR)`; if below, **rebuilds TaskProgress natively** (`MakeKillQuestTaskStatusCPP`) + Array_Set + RefresQuest=true. BP orchestrates match/compare; increment is native.
- **GATHER/collect** → `UpdateCollectTaskProgress` (E211) is a one-liner → `UpdateAcceptedCompletedQuests(...)` (s2c refresh). **Server-driven; no client counter math.**
- **REGION** → no BP raiser; the `*_rg_ar/_rg_as` sub-slots are written natively/server-side.
- **BRING** → not a counter: handled at accept + turn-in via inventory (below). Items in `Quest.BringTasks`.
- All surface via s2c `OnSendClinetUpdateQuestTask`(135)/`ClinetUpdateAcceptedQuest`(201) → native `GetQuestSubsystem().NotifyQuestTaskUpdated`.

**Bodies (real BP):**
- **`QuestAcceptSucces` (E150):** if `len(BringTasks)>0` → `GetEmptyInventorySlotCount()`; 0 → `InventoryFullError('Inventory  Full')`, else if `TaskLengt>EmtySlot` → `InventoryFullError('Inventory Emty Slot Min '+N)`; else per bring-task, if `HasItem(id)==0` → `GiveItemCPPNewWithLog(... AmountToBring, id ...)` — **hands the player the bring items on accept** (if not already held).
- **`QuestTurnIsSucces` (E152):** `IsHourlyQuestsAndTurnableQuest` gate; no objectives → true; each KillTask requires progress ≥ required; each BringTask requires `HasItem(id) ≥ AmountToBring` (else fail) and pushes it to `RobItemList` (consumed server-side on hand-in).
- **`IsAcceptQuest` (E76)** = the **eligibility/level check** (not "already accepted"): `Quest.IsQuestLevel(self, out err, CheckOptions{Disable,Nation,Level,GearScore,ActionPoints,Premium,Equipment,BattlePointMonthly = all true})` → on fail prints "Quest Not Available {EHasQuestLevelErrorCodes}". Logic is native `IsQuestLevel`.
- **`HasQuest` (E71)** = scan AcceptedQuests by object equality → True/Index/FindGuest.
- **`HasFinishQuest` (E69)** = scan CompletedQuests by object; if found & `Quest.Hour>0` (repeatable) & `Now()>RepeatableDate` → returns **false** (cooldown elapsed = available again). Repeat-aware "is it done".
- **`HasFinishQuestLock` (E68)** = scan CompletedQuests by `QuestHash` (int) → the **permanent one-time lock** (ignores repeat timing).
- **`GetQuestProcessDateTime(Quest, mode)` (native):** `(Quest,1)`→QuestExpirationDate, `(Quest,2)`→RepeatableDate, from `Quest.Hour`/`QuestExpirationMinute`.
- **`QuestGiveItemPlayer(RewardIndex, QuestNpc, self, out TurnStatus)→bool` (native):** the authoritative turn-in reward grant + gate; false → "This quest is currently deactivated and cannot be completed."

## Q3 — repeat / count / expiry / accepted-quest cap (static, 2026-12-22)
- **Turn-in completion** (ubergraph, after `QuestGiveItemPlayer`→true): rebuild QuestTaskStatus `completed=1`, copy counters, **`count = old+1`**, `ComplateDate=Now()`, `RepeatableDate=GetQuestProcessDateTime(Quest,2)`, `QuestExpirationDate=GetQuestProcessDateTime(Quest,1)` → `Array_Add` to CompletedQuests. So **`count` = times a repeatable quest was completed**; `RepeatableDate` = next-available (from `Quest.Hour`).
- **Accept init:** `completed=0`, all task/sub = 0, `AccepDate=Now()`, `count=0`, `QuestHash=Quest.QuestHash`, `QuestGroup = IsAccountQuest ? 1 : 2`.
- **`IsHourlyQuestsAndTurnableQuest` (E79):** if `QuestExpirationMinute>0` require `QuestExpirationDate>=Now()` (else expired); if `Hour>0` return `RepeatableDate<=Now()`; else true.
- **`ScanCompletedQuestsTime` (E171):** client GC — for each CompletedQuests entry with `Quest.Hour>0` & `RepeatableDate<=Now()`, Array_Remove (re-acceptable); sets NeedReplicationQuests. So `repeat_hours`/`Hour` drives both HasFinishQuest and this cleanup.
- **Accepted-quest CAP: NONE client-side** — the accept path `Array_Add`s unconditionally; no `Array_Length(AcceptedQuests)` vs any limit anywhere in MMOPlayerCharacter. `Get Quest Max Num by Index` (E56) is a 0-4 switch over task1..5 (the **≤5 task-slots-per-quest** structural cap), not a log cap. **The accepted-quest-count cap is server-enforced.** Client-visible structural caps: **5 task slots/quest, 4 sub-counters per slot**.

## Q4 — party quests (is_party/is_only_solo): kill credit, distance, turn-in (static, 2026-12-22)
**Data:** `UQuest.IsParty` (class default **TRUE**), `IsOnlySolo`; both meaningful only on `quest_system_type=2` (the wheel) — 20 party + 20 solo wheel quests (both guessed in the table; the wheel BP ties them: a party spin yields only an IsParty quest, a solo spin only IsOnlySolo).
**Client `Update Kill Quest Player` (E208) is a DEAD/debug optimistic local path** (no net flag, no caller, leftover PrintString) — in it a party quest counts any kill, a non-party quest only a solo kill. **Authoritative kill credit is the server death funnel** (native `OnDeathNative_Implementation @0x1457A2840`, see [[formulas-progression-loot]] §5.1): per-NPC **`m_sQuestTaskupType`** (`EQuestTaskUpValueTypes`, npc_stat.quest_task_up_type): **0 DefaultTaskUp** → credits the **top damager's (`DamegeHigger`) party**; **1 EveryDamagedUser** → credits **every damager + their in-range party members** (supersedes HDKO "last hitter"). **Share distance: a party member must be alive and within 60.0 of the victim (100.0 in a dungeon room, `CurrentRomType+0xFA4==4`).** PvP anti-farm: 50 consecutive same-player kills (setting @0x14BEEB754) → no reward.
**Turn-in is PER-CHARACTER** — native `QuestSubsystem.PlayerCanTurnInQuest @0x1455E5C40` (all tasks done) + `HasTurnInQuest @0x1455E0700`; must be at `QuestNpc` unless `IsRemote` (=auto-complete). No shared party turn-in; each member who holds + finished the quest turns it in individually. (The exact is_party/is_only_solo gating of task-counting vs the dead client body is the registered gap **G-P5-03**.)
**Q4 pin (from `OnDeathNative @0x1457A2840`, 2026-12-22):** the share-range values are **inline immediates**, compared **linearly (NOT squared)** against `MMONativePlayer_GetActorDistance(param_1, member)` — and **param_1 is the VICTIM** (the dying monster in the monster branch, the dead player in the player branch), so the range is measured **from the victim**, not the killer (corrects my earlier 'killer' wording; matches formulas-progression-loot §2): `iVar13 = 0x3c` (**60**) by default, `iVar13 = 100` only when the subject is class 3 (`+0x2d==3`) AND in a dungeon room (`+0xfa4==4`); a member is skipped if `60 < dist` (or `100 <`) or dead (`vtable+0x20c`). There is **no DAT_ address for 60/100 — they are hardcoded** (the unit is whatever `MMONativePlayer_GetActorDistance` returns; used as a plain threshold, not squared). The **50-same-kill** rule (PvP, player victim): per **killer**, `killer+0x3bd` = last-killed victim id and `killer+0x1dec` = consecutive-same-victim counter; killing the SAME victim id → counter++, a DIFFERENT victim → counter reset to **1**; if `_DAT_14beeb754 != 0 && counter > _DAT_14beeb754` → no reward + `ReachedMaximumPeriodicKillCounter` ("you just reached the limit of killing the same enemy periodically"). So the limit value lives at **`_DAT_14beeb754`** (per-killer, per-specific-victim, reset when you kill a different player).


## Q5 — quest wheel (RandomDynamicQuest) (static, 2026-12-22)
UI **`WBP_FortunelWheel`**. (Do NOT conflate with the separate JSON web gacha `SpinGenericEvent`/SpinSystem.)
- c2s **`MMOPlayerController.Server_GetRandomDynamicQuest(bIsParty, QuestSystemType)`** [native] — from the wheel ubergraph: `bIsParty = ComboBox.GetSelectedIndex()` (party vs solo), `QuestSystemType=2`; **no client cost/spin-count check**.
- gate c2s **`Server_CanSpinRandomDynamicQuest`** [native] → s2c **`OnCanSpinRandomDynamicQuestStatus(QuestSystemType, bIsSuccess)`** (E308) [BP]: `!bIsSuccess` → abort; else open the wheel. **The server decides if a spin is allowed and owns the limit/cost.**
- roll s2c **`OnGetRandomDynamicQuest(bIsParty, QuestSystemType, QuestAssetPtr)`** (E332) [BP]: `QuestAssetPtr.IsQuestLevel(all checks)`; require `IsParty` (party spin) / `IsOnlySolo` (solo spin); then `DynamicQuestEvent_Server/_Client` → `AddAcceptedQuestDynamic` (builds QuestStatusCPP; `QuestExpirationMinute=240` for the 40 wheel quests; QuestGroup=IsAccountQuest?1:2).
- **No reroll/accept choice in the client:** the player picks only the category (party/solo); the server rolls ONE quest; the client validates + auto-registers it. Anti-macro: `ServerRandomMacroCaptcha`/`OnClientRandomMacroCaptchaBP`. The `RandomizeQuestPool` family (`AcceptRandomizeQuestPool`/`CompleteRandomizeQuestPool` empty stubs, `TestRandomizeQuestPool`) is the separate `IsRandomizePoolQuest` system — **unused (flag false in all 727 quests)**. Limit/cost = server-side.

## Q7 — skill quests (static, 2026-12-22)
**Data** (skill_quest.md, 140 `SkillQuest` DataAssets / DT_SkillQuestInfoDB): per skill `SkillId`(magic_id), `QuestNation`, `QuestClassPlayer` (**exact class match**, client 0x1455E19A0), `QuestPlayerLvl` (min level, default 80, client 0x1455E18C0), `GoldReward` = gold **TAKEN** not given (`SkillQuest.QuestRobItem @0x1455CF2F0`), `SecondaryGoldReward`; cost items in content.skill_quest_cost_item (RewardItem=group1, SecondaryRewardItem=group2).
- s2c **`OpenClinetPlayerSkillQuest`** [native] → opens `SkillMenusuUI`/`SkillQuestOpen` with a SkillQuest asset (client-gated by class/level/nation).
- c2s **`MMOPlayerController.NativeServerPlayerSkillQuest(SkillQuest, payType:byte)`** [native] — `payType = 1` (primary: RewardItem g1 + GoldReward) or `2` (secondary: SecondaryRewardItem g2 + SecondaryGoldReward); the widget sends only the asset + tier, the server charges + validates.
- s2c **`ClinetRecvSkillOpen(NewSkillQuest)`** (MMOPlayerCharacter E37, Client Reliable) [BP] → sets `self.SkillQuest` = the unlocked/opened skill set (the login reply carries the opened skills). Carries the SkillQuest object, not a plain int.

## Sub-counter conflict RESOLVED (from the writer body, 2026-12-22)
The kill-task-status **builder** is `MakeKillQuestTaskStatusCPP` exec `@0x14554DAD0` → real worker **`FUN_145747800(out, type:int, taskStatusStruct, filterTarget, quest)`**. It copies the whole 0xA0 `QuestTaskStatus`, then — only if `filterTarget` (param_4) is valid — runs `switch(type)` and **increments exactly ONE int32 field by +1**. The `type → field` map (type = **group×10 + task-slot**, 5 groups × 5 task-slots 0..4):
| type code | field group |
|---|---|
| 0..4 | `task1..task5` (main counter) |
| 0x0a..0x0e (10-14) | `task1..5_rg_ar` |
| 0x14..0x18 (20-24) | `task1..5_rg_as` |
| 0x1e..0x22 (30-34) | `task1..5_mg_st` |
| 0x28..0x2c (40-44) | `task1..5_mg_sh` |
Also sets `QuestHash`=`quest+0x198` and `QuestGroup`=`(quest+0x11a==0)?2:1` (IsAccountQuest; corrected by Phase 5 Task 1 from the instructions at 0x145747978: `cmp [quest+0x11A], 0; sete al; inc al`, so 1 = account, 2 = character). The **getter** is `GetQuestTaskKillMaxNumByIndexCPP` exec `@0x1455342C0` → `func_0x14573D410(type, struct)` returning that field's value; `GetQuestNumberOfKills @0x14573D370` just returns the task struct's stored required count (`param_1[5]`), not a weapon lookup.

**VERDICT on the conflict (class+weapon vs monster-group/region):** the client bodies prove ONLY the mechanics — a **5 task-slots × 5 groups matrix**, `+1` per kill at `field[group×10+slot]`. They do **NOT** prove the semantic of the "group" dimension: the `type` code is computed **server-side** (the client `Update Kill Quest Player` is a dead/debug path, §Q4), so neither "per class+weapon" (the data-table/native-read reading) nor "monster-group/region" (my earlier subagent guess) is proven from the client. **I withdraw the monster-group/region claim as an unverified name-gloss guess; the better-sourced reading is the per-class/weapon one (the kill path feeds `job, ActiveWeaponTypeLeft, ActiveWeaponTypeRight`).** Final semantic needs the server-side `type` computation or a capture; keep sending **0** until then. Proven: FUN_145747800 (writer) + FUN_1455342c0/func_0x14573D410 (reader) + the 5×5 field matrix above.

## R4 — `Index` in SendClinetUpdateQuestTask / ClinetCoplateAcceptQuest (static, 2026-12-22)
`SendClinetUpdateQuestTask` exec `@0x14555DA30` deserializes `(Index:int32, UpdsteQuests:QuestStatusCPP ~0xA0)` → `vtable+0xe30` (the BP event `OnSendClinetUpdateQuestTask` → `ClinetUpdateAcceptedQuest(Index, NewQuestDurum)`), whose BP body does **`Array_Set(self.AcceptedQuests, Index, NewQuestDurum)`**. So **`Index` = the position/slot in `AcceptedQuests` (an array index), NOT a quest id.** `ClinetCoplateAcceptQuest(Index)` likewise indexes `AcceptedQuests` (the just-accepted slot). **Record order after a counted kill:** server rebuilds the TaskProgress (native) then sends `SendClinetUpdateQuestTask(Index, QuestStatusCPP)` to replace `AcceptedQuests[Index]` (one per affected quest). **After a turn-in:** the quest moves — `ClinetUpdateAcceptedQuest`/removal of the accepted slot + add to CompletedQuests (`UpdateAcceptedCompletedQuests` idx254). (Index is an AcceptedQuests slot throughout.)

## R6 — tcp 0x40 rune count + which rune table an item uses (static, 2026-12-22)
**Withdrawn.** 8 and 9 are a minimum upgrade step for a temporary rune slot, and the request has no operation byte: "R6 CORRECTION" below and `re-peer-answers.md`, R6.

`getMaximumUseableRuneCount @0x145582190` (exec) deserializes `(item:InventorySlotInfo, mode:byte)` → `*param_3` = a result code. By item **class (`item+0xdc`)** the max useable rune count is: **class 3 or 5 → 9**; **class 0x21/0x23/0x24/0x26/0x27/0x29 → 8** (the handler returns "can use more" while current rune count < that threshold, via `FUN_14574c970` counting the item's filled `ItemRuinSlot`). The `mode` byte: 0 = query (returns 2 if `item+0x35`∈{3,4} else 1), 1 = add/socket check (item type `+0x34` must pass bitmask `0x40100401>>(b+0x2e)` then the class-threshold compare), 2 = (item+0x34==0xAC → 4). The item's rune TABLE is selected by `item+0x34` (type) + `item+0x35` + `item+0xdc` (class). See [[re-sets-runes]] for the 0x40 socket op `SendRuneSystem_0x40(op, slot, selector)`; **which stones clear a slot** is the op-byte path in that handler (a clear/unsocket op) — the stone→effect map is the `ERuinType` of the socketed `RuinSlotDetails` (clearing writes `isSlotEmpty`).

## R12 — disabled quest-hash list @0x14C33F8E8 (static, 2026-12-22)
`0x14C33F8E8` is the **disabled-quest-hash list**, READ by three quest-gate checks (`FUN_1455cda00`, `FUN_1455e7060`, `FUN_14570b760` — they test a quest's `QuestHash` against the list before accept/show). **No direct store xref writes it** (all 6 xrefs are READ) → it is **bulk-loaded** (memcpy/array-fill from an s2c admin/config packet), not filled by an inline setter. The writer/packet that populates it needs a capture or the bulk-load trace → **close as needs-a-capture for the fill source**; the readers (the gate) are identified.

## R7 — gathering node (static Ghidra, 2026-12-22)
**Gather-attempt handler `FUN_145674780`** (NativeObjeActor can-possess/start-gather; writes `param_3` = the gather result incl. DropTime `+0xf` and XP `+0xe`):
- **Duration (gather time)** = `param_3[0xf]` (= "DropTime"), computed per-node from the node's base drop time × bonuses, two models by `_DAT_14beeb794`: **1 = additive** (class bonus `func_0x14558b5b0`, skill bonus `GetCraftSpeedBonus`, external `FUN_1457c84d0(7,0x28)`, premium `FUN_14578cd20(0x10)`, item-speed bonus `piVar16[10]`) via `FUN_145735aa0` ("Gathering(%s) WatchWaitTime"); **2 = subtractive** (base − class% − skill% − prem% − external%); floored at `_DAT_14beeb788`. XP `param_3[0xe]` = node base XP `piVar16[0xe]` + craft-XP bonus (`GetCraftXPBonus`, prem `FUN_14578cd20(0x11)`, guild, external `FUN_1457c84d0(7,0x18)`, item `piVar16[0xb]`).
- **Tools:** the node requires a tool category/count — player tool level `uVar7` (cap 50) vs required `param_1[0x65]` → error **0xd** if too low; tool-type mismatch → error **0x10**; drop-data missing (`piVar16[0x8e]==0`) → error **0x15**. Requirement errors via `FUN_145680930(player, code)`: 0xe busy-state, 0xb, level min/max 0x11/0x12, 0x13/0x14, action-points 0x16/0x17, class 2, inv-full 4, slot 0xc.
- **Cooldowns (all default 0x78 = 120 s, premium-adjustable via `FUN_14578cd20`):** channel-change cooldown (`player+0x14e`; "CanPossesPlayerCooldownProblemChannelChange … wait {CooldownSecond} sec"), TP-skill cooldown (`player+0x14f`; "…ProblemTPSkill"), and **different-profession cooldown** `FUN_1457CB380` (`player+0x1dd8`=last profession, `+0x1de0`=last gather time; wait `sVar3` s, default 120 − external `FUN_1457c84d0(7,0x2a)`; "hasGatheringInvalidCooldownMsgText … wait {DiffSecondCalc} sec to collect in a different profession"; stamps last-profession+time on success).
- **Respawn** of the node itself is the ObjectSpawner/NativeObjeActor spawn side (not in this attempt handler) — the node's drop list is its `ActorDropData` (`piVar16`).
The tool/node base values (tick/respawn/tool ids) are the gathering DATA tables (map_gathering_*) — see the Phase-5 data pass.

## R9 — party-quest gating + m_sQuestTaskupType (data, 2026-12-22)
**m_sQuestTaskupType = 1 (EveryDamagedUser): NO data source in snapshot.** `npc_stat.quest_task_up_type` (`m_sQuestTaskupType`, enum `EQuestTaskUpValueTypes {0 DefaultTaskUp, 1 EveryDamagedUser, 2 _MAX}` — enum verified) is **server-owned, all rows NULL** (not in the 31-column Phase-3 fill rule; client holds no monster value). So there is no list of which monsters are EveryDamagedUser → **needs a capture / the server table.** Semantics (native, [[formulas-progression-loot]] §1.2, actor+0x13A0): 0 → party of `DamegeHigger` (the 60/100 alive-range), 1 → every damager + their in-range party.
**Kill-counting gates (data):** (1) **Zone** — `quest_required_zone` (`Quest.NeedZones[]`, server setting `quest.CheckQuestNeedZone` default true; only 4 rows, zones 5000/7500); (2) **Area region** — `quest.regional_limit` (`EQuestAreaType`, 0=none) ↔ `map_region.quest_area_type` (the `QuestAreaRegion_C` volume the player must stand in; box/spline geometry in map_region); (3) **Hour window** — per kill-task `quest_kill_task`: `is_hour_limited` (`HourLimitlyTask`) + `minimum_hour_limit`/`maximum_hour_limit` (seen 1–6, the Ramadan quests; clock base/inclusivity guessed). `quest.quest_zones` text is DISPLAY-ONLY (not a gate). Target match = the 6 `CharacterToKillID` columns (1=Lunaskar player, 2=Protean player, else npc_id).
**IsParty/IsOnlySolo:** verified booleans (`IsParty` class default **true**, ctor 0x1455B1B60; set true for 20 party wheel quests; `IsOnlySolo` true for 20 solo wheel quests) — **no extra gating column; effect inferred from the name only** (open: whether party-member kills count under IsParty, what IsOnlySolo blocks → observation). IsParty (quest flag) and m_sQuestTaskupType (monster flag) are SEPARATE mechanisms.

## R11 — reward expiration_time unit + give_flag (data, 2026-12-22)
**`expiration_time` unit = dual-encoded relative/absolute, magnitude-switched** (VERIFIED in sibling tables `exchange_reward.item_expiration` + `event_completion_reward.expiration_time`): **0 = never/unlimited; < 10,000,000 = MINUTES after receipt (relative); ≥ 10,000,000 = absolute Unix-seconds.** Quest values (`quest_reward_item.expiration_time`): 1440/4320/10080/43200 — all < 10M → **minutes = 1/3/7/30 days** relative to receipt. (Distinct from `duration`: 0 = take ITEMTABLE.Duration base lifetime; `give_hours` unused=0.)
**`give_flag`** (`ItemFlag` enum, verified): **10 = `ITEM_FLAG_NOT_TRADEMERCHANT`** (no player-trade, no NPC-sell), **21 = `ITEM_FLAG_NOT_TRADEMERCHANTBANK`** (adds no-bank on top of 10); 0 = none. Stamped on the reward item instance at creation (0x1455CDA00) — quest rewards flagged 10/21 are bind-like. (Sealed variants +100: 110/121.)

## R7 (data supplement) — gathering timing tables (data, 2026-12-22)
`map_gathering_node` (3,387 nodes, `NativeObjeActor`): `is_respawn`=true all; **`spawn_time` = respawn after depletion** (10→43200, default 10/60, ~seconds UNRESOLVED); **`turn_item_maximum_count` = gathering turns before depletion** (1–20 normal, 50–92 BOSS); `maximum_player_count` = simultaneous gatherers (1–40). `map_gathering_node_tool`: **`drop_time` = one gathering-turn tick with that tool** (2.0→36.0 s, shorter for better tools; this is `param_3[0xf]` DropTime's base from §R7), `gain_experience` = profession XP/turn (0–4800). Per-node cycle: each turn = `drop_time`, yields for `turn_item_maximum_count` turns, then unavailable `spawn_time`. `map_gathering_node_drop` item list is candidate/display (server rolls from GATHERING_ITEM/GROUP). Units (seconds) UNRESOLVED without a capture.

## Distance unit — CONFIRMED meters (static, 2026-12-22)
`MMONativePlayer_GetActorDistance @0x145608F40` returns `SQRT(dx²+dy²+dz²) × 0.01` — it takes the 3D euclidean distance between the two actors' root locations (UE units = cm) and **multiplies by 0.01, so it returns METERS** (NOT squared). Therefore every threshold compared against it is in **meters**: the quest/exp kill-credit share range `0x3c`=**60 m** (default) / **100 m** (class-3 in a dungeon room `+0xfa4==4`); the NpcItemGet party-coin split range `50.0`=**50 m**; the loot-box/trade ranges elsewhere that use other distance calls stay in their own units. (This settles the Q4/Q9 "60/100 unit" question: meters, linear.)

## R8 — skill transfer result codes + what opens the skill-quest window (static, 2026-12-22)
**R8(a) skill transfer:** c2s `Server_CharacterSkillTransferRequest()` (no params) is sent from real-BP `dialog::JobChange` (`UserInterface/widgetsDialog/dialog`). The result `Client_CharacterSkillTransferRequestResult(iResultCode:i32, ResultSkillQuestArr:i32[])` (SocialSystemNativeComponet idx 7) is handled **entirely native** — exec thunk `0x1455D33A0` → impl **`0x1456C2F10`**: the ONLY hardcoded value is **`iResultCode==0` = SUCCESS → overwrite `MMO_Native_Player.SkillQuest` (+0x29A0) with the returned array** (confirms T34: REPLACE with the list, client uses it); **any non-zero = FAILURE** (array NOT applied, code forwarded to a BP/UI event for the message). There is **NO `ESkillTransfer*` result enum in the client** (only `ELogType::LogTypeSkillTransfer=40`, a server log category) → the specific failure-code meanings are **server/DB-defined, need a capture**.
**R8(b) skill-quest open:** `OpenClinetPlayerSkillQuest(SkillId)` is **native s2c** (no BP owner) — the server's reply to an NPC interact that opens `SkillMenusuUI`/`SkillQuestOpen` (client-gated by class/level/nation; `SkillQuest.IsOpenSkill` @0x1455E17E0). Flow: NPC interact → server pushes `OpenClinetPlayerSkillQuest` → `SkillQuestOpen` widget (real-BP) sends c2s `NativeServerPlayerSkillQuest(SkillQuest, payType)` (**1 = primary RewardItem g1+GoldReward / 2 = secondary**) → server charges/validates → `ClinetRecvSkillOpen(NewSkillQuest)` (real-BP, MMOPlayerCharacter) sets the unlocked skill set. The INITIAL open has no BP sender (server-triggered by the interact).

## R10 — GM quest ops + QuestCancelAndAddLog types (static, 2026-12-22)
**R10(a)** `Server_GmQuestOperation(strPlayerName:FString, OpType:EQuestOperationType)` (SocialSystemNativeComponet idx 121) — sent from the GM panel (WBP_RAP_*, account authority 0); no client operation body (server interprets). **`EQuestOperationType {0 None, 1 UpdateKillCounters, 2 ResetQuests, 3 _MAX}`** (verified dump). `UpdateKillCounters(1)` = force the target's quest kill-counter/task-progress update; `ResetQuests(2)` = reset the target's quests — **both execute native/server** (no `UpdateKillCounters` symbol in any BP).
**R10(b)** `Quest.QuestCancelAndAddLog(type, Player, QuestNpc)` — **native body** on the Quest class; exactly **2 client call sites** in `ExecuteUbergraph_MMOPlayerCharacter`: **type 1 = quest ACCEPTED** (accept path, passes the giver NPC — logs the accept), **type 2 = ABANDON** (abandon path, NPC=None). No type 0/3/complete/expire literal in the client; quest complete/cancel notices use the separate `GetQuestSubsystem().NotifyQuestCompleted/NotifyQuestCancelled` (no type arg). The full `type→ELogType` map is in the native Quest body (it's a general quest-log writer, not cancel-only).

## R6 CORRECTION (2026-12-22) — 8/9 is an upgrade-step cap, not a rune count
My earlier R6 read was wrong (an item has only 4 rune slots, so 8/9 cannot be a rune count). Re-reading the count function **`FUN_14574c970`**: it takes the item's **data/name wide-string** (`param_1+0x10/+0x18`), splits it on delimiters (`FUN_1412fb5d0` with `UNK_14958cb00` / `UNK_148ede568` / for classes 5/0x23/0x26/0x29 also `UNK_148eca234`) and `_wtoi`s a field → returns an integer embedded in the item string. `getMaximumUseableRuneCount @0x145582190` then caps that parsed integer at **9 for item classes 3/5, 8 for classes 0x21/0x23/0x24/0x26/0x27/0x29**. So **8/9 is the item's upgrade/enchant-STEP cap (the "+N" level carried in the item's data string), gating whether a further upgrade/socket operation is allowed — NOT the number of rune slots (which is fixed at 4).** The `mode` byte (0/1/2) selects the operation; return codes 0/1/2/4 are the usability result.
**Rune clear:** per the c2s 0x40 record having **no operation byte** (peer's phase-4/p4-rows analysis), add-vs-clear is **not** an opcode — it is driven by the **stone used** (the record carries item slot + stone slot; the stone's type decides socket vs clear/reset). My earlier `SendRuneSystem_0x40(op, slot, selector)` "op byte" framing is **withdrawn**; the exact clearing-stone id/record is the peer's 0x40 record layout (defer to phase-4/p4-rows). 

## R14 — which NPC opens OpenClinetPlayerSkillQuest + how it names the skill (OPEN — needs the NPC-interact scan)
**Answered** by `re-peer-answers.md`, "R14 REVISED": no NPC opens it; the player right-clicks the skill book. The text below is the older state.

`OpenClinetPlayerSkillQuest(SkillId)` is server-pushed on an NPC interact (R8b: native s2c, no BP sender). WHICH npc class opens it and HOW the interaction names the SkillId (the NPC's `SkillQuest`/teach list vs a dialog option id) is not yet read — flagged for the NPC-interact BP scan (NPC_C / the skill-quest NPC dialog → the c2s that triggers the server to push OpenClinetPlayerSkillQuest with that SkillId). Status: open, needs the NPC dialog body.
