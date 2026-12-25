# `game.quest_progress` — accepted and completed quests of a character

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61), the two owed columns 2026-12-22 (K230 (3)); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `QuestDb : TableRowBase` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | the record Rise loads and saves per quest (K26) | verified |
| SDK struct | `QuestTaskStatus, QuestStatusCPP` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | the same fields on the wire | verified |
| RPC matrix | `docs/rpc-value-matrix.md`: `UpdateAcceptedCompletedQuests` | wire order and types; values empty in the capture | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

not used. HDKO has `user_quests` and `daily_quests`; the Rise struct already defines everything that is stored, and the HDKO tables were not read.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | owner | — | — | no | verified | server: new; GetUserQuestDataJson(character_id, ...) loads the list per character |
| `quest_id` | `Quest` | integer | the quest (foreign key to content.quest_map); on the wire the Quest object, whose path content.quest_map translates | — | — | no | guessed | QuestDb.Quest is an FString; that it holds the asset path is inferred from LoadQuestFromPath and IsQuestDisabledFromPath, no server row was ever seen |
| `quest_hash` | `QuestHash` | integer | copy of content.quest_map.quest_hash made when the quest is accepted; the client applies all "already accepted / already done / previous quest" rules to this hash | — | — | no | verified | client code 0x1455C8150, 0x145747800; unique among open quests of a character |
| `completed` | `completed` | integer | 0 = accepted, 1 = completed; decides whether the row is sent in AcceptedQuests or CompletedQuests | — | — | no | guessed | int32 in QuestDb; the two values are inferred, the lists are empty in every capture |
| `task1` | `task1` | integer | kills counted for kill task_number 0 | — | — | no | verified | client code 0x145747800 (MakeKillQuestTaskStatusCPP) |
| `task2` | `task2` | integer | kills counted for kill task_number 1 | — | — | no | verified | client code 0x145747800 (MakeKillQuestTaskStatusCPP) |
| `task3` | `task3` | integer | kills counted for kill task_number 2 | — | — | no | verified | client code 0x145747800 (MakeKillQuestTaskStatusCPP) |
| `task4` | `task4` | integer | kills counted for kill task_number 3 | — | — | no | verified | client code 0x145747800 (MakeKillQuestTaskStatusCPP) |
| `task5` | `task5` | integer | kills counted for kill task_number 4 | — | — | no | verified | client code 0x145747800 (MakeKillQuestTaskStatusCPP) |
| `accepted_at` | `AccepDate` | timestamptz | last acceptance | — | — | no | verified | source typo AccepDate |
| `completed_at` | `ComplateDate` | timestamptz | last completion; NULL = never completed | — | — | yes | verified | source typo ComplateDate; FDateTime 0 = NULL |
| `count` | `Count` | integer | number of completions | — | — | no | guessed | int32 in QuestDb; meaning inferred from the name |
| `repeatable_at` | `RepeatableDate` | timestamptz | from then on the quest may be taken again; NULL = not set | — | — | yes | verified | client code 0x145534110 |
| `expires_at` | `QuestExpirationDate` | timestamptz | the accepted quest expires then; NULL = never | — | — | yes | verified | client code 0x145534110 |
| `owed_experience` | — | bigint | experience of the last completion that no character save holds yet | experience | — | no | verified | server: new (game 0220); decision 7 |
| `owed_battle_points` | — | bigint | battle points of the last completion that no character save holds yet; they count for the total and the month | battle points | — | no | verified | server: new (game 0220); decision 7 |

### 2a. Guessed columns

- `quest_id`: QuestDb.Quest is an FString; that it holds the asset path is inferred from LoadQuestFromPath and IsQuestDisabledFromPath, no server row was ever seen.
- `completed`: int32 in QuestDb; the two values are inferred, the lists are empty in every capture.
- `count`: int32 in QuestDb; meaning inferred from the name.

### 2b. Source columns not imported

| Source column | In the source rows | In schema / struct | Reason |
|---|---|---|---|
| `task1_mg_sh` … `task5_mg_sh`, `task1_mg_st` … `task5_mg_st`, `task1_rg_ar` … `task5_rg_ar`, `task1_rg_as` … `task5_rg_as` | — | yes | always 0 in this build (section 4) |
| `QuestGroup` | — | yes | computed from `content.quest.is_account_quest` |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_progress_pkey` | `(character_id, quest_id)` | one row per quest and character |
| Unique (partial) | `quest_progress_character_id_quest_hash_key` | `(character_id, quest_hash) WHERE completed = 0` | the client refuses a quest whose hash is already open (0x1455C8150); the six sponsor letter families share one hash for up to 7 quests |
| Foreign key | `quest_progress_character_id_fkey` | `character_id → game.character(character_id)` `ON DELETE RESTRICT` | owner, group 14a; created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | `quest_progress_quest_id_fkey` | `quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | points to the map, not to content.quest: a quest removed by a patch keeps its id and the progress survives; the registry step stops when a removed path is still referenced (quest_map.md) |
| Index | `quest_progress_quest_id_idx` | `(quest_id)` | N-28 |
| Check | `quest_progress_owed_experience_check`, `quest_progress_owed_battle_points_check` | `>= 0` | never negative |
| Check | `quest_progress_task1_check` … `task5_check`, `quest_progress_count_check` | `>= 0` | never negative; they return to 0 when the quest is taken again |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The 20 class counters `task1_mg_sh` … `task5_rg_as` are not stored; the encoder sends 0 | In this build the function that selects the counter returns the plain task index, so only `task1`..`task5` are counted | 0x145533C60 → 0x1413201C0 |
| 2 | `QuestHash` is stored as a copy, `QuestGroup` is not | the hash rule needs the hash in the table (partial unique index; it also survives removal of the quest). The group is computed from `is_account_quest` (1 account, 2 character) | 0x145747800, 0x1455C8150 |
| 3 | Counters stay five columns | same as the struct; a quest has at most 4 kill tasks today, the extractor stops at more than 5 | SDK, data |
| 4 | No table for account quests | `is_account_quest` is false in all 727 quests | data |
| 5 | No row-per-completion log | nothing in Rise reads one; `count` and the dates are the stored history | SDK |
| 6 | Dates are UTC; 0 ticks = NULL | N-12. The client code uses the local time of the machine (`FDateTime::Now`), so the encoder converts to the server time zone (UTC+3: observed in `AccepDate`, `docs/phase-5/re-turn-in-answers.md`) | 0x141464850 |
| 7 | What a turn-in gives beside items is stored as owed in the turn-in's transaction and set to 0 by the save that holds it | the experience and battle points of a character are written by its save, not by the turn-in. A crash or a lost answer between the two would lose or double them | server: Phase 5 Task 8 |

### Who writes which part of a row (Phase 5 Task 8)

| Writer | Writes | Never |
|---|---|---|
| character save | inserts an accepted quest with `count` 0; raises the counters of the same acceptance; reopens a finished row for an acceptance after its `completed_at`, with the same `count`; sets the owed values to 0 that it wrote | `count`, `quest_hash` and `completed_at` of an existing row, `completed` = 1, a delete |
| abandon job | deletes a row with `count` 0; sets any other one back to `completed` = 1 with counters 0 and no `expires_at` | `completed_at`, `count`, `repeatable_at` |
| reset job (GM, daily) | deletes rows, finished ones too; refused while one of them is owed something. The daily one writes its day in `character_quest_reset` and `account_quest_reset` in the same transaction; for a quest of the account it deletes the rows of the other characters as well, but those still owed something | anything of another quest |
| accept with items (Task 9b, in the item transaction) | a new row, or a finished one with the same `count` reopened for an acceptance after its `completed_at`; anything else refuses the transaction | `count`, `quest_hash`, `completed_at` and `repeatable_at` of an existing row |
| turn-in transaction (Task 11) | `completed` = 1, `count` + 1, counters 0, `accepted_at`, `completed_at`, `repeatable_at`, the owed values; only over a row with the same `count`, nothing owed, and open or finished before this acceptance; without a row it inserts one with `count` 1 | `quest_hash` of an existing row |
| spin of the wheel (Task 14, a job of its own) | as the accept with items, and the next spin in `player_event_timing`; may run twice | as the accept with items |

Each row of a save has its own savepoint: a row that breaks a constraint is left out, the save goes through. At the login a row that breaks the rules (`completed` other than 0 or 1, a finished row without `count` or `completed_at`) refuses the entry.

### Quest state: what is stored and what is computed

| State (`EQuestStatus`) | Source |
|---|---|
| 0 GorevAlinmadi (not taken) | no row, or a completed row that may be taken again |
| 1 GorevAlindi (taken) | `completed` = 0 |
| 2 GorevTeslimEdilecek (ready to turn in) | computed: kill counters reached, or items in the inventory |
| 3 GorevBitti (finished) | `completed` = 1 |

### Messages that carry quest state

All are UDP RPCs of the player character; no TCP layout carries quest state.

| RPC | Direction | Content |
|---|---|---|
| `GetServerQuest` → `UpdateAcceptedCompletedQuests` | request / reply at login | all accepted and all completed quests as `QuestStatusCPP` |
| `AcceptQuest`, `ServerGiveQuest`, `TurnInQuest(Quest, RewardIndex, QuestNpc, IsRemote)` | client → server | the Quest object |
| `ClinetNewAcceptQuest`, `SendClinetUpdateQuestTask`, `ClinetUpdateAcceptedQuest` | server → client | one `QuestStatusCPP` |
| `ClinetCoplateAcceptQuest`, `ClinetGiveQuest` | server → client | `Index` |

The only capture of the login reply (frame 1620) has both lists empty.

### What must survive logout

- Accepted quests with their counters and dates.
- **Every completed quest, permanently.** The client needs the whole list for quests that can be done once, for previous quests and for the opposite-faction check. All these checks compare `quest_hash`, which the row carries.
- Limits per hour, day, week or month need no history: `repeatable_at` is enough.
- The wire still carries the Quest object. The server translates in both directions through `content.quest_map` (`quest_map.md` section 4).
- Time-limited quests: the SDK function `ControlAndClearHourlyQuests` suggests that the server leaves a completed quest out of the list once `repeatable_at` has passed (not observed).

Proposed use of the single row per quest and character (no Rise source shows the server side):
- Taken again: `completed` and the counters return to 0; `completed_at` and `count` stay, so "done before" is not lost.
- Cancelled: the row is deleted if the quest was never completed; otherwise `completed` returns to 1.

### The hash rule

The client keys accepted and completed quests by `QuestHash`, not by the quest (QuestSubsystem: `AcceptedQuests` is a `TMap<int32, Quest*>`, the completed quests a set of int32). Before a quest is offered (0x1455C8150) it is refused when:
1. its hash is in the accepted set (already accepted, also by another quest of the same name);
2. its hash is in the completed set, unless `is_repeatable_quest` is true and the global switch `IsRepeatableQuestsDisabled` is off (already done);
3. `lock_quest_id` is set and the hash of that quest is not in the completed set (previous quest);
4. `friend_quest_hash` is in the accepted or the completed set (opposite faction, 0x1455C7AA0);
5. the conditions of `IsQuestLevel` fail.

The server applies the same rules to `quest_hash` of the rows of the character. Rule 1 is also a database constraint (partial unique index).

**Rows of removed quests** (`content.quest_map.removed_in_build` set; proposal, Rise behaviour not observed):
- They are not sent to the client, which could not load the asset. **Completed rows still count on the server, by their stored hash (K228 (1)):** a quest of the same name, or the same quest after it came back, cannot be done again. So the server may refuse a quest the client offers.
- An open row of a removed quest would still hold its hash in the partial unique index and block a same-name quest that the client offers. When the character is loaded, the server therefore treats such a row like a cancellation: deleted if the quest was never completed (`completed_at` NULL), otherwise `completed` = 1 and the counters 0. The import never writes `game` tables; the registry step only reports how many open rows are affected.
- If the quest comes back (same path, or a declared move), the kept completed rows count again.
- A removed quest that is the `lock_quest_id` of another quest leaves that quest locked for everybody who has not finished it; who has finished it passes rule 3 on the server by the stored hash. The import keeps the dependent quest (its `lock_quest_id` refers to `content.quest_map`, which keeps the removed quest, K74), the registry step reports every remaining quest whose lock quest has no asset in the build, and the operator declares a move back or accepts the lock. (No lock quest is removed in this build.)

Disabling works in two ways. The disabled lists of QUEST_MANAGER compare the **path** (0x145745870), per nation. A global list compares the **hash** (0x14C33F8E8, filled by a console command at 0x14570B760; table `content.quest_disabled_hash`); a hash entry also blocks every quest of the same name. Today 6 of the 113 disabled-only quests share their hash with an active quest.

### Daily reset and the wheel (K44)

| Rise structure | Meaning | Stored in |
|---|---|---|
| `EQuestDailyResetType` {All, Character, Account} | scope of a reset | `character_quest_reset`, `account_quest_reset` |
| `GetUserQuestDataJson(character_id, QuestList, ResetedQuestInfo, ResetQuestCharacter, ResetQuestAccount)` | the loader resets while loading and reports what it removed | the reset tables hold the last reset per scope |
| `QuestResetInfo` (Quest, completed, dates, QuestHash, QuestGroup, DeleteType) | one removed quest, returned by the loader | not stored: it is the removed row itself; `DeleteType` is unresolved |
| `LogQuestResetInfo` (PartyMemberList, strMessage) | log record of a reset | log tables (later group) |
| console `quest.addresetquesthash`, `clearresetquesthash`, `dumpresetquesthash` | the set of hashes a reset clears | `content.quest_reset_hash` (schema only) |
| console `quest.setresettime` | time of the daily reset | server setting `quest.reset_time` (`game.server_settings`, group 14a) |
| `EQuestOperationType` {UpdateKillCounters, ResetQuests} via `Server_GmQuestOperation(strPlayerName, OpType)` | GM command | no table |
| `EQuestTimeProcessType` {ExpirationTime, RepeatableDate, AcceptDate, CompleteDate} | which date `GetQuestProcessDateTime` computes | `expires_at`, `repeatable_at`, `accepted_at`, `completed_at` |
| `PLAYER_EVENT_TIMING` (ID, data_type, character_id, account_id, dynamicwheeltime, randomantideftime) in `PlayerControllerNative.EventTimingInfoAllDB` | timer of the dynamic wheel | `game.player_event_timing` |
| `Server_CanSpinRandomDynamicQuest`, `Server_GetRandomDynamicQuest` → `Client_GetRandomDynamicQuestRequest(bIsParty, QuestSystemType, Quest)` | spin check and result | the result is an ordinary row here, with `expires_at` (240 minutes) |

No Rise structure holds a number of spins left; the only wheel state is `dynamicwheeltime`. Client server settings with their defaults, proposed as keys of `game.server_settings` (group 14a): `quest.EnableResetDailyQuestSystem` true, `quest.EnableResetDailyQuestLogs` true, `quest.CheckQuestNeedZone` true, `quest.IsKillQuestCounterActive` true, `quest.IsMonsterKillQuestCounterActive` true, `quest.IsPlayerKillQuestCounterActive` true, `quest.QuestTaskUpOppositeNation` true; `quest.setresettime` and `IsRepeatableQuestsDisabled` without a visible default.

### Limit of accepted quests

The client shows "You can have 5 quest at max" (`WBP_QuestListMain`, `WBP_QuestQuide`; in the second one an integer constant 5 stands shortly before the text). This is a rule for the server, not a constraint of the table.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Values of `completed`, meaning of `count` | encoding of the login reply | observation: accept and complete one quest on the official server |
| 2 | Closing open rows of removed quests on load (section 4) is a proposal (guessed): does the official server drop them, keep them, or never remove quests with open rows? | patch handling | observation after an official patch that removes a quest |
| 3 | Time zone of the official server | dates on the wire | observation |
| 4 | `Index` in ClinetCoplateAcceptQuest and ClinetGiveQuest: list position or something else? | catalog, not this table | observation |
| 5 | Is a cancelled quest removed, and does the official server keep a completed row while the quest is active again? | re-accepting | observation |
| 6 | Daily reset time and the list of reset quests (the wheel has waits instead of spins per day, K227 (4)) | may need one more column or setting in Phase 5 | observation; not designed now |

## 6. Verification

- **Round trip:** accept, count, complete, re-accept; the record built from the row equals the `QuestTaskStatus` fields that went in.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
