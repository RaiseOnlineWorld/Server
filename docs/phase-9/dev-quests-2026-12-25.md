# Quests on the development server, 2026-12-25: three reports and the spawn rule

The user played on the development server (client 17.0.1, server = the dev stopgap bc700c682) around
17:20 and reported:

1. Quests seem to come from an old source, or quests that were never done look done.
2. "Go to Quest Zone" answers "No slot found" (Turkish UI: "yuva bulunamadı").
3. Are there quests in the official recordings that we do not have?
4. (Added later) Below level 30 a character starts at the Dorion castle gate, not on the town square, and
   the quests begin there; from level 30 on it starts in, and returns to, the town.

Sources read: `release/trial-17/logs/console.log` (debug) and `wire.log.2026-12-25`, the development
database read-only, the snapshots `data/builds/2026-12-04`, `2026-12-17` and (branch `build/2026-12-23`)
`2026-12-23`, the client's decoded packages, and the official recordings of 2026-12-06, 2026-12-12 and
2026-12-22 (zone UDP through `tools/drop-tables` of `phase-8`, under the capture lock; only quest asset
paths, actor classes and close reasons were taken out). No player name, address or key is in this file.
The character is "the test character" (level 80, nation 1).

## 0. Facts that change the starting point

| Fact | Evidence |
|---|---|
| The test character had no quest progress when it logged in at 16:53 | the login query of `game.quest_progress` returned 0 rows (console.log, both logins after the 16:38 start) |
| Its only quest row now is quest 344 (`DorionRework/ProteanChats/Welcome`), accepted 17:18:46, not completed | `game.quest_progress` (read-only), console.log "quest accepted ... quest_id=344" |
| No reset rows exist (`game.character_quest_reset`, `game.account_quest_reset` empty) | read-only query |
| "AcceptedQuests=absent, CompletedQuests=absent" is from the server builds that ran before 16:38 | in bc700c682 the rows `UpdateAcceptedCompletedQuests`, `GetServerQuest`, `AcceptQuest`, `Server_TeleportQuestSlot` are `implemented`, so the wire log no longer writes them; since 16:38 the server sends both lists from the quest log (`Player::quest_lists`), empty at the 16:53 login |
| `content.quest_registration` of the development database equals the 17.0.0 `QUEST_MANAGER` row for row (797 rows, 0 differences); 126 rows more than and 182 rows different from 2026-12-04 | comparison with `data/builds/2026-12-17/dump_ram_QUEST_MANAGER.jsonl` |

So stale 2026-12-04 progress is **not** the cause: there was none, and the quest reset of the guide
(`reset.py`) would have changed nothing for this character.

## 1. "Old source" and "done without doing it"

### 1a. Root cause found: our offer switches are the 2026-12-04 decisions

`content.quest_offer_switch` (server-owned, written by `ro-import import` from
`tools/ro-import/src/quest_decisions.rs`, re-added at today's 15:33 import) overrides the registration
of 86 quests. **All 86 contradict 17.0.0's own registration status:**

| Rows | Our switch | 17.0.0 `Status` | Effect on 17.0.1 |
|---|---|---|---|
| 42 starts of the sponsor letter quests at 7114 `[Quest] Agatha` and at the event NPC 8100 (K230 (2), K236 (2)) | off | 1 (offered) | the client offers them; our server refuses the accept |
| 10 starts of the New Year quests at 62019 "Ayaz Ata" (`DorionQuest/Chat/Xmass/`, quests 161-170) | off | 1 (offered) | same; the table's own note says "To start the event, set the ten rows to true" |
| 34 starts of the Narungard quests at 80110-80112 | on | 0 (not offered) | our server would accept quests the client does not show |

**Evidence in the log:** 16:55:32 "quest not accepted character_id=3 quest_id=161 refusal=the NPC does
not offer the quest here" (`AcceptRefusal::NotOffered`, `quest::rules::can_accept`). Quest 161 is
`DorionQuest/Chat/Xmass/Dino`, registered at 62019 in zone 7000 with status 1 in 17.0.0, switched off by
our row. The refusal is silent (`guessed`, `instance/quest.rs` `try_accept`), so the player sees the
offer, presses accept and nothing happens; at 16:55:35 the client's give-up of the same quest followed
("not given up ... Log(NotAccepted)").

A second, cosmetic old source: every generated quest script of `scripts/lua/quests-2026-12-17` says in its
header "NPC and on/off are those of build 2026-12-04", and its per-quest comments ("NOT OFFERED
(registration off)") follow 2026-12-04. The comments do not change behaviour.

### 1b. "Done without doing it": no completion comes from our server

- The completed list the server sent at login was empty (no progress row); no turn-in was received
  (no "quest turned in" line, no `TurnInQuest` handling) and nothing was completed.
- The one quest accepted, Welcome (344), is a delivery with `IsAutoCompleteQuest` true in the client's
  own asset (17.0.0 and 17.0.1): the accept hands over the token "Talk to Agatha" (910347000), so its only
  task (bring 1 x 910347000 to `[Quest] Agatha`) is met at once and the client shows it ready (remote
  turn-in). The official recording of 2026-12-22 shows exactly this for Welcome (token at the accept, then
  a turn-in; `docs/phase-5/evidence-official-quests.md` section 2). This is official behaviour, not a bug.
- Anything else the journal marks as done is the client's own judgement (`GetStatusQuestUI`,
  `HasFinishQuest`, `IsQuestLevel`; the journal lists quests from the client's own assets since patch
  16.0.0, P9-344). Which quests the user saw marked, and with which mark, is not known: **a screenshot of
  the journal is needed** before anything else is changed.

### 1c. Fix

- **Data now (development database, no loss, user decision):** set the offer switches to follow 17.0.0.
  For the New Year event (official since 2026-12-17):

  ```sql
  UPDATE content.quest_offer_switch SET is_offered = true, updated_at = now()
   WHERE quest_type = 1 AND npc_id = 62019 AND quest_id BETWEEN 161 AND 170;
  ```

  then a content reload (or restart). The 42 sponsor rows stay off unless the user lifts K230 (2) /
  K236 (2) (their letters have no source, so a player could accept but never finish them); the 34
  Narungard rows should be removed or set off so that server and client agree. Nothing played is lost.
- **Code (Phase 7, K334):** `quest_decisions.rs` must judge its rows against the imported build's
  `Status`, not the 2026-12-04 one, and the import must report every switch that contradicts the build;
  regenerate the quest scripts of 2026-12-17 so their headers name the right build.
- **No database restore or quest reset is needed** for this problem.

## 2. "Go to Quest Zone" answers "No slot found"

### Root cause: the client's own message; our server never got a request

- "Go to Quest Zone" and "No slot found" are both strings of the client widget
  `Blueprints/UserInterface/widgetsDialog/Quest_Dialog`. "Go to Quest Zone" is `Quest_DialogBtn`
  (Type 0), the client-side auto-walk (`docs/phase-5/re-quests.md` Q1): `QuestLocation` ->
  `GameFunctionLibrary.GetMonsterSlotLocation(FindSlotName, ...)`, which is a Blueprint doing
  `GetAllActorsOfClass(BP_SpawnerSlot_C)` and matching `SlotName`; the widget also calls
  `GetQuestNpcLocation(SlotName, ...)` (`isNPC`, `Tags`). The paid teleport (`Walk_dialogBtn`, Type 1)
  is the only path that sends `Server_TeleportQuestSlot`.
- The server log has no `Server_TeleportQuestSlot` and no "quest slot teleport refused" line (the
  handler logs every refusal at debug except the cooldown, which cannot apply before a first teleport), in
  console.log nor in the JSON log of the day. Our own refusal
  text "No slot found" (`SlotRefusal::NoSlot`) was therefore not the one shown.
- The only accepted quest was Welcome (344). Its client asset has `BringTasks[0].SlotName = []` and no
  `NpcName`; the target is only `OtherNpcName` "[Quest] Agatha" (NPC 7114 at about x -110929, y -3496).
  With an empty slot list the slot search cannot find anything. Whether the client then looks for the NPC
  actor, and by which key, is not known; the accept happened near Akasha (7108, about 225 m from Agatha),
  and NPC actors are culled by relevancy on our server (about 80 m) as on the official one (2026-12-22:
  53 `NPC_C` opens, 29 closes with reason Relevancy), so an NPC lookup would not find Agatha either.
- Not tied to the spawn rule of section 4, and not to the 17.0.1 `SocialSystemComponent_C` index shift
  (no social call is involved).

### Fix

None on the server until the RE question below is answered; the same message may well appear on the
official server for this quest. If the answer shows that the client needs an actor or a property from us
(for example the placed spawner slots or a replicated NPC tag), that becomes a Phase 7 row.

**RE question for the peer:** in `Quest_Dialog` (17.0.1), what does the Type 0 branch call for a bring
task with an empty `SlotName` and `OtherNpc` true: `GetQuestNpcLocation` with which string, and which
actor class and key does `GetQuestNpcLocation` search; when exactly is "No slot found" shown?

## 3. Quests in the official recordings that we do not have

Quest asset paths in the NetGUID export tables of every official zone session on this PC (the quest
calls name a quest by path on first use, and the login list carries every accepted and completed quest):

| Recording | Client | Quests named |
|---|---|---|
| 2026-12-22, 20:09-22:03 (`official-drop-all`) | 17.0.0 | 24: `DorionQuest/Toplama/RentItem`, `DorionRework/ProteanChats/{TrialoftheValiant, Welcome}`, `DorionRework/ProteanKill/{BunnyBane, GlimmerwingGrounded, GnollArcherAmbush, GnollShamansMischief, GnollWarriorsChallenge, GnollWorkerMenace, GuardiansCalltoArms, KoboldMenace, LepicornThreat, MankiMischief, MonkstersChallenge, SlythertoothMenace, SweepingBoars, TurtleTrouble, WrathofAzuranth}`, `DorionRework/ProteanToplama/{ForgingtheTrail, GlimmerwingRelics, GnollBounty, LepicornLoot, MankiHarvest, SlythertoothTreasures}` |
| 2026-12-12 (anvil session) | 2026-12-04 | `DorionQuest/Chat/dnzgame/DNZGameOrange`, `LunaskarQuest/NewQuest/Kesme/SweepingTrolls` |
| 2026-12-06 proxy sessions | 2026-12-04 | `DorionQuest/Chat/dnzgame/DNZGameOrange` |
| 2026-12-12 official sessions, 2026-12-22 first file | - | none (no quest call; the first file of 2026-12-22 has no zone UDP) |

**Result: none is missing.** All 26 are in `content.quest_map` and `content.quest` (ids 181, 294, 343,
344, 347, 349-358, 361-363, 365-368, 370, 371, 373, 600) with a 17.0.0 registration, and in the 17.0.1
snapshot. Two remarks:

- `DNZGameOrange` (181) was active on the official server; on ours it is one of the 42 sponsor rows
  switched off (section 1a).
- `SweepingTrolls` (600) has `Status` 0 in 17.0.0; it was seen in 2026-12-12 only.

The recordings hold one low-level Protean character and a few older sessions, so this is no proof of
completeness. **What the 17.0.1 client has and our 17.0.0 content lacks** (K339 migration package,
branch `build/2026-12-23`):

- `Haddar/Kesme/HolyWeaponsI` and `Haggard/Kesme/HolyWeaponsI` (registrations 1831, 1832 at 80108 /
  80107): unknown to our server, an accept is refused.
- `LunaskarQuest2026/Kesme/Q57_1_DriveBackThePoisonousRocks` and its Protean twin: new `QuestHash`, new
  kill tasks, new `IsTeleportableSlotQuest` and texts; our server sends the old hash.
- `DorionQuest/85Quest/{CollectingMaterialsI, DefeatingEliteMonstersI, DefeatingEliteMonstersII}`:
  `IsAutoCompleteQuest` true in 17.0.1 only.

## 4. Where a character starts and returns to (below level 30 versus above)

### What our server does

- A new character starts at its nation's castle town point of L_Dorion: `content.class_start` holds
  (-103610, -2891) for nation 1 and (-103930, -2871) for nation 2, the points `LunaskarCastleTown1_0` /
  `ProteanCastleTown1_1` (gate name "Dorion"), for every race.
- A town return, revive in town and the zone start use `ZoneTable::town_points`: the points whose
  `LevelNumber` is the zone's landing number (7000). In L_Dorion that is only `*CastleTown1_0` /
  `*CastleTown1_1`. Level plays no part: `StartPoint` does not even load `PlayerLevelCap`
  ("meaning inferred from the name only", `ro-content/src/zone.rs`). Today's town return of the test
  character (level 80) landed at (-101839, -2557), and the level 2 character of nation 1 stands near
  (-104396, -7018): both at the castle town.
- The nation camps are only gate destinations: `LunaskarTown1..6` (gate "OrcCamp", around
  -197900, 75900) and `ProteanTown1..6` (gate "HumanCamp", around -199000, -83500), `LevelNumber` 0.

### What the client data and the recordings show

| Evidence | Reading |
|---|---|
| The camps hold the nation's gate actor (`GateActor_Child3_2` "Lunaskar Gate" at -196609, 78907; `GateActor_Child2_2` "Protean Gate" at -199154, -85653) | the user's "castle gate" is most likely the camp with the gate to the nation's castle |
| The level-1 quest chain starts in the camps: `[Guard Captain] Grak` 7201 (-195394, 76652), `[Champion] Chief Karg` 7202; `[Guard Captain] Roland` 7101 (-197254, -86682), `[Champion] Sir Aric` 7102 (-194040, -89486); the camps also have their own weapon, armor, potion and supply merchants | "the quests begin here" |
| The 2026-12-22 character (Protean, level 15 to 48; the quests at 15 to 24) did TrialoftheValiant (7102 -> 7103) and the kill and collect quests of 7103-7107 and 7113, the road from the camp to the castle; Welcome (7108 -> 7114) at level 23-24 brings it to the castle | the low-level path runs camp -> castle |
| In that recording, 47 s after the login two player pawns opened at (-199326, -83243) and (-199100, -84847), inside `ProteanTown1`'s radius | players land on the camp points; their levels were not read |
| `MMOPlayerStart.PlayerLevelCap` is 25 on the four castle town points and 0 on the camp points (SDK 17.0.1: offset 0x2E8, beside `PlayerConut` 0x2E0); `PlayerTown_C.LvlMin/LvlMax` are 1/83 everywhere; gates `ProteanKingdom` and `LunaskarKingdom` require level 25 | a level rule exists in the data, but at 25, not 30, and the direction is not proven |
| No Blueprint reads `PlayerLevelCap` (`MMOGame_C` has `FindPlayerStart`, `GetZoneTownSpot(Nation, TownActor)`, `GetZoneTownPosition(Nation, ZoneTown)` and no level variable); the rule is native | needs Ghidra |
| The 2026-12-22 recordings do hold a new character: in the first file a class 208 character of nation 2 logs in at level 1 (19:08:56) and is the level 15 character of the second file | section 4b; its login position is not recorded (no zone UDP in that file) |

### 4b. Town returns in the official recordings (added 2026-12-25 on the user's word)

Read with `tools/drop-tables` (`zone_tcp.py`, `drop_session.py`, branch `phase-8`) under the capture
lock: every c2s `0x05/0x01` town return request and its answer, s2c `0x05/0x03` `actor_init_transform`
(the server's placement of the own pawn) or s2c `0x38` `town_teleport_reject`. Nation, class and level
come from the login record `inventory_full_sync` and the `ChangePlayerLvlClinet` calls of the session.
Points: `content.map_start_point` of L_Dorion; "dist" is the horizontal distance to the point's centre,
"r" its `RandomRadius`.

| Recording (client) | Time | Nation, level | Answer | Landing (x, y, z) | Point (dist / r) | Gate, `LevelNumber`, `PlayerLevelCap` |
|---|---|---|---|---|---|---|
| 2026-12-22 file 1 (17.0.0) | 19:19:32 | 2, between 1 and 15 (logged in at level 1 at 19:08:56) | placed | -198575, -83685, 440 | `ProteanTown1` (484 / 586) | HumanCamp, 0, 0 |
| same | 19:51:34-37 | 2, 1 to 15 | 4 refusals, reason 1 (HP) | - | - | - |
| same | 19:51:46 | 2, 1 to 15 | placed | -199192, -83130, 440 | `ProteanTown1` (425 / 586) | HumanCamp, 0, 0 |
| 2026-12-22 file 2 (17.0.0), login 20:11:32 at level 15 | 20:12:18 | 2, 15 | placed (a second request refused, reason 2) | -199424, -83600, 440 | `ProteanTown1` (401 / 586) | HumanCamp, 0, 0 |
| same | 20:26:31 | 2, 16 | placed | -199143, -83834, 440 | `ProteanTown1` (331 / 586) | HumanCamp, 0, 0 |
| same | 20:51:17 | 2, 25 (since 20:50:28) | placed | -199154, -83354, 440 | `ProteanTown1` (210 / 586) | HumanCamp, 0, 0 |
| same | 21:06:43-58 | 2, 48 | 22 refusals, reasons 1 and 2 | - | - | - |
| same | 21:07:01 | 2, 48 (since 21:04:16) | placed | -198861, -83323, 440 | `ProteanTown1` (262 / 586) | HumanCamp, 0, 0 |
| 2026-12-12 official (2026-12-04) | 17:36:33 | 1, 82 | placed | -103496, -4705, -187 | `LunaskarCastleTown1` and `_0` (1817 / 1880) | DorionCastle / Dorion, 0 / 7000, 25 |
| 2026-12-12 anvil (2026-12-04) | 20:35:36 | 1, 57 | placed | -102809, -3021, -198 | `LunaskarCastleTown1` and `_0` (812 / 1880) | DorionCastle / Dorion, 0 / 7000, 25 |

The other town returns of these files were in other zones (ports 22000 and 23000) and are left out.
Level times of file 2: the session's level-ups relative to its first datagram, anchored on the level-ups
20 -> 21 at 20:45:37 and 23 -> 24 at 20:49:47 of `docs/phase-5/evidence-official-quests.md` section 7
(both give a start of 20:11:28). Placements of other players seen in file 2 (levels and nations not read)
land on the castle town points four times and on `LunaskarTown1` (OrcCamp) once.

**What this proves:**

- **No castle town landing below level 25.** All six town returns of the nation 2 character below 25
  landed on `ProteanTown1`, the HumanCamp point, never on a castle town point and never on
  `ProteanTown2..6`.
- **A cap of 25 does not explain the camp at 25 and 48.** On 17.0.0 the same character still returned
  to `ProteanTown1` at level 25 and at level 48. The two castle town landings are of nation 1 characters
  at 57 and 82, on the older client 2026-12-04. If one level rule holds for both nations and both
  builds, its switch lies between 49 and 57, not at 25 or 30. The recordings cannot tell a level rule
  from a nation or build difference: a nation 1 character below 57, or a nation 2 character above 48,
  returning in Dorion on 17.x would decide it.
- **Camp point per nation:** nation 2 -> `ProteanTown1` (HumanCamp), seen six times. Nation 1 ->
  `LunaskarTown1` (OrcCamp) by symmetry, supported by one placement of another player there; not seen for
  the own character.
- **The first spawn of the level 1 character** is not in the recordings (no zone UDP in file 1); its
  first town return, at level 1 to 15, went to the camp.

### Root cause and fix

Our start, revive and town-return placement ignores this: every character is put on the castle town
points (`LevelNumber` 7000). The official server puts the recorded low-level character on its nation's
camp point `ProteanTown1` (`LevelNumber` 0, `PlayerLevelCap` 0), up to level 48 at least, and higher
level nation 1 characters on the castle town.

- **Threshold:** K342 (the user's answer today) takes 25 from the data. The recordings agree that
  nothing below 25 goes to the castle, but contradict 25 as the switch (levels 25 and 48 went to the
  camp). **For the user:** keep 25 (guessed), or take the recordings' range (camp up to 48, castle from
  57), or record a nation 1 character between 25 and 56 doing a town return in Dorion. **RE question
  for the peer:** which native function reads `MMOPlayerStart.PlayerLevelCap` (0x2E8) and `PlayerConut`
  (0x2E0), with which comparison, and does it serve the first spawn, the revive in town and the town
  return alike?
- **Code (Phase 7 with the Phase 5 leftovers, K334, or a Phase 9 row if the user prefers):** load
  `player_level_cap` into `StartPoint` (catalog/mapping first); below the threshold the first spawn
  (`creation::initial_values`, instead of the fixed `class_start` position), the revive in town and the
  town return (`town_points`) use the nation's camp point `LunaskarTown1` / `ProteanTown1` (the
  recordings show only point 1, its `RandomRadius`, ground height about z 440); from the threshold the
  castle town points as now; with tests. The threshold stays `guessed` until the RE answer or a
  recording proves it.
- **No database step** is needed; characters move on their next start or town return.
## 5. Not done, and why

- No change to the development database and no code change (task rules).
- The level spawner and `copy-drops` of the guide were not run at today's switch: eight quests are
  named at boot because their task monsters do not spawn (Haddar/Haggard 85 quests, the two
  `DefeatingEliteMonsters`); the quest list itself is not affected. Running the guide's `level-spawner`
  is a separate decision.
