# Server research, group C: Phase 7 rows waiting for a recording or a measurement (2026-12-25)

Rows: `.superpowers/sdd/plans/SERVER-RESEARCH-C.md` (14 rows of `docs/phase-9/open-list.md`). Order of work per row: the graph and our own data (build snapshot `data/builds/2026-12-17`, imported tables, earlier RE documents), then RE questions for the peer, then public sources. Nothing here was taken from `docs/research/local` or the banned fan sites.

Confidence marks:

| Mark | Meaning |
|---|---|
| **client data** | a table, level or text the 17.0.0 client ships |
| **official** | a patch note or an official forum post (staff or moderator) |
| **online-guessed** | a public source that is not official |
| **still open** | none of the above settles it |

Sources:
- `PN x.y.z` is the publisher's patch note at `https://www.riseonlineworld.com/en/patch-notes/<slug>`, read 2026-12-25.
- `F <id>` is a thread of the official forum, `https://forum.riseonlineworld.com/konular/<slug>.<id>/`, also read 2026-12-25.
- `snapshot` is `data/builds/2026-12-17/`.

## Summary

| Row | Answer in one line | Confidence |
|---|---|---|
| P9-120 | Dungeon rooms (8 levels, clan boss included) carry `RoomType::Dungeon` (4); the two party arenas carry `PartyvsParty` (2). The five event rooms (Blood Valley, Crystal Fortress, Inferno, Death Match and Snowball, Mount Race) use their class default, which is not read yet | client data (part); RE for the rest |
| P9-128 | The Death Valley hourly boss is 62001 "Santa Claus" in level slot `LunaskarArchdemon_0` (`RegTime` 3600 s). 62018 and 62020 are identical client rows that no level places, so one of them is the Narungard 23:00 boss. The bingo answer is server-side | client data and official (part); user and recording for the rest |
| P9-129 | Snowball mode = `DMCharacterData` preset 3: 14 class presets, level 85, awake 10, the same Christmas outfit with a Candy Cane in each hand, 9,999 Snow Balls, skill bar slot (0,0) = skill 30075619 | client data, matching official |
| P9-130 | Svaland and the dungeon keys are settled already. The wire numbers of the event zones and the castle-war zone are not in any client table | still open (recording) |
| P9-131 | The answers to the lucky-draw `join` and `winners` socket calls are server output | still open (RE for the shape, recording for the values) |
| P9-147 | The premise is out of date: monster casts come from `npc_agree_mode` and `npc_swing_skill`, which are built. No fallback is needed | client data and code |
| P9-185 | Both rules are official (PN 5.0.4, PN 11.0.0). The client does not enforce them (RE), so the server does | official |
| P9-340 | 15000 Land of Despair = `L_SoloDungeon`; 15500 Dragon's Lair = `L_ClanDungeon`, matched by their monsters to official texts | client data and official (not wire-confirmed) |
| P9-270 | The gear-score part is official for Inferno only (PN 11.0.4). Brackets by level exist (PN 5.0.1), but no source names the moment the level is read | official (part); RE for the rest |
| P9-271 | The ticket limit, sale times and prizes vary per draw (official). No public number for 10 tickets, 30 or 60 minutes, or the spin-board chances | official (rule); still open (values) |
| P9-272 | Phase 5 content 0177 already holds the observed level, HP and MP of 62002 and 62006, plus rule values that differ from Phase 7's. The bingo chip in the drop rows is the wrong year | client data, observed; conflict to resolve |
| P9-273 | 16 Phase 7 settings can be registered from official text now (table in that section) | official |
| P9-132 | King-title bonuses come from the server; no official text. The king's note has no source | still open (RE, recording or user) |
| P9-171 | Official respawn rules for Death Valley (bosses every 1 to 4 h, the four skill-book bosses every 4 min, +20 % health). No monster statistics | official (part); recording for the statistics |

---

## P9-120: which `RoomType` the official server sends in `ClientEventStartNotify`

**Answer.**
- The enum is `RoomType` (`catalog/enums/rise/event.toml:508`): Event 0, PvP 1, PartyvsParty 2, ClanvsClan 3, Dungeon 4, None 5.
- The start notify is called by the room blueprint itself, with its own `RoomType` as the argument. RE part A (`docs/phase-7/re-partA-events.md` A8) found that call in the `EventRoom_Bp` ubergraph.
- So the value sent is the `RoomType` of the placed room actor: its per-instance value if the level sets one, otherwise its class default.

**Instance values the levels set** (snapshot `data/levels/level-actors.jsonl`, origin `instance`):

| Level | Room class | `RoomType` |
|---|---|---|
| L_SoloDungeon, L_SwampDungeon, L_LavaDungeon, L_AbondenersCaveDungeon, L_Svaland, L_KalebDungeon, L_ClanBoss, L_ClanDungeon | `EventRoom_Dungeon_C` | `RoomType::Dungeon` (4) |
| L_8v8Arena | `EventRoom_Bp_C` | `RoomType::PartyvsParty` (2) |
| L_MageTournement | `EventRoom_MageTournement_C` | `RoomType::PartyvsParty` (2) |
| L_BloodValley | `EventRoom_Bp_C` | no instance value: class default |
| L_CrystalFortress | `EventRoom_Bp_CFW_C` | class default |
| L_InfernoTemple | `EventRoom_Bp_COM_C` | class default |
| L_DeathMatch, L_SnowBall | `EventRoom_DM_C` | class default |
| L_MountRace | `EventRoom_Mount_C` | class default |

The castle war runs attached in its level, and no room actor was found in `L_CastleDefenceWar` in this export.

**Corrections.**
- `re-recordings-retriage-recalibration.md` says the placed rooms carry no `RoomType`. That is wrong: ten of them do (table above).
- The bands of `EEVTRoomType` (1 to 8, 100 to 105, 201) in `re-events.md` 7-03 belong to the event definition, not to this parameter (RE-MASTER-QUEUE P7-R1, 17.0.0 export).

**Confidence.**
- **Client data** for the dungeons, the clan boss and the two arenas.
- For the five event rooms, the class default is not in our asset export. This is an RE question (below). Uninitialised it would be 0 = Event.

**What the server should do.**
- Keep `content.zone_definition.room_type` as the source; it already agrees with every instance value above (Dungeon 4, PartyvsParty 2).
- The event levels stay 0 (Event), `guessed`, until the RE peer reads the five class defaults. No recording is needed if they are readable.

## P9-128: Santa as a boss, the bingo answer, and the Death Valley boss

**Official** (PN 17.0.0 page, summarised in `docs/research/web/2026-12-17-patch-17.0.0.md` lines 14 to 18): the boss appears in the middle of Death Valley every hour, and in Narungard daily at 23:00 (a clan is needed to enter).

**Client data.**
- Death Valley level `L_IsleOfConquest_Revize`, spawner slot `LunaskarArchdemon_0` (zone 6000, `EnableSlot` true, radius 1500), has one entry: **62001 "Santa Claus"**, `RegTime` 3600 s, `MaxRegTime` 3660 s, `DisappearTime` 10.
  - That is the hourly Death Valley boss, and it matches the official "every hour".
  - 62001 uses the `SantaBOSS` model and has two agree turns (skills 29951063 and 29951062).
- **62018 and 62020 "Ayaz Ata"** (model `AyazAta`, `AnimBP_Monster_Ayazata`):
  - Their rows in `monster-info.jsonl` are identical in every field except the id.
  - No level of 17.0.0 places either one.
  - So the client cannot tell them apart, and whichever one the server spawns at Narungard 23:00 looks and behaves the same on the client.
- The quest NPC 62019 is a third, separate actor, placed once in Dorion (`docs/phase-9/re-p9-k308-ayaz-ata-single-placement.md`).

**Bingo answer.** The client does not send the number; the server picks it (`docs/phase-9/re-p9-bingo-coupon-register.md` Q4). The card struct and its result codes are known (`re-p9-bingo-task29.md`): `RET_BINGONUM_SET_SUCCESS` 3, `_FAILED` 4, and row rewards 11 to 13. Which message carries the answer after `Server_RegisterBingoNumberCoupon` is an RE question (below). The number chosen is server output.

**Confidence.** Client data plus official for the Death Valley boss. The choice between 62018 and 62020 has no client-visible effect; it is a user decision (question 1). The bingo number stays a recording.

**What the server should do.**
- Death Valley: spawn 62001 hourly at that slot with the level's timing (client data, not `guessed`).
- Narungard 23:00: spawn 62018 (`guessed`) and leave 62020 unused until a recording shows otherwise.
- Bingo: keep "first open number" (`guessed`) and answer with code 3, or 11 to 13 when a row completes.

## P9-129: death match and snowball mode (T17)

**Client data:** `dump_ram_DMCharacterData.jsonl` (48 rows, imported as `content.deathmatch_character_data`, mapping `docs/data/mapping/deathmatch_character_data.toml`). The client keeps the rows whose `EventID` equals the zone's preset id.

| Preset (`EventID`) | Rows | Level / awake | What it is |
|---|---|---|---|
| 0 | 6 | 65 and 85 / 10 | three Priest support presets at each level |
| 1 | 14 | 85 / 10 | death match, full gear per class preset |
| 2 | 14 | 65 / 10 | death match at level 65 (PN 9.3.1 moved the 17:00 death match to level 65) |
| 3 | 14 | 85 / 10 | **snowball mode** |

**Snowball mode (preset 3).** All 14 class presets (JobID 1001 to 4004) have the same loadout:

| Equipment slot | Item |
|---|---|
| 6 and 8 (both hands) | 810470000 Candy Cane |
| 14 | 810638390 Christmas Wing |
| 15 | 817650000 Xmas Costume Helmet |
| 18 | 817660000 Xmas Costume Body |
| 22 | 820631000 Xmas Cloak (2027) |

- Inventory: 389047000 Snow Ball × 9999.
- Skill bar: one slot, bar 0 slot 0 = **30075619 "Snow Ball"**.
- The stats and skill points stay per class (for example Warrior Attack: strength 255).

**Official confirmations.**
- PN 17.0.0 and PN 12.0.0: "You'll spawn in a Christmas outfit with a Candy Cane in each hand", daily at 19:00.
- PN 15.0.0 (35): death-match characters are level 85, awake 10.
- PN 12.0.1: the snowball cooldown went from 2 s to 1 s.
- The choice window: PN 10.0.0 (122) "you will have to choose another class when you die"; PN 10.0.1 (11) updated the class selection.
- Skill bars: PN 14.0.0 (21) "abilities are removed from the skill bar when the character dies" after a "skill bar load".

**Correction.** `re-p9-129-snowball-mode.md` puts "Snowball Explosion" 29951060 on the bar. The preset bar holds only 30075619; 29951060 is the Snowman monster's cast (`docs/phase-5/monster-stats-measured.md` line 144). The same document's "clothes and level are server-assigned" is also superseded: they are in this table.

**Confidence.** Client data, matching official text. The row is answered. Only the exact window flow (which presets the window offers per death) needs the window's BP if it is wanted byte-exact.

**What the server should do.**
- Load preset 3 for the snowball room and presets 1 and 2 for the death match by level band, from `content.deathmatch_character_data`.
- On every death, offer the choice again and refuse the class just played (PN 10.0.0).
- Clear the loaded bar on death (PN 14.0.0).

## P9-130: wire numbers of the event zones (T3), the castle-war zone (T23a), Svaland (T11b)

**Already answered** (`docs/phase-9/re-p9-130-rest-zones-close.md`, `DT_DungeonInfoDB`):
- Svaland 8500.
- The dungeon keys: Arachne's Den 16500, Abandoners Cave 17500.

**Still open.**
- The two event zones (Blood Valley, Mage Tournament) and the castle-war zone have no number of their own in any client table: their levels hold copies of other zones' numbers (`docs/phase-7/re-events.md` 7-01).
- No public source gives zone numbers.
- The one client field that carries the live numbers is the replicated `SocialGameState.zoneChannelInfo` (`re-events.md` 7-05). Only an official session fills it, so this needs one official login: any zone is enough to read that array.

**Svaland's entry rule (T11b).** Official texts found: PN 6.0.2 activated the solo dungeon "Svaland"; PN 6.1.0 "In Svaland dungeon, the door will open automatically after 15 minutes if you do not slay any creatures"; PN 9.5.0 names its "Hard" mode. They state no entry rule beyond the dungeon window's own rows (`DT_DungeonInfoDB`: solo, 1 player).

**Confidence.** Still open for the three zone numbers (recording). The Svaland door rule above is official and new for 11b.

**What the server should do.**
- Keep the negative placeholder zone ids, refused at entry, until a recording.
- Add the Svaland 15-minute door rule (official).

## P9-131: lucky-draw socket, the answers to `join` and `winners`

- No public source shows these socket messages.
- F 14797 (official guide, 2022) describes the windows: participants against the maximum, an expiry counter, the price, the reward list, and the result screen. That fixes what the answers must carry, not their shape.
- The shape is client code: the clan-socket handlers that read the reply (RE question below). The values are server output.

**Confidence:** still open. RE for the shape; a recording only if the handler leaves a field unnamed.

## P9-147: monster skills (G-P3-51)

**Answer.** The row's premise ("every `npc_stat.magic_1..3` is NULL, so no monster casts") is out of date:
- Monster skills come from `MonsterInfoDb.agreeHpTurns` = `content.npc_agree_mode`: 138 monsters, 109 distinct magic ids (`docs/phase-4/re-monster-skills.md`, correction of 2026-12-22).
- Field monsters also land a skill instead of a swing: `content.npc_swing_skill` (content 0131 and 0178).
- Both are built: `crates/ro-game/src/ai/turns.rs` (module header: "the scripted casts of its turns (`npc_agree_mode`) and the skill a field monster lands instead of the hit of a swing").
- Every agree turn names its own wait, so HDKO's cast-chance fallback for "skills without a usable wait" has no row that needs it.

**Confidence.** Client data, and the code exists. The row can close.

**What the server should do.** Nothing new. `npc_stat.magic_1..3` stay empty, and the fallback is not built.

## P9-185: official rules of the ROW Assistant (G-P4-134)

**Official.**
- PN 5.0.4 (10 May 2023): "Disabled crafting while Row Assistant is active."
- PN 11.0.0 (14 Aug 2025), item 42: the assistant "break[s] when character health falls below 50% on PVP maps".
- Also official, from the same gap row: PN 9.5.0 says R.O.W.A "will stop as soon as the opposing race deals damage" in Death Valley and "cannot be opened in the Death Valley center zone". PN 5.0.4 also sets "a 10 second cooldown" for the start and stop buttons.

**Who enforces them.**
- RE (`docs/phase-9/re-p9-194-185-helper-townforce.md`): the client blueprint holds neither rule, and the assistant's native class has no reachable check.
- By R-PROTO-7 the server enforces them in any case.
- The server can stop the assistant: s2c 0x83 `player_helper_start_result` with `new_is_start` false and an `error_message` (`docs/protocol/tcp.md` 0x83). An empty message makes the client show its own "Start Player AI".

**Confidence.** Official for the rules. The refusal texts and the craft-refusal code are not published (`guessed`).

**What the server should do.**
- Refuse a craft request while the player's assistant runs.
- On a PvP map, stop the assistant (0x83, start false) when health falls below 50 %.
- In Death Valley, stop it on damage from the other nation and refuse a start in the centre zone.
- Refuse start and stop requests that come less than 10 s apart.
- Every text is `guessed`; the rules themselves are official.

## P9-340: levels of 15000 Land of Despair and 15500 Dragon's Lair

**Answer.**
- **15500 Dragon's Lair = `/Game/Maps/ClanDungeon/L_ClanDungeon`.**
  - Its spawners hold, each in four difficulty variants (ids 90001 to 90055): Desperate Skull, Ogre, Orc Chieftain, Veteran Orc, Medusa, Scared Rae, Hell Guardian, Venomspiller, Diabolic Dragon, Frost Soldier, Poisonous Plant and Poisonous Skeleton.
  - The official Dragon's Lair guide (F 16724, by a forum moderator, last edited Feb 2024) names the same monsters, region by region: Desperate Skull; Ogre, Orc Chieftain, Medusa, Veteran Orc; Scared Rae, Hell Guardian; Venomspiller.
  - It also confirms 8 players and four difficulties at levels 63, 65, 68 and 70, as `DT_DungeonInfoDB` says.
  - Its `EventRoom_Dungeon` is `RoomType::Dungeon`.
- **15000 Land of Despair = `/Game/Maps/L_SoloDungeon`.**
  - Its spawners hold Ogre, Barbarian Human, Zombie Axeman, Sting, Lizardman, Guardfish, Spider Queen, Wumbat and Lizard Dragon in four variants (91001 to 91236).
  - PN 2.0.0 names the solo dungeon "Land of Despair". PN 3.1.2 fixed experience from "Ogre and Barbarian Human creatures in Solo Dungeon Hell and Death mode". Closed beta 1.5 and 1.7 name the Lizard Dragon of the solo dungeon.
  - Darkness Cavern (`L_SwampDungeon`) and Svaland have their own levels, so `L_SoloDungeon` is the only solo level left.
- The editor names `Bdv_MapV001` and `Dungeon_Final` in `DT_DungeonInfoDB` are source names; no cooked map carries them. This confirms the "strong candidate" of `re-p9-dungeon-window-zone-level.md` for 15000, and settles 15500, which that document left to a capture.

**Confidence.** Client data plus official text (monster lists). The exact URL the official server sends at entry is not wire-confirmed; mark it `guessed (client data, official monster lists)`.

**What the server should do.** Lift the refusal of both dungeons. Name `L_SoloDungeon` for 15000 and `L_ClanDungeon` for 15500 at entry, in the same URL form as the other dungeons (for example 17000 → `L_SwampDungeon`).

**Extra, official** (F 16724), for the Dragon's Lair doors (Phase 7 T13 and the open "keys and boxes of Dragon's Lair"):

| Region | What opens | Minute |
|---|---|---|
| 1 | door | 8 |
| 2 | door | 16 |
| 3 | door | 24 |
| 4 | portal across | 28 |
| 4 | Venomspiller's door | 32 |
| 5 | pearl area: opens even if no pearl is placed | 40 |
| 6 | bridge to the final boss | 48 |

These replace guessed door timers.

## P9-270: the event reward is judged at the first arrival and by level

**Official.**
- PN 11.0.4 (7): "Your Gear Score when you enter the event will be used as a basis". This is the Inferno event only, and it also says rewards are no longer earned from item exchanges inside.
- PN 11.0.3: extra Inferno crystals by gear score (5000 to 6000, 6001 to 7000, above 7000).
- PN 5.0.1: Crystal Fortress rewards by level bracket (60 to 69, 70 to 79, 80 to 85).
- No official text says *when* the level is read.

**Client side.** The base room pays per team and outcome, with no bracket (`re-partA-events.md` A8). The bracketed rooms (CFW, COM) have unreadable bytecode. If the room stores a per-player join record with a level, as `SavedPlayer.SavedGearScore` suggests for the gear score, that settles "at arrival". RE question below.

**Confidence.** Official for the gear score at entry (Inferno). Still open for the level moment.

**What the server should do.**
- Keep "both read at the first arrival", `guessed` for the level part.
- Note in K253 (2) that the official gear-score text is for Inferno. Applying it to the other bracketed rooms is our choice.

## P9-271: lucky draw (10 tickets, 30 and 60 minutes) and spin-board chances

**Official.**
- F 14797 (2022): the 10-second wait between two tickets, and an example of 10,000 maximum participants with 2 entries each at 10,000 gold. It adds: "The duration, required items/gold, and the rewards could vary for each Lucky Draw Event".
- F 17419 (Apr 2023): the price can be gold plus one item chosen from a list.
- PN 11.0.4 (10): craft-coupon draws with required quantities such as 10, 20, 50 or 100.

**Client data.**
- `DT_EventCalender` rows `LuckyEvent*`: 14:30, 19:00, 21:00 and 01:00, levels 1 to 85, status on. This matches K247's hours.
- The description text is "Try your luck and hit the jackpot!", which names no number.

**Not found.** A ticket limit of 10, sale times of 30 or 60 minutes, or any spin-board chance. Searched: all patch notes 2020 to 17.0.1, the two official lucky-draw guides, and the earlier web research (`2026-12-22-open-rules.md`: "chances NOT FOUND").

**Confidence.** The per-draw configurability is official; the values are still open (recording).

**What the server should do.**
- Keep K247's values `guessed`, as per-draw settings, not constants.
- Add the official 10 s ticket gap (ours is 500 ms in `instance/event/lucky.rs`, Phase 7 report 15.3).

## P9-272: New Year monster values; Santa's direction

**Our own data.**
- Phase 5 content `0177` (commit `75af971cd`, not yet on phase-4-item) writes `npc_stat` rows for 62002 Snowman and 62006 Chestmunch:
  - level 70, HP 200, MP 25, **observed** in the official recording of 2026-12-22;
  - the rest by the K161 fill rule: damage 21, defence 388, hit 167, evasion 307, experience 69, attack interval 1240 ms.
- Phase 7's separate list (evasion 1, attack interval 1.4 s, base experience 6) disagrees with it in three values. Both lists are guessed.
- Measured (`docs/phase-5/monster-stats-measured.md` line 33): the Snowman takes a fixed 20 per hit. The Snowman casts 29951060 and 29951061 about twice per fight (line 144).
- The client's monster row gives speeds, ranges and agree turns, no statistics.

**Finding (bingo chip, client data and official).**
- `migrations/content/9001_official_values.sql` line 248 and phase-7 `0541` give the Snowman's slot 7 as **800653000**.
- 17.0.0's active chip is **800655000**: `IsActiveYearBingoCoupon` in `re-p9-bingo-coupon-register.md` Q3, and the Snowman box opened in the official recording held it.
- 800653000 is an old-year chip, which the client refuses to register.

**Santa's direction.** No client field or public text gives the facing of NPC 62019. The level places 62019 once in Dorion, so its rotation is in `L_Dorion`'s placement if the export kept it (RE question below).

**Confidence.** The level, HP and MP are observed. The other values stay guessed whichever list is kept.

**What the server should do.**
- Keep one source: Phase 5's 0177 (observed values plus the documented rule) and drop Phase 7's three differing guesses.
- Fix slot 7 of 62002 to 800655000 in the generator input (`data/official-values`), not by hand in the migration.

## P9-273: Phase 7 values to register

Official values that replace or confirm Phase 7 guesses. Register them in the shared values file (`status` official, with the source):

| Value | Official | Source |
|---|---|---|
| Death match room size | 50 | PN 9.3.0 |
| Death match length | 15 min | PN 9.3.0 |
| Death match preparation | 1 min | PN 9.3.0 |
| Death match order | kills, then deaths; no penalty for leaving | PN 9.3.0 |
| Death match random reward | needs 10 kills | PN 12.0.0 (13) |
| Death match HP scroll | 2, cooldown 60 s | PN 9.3.1 |
| Death match characters | level 85, awake 10 | PN 15.0.0 (35) |
| Blood Valley | 20 min; final score 750; side monuments every 5 min, central every 10 min | PN 14.0.0 (16) |
| Blood Valley entry | 10,000 battle points | PN 2.0.9; client calendar text |
| Crystal Fortress | first to 50 | client calendar text "First team to reach 50 points wins."; PN 2.0.9 |
| Draw and loss reward | at least half the winning score (750/1500 BV, 25/50 CFW) | PN 2.0.9 |
| Surrender | CFW and Inferno only; more than half the team | PN 14.0.0 |
| 4v4 arena | 15 min or 510 points; a tie adds 5 min; first kill wins | PN 10.0.0 |
| Castle defence war | 60 min, including 10 min preparation | PN 10.0.0 |
| Inferno minimum gear score | 2500 | PN 10.0.0 (a later official thread says 3000: `2026-12-22-open-rules.md`) |
| Event levels | CFW 60-85, BV 70-85, Mount Race 60-85, Inferno 79-85, Death match 70-85, Sevenfold 84-85 | client `DT_EventCalender` |

Contradictions to note, not to resolve here:
- The client calendar's Blood Valley text still says 1500 points; PN 14.0.0 and the room blueprint say 750 (`re-events.md`).
- The death match level is 84 in PN 9.5.0 against 70-85 in the client calendar.

Not found officially: the hunting race (our K247 (3) weekly race has no official counterpart; "The Hunt" of PN 16.0.4 is a different, personal timed task); the clan-boss rules beyond PN 14.0.0 (25, 26: level 6 and the action-point steps); wave timings.

## P9-132: king-title bonuses; the king's own note

**Found.**
- Official: the kingdom cycle and the treasury (PN 7.0.0); king bonus events (PN 8.0.0); 10 Sigils of Monster Summon per reign (PN 12.0.0).
- No official text gives the bonuses of the 16 king titles. Only the fan guide has them, which may not be copied (K220 (4)).
- The client's `SPESIFIC_TITLE_BONUS` table (snapshot, 21 rows) holds the ranking, clan-ranking and grand-master titles, **not** the king's titles.
- The king-title bonus reaches the client in `ClientExternalBonusInfo(NewKingBonus, …)`, from a server table (`docs/phase-7/re-titles.md`).

**The king's note.** No source says whether `current.lunaskar_note` is the note of the winning candidacy.

**Confidence:** still open. The bonuses need a recording of a title holder's `ClientExternalBonusInfo`, or an operator decision. The note is a user decision (question 2).

## P9-171: Death Valley spawns no monster (G-P3-140)

**Official spawn rules** (patch notes):

| Rule | Source |
|---|---|
| Named bosses respawn at random between 1 and 4 hours | PN 6.1.0 |
| Four skill-book mini bosses (Lizardbane, Wyrmcaster, Lizardflame, Lizardblade) spawn every 4 minutes on Death Valley channels 1 and 2 only; drop 15 %, 30 % with Farm premium | PN 9.0.4 |
| Gloomgong spawns in the centre every 150 s | PN 7.0.0 |
| Health of all Death Valley creatures +20 % | PN 10.0.0 (28) |
| Thunderbreath in the windows 09-10, 17-18, 23-24 | PN 10.0.4 |
| Sevenfold creatures on Global Death Valley every 50 to 65 s | PN 12.0.0 (21) |

The four skill-book mini bosses are the row's "4 `SkillBook` boss points".

**Not found.** Statistics or drop chances of the 38 monster types (as in `2026-12-22-open-rules.md` section 10).

**Confidence.** Official for the timings above; still open for the statistics (recording).

**What the server should do.** Put the official timings into the Death Valley spawn rows (respawn windows, channels 1 and 2 for the skill-book bosses). Enabling the group with guessed statistics is a user decision (question 3).

---

## For the RE peer

1. **P9-120.** Read the class default (CDO) of `RoomType` for `EventRoom_Bp_C`, `EventRoom_Bp_CFW_C`, `EventRoom_Bp_COM_C`, `EventRoom_DM_C` and `EventRoom_Mount_C`, and the native default of `MMOEventRoom.RoomType`. Confirm that the `ClientEventStartNotify` call in the room ubergraph passes `self.RoomType`. Is there a room actor in `L_CastleDefenceWar`?
2. **P9-128.** Which s2c message answers `Server_RegisterBingoNumberCoupon` (`OnGetBingoTicketData` with the card, or a separate result RPC), and which `RetCode`s its handler branches on?
3. **P9-131.** The client handlers of the lucky-draw socket replies to `join` and `winners`: the field names and types they read.
4. **P9-270.** Does the event room keep a per-player join record (`SavedPlayer`, or a level field beside `SavedGearScore`), and is it written at the join?
5. **P9-272.** The rotation of NPC 62019's placement in `L_Dorion` (Santa's direction), if the level export kept the transform.
6. **P9-132.** Any client text of the king titles' bonuses (KingWD tooltips, title widget strings)? If none, it is server-only.

## Questions for the user (Turkish)

1. **P9-128, Narungard 23:00 Ayaz Ata.** 62018 ve 62020 istemcide birebir aynı (isim, model, AI); hiçbir harita ikisini de yerleştirmiyor. Death Valley'deki saatlik boss haritada zaten 62001 (`RegTime` 3600 s). Narungard 23:00 için hangisini kullanalım?
   - (a) 62018 (öneri; `guessed`, istemcide fark görünmez)
   - (b) 62020
   - (c) kayıt gelene kadar Narungard 23:00 bossunu kapalı tut
2. **P9-132, kralın kendi notu.** `current.lunaskar_note` / `protean_note` boş kalıyor. Kralın notu, seçimi kazandığı adaylık notu olsun mu?
   - (a) evet, kazanan adaylığın notu gösterilsin (öneri; `guessed`)
   - (b) boş kalsın
   - (c) kral sonradan ayrıca not yazabilsin
3. **P9-171, Death Valley canavarları.** Resmi zamanlamalar bulundu (boss 1-4 saat, 4 skill-book boss 4 dakikada bir, kanal 1-2), istatistikler bulunamadı. Grup tahmini istatistiklerle açılsın mı?
   - (a) resmi zamanlamalar + `guessed` istatistiklerle aç (öneri; test sunucusu için)
   - (b) kayıt gelene kadar kapalı kalsın

## Still open after this research

- P9-130: the three zone numbers.
- P9-131: the socket answers.
- P9-128: the bingo number.
- P9-271: the lucky-draw and spin-board values.
- P9-132: the king-title bonuses.
- P9-171: the Death Valley statistics.
- P9-120: the class defaults (RE), then closed without a recording.

Evidence: the 17.0.0 snapshot tables and levels, the earlier RE documents named above, all official patch notes up to 17.0.1, and the official forum threads 14797, 17419 and 16724. Game data only; no player data, no network addresses, no keys.
