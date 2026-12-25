# Phase 5 — RE answers for the peer (static, 2026-12-22)

## R6 (rest) — `getMaximumUseableRuneCount` @0x145582190 (rune-slot count & temp-slot gate)
Params: `(player, item, mode)` → out `*param_3` = count. `mode` (the second unpacked byte) selects the query; item-info resolved via `FUN_1454d06b0`; item **type** byte at `info+0x34` (T), a second type byte at `info+0x35` (T2), item **category** byte at `info+0xDC` (C), and the item's **upgrade step** via `FUN_14574c970`.

**Results 0/1/2/4 ARE the number of slots** (confirmed):
- **mode 0** (permanent slots): T2==3 or T2==4 → **2**; otherwise → **1**. (Matches "2 for item type bytes 3 and 4, otherwise 1".)
- **mode 2** (shoulder): if T==0xAC (−0x54, the shoulder type) → **4**; otherwise 0. (Matches "4 for the shoulder".)
- **mode 1** (temporary slot): **1 if allowed, else 0** (see gate below).

**mode 1 temporary-slot gate — the 8/9 is a MINIMUM upgrade step ("at least"), not "below":**
1. Early reject: if `(T + 0x2E)` ∈ {0,10,20,30} (i.e. T ∈ {0xD2,0xDC,0xE6,0xF0}) → **0** (these item types never get a temporary slot).
2. Else read the item's upgrade step and branch on category C:
   - **C == 3 or C == 5:** allowed (→ **1**) iff upgrade step **≥ 9**.
   - **C ∈ {0x21,0x23,0x24,0x26,0x27,0x29}:** allowed (→ **1**) iff upgrade step **≥ 8**.
   - **any other C:** **0** (not allowed — no temporary slot).
→ So for 508150119 (open a temporary rune slot): the item must be upgraded **to at least step 8** (**step 9** for categories 3 and 5); below that, or for a category not in the list above, the client returns 0 and the open is refused (code 5). The cap side that is allowed is **at or above** (≥). A category not listed gets **0**.

(Unblocks T3 opening a temporary rune slot.)

## R14 — which NPCs open the skill quest window / how the client names the skill
**Not in the client data — neither an NPC type, nor an NPC id list, nor a field of the skill quest asset.**
- `DT_SkillQuestInfoDB` (140 rows) carries only `{SkillQuestAsset}` per row (a `SkillQuest` data asset, e.g. `ProteanHealMiracle → /Game/MMO/Quests/PlayerSkillQuest/ProteanPriest/MiracleHeal`).
- The `SkillQuest` asset itself holds the skill's requirements/rewards (e.g. `Class`, level, item groups, gold — the T-plan's open logic), **no NPC field**. There is no NPC→skill-quest mapping table anywhere in the client.
- So the NPC→skill offer is **server/NPC-config side**: the client's NPC interaction sends the NPC id (the ordinary NPC-interact/`GetServerQuest` path), and the **server** decides and replies `OpenClinetPlayerSkillQuest(SkillId)` to open the window. The client does not pick the skill from its own data.

→ **Answer:** T16 (`OpenClinetPlayerSkillQuest`) cannot be driven from client data; OUR server must own the NPC-id → SkillId mapping (a server-authored table / NPC script), there is nothing to RE client-side. (Confirms the plan's note "which NPC offers which skill is not in the data", gap G-P5-08.)

## R2 — `MMOPlayerHelperDb` meaning
Already documented in `docs/phase-4/re-player-helper.md` (ROWA time budget: Free/Premium/PremiumPower tiers, Current minutes = remaining, Limit, daily total, begin timestamps). Nothing in T7b waits on it.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Round 2 (2026-12-22) — Q2–Q5

### Q3 — `ClinetCoplateAcceptQuest(Index)` (what/when)
**Sent at ACCEPT** (it finalises the accept; "Coplate" = "Complete" the accept). s2c **Client Reliable** on `MMOPlayerCharacter` (E33). Body: `if Array_IsValidIndex(self.AcceptedQuests, Index)` → `Array_Set(AcceptedQuests, Index, NewQuestDurum)` else `Array_Add(AcceptedQuests, NewQuestDurum)` + `QuestSubsystem.NotifyQuestAccepted(Quest, TaskProgress)`; on an invalid/edge path it shows `NpcMesafeError()` (NPC-distance error). → the client commits the accepted quest into its `AcceptedQuests` list at `Index`. (The turn-in is the separate `TurnInQuest` c2s + the completed-quest update below — not this.)

### Q2 — `EQuestTurnStatus` (turn-in status carrier + values)
`EQuestTurnStatus` is the out-param of a **client-side native pre-check** (the turn-check native behind `QuestSubsystem.PlayerCanTurnInQuest` 0x1455E5C40 / `IsQuestTurnInReady` 0x1455E2340 / `HasTurnInQuest` 0x1455E0700). It is computed **client-side** to gate the Turn-In button and show *why* a quest can/can't be turned in — it is **not a value the server pushes**. The actual turn-in RESULT to the client rides the completed/accepted-quest updates: **`UpdateCompletedQuestInfo`** (E212, Client) and **`UpdateAcceptedCompletedQuests`** (E209, Client Reliable), plus the local `Quest Turn Is Succes` (E152) handler; the c2s request is `TurnInQuest` (E206, Server Reliable).
**Values:** the `EQuestTurnStatus` enum body is **not in the SDK dump** (same as `ItemFlag`), so the exact enumerators need the **live UEnum** (read it next sitting). So: carrier = client-local native check (not an RPC/TCP field); the per-value meanings are deferred to a live enum read.

### Q4 — `ClinetPartyInviteUI(Name)` = `NativePlayerState.ClinetStatePartyInvite` (s2c)
RPCs on **`NativePlayerState`**: c2s `ServerStatePartyInvite` (0x145566670-area), `ServerStatePartyInviteAccept`, `ServerStatePartyInviteClan`, `ServerStatePartyInviteDecline`; s2c **`ClinetStatePartyInvite`** (0x14551A010) → handler **`OnClinetStatePartyInvite`** (0x145553140; BP event E111 on `MMOPlayerState`).
**When:** the server sends it to player B when player A invites B (A's `ServerStatePartyInvite`). **What the client shows:** `OnClinetStatePartyInvite` reads a single **FString = the inviter's name** and passes it to the BP (vtable+0x900) which pops the **party-invite dialog** naming the inviter (Accept→`ServerStatePartyInviteAccept`, Decline→`ServerStatePartyInviteDecline`; the clan variant is `ServerStatePartyInviteClan`).

### Q5 — `QuestNpc`: how the client names a run-time-spawned NPC
The quest-status struct holds **`QuestNpc` as a direct `NPC_C*` object pointer @0x4F8** (alongside `QuestIndex`@0x47C, `KillSucces`/`ItemSucces` bool arrays, `QuestLocation`@0x4A0, `Objective`@0x4B8). So the client does **not** name a run-time-spawned NPC by a placed-level name/id — it holds a **live pointer to the actual NPC_C actor** it is interacting with, resolved from that actor's **replication id / SSID** (the `SpawnSSid`/IRep from the 0x03 spawn, `MMOClient_ResolveActorByRegistry`). Quest talk/accept therefore identifies the NPC by the **live actor (its SSID/replication id)**, not a static `NpcId`, which is exactly why a dynamically-spawned (non-level-placed) quest NPC works: the client just references whichever NPC actor it clicked. (The server-side NPC→quest offer mapping is the separate R14/G-P5-08 server data.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## R14 REVISED (2026-12-22) — a skill quest opens by RIGHT-CLICKING the skill book, NOT an NPC
The user's memory is correct: there is **no NPC**. A quest skill is opened by **using (right-click) the skill-book item**. This supersedes the earlier R14 "server NPC→skill mapping" reading.

1. **Client use path.** The skill book (e.g. item **389044000**, a **dungeon Grade-1 drop** — `DT_DungeonInfoDB.DungeonDropItems_Grade1`; other books are its siblings) is used by item-kind; the use routes to the c2s **`PlayerControllerNative.NativeServerPlayerSkillQuest(id, flag)`** (0x14554F0F0 → vtable+0x11c0): `id` = the skill/book identifier, `flag` (u8) = the **payment group** (1 ⇒ group-1 items + `GoldReward`; 2 ⇒ group-2 items + `SecondaryGoldReward`). No NPC interaction, no `GetServerQuest`. (So OUR server does **not** need an NPC→skill table — the item carries it.)
2. **Server body + what tells the client it's open.** The request runs `SkillQuest.QuestRobItem` (0x1455E7F10): it **takes the gold** (GoldReward / SecondaryGoldReward by the flag) and the **cost items** (the server content table `skill_quest_cost_item`: `item_group` / `item_number`), in one Exchange transaction that removes the items+gold and inserts `character_skill_quest`; checks are class (exact match), level ≥ `QuestPlayerLvl`, not-already-open, and payment present (any other flag refused). Then the server sends **`MMOPlayerCharacter_C.ClinetRecvSkillOpen(NewSkillQuest)`** (s2c) = the **whole opened-skill list**, and the client stores it in `self.SkillQuest`. **That list is what `IsOpenSkill(SkillId)` reads** (`SkillQuest.IsOpenSkill` 0x1455E17E0 resolves the actor and calls the list-membership check with the SkillId; also `MMO_Native_Player.IsOpenSkill` 0x145545260) — the window / skill bar grey-out is driven by it. `OpenClinetPlayerSkillQuest(SkillId)` (0x145555C20) opens the skill-quest window; the same opened-list answers `GetServerQuest`.
3. **NPC / source.** **No NPC is involved.** The skill **books drop from dungeons** (389044000 is a `DungeonDropItems_Grade1` entry); the right-click on the book is the whole trigger. (Resolves R14/R19 and closes G-P5-08 the other way: it was never an NPC-config gap — the trigger is the item.)

→ **Correction to the Q5-round R14 note** (`ClinetCoplate…`/NPC server-mapping): the skill-quest open is item-driven (`NativeServerPlayerSkillQuest` from the book's use), not an NPC reply. `OpenClinetPlayerSkillQuest` is the window-open s2c that follows the item request, not an NPC interaction result.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## R15 (2026-12-22) — `EQuestTurnStatus` + what tells the client a turn-in failed
**Completed later the same day:** the official caller tells it with `AddInfoLogWindow`, one text for each of the statuses 1 to 5 (`re-turn-in-refusal.md`). The system message advised below is used only where that line is empty.

`EQuestTurnStatus` is the out-param `TurnStatus` of the native **`QuestGiveItemPlayer`** (exec-thunk `Quest.QuestGiveItemPlayer` 0x1455E6EF0 → core **`FUN_1455cda00`**). (This CORRECTS the Q2 note, which pointed at `PlayerCanTurnInQuest` — that's a separate turnable-list check. The real status source is `QuestGiveItemPlayer`.) Values (plan): **0 success, 1 inventory full, 2 weight, 3 unknown/default, 4 reward-selection/class, 5 disabled, 6 requirement failed.**

**What the core does with each (client-side body = prediction; the server runs the same logic authoritatively):**
- The out-param is initialised to **3** (default/unknown), then set per branch: a quest-pool/class gate → **4**; several gate fails (`g_...` flags, `FUN_145745870`, GM/map gate) → **5**; `FUN_1455c7ec0` fail → **6**; the inventory count check (`func_0x1457874e0` free slots < needed) → **1**; success path → **0** then `FUN_1455bcc20` grants the items and returns 1.
- **Client message on failure:** for the special-mode gates (Deathmatch / SnowWar active) it DOES push a localized **system-message record** — `FUN_14579e1b0(player, <localized text>, 0x10, 2, 3)` (e.g. "Deathmatch mode is active. This operation cannot be performed.") — i.e. there IS a client-notify channel (`FUN_14579e1b0` = the system-message/`Client_ReceiveSystemMessage`-equivalent, flags 0x10/2/3).
- **For statuses 1/4/5/6** (inventory full / class / disabled / requirement): the core **only sets `TurnStatus` and returns 0** — in this client body it does **not** itself fire a dedicated per-status record; the status gates the Turn-In UI (the button/why-greyed), and the **refusal text for those comes from the caller / the server's own `TurnInQuest` body** (which can call the same `FUN_14579e1b0` system-message, or an `InventoryFullError`, when it refuses). So: **a generic system-message record exists (`FUN_14579e1b0`), used for the mode gates; whether the server sends it for the full-bag/weight refusal is the server body's choice — our server should send a system-message with the matching reason for statuses 1/2, and nothing is strictly required for 4/5/6 beyond the status.** (Confirms the plan's "no dedicated carrier"; the carrier that DOES exist is the generic system-message.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Skill-book MISSING STEP (2026-12-22) — the skill is chosen in the SKILL TREE, the book is only the price
The books are generic (all 140 quests cost the same two), so the click on a book cannot name the skill — correct. The resolved flow:
1. **The player picks the skill in the skill menu/tree** — widget **`SkillMenusuUI_C`** (`/Game/MMO/Blueprints/UserInterface/SkillDialogMenu/SkillMenusuUI`). Clicking a **locked** skill there sets the controller's **`LockSkillID`** and fires the client event **`ExecuteEventByName(SkillMenusuUI, 'OpenSkillQuest')`**, which opens the skill-quest sub-view (`SkillQuestOpen`) for that skill. The list/filter is the class's skill tree; a skill is openable when it is **locked, the class matches, level ≥ `QuestPlayerLvl`, and it is not already open** (the same checks `QuestGiveItemPlayer`/`QuestRobItem` enforce).
2. **Server-driven open:** the server can also open the window for a specific skill with s2c **`OpenClinetPlayerSkillQuest(SkillId)`** (0x145555C20 → vtable+0x11b8(SkillId)) — i.e. the window is opened **for a chosen SkillId**, not from the book.
3. **The book is only the price.** On confirm the client sends c2s **`NativeServerPlayerSkillQuest(id, group)`** where **`id` = the chosen SkillId** (from `LockSkillID` / the skill-tree selection), `group` = payment group (1/2). The server's `QuestRobItem` then consumes the **two skill books + the gold** (`GoldReward`/`SecondaryGoldReward`) as the cost and inserts `character_skill_quest`; `ClinetRecvSkillOpen` returns the opened list.

**So the answer:** it is **not** "right-click the book → server guesses the skill". The skill identity comes from the **skill tree (`SkillMenusuUI_C`, `LockSkillID`)**; the book is the consumed price. The right-click on a book opens/points to the skill window, but the **SkillId is carried by the request from the tree selection** (or set by the server's `OpenClinetPlayerSkillQuest`). OUR server therefore receives the SkillId in `NativeServerPlayerSkillQuest(id, group)` and does not need to infer it from the book. (Revises the earlier "right-click book" phrasing: the book is the price, the tree is the chooser.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## R16 / R17 / R20 (2026-12-22)

### R16 — where `NewQuestDurum` comes from (corrects the Q3 trace)
**Corrected by the capture of 2026-12-22:** `ClinetCoplateAcceptQuest(Index)` belongs to the turn-in: it says that the quest at that place is finished (`re-turn-in-answers.md`).

There are **two separate accept RPCs** on `MMOPlayerCharacter`, and they **share the same accept-commit ubergraph region** — my Q3 trace mixed them:
- **`ClinetNewAcceptQuest(NewQuestDurum)`** (E36, Client Reliable) — **this is the record that CARRIES the quest status**: its parameter `NewQuestDurum` is the full `QuestStatusCPP` (Quest + TaskProgress + dates…). Its body `Array_Add(self.AcceptedQuests, NewQuestDurum)` + `QuestSubsystem.NotifyQuestAccepted(NewQuestDurum.Quest, NewQuestDurum.TaskProgress)` — i.e. **"a new quest was accepted, here is its whole record."**
- **`ClinetCoplateAcceptQuest(Index)`** (E33, Client Reliable) — carries **only `Index`**; it finalises/overwrites the slot: `Array_Set(self.AcceptedQuests, Index, NewQuestDurum)`. The `NewQuestDurum` it writes is the one already delivered by `ClinetNewAcceptQuest` (shared ubergraph var), not a field of its own record.
So: **`NewQuestDurum` is the parameter of `ClinetNewAcceptQuest`, not of `ClinetCoplateAcceptQuest`.** The accept flow is: server sends `ClinetNewAcceptQuest(QuestStatusCPP)` (adds the quest), and `ClinetCoplateAcceptQuest(Index)` confirms/positions it at the list index. (Corrects the Q3 note, which showed the Array_Add/Set under ClinetCoplateAcceptQuest.)

### R17 — `ClinetPartyInviteUI(Name)` vs `ClinetStatePartyInvite`: SAME record
There is **no separate `ClinetPartyInviteUI`** — it is not a native UFunction (native map has only `NativePlayerState.ClinetStatePartyInvite` 0x14551A010 / `OnClinetStatePartyInvite` 0x145553140) and not a Blueprint function on `MMOPlayerState`/`MMOPlayerController`/`MMOCharacter`. So **`ClinetPartyInviteUI(Name)` is the plan's name for `ClinetStatePartyInvite(Name)`** — the same s2c record (inviter-name FString → party-invite popup). My R17/Q4 answer stands; they are one record, not two.

### R20 — monsters 20112 / 20113 and 30009 / 30014 (shared spawn)
- **20112 = "Frost Fist"**, **20113 = "Fire Fist"** — both have **empty `worldMaps`** (not placed in any level) and **`ssidColumn = 8916`**.
- **30009 = "Frost Fist"** (`NarunTower_Kat4`) and **30014 = "Fire Fist"** (`NarunTower_Kat5`) — **same names, same `ssidColumn = 8916`**.
So **20112/20113 do not spawn on their own**; they are the base/template rows, and **30009/30014 are their placed Narun-Tower instances (Kat4/Kat5), sharing the same spawn-set id `ssid 8916`.** i.e. 30009/30014 "count for" 20112/20113 via the shared `ssidColumn` — the Narun Tower placements are where Frost Fist / Fire Fist actually appear.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
