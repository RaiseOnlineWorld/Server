# Quests on the official server: evidence from the recording of 2026-12-22

Source: official client build 2026-12-17, one character (rogue, level 15 to 24), XP premium active (+500 % exp, +80 % gold, +20 % drop). Zone UDP, read with `tools/drop-tables` on `phase-8/t28a-evidence`; every call named here was read to the last bit. Times are clock times of the recording machine. No player name, id, address or token is in this file. Content = `data/builds/2026-12-04/data/quests/pak_quest_assets.jsonl`.

**Observed** = in the recording. **Read from it** = a conclusion, with its limits.

## 1. The calls (all on `ModularPlayerCharacter_C`)

| Call | Direction | Index new (old) | Parameters seen |
|---|---|---|---|
| `GetServerQuest` | c2s | 215 (205) | none; once at login |
| `UpdateAcceptedCompletedQuests` | s2c | 264 (254) | accepted list, completed list; once, 0.1 s after the request; 8,250 bits |
| `ClinetRecvSkillOpen` | s2c | 207 (197) | empty; at login |
| `AcceptQuest` | c2s | 189 (179) | `Quest` by asset path, `QuestNpc` = the NPC's NetGUID |
| `ClinetNewAcceptQuest` | s2c | 206 (196) | the new entry: quest, `AccepDate`, `QuestHash`, `QuestGroup` 2, no progress |
| `SendClinetUpdateQuestTask` | s2c | 141 (135) | `Index` in the accepted list, the whole entry with the new counters |
| `Server_TeleportQuestSlot` | c2s | 245 (235) | quest, `QuestIndex` not sent (0), `MonsterId` |
| `TurnInQuest` | c2s | 262 (252) | quest, `RewardIndex` -1 always, then either `QuestNpc` with `IsRemote` false, or no NPC with `IsRemote` true |
| `ClinetCoplateAcceptQuest` | s2c | 203 (193) | `Index` of the finished quest in the accepted list |
| `AddInfoLogWindow` | s2c | 190 (180) | the refusal text, colour red |

After the first use the client names a quest by its NetGUID instead of the path. `ClinetGiveQuest` (giving a quest up) was not used.

## 2. Accept

11 accepts, each answered by `ClinetNewAcceptQuest` 0.11 to 0.22 s later. `AccepDate` is in 100 ns ticks of the server's LOCAL time (UTC+3), with 10 ms steps; entries of the login list have whole seconds. `Welcome` also gives its token item at the accept: `ClientReceiveLoot` "Talk to Agatha" 910347000, `Picket` false, before the accept answer. All other gifts below have `Picket` true.

## 3. Progress

One `SendClinetUpdateQuestTask` per counted kill, in the same second as the kill, until the count is reached; the last kill (10 of 10) is sent the same way and nothing else marks the quest as ready. Two kill tasks count in `task1` and `task2` of one entry (Sweeping Boars 5 + 5). `Index` moves down when an earlier quest is finished. Bring quests send no progress.

## 4. Turn-in and its answers

Order within one frame, 0.05 to 0.20 s after the request:
1. `UpdateInventoryNativeRobItemClinet`: the brought items leave the bag (the new stack count)
2. `ClientReceiveLoot` per reward item, in the order of the reward rows
3. `ClinetCoplateAcceptQuest(Index)`
4. gold: `ChangeGoldClinetSend` type **2**
5. exp: `UpdateExpClinet` + `ChangeExpClinet`; with a level-up instead `ChangePlayerLvlMultiCast`, `ChangePlayerLvlClinet`, `ChangeExpClinet`, `ChangePlayerLevelMulticast`

No repeat or reset record and no second full list was sent. No dialog call was seen; the dialog is the client's own.

- **Remote turn-in works:** 8 of the 11 finished quests were turned in with `IsRemote` true and no NPC; the other three at the NPC.
- **Full bag:** the turn-in is refused as a whole, nothing is taken or given, only the text comes: "Quest could not be completed. (Your inventory was full)". 4 refusals, then success after items were destroyed.
- **A quest already finished:** two more turn-ins of Manki Mischief got NO answer at all.
- **Quest teleport:** each costs one item of the stack in bag slot 24 (`UpdateInventoryNativeRobItemClinet`, -1); content names 910352000 as `SlotTeleportItemNum`. That slot's item number is not in these calls.

## 5. The quests against content

Exp columns: content without / with premium, and what came. Gold: content and what came.

| Quest (asset) | Task | Exp content | Exp came | Gold content | Gold came | Items came | Same as content |
|---|---|---|---|---|---|---|---|
| Forging the Trail (ForgingtheTrail) | bring 2 Essence | none | none | none | none | 310110025 Bronze Earring, 2 times, flag 10 | item and flag yes; the count of rows for the rogue was not compared |
| Lepicorn Threat | kill 10 x 52006 | 4800 / 5280 | 5280 | 4800 | 4800 | none | yes |
| Lepicorn Loot | bring 3 Essence | 2400 / 2640 | 2640 | none | none | 320110025 Bronze Necklace, flag 10 | yes |
| Glimmerwing Grounded | kill 10 x 52008 | 6000 / 6600 | 6600 | 6000 | 6000 | none | yes |
| Glimmerwing Relics | bring 3 Essence | none | none | none | none | 889012000 and 889018000, content 60 each, flag 10 | yes (stacks show 60 each) |
| Manki Mischief | kill 10 x 52009 | 8000 / 8800 | 8800 | 8000 | 8000 | none | yes |
| Manki Harvest | bring 5 Essence | 6000 / 6600 | 6600 | none | none | 340110025 Belt of Town Guard, flag 10 | yes |
| Monkster's Challenge | kill 1 x 52010 | 10000 / 11000 | 11000 | none | none | 379221000 Common Upgrade Scroll, content 3 | yes (stack shows 3) |
| Sweeping Boars | kill 5 x 52022 and 5 x 52023 | 5000 / 5500 | 5500 | none | none | none | yes |
| Trial of the Adept (RentItem) | bring 1 Essence | 100797309 / 461210719 | 461210719 | none | none | 14 items, section 6 | yes, same order |
| Welcome | bring the token | 10000 / 11000 | 11000 | none | none | none | yes |

- **Exp with a premium is content's own second value (`ExpWithPremium`)**, not a percentage of the first: the +500 % of the premium is NOT applied to quest exp.
- **Gold gets no premium bonus** (three of three equal to content, although kills give +80 %). **Items get none** either: the counts are those of content.
- Without a premium: not recorded.

## 6. Trial of the Adept: 14 items for 7 days

Turned in 20:45:37 at its NPC. All class-2 rows of content, in content's order, one each: 245001517, 245002517, 245003517, 245004517, 245005517, 110470047 (2), 160240047, 320750132, 330730265 (2), 310670109 (2), 340180121. Item flag 0, durability full, `RemainingRentalTime` 0.

`ExpirationTime` 1798577132 for all. Read as UTC that is 2026-12-29 20:45:32, seven days after the turn-in by the LOCAL clock. So: content's 10080 is in **minutes**, and the server writes its local time (UTC+3) as if it were unix time.

## 7. Exp far above one level: one gain, one level

| Time | Gain | Level before -> after | Exp after (`exp`) | Needed for the new level (`newExp`) |
|---|---|---|---|---|
| 20:45:37 | quest 461,210,719 | 20 -> 21 | 461,190,514 | 43,736 |
| 20:48:26 | 2,304 | 21 -> 22 | 461,149,082 | 51,497 |
| 20:49:32 | 2,355 | 22 -> 23 | 461,099,940 | 60,244 |
| 20:49:47 | quest Welcome 11,000 | 23 -> 24 | 461,050,696 | 73,180 |

- **Observed: every gain gives exactly ONE level**, however much exp is there. The rest is kept in full, not cut to the new maximum. Nothing rises between two gains: 169 s passed at level 21 with 461 million exp.
- **The arithmetic is exact in all four:** exp after = exp before + gain - maximum of the OLD level (for example 461,190,514 + 2,304 - 43,736 = 461,149,082).
- **The server does it, not the client:** the values stand in the server's own record.
- **`newExp` is the maximum of the new level**, equal to `LEVEL_UP` in content for all 9 level-ups of the recording (levels 16 to 24).
- `UpdateExpClinet` is not sent at a level-up; `ChangePlayerLvlClinet` carries the new value.
- `newPoints` and `newSkillPointFree` are totals of free points: they fell when the user spent some and otherwise rose by 3 and 2 per level.

**Differs from ours:** `crates/ro-game/src/progression/level.rs` line 55 loops (`while`) over several levels in one gain; `docs/phase-3/guessed-values.md` line 102 says so as a guess. The official server does one step per gain. Not seen: the behaviour at the level cap.

## 8. HP at a level-up (new, also differs from ours)

At all 9 level-ups the server first sends HP filled to the OLD maximum, then the new maximum with that HP. In 8 of them HP was below the maximum before, for example 104 of 161, then 161 of 161, then 161 of 171. In the ninth it was already full. So a level-up heals to the old maximum. MP came at the old maximum too, but the last MP record before was already full each time: undecided. `guessed-values.md` line 103 ("no HP or MP refill at a level-up") is wrong for HP.

## 9. The sent text (`FText`), open since Phase 1 (G-X-01)

`AddInfoLogWindow`, 986 bits, four times, read to the last bit: send bit 1; flags u32 = 8; history type u8 = 0; namespace FString (empty); key FString (32 hex characters); source text FString; then send bit 1 and the colour as four f32 (1, 0.0003, 0.0003, 1). This is the form for a text with a key (history type 0) only.

## 10. Not found out

- The turn-in without a premium, a repeatable quest, a quest given up, a party's shared kill, a choice of reward (`RewardIndex` was always -1).
- What a turn-in too far from the NPC, or with too few items, gets.
- Whether the refused turn-in needs one free slot per item: it failed until the user had destroyed several stacks; the number of free slots was not counted.
