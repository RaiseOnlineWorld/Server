# The New Year event on the official server: what the recording of 2026-12-22 holds

Source: `official-drop-all-20261222` (200912 + 211230), 20:11:28 to 21:56:13, client build 2026-12-17. Maps: Dorion 1 until 21:07:55, then Protean Kingdom 1 and 3. Publisher = `docs/research/web/2026-12-17-patch-17.0.0.md` (this repository).
*Observed* = read from the wire. *Inferred* = fits, not proven. *Not seen* = looked for, absent. No player names or ids are in this file.
**The user killed one Snowman.** Every rate below that would need more kills is therefore left out.

## 1. Monsters

Seen from 20:42:22 to 20:47:03, while the user crossed one region of Dorion. Before and after: none. Other event monsters (62001, 62005, 62018, 62020): not seen.

| | Snowman 62002 | Chestmunch 62006 |
|---|---|---|
| Actors / openings | 15 / 28 | 15 / 41 |
| Spawn entry | level 70, HP 200, mana 25, nation 3, unit type 2, box drop type 0, clan -1 | the same |
| In view at once, at most | 8 | 7 |
| Deaths seen | 12 | 9 |
| Normal swings (0x26) | 30 | **0** |
| Skills | Snowball Explosion, Charcoal Throw (`monster-skills-evidence-official.md`) | none |

- **Size:** no scale is sent in the entries.
- **Place:** one region, x -162,000 to -132,700, y -14,000 to 3,700. Both kinds stand mixed. The nine areas the coordinator mentioned are neither confirmed nor refuted: only this region was crossed.
- **Respawn:** the monster is visible with 200 HP again 67.2 s (8 cases, 67.16 to 67.33) after its death; the corpse is hidden 7.0 s after the death (6.7 to 7.4). So 60 s from hiding to coming back (inferred).
- **Regeneration:** +10 HP (5 %), seen four times.
- **Aggression:** the Snowman fights back when hit. Whether it attacks first was not tested: in the one own fight the user struck first. Chestmunch never struck; our table gives it only `FleeMode`. Its flight was not measured: positions are not decoded.

**Damage**
- Every hit takes **20**, whoever strikes: 10 of the user's 11 hits (level 20), the last one took the 10 left. On all event monsters the HP falls by 20 (147 updates), 40 (22, two hits in one update) or 10 (37; fits a hit with a regeneration or the last hit).
- So 200 HP are 10 hits.
- **Only the basic attack** is supported, not proven: 326 attack records on the two kinds, all of attack kind 1, and **no** skill record of any player names one of them. The user's 5 casts of Smash (30325854) on the Snowman were all refused (s2c 0x20 with 0). The user cast Smash at nothing else, so the refusal may have another reason. No record with damage 0 was seen.

**Reward of the one Snowman** (20:42:57, player level 20)
- Experience +54. The drop tool measured the user's total factor as 9, so the base is 6 (inferred).
- No gold.
- A box, taken by the pet: 1 Snowball 650005220 (stackable, not bound) and 1 item **800655000 = bingo number**: `Duration` **86**, `ItemFlag` 10 (not tradable), an end time 60 days ahead. That `Duration` is the number on the bingo card is inferred: the card's columns run up to 90, and an amount of wear makes no sense for this item.
- The user opened the box afterwards: it was empty.
- A box appears within 0.6 s of all 21 observed deaths (by time; other boxes open nearby too). Contents of other players' boxes are not sent.

## 2. The server-wide bonus

**No record that carries it was found.**
- `ClientExternalBonusInfo` came once, at the login (20:11:33), with the king's and the achievement bonus; **every value is 0**. It does not come at the changes of map.
- The game state's properties do not change during play except the clock and one king title. Its 8 opening blocks are read only up to the auction tax, 3,100 to 4,100 bits stay unread, so a value there cannot be ruled out.
- **The rise from 9 to 9.2 is not the event:** at 20:48:34 the user used the scroll "Exp Scroll %20" (magic 30028691, `ExpPct` 20). The first kill after it is the one at the 2284th second (20:49:32).
- So 300 % experience can only be derived from the amounts, not read. Battle points, gathering and craft bonuses: nothing to measure in this recording.

## 3. Event state, bingo, notices

| Record | When | Content |
|---|---|---|
| c2s `ServerGetEventStatusMap`, s2c `ClientRecvEventStatusMap` | at each of the 3 entries | the list is **empty**: New Year is not announced here |
| `SetZoneName` | at each entry | name, number, `isEventZone` false |
| `Client_UpdateSequentialDetails` | first login only | the sign-in calendar: `DailyRewardIndex` 3, `EventHash` 0 |
| c2s index 153 (`Server_GetBingoTicketInformation` by the shift), s2c `Client_GetBingoTicketData` | 20:17:42, the user opened the window | see below |
| s2c 0x37 `event_score_update` | 20:30:08 to 20:34:03, 215 times | `event_id` 10, scores of two teams; a team event, no link to New Year seen |
| `Client_ReceiveSystemMessage` type 1 | at each entry | a text whose length changes exactly with the map's name: a greeting (inferred) |
| `write_log_from_server` 0x27 | 15 times 20:51:49 to 20:52:03, twice 20:59 | the first 15 fall together with the user's bank actions |
| Chat, announcements, timers, "Lucky Event", calendar of events | - | not seen |

**The bingo card** (before any number was registered): `Status` true, `RetCode` 0, a background colour, three rows of nine cells with five numbers each; 0 = empty cell.

| Row | Numbers |
|---|---|
| 1 | 1, 29, 59, 65, 71 |
| 2 | 15, 37, 52, 76, 87 |
| 3 | 7, 30, 45, 61, 84 |

Every number stands in the column of its ten: 1 to 10 in column 1, 11 to 20 in column 2, up to 81 to 90 in column 9. Every number has a `RegisterTime` (0) and every row a `RewardTime` (0). The message also carries three `rewards`: 800021000 (+2,750 maximum HP), 800022000 (+325 defence) and 800023000 (Heroism Scroll), each `Amount` 1, `Duration` 10, flag 10, `Droprate` 10,000. That row n gives reward n is not said. The user's number 86 is not on this card; the user did not register it.

## 4. Santa in Dorion

**Present:** NPC **62019 "Ayaz Ata"**, class `NPC_C`, at **-107,859 / -3,496 / -251**, opened at 21:07:29 after the gate to that town. HP 1,000,000 (the other NPCs have 100,000), level 70. `InitNpcClinet`: `NpcType` and `SellingGrup` not sent (0), so no shop.
Its opening block goes on with handle 73, a path to the widget `WBP_QuestListMain`, and a welcome text, as for the other quest NPCs. **No quest list is sent**; the client has it from its own files.
The user passed by and did not open it: no quest of 657 to 666 was accepted, handed in or listed as a call.

## 5. Christmas trees

**New for us:** 19 gathering nodes of the class `Lv_1_XmasTree_C` stand in the same region as the Snowmen (20:42:27 to 20:46:42). The name is not in our documents or content migrations. Nobody was seen gathering at one, so tool, turns and yield are unknown.

## 6. Craft, Death Match, PvP event

None of them left a record: no craft call, no snowball mode, no PvP registration or ranking.

## 7. Against the publisher's text

| Statement | Recording |
|---|---|
| Snowman drops Snowball and a bingo number that cannot be traded | agrees (one kill; flag 10) |
| Chances 50, 20, 10 % and so on, doubled with Farm Premium | not testable with one kill |
| Santa stands in Dorion | agrees |
| Chestmunch in Dorion | agrees; in Death Valley: not visited |
| Three rows on the bingo card | agrees |
| Bingo rewards HP, Defense and Heroism Scrolls | agrees, all three |
| Contradictions | none found |

## 8. What part 2 must show

1. Kill at least 50 Snowmen and 50 Chestmunch with the basic attack, everything picked up, the premium noted. Even 50 give a 10 % chance only within about 3 to 22 %.
2. Use one skill that surely works on another monster just before, then on a Snowman.
3. Stand 2 minutes near a Snowman without hitting it (does it attack first?), and let one Chestmunch flee.
4. Open the NPC Ayaz Ata in Dorion, look at every quest, accept one and hand one in.
5. Register the bingo number 86 and one number that is on the card.
6. Gather one Christmas tree to its end.
7. Craft one snowman and one Christmas Present Box, then open the box.
8. Be in Dorion or Death Valley at the full hour for the Santa boss, in Narungard at 23:00, and in the Death Match at 19:00.
9. Open the event calendar and the "Lucky Event" window once.
