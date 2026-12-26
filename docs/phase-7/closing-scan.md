# Phase 7 closing scan (K215 (3)), draft

Drafted on 2026-12-26 on `phase-7/batch22` (dcf97c422), brought up to date on `phase-7-ahead` a0e7b6af5 (batches 23 to 25, p7-fix26). The base is `.superpowers/sdd/ahead/p7-status-2026-12-26.md`.

This scan only reads files. Nothing was built or run for it:
- The matrix counts come from the page that p7-batch21 generated (`phase-7-ahead` 014f1b253).
- The test markers that batch 22 adds were counted from the test sources.
- p7-close (2d0994097) confirms the counts: `ro-codegen check` finds 60 of the 138 phase 7 rows not implemented and tested, the 46 `none` and the 14 stubs.

The closing run and its result go into the [gate report](acceptance-report.md).

**Rule:** each row is either done, or it stands in the plan of the phase that owns it. A row that no later task owns goes into the Phase 9 list (K277). Each carried line has an id `P7-C<n>` (section 7). The Phase 9 list enters them; this scan does not make those entries.

## 1. Result

| Source | Rows looked at | Outcome |
|---|---|---|
| Protocol matrix, phase 7 | 138 | 78 implemented, 14 stub, 46 `none`. With the markers of batch 22, all 78 implemented rows and all 14 stubs carry a test marker (section 2) |
| Tasks of the plan | 44 (Tasks 1 to 38 with 4a to 4c, 11a to 11c, 14b, 23a to 23c, 30a and 30b; Task 12 moved, Task 35 struck) | 21 done and tested, 15 in part, 2 written but untested, 3 not written, and the 3 tasks of the close (section 4; the close audit moved Tasks 7, 25 and 30b from done to part) |
| Guessed values | 47 rows in the Phase 7 sections of `docs/phase-3/guessed-values.md` (from "Phase 7 event settings against the official texts" to "Bingo") | approved as a whole by K362 (section 5) |
| Phase 9 list | 56 rows of phase 7, and the 23 of the close audit (P9-480 to P9-502) | 13 open before the audit, the 23 audit rows all open (section 6) |
| Carried lines of this scan | P7-C1 to P7-C21 | section 7 |
| What still blocks the K112 gate | section 8 | |

## 2. The protocol matrix

- **138 rows of phase 7:** 78 `implemented`, 14 `stub`, 46 `none` (the page of p7-batch21).
- **Implemented rows without a marker on that page:** batch 22 marks them all.
  - New wire tests:
    - the dungeon room's records (`item_services/dungeon_wire.rs`: the pool, Kaleb's window, the swamp's poison, light and sources, an unknown world object);
    - the event start and end, the score, the pause, the team text, the registration answers and requests, the AFK vote, the queue window, the lucky draw ticket, the rank window, `event_notify` (`events/main.rs`, `death/pvp.rs`);
    - the four dungeon requests (`item_services/dungeon_key.rs`).
  - Batch 21 marked the event register, the escape, the surrender vote and the inactivity vote.
- **The 14 stubs:** each has a marker now. They stay stubs because their official behaviour is not known:
  - `ClientExternalBonusInfo`: the achievement block is sent empty (Task 26).
  - `Client_ObjectEventLogMessage`: only the codes of the world objects and gathering are used.
  - `UpdateZoneBonusByZoneID`: its parameters are not decoded.
  - The 11 records of the subevent socket: the Node prototype's draw session, close and open replies (`ro-social/subevent.rs`, guessed); the 17.0.0 client runs the draw on the clan socket.
- **The 46 `none` rows, by reason:**

| Group | Rows | Why no code | Carried as |
|---|---|---|---|
| Collection Race Plus | 10: `Server_CollectionRacePlus{AcceptRequest,Complete,GetStatusAll}`, `SendClinetCollectionRacePlus{AcceptResult,CompleteResult,PartyCountChange}`, `SendClinetUpdateCollectionRacePlus{All,Fish,Gather,Task}` | The element of `CompleteResult.rewards` is unresolved (R-PROTO-1). The scenario values are not known (U11); `Dorion_Kill_Basic` is a sample. RE 9536cc823 gives the scenario's form and units only | P7-C1 |
| Castle war and Sevenfold status | 2: `Client_CastleDefenseWarStatusUpdate`, `Client_SevenFoldStatusUpdate` | Tasks 22 and 23a stop at the world objects. RE 2dbf9b4d1 names them, but not the gate socket event, the trigger's wire form or the HP | P7-C2 |
| The lucky draw's UDP calls | 8: `GetLuckyDrawDetails`, `Client_SetLuckyDrawDetails`, `Server_LuckyDraw{Open,Close,Session,CleanSession}`, `Client_LuckyDraw{Rolling,Interplay}Result` | 17.0.0 runs the draw on the clan socket (Task 30b). 17.0.1 sends `GetLuckyDrawDetails`, but its answer is not seen. RE 9536cc823 settles the details struct's units | P7-C3 |
| The spin board's UDP calls | 4: `Server_GetSpinboardGroups`, `Client_GetSpinboardGroups`, `Client_SpinBoard{Success,Fail}Result` | The board is served on the clan socket (Task 28); the client does not call these | P7-C4 |
| Death match records | 4: `sendDeathMatchReset`, `sendPlayerDeathMatchInitPacket` (pawn and `NPC_C`), `Update_DM_LeaderBoard` | The `gender` value and which side sends the reset are not known. `LeaderBoard` is an unresolved array. RE 9536cc823 settles the preset form, which `content.deathmatch_character_data` already has | P9-129, P7-C5 |
| Mount race | 2: `ClientEventStartNotifyMount`, `ClientUpdateRaceRank` | Task 18 has its rules only: the race mount's top speed and the finish box need the asset export | P7-C6 |
| Gift widgets | 3: `ClientGiftsWidget`, `GiftWidget`, `Client_GiveResultEventCompeteMatchReward` | Two carry an unresolved array. When `GiftWidget` is sent is not known | P7-C7 |
| Matching | 2: `ClientShowMatchMakingWidget`, `removeAllPartyTournement` | RE 371fb5871 shows `autoParty` is a bare trigger. Its answer and the tournament cleanup are not settled | P9-051 residual, P7-C8 |
| King title | 1: `Client_KingTitleChange` | The meaning is known (`EExternalTitleTag`), but the width is not: 8 bits in `re-duel.md`, an enum narrower than 8 bits in `re-titles.md` | P7-C9 |
| Event trades | 4: `ServerTradeReady`, `ReadyActivateClinetSend`, `ReadyDecideClinetSend`, `ClinetCommandModePvpTradeOkey` | Party and clan stake rooms are closed (Task 14b, U15); the duel stake is Task 19's own path | P7-C10 |
| Team record 0x84 | 2: `actor_team_id_update`, `actor_ai_hp_turn_update` | RE: the team and turn values of Task 15 and Task 13 | P7-C11 |
| Boss turns | 3: `NPC_C.MulticastAgreeReSpawm{Emit,Niagara}`, `NPC_C.MulticatCommandModeStop` | Task 13 is not written (the turn rule contradicts the wait columns). The NPC copy of the duel stop names no NPC | P7-C12 |
| `playerAt` | 1 | No parameter, and no Blueprint sends it (RE 7-33): purpose not proven | P7-C13 |

## 3. Plan boxes and gap rows

- The plan's boxes are not ticked as work lands. The task table (section 4) stands for them.
- `docs/phase-7/gap-list.md` does not exist yet (Task 1). The gap rows of phase 7 live in `docs/phase-1/gap-list.md` (`G-P7-*`), and their state is in this scan's carried lines.

## 4. Tasks

From `p7-status-2026-12-26.md`, with batch 22 added and the close audit's corrections (Tasks 7, 25 and 30b were listed done, but part of each is not built):

| State | Tasks |
|---|---|
| done and tested | 3, 4a, 4b, 4c, 5, 6, 8, 10, 14, 16, 19, 20, 21, 24, 26, 27, 28, 29, 30a, 31, 36 |
| part | 1 (intake), 2 (asset export), 7 (the price in points, P7-C18), 9 (tax), 11a (world objects, keys), 11c (clan boss price), 15 (doors, structure points), 17 (choice window), 18 (rules only), 22, 23a, 23b (the tax share is not wired, P7-C21), 25 (the rank rewards, P7-C17), 30b (the subevent socket, P7-C20), 38 (low-HP and charge procs) |
| written, untested | 11b (Svaland and Kaleb waves), 23c (special skill area) |
| not written | 13 (boss turns), 14b (stakes, closed by U15), 37 (ROW Assistant on PvP maps) |
| the close itself | 32 (end-to-end on the client), 33 (review and gate report), 34 (this scan) |

Batch 22 moved:
- Task 3: K349 built (zone 18501, endpoint 34, channel 6, `check_lone_channels`).
- Task 38: the damage procs and the pool procs built.
- K357 (4) built.

## 5. Guessed values

- The Phase 7 sections of `docs/phase-3/guessed-values.md` hold 47 rows:
  - Phase 7 event settings (P9-273): 15;
  - Mark the Weakling: 1;
  - Hunting race and dungeon kills in a party: 2;
  - Death and the mount: 4;
  - One zone and channel per party: 2;
  - The Snowball War's zone: 2;
  - Set procs on damage: 3;
  - Deaths in a dungeon: 1;
  - Event zones and teleports: 3;
  - Start, revive and town return by level: 1;
  - The king's own note: 1;
  - Narungard's 23:00 Ayaz Ata: 2;
  - Bingo: 10.
- The event, dungeon and reward rows of content/0540 to 0553 carry `row_status = 'guessed'` in the database.
- Approved as a whole by K362 (2026-12-26), as Phase 6's were by K338 (1): P7-C14 is closed.

## 6. The Phase 9 list

The list holds 56 rows of phase 7 from before the close and the 23 rows of the close audit (P9-480 to P9-502, section 7), all of these open. The 13 older rows still open:
- P9-078: the special skill area's shape.
- P9-129: the death match choice window.
- P9-130: the wire numbers, the dungeon keys and the Svaland entry rule.
- P9-147: monster skills.
- P9-171: Death Valley.
- P9-185: the ROW Assistant's rules.
- P9-256: the sample wheels.
- P9-270 and P9-271: the reward bracket and the lucky draw values.
- P9-272: the New Year monsters.
- P9-273: the event settings.
- P9-340: the levels of 15000 and 15500.
- The Task 14 residual of P9-051.

## 7. Carried lines

| Id | Line | Owner |
|---|---|---|
| P7-C1 | Collection Race Plus (10 rows): the `rewards` element and the scenario values (U11) | Phase 9 (new row), RE and the user |
| P7-C2 | Sevenfold and Castle Defence War status and world objects (Tasks 22, 23a): gate socket event, trigger wire form, HP values | Phase 9 (new row), RE or a recording |
| P7-C3 | The lucky draw's UDP calls: the answer of `GetLuckyDrawDetails` in 17.0.1 | Phase 9 (new row), RE |
| P7-C4 | The spin board's UDP calls: never sent while the clan socket serves the board | Phase 8 Task 2 (`never_sent`) |
| P7-C5 | Death match reset and init: `gender`, the reset's direction, the leaderboard array, the nation equipment table | P9-129, RE |
| P7-C6 | Mount race: top speed, finish box, the two records | Phase 9 (new row), asset export |
| P7-C7 | Gift widgets: their arrays and when they are sent | Phase 9 (new row), RE |
| P7-C8 | `ClientShowMatchMakingWidget`, `removeAllPartyTournement`, TCP 0x41 | P9-051 residual, RE |
| P7-C9 | The width of `Client_KingTitleChange.nTitleID` | Phase 9 (new row), RE |
| P7-C10 | Party and clan stake rooms (Task 14b) with the four event-trade rows | user (U15), Phase 9 |
| P7-C11 | The team record 0x84 (team id, AI HP turn) | Phase 9 (new row), RE |
| P7-C12 | Scripted boss turns (Task 13) | Phase 9 (new row), recording |
| P7-C13 | `playerAt` | Phase 9 (new row), RE |
| P7-C14 | Approval of the 47 Phase 7 guessed values | **done**: approved as a whole by K362 |
| P7-C15 | Task 38's open half: the low-HP procs (the self target and type 3 direct 51) and the `TriggerExtrasID` charge procs (`ChargeType` 1/2/4, the 1001 to 1041 link) | Phase 9 (new row), RE |
| P7-C16 | Task 37: the ROW Assistant on PvP maps | P9-185, RE |
| P7-C17 | Task 25: the rank rewards of a season are not paid (no `RankPeriod` claim) | P9-480 |
| P7-C18 | Task 7: the price in experience or battle points (G-P4-61) | P9-481 |
| P7-C19 | K359: one lucky draw per event with its own price and prizes (the schema keys draws by schedule alone); a known gap, not a close blocker | P9-489 |
| P7-C20 | Task 30b: the subevent socket checks no session and echoes the client's keys (**security, before players**) | P9-499 |
| P7-C21 | Task 23b: the castle tax share is not wired (K229 (3) answered U17) | P9-491 |

The close audit's other 18 rows (P9-482 to P9-488, P9-490, P9-492 to P9-498, P9-500 to P9-502) are carried with their own rows; P9-500 (the lucky draw news reaching unverified clan sockets) is the second security row to fix before players.

## 8. What still blocks the K112 gate of Phase 7

1. ~~A green run of the joined tree~~: p7-batch25 (affected 7094 of 7095, heavy 265 of 265), its red fixed in p7-fix27 (green); p7-close `all` 7095 of 7095, `full` 10 of 15 (P9-534 to P9-538, none a fault of the server). Mark the Weakling passes since batch 23 (its test row was no class skill).
2. **The 46 `none` rows and 14 stubs.** K112 wants every row implemented and tested, or named in the report with what it waits for. Every one of them waits for RE, a recording, the asset export or a user answer (section 2), none for work only. The close can name them, as Phase 6 did with its 37.
3. ~~The guessed register~~ (P7-C14): approved as a whole by K362.
4. ~~The close audit~~ (K337): done, 23 findings (12 medium, 11 low, none high), all carried as P9-480 to P9-502; P9-499 and P9-500 are security rows to fix before players.
5. **Task 32**, the end-to-end list on the client: K317 lets a phase close without it, as Phase 5 and 6 did.
6. **The 17.0.1 package** (K360) goes to `main` with this close, so the closing run is the one of the joined tree.
