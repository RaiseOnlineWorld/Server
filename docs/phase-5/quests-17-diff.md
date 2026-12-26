# Quests of client 17.0.0 compared with 2026-12-04

One row per quest, with every old and new value: [quests-17-diff.csv](quests-17-diff.csv).

| | |
|---|---|
| Old build | `data/builds/2026-12-04` |
| New build | the quest packages of client 2026-12-17 (17.0.0), `pak_quest_assets.jsonl` of the final `ro-uexport` run, SHA-256 `5e1fd12ae23bb00f83ee7f5d9df6a6f1967810674622353185de5c37373fc9ef` |
| Status | the quests themselves: `verified`. NPC of a quest and whether it is on in 17.0.0: read from `QUEST_MANAGER` of 2026-12-17 ([quest-coverage-17.md](quest-coverage-17.md) §2) |

## 1. Is the export right?

- **The 11 quests recorded on the official server on 2026-12-22 are equal** in kill targets, counts, items to bring, experience with a premium, gold and reward items (`tools/quest-scripts/official.py`). Not covered: experience without a premium (not recorded), and the exact level limits (only that a character of level 15 to 24 could take them).
- Limit: none of the 11 changed between the two builds. They prove that the values are the official ones today, not that a *changed* quest was read correctly.
- For the changed ones: no field appeared or vanished, the 585 unchanged quests are equal field by field, and in the quests whose text was rewritten the numbers of the text fit the task, except those of section 5.

## 2. What the patch did

- **Lunaskar and Protean, level 25 to 59:** a new line of 60 quests for each nation, the same for both. Mostly 10 monsters or 2 to 3 items each. The 125 older quests of the two maps are still in the client, unchanged.
- **Haddar and Hagard:** 64 and 63 quests changed in experience, target or count; 3 new ones each. Counts mostly fell from 20 to 10 and from 5 to 3. Experience rose for 34 and 33 quests, often to about the double and at most to 3.2 times (once 4.6), and fell for 29 and 29. With a premium it is now 25 % more, mostly 10 % before; the repeatable ones give the double with a premium, and most of them less than before.
- **"A new weapon quest"** of the patch notes, our reading: *Trouble With Troll Chieftains* (from level 25), *Drive Back The Elemental Casters* (40), *Orlaiths Hunt* (45) and *Defeat Black Mummies* (60) now give weapons by class (for the last one read from the item numbers, which continue the row of the others; their names are not read). *Weapon Quest* and *Obtain Dorion Sigil* of Death Valley opened to level 75 to 85 (before 84 to 86).
- **"Other jewelry":** earring, necklace, ring and belt by class in four new quests (levels 35 to 40), with item numbers that did not exist before.
- **Dorion:** *The Wandering Guide* gives priests other armour. The ten Santa quests are the 2027 edition: only the mount is new, amounts are equal.
- **Not changed:** the 140 skill quests with their prices, the wheel, the Fairy list, the dungeons' quests, Narun Tower, Narungard.

## 3. What is not known

1. ~~**Which NPC offers a quest, and whether it is on.**~~ **Answered:** `QUEST_MANAGER` of 2026-12-17 was read from the client's memory ([quest-coverage-17.md](quest-coverage-17.md) §2). The 126 new quests have registrations, 92 on and 34 off (17 of each new line); the official server switched the older lines of Lunaskar and Protean off (124 quests), so a player does not get the experience of both lines. A recording can still confirm single NPCs ([quests-17-recording-checklist.md](quests-17-recording-checklist.md)).
2. **Names of 26 reward items** in 11 quests (jewelry, the weapons of *Defeat Black Mummies*, Santa's Sleigh 810450450). Our import needs the new item table before it can take these quests.
3. Every monster of a new collecting quest whose item was asked from another monster before has a drop row for it in the drop table of 2026-12-04.

### Places in the new levels

Checked on 2026-12-23 with the final level export of 17.0.0 (all 65 levels), columns "giver stands", "targets stand", "spawn slots" and "quest area" of the CSV. In the four rebuilt kingdoms and castles the levels named `...New` count, not the replaced ones.

- **All 126 new quests are complete:** the NPC and the monsters stand in the quest's own map, and at least one spawn slot of each quest exists.
- **The changed quests:** every giver stands, Santa included. The monsters of four Haddar and Hagard quests stand elsewhere (*Sweeping Hell Forces*, *Sweeping Mythical Creatures*: clan dungeon, Narun Tower, the kingdoms), as before.
- **Slot names:** the quests name slots for the way and the teleport of the Monster Tracker Scroll; kills count without them. Of the 642 quests that are new or were offered, 425 find all their slots, 65 only some, 9 none, 143 name none. No quest lost its last slot against the older build; six lost one name (four bosses of Haddar's level 75 quests, and `Treant1` in two older Protean quests). The nine had none before. Eight are wheel quests that have no teleport button and name Tyrant slots by the actor, although their target is Manti Claw: no loss in play, and the official server finds nothing there either ([re-quests.md](re-quests.md), "The name of a slot"). The ninth is *Defeat Red Tail*, which has the button: its three names are in no level of either build.
- **Quest areas:** all 20 quests that need one have it: 18 in Death Valley and 2 in Narungard.
- **The quest lists stored on the NPCs in the levels name none of the new quests.** They are the lists of the older build and incomplete there too, so they do not say what is on.

## 4. The decisions against the new data

| Decision | Fits? |
|---|---|
| Sponsor quests off (K230, K236) | yes, the 33 quests are unchanged |
| `Buy_a_weapon` off (K228 (4)) | yes. Unchanged, its item still does not exist. The new weapon quests do not replace it: it is a tutorial of level 1 |
| Elite quests once a week (K228 (3)) | yes, the data still says 1 hour and the title once a week |
| Event NPCs 8100 and 8325 off (K219 (4)) | yes, their quests are unchanged |
| Santa's quests off until the event | needed a switch of its own. The official NPC stood in Dorion on 2026-12-22, so the new registrations may be active. `quest_decisions.rs` writes ten rows that are off |
| A finished quest cannot be repeated (K228 (1)) | not for the 20 renamed quests: the client knows a quest by a key made from its name, ours also by our own number, so whoever finished the 2026 edition of a Santa quest would be refused. **Decided (K242 (1)): all quest progress is reset at the switch**, section 6 step 3 |

## 5. Found in the data

- *Defeat Cyclops* of the new line (`Q57_1_DriveBackThePoisonousRocks`, kill 5) has the name and key of *Defeat Cyclops* of Death Valley. **Finishing one marks both** as finished.
- `Haggard/Kesme/sweepingogres2` gives twice the experience of its Haddar twin, and `Haggard/Kesme/sweepingogres` was not changed at all while its twin was.
- Texts that do not fit the task: *Sweeping Harpies* ("20 times of all", task 10 each), Haddar *Obtain Devil Whips* (6, task 3), the two Santa boxes (50, task 25). The task counts.

## 6. When the server moves to this build

Before the day:

1. Snapshot `data/builds/2026-12-17` with the packages, `QUEST_MANAGER` and the item tables. No mapping changes: the columns are the same.
2. Run `generate.py`, `check.py`, `official.py` and `compare.py` again with `--snapshot data/builds/2026-12-17 --old data/builds/2026-12-04`; scripts in `scripts/lua/quests-2026-12-17`.

On the day, in this order:

1. **Stop the server** in the normal way, so that every player is saved, and close every other tool on the database.
2. **Make the backup:** `pg_dump --format=custom --file=<file> <database>`.
3. **Reset the quest progress (K242 (1)):** `python tools/quest-reset/reset.py --build 2026-12-17 --backup <file>`. It checks the backup, shows what will go and asks for the build once more. It deletes accepted quests, counters, finished marks and waits, the days of the daily reset and the wheel's wait. Items, coins, experience, titles and opened quest skills stay. It refuses while a finished quest still owes a player experience: that player has to enter the old build once more.
4. **Import the new build.** Not before step 3: the import stops at the 20 changed keys while a player has one of these quests (`quest_map.md` rule 9). And the reset refuses after the import, so that a second run can never delete new progress.
5. Set `quest_scripts_dir` to `scripts/lua/quests-2026-12-17` together with the build. A script of a quest the content does not have stops the boot, so the folders cannot be mixed. Zones 1000 to 4000 play the levels named `...New`.
6. Start the server.

If something is wrong after step 3, restore the backup of step 2. Letters and other quest items a player holds stay in the bag; an accept gives a letter only to somebody who has none.

Numbers in the tests: 727 quests become 853 and the registrations a new number, in `ro-server::all_quests`, `quest_scripts_real`, `ro-content::phase5_quests_real` and `ro-import::group_14d`. `quest-coverage.md` is then written by its test; it stays at build 2026-12-04 until then. The quests of this build have their own table already: [quest-coverage-17.md](quest-coverage-17.md), checked by `ro-server::all_quests_17`.

## 7. The tables

<!-- below this line: written by tools/quest-scripts/compare.py -->

**853 quests: 126 new, 142 changed, 0 removed, 585 unchanged.**

### By map and level

The level is the lowest one the quest can be taken with.

| Map | Level | new | changed | removed | unchanged |
| --- | --- | --- | --- | --- | --- |
| Death Valley | 1-24 |  |  |  | 2 |
| Death Valley | 60-69 |  |  |  | 44 |
| Death Valley | 70-75 |  | 4 |  | 16 |
| Death Valley | 76-86 |  |  |  | 42 |
| Dorion | 1-24 |  | 11 |  | 248 |
| Dorion | 25-39 |  |  |  | 3 |
| Dorion | 70-75 |  |  |  | 3 |
| Event | 76-86 |  |  |  | 2 |
| Haddar | 60-69 | 1 | 31 |  | 12 |
| Haddar | 70-75 | 2 | 19 |  |  |
| Haddar | 76-86 |  | 14 |  |  |
| Hagard | 60-69 | 1 | 30 |  | 12 |
| Hagard | 70-75 | 2 | 19 |  |  |
| Hagard | 76-86 |  | 14 |  |  |
| Lunaskar | 1-24 |  |  |  | 1 |
| Lunaskar | 25-39 | 15 |  |  | 26 |
| Lunaskar | 40-49 | 10 |  |  | 15 |
| Lunaskar | 50-59 | 35 |  |  | 21 |
| Narun Tower | 25-39 |  |  |  | 6 |
| Narun Tower | 40-49 |  |  |  | 8 |
| Narun Tower | 50-59 |  |  |  | 8 |
| Narun Tower | 60-69 |  |  |  | 9 |
| Narun Tower | 70-75 |  |  |  | 1 |
| Narun Tower | 76-86 |  |  |  | 2 |
| Narungard | 76-86 |  |  |  | 2 |
| Protean | 25-39 | 15 |  |  | 26 |
| Protean | 40-49 | 10 |  |  | 15 |
| Protean | 50-59 | 35 |  |  | 21 |
| Quest wheel | 76-86 |  |  |  | 40 |

### What changed

A quest can stand in several rows.

| What | Quests |
| --- | --- |
| experience | 125 |
| text | 59 |
| count | 50 |
| level | 24 |
| key | 20 |
| name | 20 |
| place | 20 |
| monster | 12 |
| reward | 4 |

### New quests

**Haddar** (3)

| Level | Quest | From | What to do | Experience (with premium) | Items |
| --- | --- | --- | --- | --- | --- |
| 66-75 | Defeat Gloomgong | [Quest] Baelkar | kill 10x Gloomgong | 395,648,000 (494,560,000) | none |
| 70-75 | Repeatable Graveguard | [Quest] Baelkar | kill 20x Graveguard | 2,000,000 (4,000,000) | none |
| 70-75 | Repeatable Wingrend | [Quest] Baelkar | kill 20x Wingrend | 2,000,000 (4,000,000) | none |

**Hagard** (3)

| Level | Quest | From | What to do | Experience (with premium) | Items |
| --- | --- | --- | --- | --- | --- |
| 66-75 | Defeat Gloomgong | [Quest] Lilith | kill 10x Gloomgong | 395,648,000 (494,560,000) | none |
| 70-75 | Repeatable Graveguard | [Quest] Lilith | kill 20x Graveguard | 2,000,000 (4,000,000) | none |
| 70-75 | Repeatable Wingrend | [Quest] Lilith | kill 20x Wingrend | 2,000,000 (4,000,000) | none |

**Lunaskar** (60)

| Level | Quest | From | What to do | Experience (with premium) | Items |
| --- | --- | --- | --- | --- | --- |
| 25-75 | Elder Trolls And Trolls | [Quest] Zurock | kill 5x Elder Troll, 5x Troll | 92,500 (101,750) | 1x 1500 Max HP Increase, 1x 250 Defense Increase, 1x Attack Scroll, 1x Movement Speed Boost |
| 25-75 | Trouble With Troll Chieftains | [Quest] Zurock | kill 10x Troll Chieftain | 115,000 (126,500) | 1x Warrior Polearm, 1x Assassin Dagger, 1x Hunter Bow, 1x Magician Staff, 1x Priest Mace, 1x Paladin Club, 1x Paladin Shield |
| 25-75 | Drive Back The Poisonous Scorpions | [Quest] Zurock | kill 10x Poisonous Scorpion | 152,500 (167,750) | none |
| 25-75 | Raw Fabric For The Kingdom | [Quest] Zurock | bring 2x Raw fabric (607500000) | 107,500 (118,250) | 100x Big mana potion, 100x Big health potion |
| 25-75 | Collecting Poisonous Scorpion Tail | [Quest] Zurock | bring 2x Poisonous Scorpion tail (607100000) | 177,500 (195,250) | none |
| 30-75 | Thinning The Red Scorpions | [Quest] Zurock | kill 10x Red Scorpion | 217,500 (239,250) | none |
| 30-75 | Trouble With Awful Beasts | [Quest] Zurock | kill 10x Awful Beast | 320,000 (352,000) | 1x Warrior Heavy Plate Gloves, 1x Rogue Heavy Plate Gauntlets, 1x Mage Elder Gloves, 1x Priest Heavy Plate Gauntlets |
| 30-75 | Enraged Beasts And Ghouls | [Quest] Zurock | kill 5x Enraged Beast, 5x Ghoul | 442,500 (486,750) | none |
| 30-75 | Mad Pigs And Beasts | [Quest] Zurock | kill 5x Mad Pig, 5x Beast | 447,500 (492,250) | 1x Warrior Heavy Plate Helmet, 1x Rogue Heavy Plate Helmet, 1x Mage Elder Helm, 1x Priest Heavy Plate Helmet |
| 30-75 | Gathering Flesh | [Quest] Zurock | bring 2x Flesh (605500000) | 365,000 (401,500) | 1x Warrior Heavy Plate Greaves, 1x Rogue Heavy Plate Greaves, 1x Mage Elder Boots, 1x Priest Heavy Plate Boots |
| 35-75 | Drive Back The Frost Knights | [Quest] Zurock | kill 10x Frost Knight | 485,000 (533,500) | 1x Warrior Heavy Breastplate, 1x Rogue Heavy Plate Cuirass, 1x Mage Elder Chest Armor, 1x Priest Heavy Plate Cuirass |
| 35-75 | Frost Warriors Hunt | [Quest] Ulreg | kill 10x Frost Warrior | 610,000 (671,000) | 100x Great mana potion, 100x Great health potion |
| 35-75 | Trouble With Matta's Ice Guards | [Quest] Ulreg | kill 10x Matta's Ice Guard | 790,000 (869,000) | by class, names not read |
| 35-75 | A Bag Of Pork Rib | [Quest] Zurock | bring 3x Pork rib (607200000) | 470,000 (517,000) | 1x Warrior Heavy Plate Pants, 1x Rogue Heavy Plate Tasset, 1x Mage Elder Pants, 1x Priest Heavy Plate Pants |
| 35-75 | Frost Amulet For The Kingdom | [Quest] Ulreg | bring 2x Frost amulet (605600000) | 632,500 (695,750) | none |
| 40-75 | Drive Back The Elemental Casters | [Quest] Ulreg | kill 10x Elemental Caster | 832,500 (915,750) | 1x Warrior Polearm, 1x Quest Dagger, 1x Hunter Bow, 1x Magician Staff, 1x Priest Mace, 1x Paladin Shield, 1x Paladin Club |
| 40-75 | Thinning The Matta's Fire Guards | [Quest] Ulreg | kill 10x Matta's Fire Guard | 1,275,000 (1,402,500) | by class, names not read |
| 40-75 | Trouble With Barbarian Orcs | [Quest] Ulreg | kill 10x Barbarian Orc | 1,625,000 (1,787,500) | by class, names not read |
| 40-75 | Collecting Earth Essence | [Quest] Ulreg | bring 2x Earth Essence (605100000) | 1,100,000 (1,210,000) | by class, names not read |
| 40-75 | Gathering Big Flask | [Quest] Khal | bring 2x Big Flask (604400000) | 1,700,000 (1,870,000) | none |
| 45-75 | Barbarians Hunt | [Quest] Khal | kill 10x Barbarian | 2,475,000 (2,722,500) | none |
| 45-75 | Thinning The Treants | [Quest] Khal | kill 10x Treant | 2,850,000 (3,135,000) | none |
| 45-75 | Drive Back The Stalkers | [Quest] Khal | kill 10x Stalker | 4,075,000 (4,482,500) | 100x Great mana potion, 100x Great health potion |
| 45-75 | Orlaiths Hunt | [Quest] Khal | kill 10x Orlaith | 5,600,000 (6,160,000) | 1x Warrior Polearm, 1x Assassin Dagger, 1x Hunter Bow, 1x Magician Staff, 1x Priest Mace, 1x Paladin Shield, 1x Paladin Club |
| 45-75 | A Bag Of Wood Piece | [Quest] Khal | bring 2x Wood piece (608500000) | 3,775,000 (4,152,500) | none |
| 50-75 | Beastman Mages And Giant Trolls | [Quest] Ulreg | kill 5x Beastman Mage, 5x Giant Troll | 5,620,000 (6,182,000) | 1x Warrior Elite Gauntlets, 1x Rogue Elite Gauntlets, 1x Mage Elite Gloves, 1x Priest Elite Gauntlets |
| 50-75 | A Bag Of Orc Token | [Quest] Ulreg | bring 3x Orc token (606700000) | 3,380,000 (3,718,000) | none |
| 51-75 | Drive Back The Fiery Skeletons | [Quest] Ulreg | kill 10x Fiery Skeleton | 6,740,000 (7,414,000) | 1x Warrior Elite Greaves, 1x Rogue Elite Greaves, 1x Mage Elite Boots, 1x Priest Elite Boots |
| 51-75 | Collecting Flame Ring | [Quest] Ulreg | bring 3x Flame ring (605300000) | 4,060,000 (4,466,000) | none |
| 52-75 | Thinning The Oracles | [Quest] Grasha | kill 10x Oracle | 7,400,000 (8,140,000) | none |
| 52-75 | Drive Back Burning Treant | [Quest] Grasha | kill 10x Burning Treant | 29,720,000 (32,692,000) | 1x Warrior Elite Helmet, 1x Rogue Elite Bascinet, 1x Mage Elite Helm, 1x Priest Elite Helmet |
| 52-75 | A Bag Of Purple Sash | [Quest] Grasha | bring 3x Purple sash (607400000) | 4,440,000 (4,884,000) | none |
| 52-75 | Collecting Burning Wood | [Quest] Grasha | bring 3x Burned wood (604700000) | 2,840,000 (3,124,000) | none |
| 53-75 | Drive Back The Cyclops | [Quest] Grasha | kill 10x Cyclops | 9,370,000 (10,307,000) | none |
| 53-75 | Drive Back Bandit Mage | [Quest] Grasha | kill 10x Bandit Mage | 19,100,000 (21,010,000) | 1x Warrior Elite Tasset, 1x Rogue Elite Tasset, 1x Mage Elite Pants, 1x Priest Elite Pants |
| 53-75 | Drive Back Gorgon | [Quest] Grasha | kill 10x Gorgon | 17,590,000 (19,349,000) | 1x Warrior Elite Chestplate, 1x Rogue Elite Chestplate, 1x Mage Elite Chest Armor, 1x Priest Elite Chestplate |
| 53-75 | Collecting Huge Mace | [Quest] Grasha | bring 2x Huge mace (606300000) | 5,620,000 (6,182,000) | none |
| 54-75 | Thinning The Harpies | [Quest] Grasha | kill 10x Harpy | 14,560,000 (16,016,000) | none |
| 54-75 | A Bag Of Harpy Foot | [Quest] Grasha | bring 2x Harpy foot (606200000) | 8,650,000 (9,515,000) | none |
| 54-75 | Collecting Hair | [Quest] Grasha | bring 3x Hair (606100000) | 5,580,000 (6,138,000) | none |
| 55-75 | Drive Back The Soothsayers | [Quest] Grasha | kill 10x Soothsayer | 19,820,000 (21,802,000) | 1x Warrior Elite Gauntlets, 1x Rogue Elite Gauntlets, 1x Mage Elite Gloves, 1x Priest Elite Gauntlets |
| 55-75 | Drive Back Saboteur | [Quest] Grasha | kill 10x Saboteur | 11,200,000 (12,320,000) | 100x Great mana potion, 100x Great health potion |
| 55-75 | Collecting Soothsayers Red Sash | [Quest] Grasha | bring 2x Soothsayers Red sash (608000000) | 11,750,000 (12,925,000) | 1x Warrior Elite Greaves, 1x Rogue Elite Greaves, 1x Mage Elite Boots, 1x Priest Elite Boots |
| 55-75 | Collecting Skull | [Quest] Grasha | bring 3x Skull (607900000) | 6,640,000 (7,304,000) | none |
| 56-75 | Thinning The Snake Queens | [Quest] Grasha | kill 10x Snake Queen | 29,720,000 (32,692,000) | 1x Warrior Elite Helmet, 1x Rogue Elite Bascinet, 1x Mage Elite Helm, 1x Priest Elite Helmet |
| 56-75 | Drive Back Manticore | [Quest] Grasha | kill 10x Manticore | 35,000,000 (38,500,000) | none |
| 56-75 | A Bag Of Hair | [Quest] Grasha | bring 2x Hair (606100000) | 17,590,000 (19,349,000) | 1x Warrior Elite Tasset, 1x Rogue Elite Tasset, 1x Mage Elite Pants, 1x Priest Elite Pants |
| 57-75 | Defeat Cyclops | [Quest] Grasha | kill 5x Cyclops | 33,330,000 (36,663,000) | none |
| 57-75 | Drive Back Dire Troll | [Quest] Grasha | kill 10x Dire Troll | 21,380,000 (23,518,000) | none |
| 57-75 | Collecting Poisonous Rock Piece | [Quest] Grasha | bring 2x Poisonous rock piece (607000000) | 19,850,000 (21,835,000) | none |
| 58-75 | Thinning The Flame Rocks | [Quest] Nambra | kill 10x Flame Rock | 56,590,000 (62,249,000) | none |
| 58-75 | Drive Back Fat Ogre | [Quest] Nambra | kill 10x Fat Ogre | 55,200,000 (60,720,000) | none |
| 58-75 | Drive Back Oracle | [Quest] Grasha | kill 10x Oracle | 56,590,000 (62,249,000) | none |
| 58-75 | A Bag Of Flame Rock Piece | [Quest] Nambra | bring 2x Flame rock piece (605400000) | 34,250,000 (37,675,000) | none |
| 59-75 | Drive Back The Charming Centaurs | [Quest] Zurock | kill 10x Charming Centaur | 85,720,000 (94,292,000) | none |
| 59-75 | Drive Back Soothsayer | [Quest] Grasha | kill 10x Soothsayer | 85,720,000 (94,292,000) | none |
| 59-75 | Drive Back Snake Queen | [Quest] Grasha | kill 10x Snake Queen | 85,720,000 (94,292,000) | none |
| 59-75 | Collecting Centaur Bow | [Quest] Zurock | bring 3x Centaur Bow (604800000) | 51,830,000 (57,013,000) | none |
| 59-75 | Collecting Soothsayer Red Sash | [Quest] Grasha | bring 3x Soothsayers Red sash (608000000) | 51,830,000 (57,013,000) | none |
| 59-75 | Collecting Hair II Sash | [Quest] Grasha | bring 3x Hair (606100000) | 51,830,000 (57,013,000) | none |

**Protean** (60)

| Level | Quest | From | What to do | Experience (with premium) | Items |
| --- | --- | --- | --- | --- | --- |
| 25-75 | Elder Trolls And Trolls | [Quest] Ozra | kill 5x Elder Troll, 5x Troll | 92,500 (101,750) | 1x 1500 Max HP Increase, 1x 250 Defense Increase, 1x Attack Scroll, 1x Movement Speed Boost |
| 25-75 | Trouble With Troll Chieftains | [Quest] Ozra | kill 10x Troll Chieftain | 115,000 (126,500) | 1x Warrior Polearm, 1x Assassin Dagger, 1x Hunter Bow, 1x Magician Staff, 1x Priest Mace, 1x Paladin Club, 1x Paladin Shield |
| 25-75 | Drive Back The Poisonous Scorpions | [Quest] Ozra | kill 10x Poisonous Scorpion | 152,500 (167,750) | none |
| 25-75 | Raw Fabric For The Kingdom | [Quest] Ozra | bring 2x Raw fabric (607500000) | 107,500 (118,250) | 100x Big mana potion, 100x Big health potion |
| 25-75 | Collecting Poisonous Scorpion Tail | [Quest] Ozra | bring 2x Poisonous Scorpion tail (607100000) | 177,500 (195,250) | none |
| 30-75 | Thinning The Red Scorpions | [Quest] Ozra | kill 10x Red Scorpion | 217,500 (239,250) | none |
| 30-75 | Trouble With Awful Beasts | [Quest] Ozra | kill 10x Awful Beast | 320,000 (352,000) | 1x Warrior Heavy Plate Gloves, 1x Rogue Heavy Plate Gauntlets, 1x Mage Elder Gloves, 1x Priest Heavy Plate Gauntlets |
| 30-75 | Enraged Beasts And Ghouls | [Quest] Ozra | kill 5x Enraged Beast, 5x Ghoul | 442,500 (486,750) | none |
| 30-75 | Mad Pigs And Beasts | [Quest] Ozra | kill 5x Mad Pig, 5x Beast | 447,500 (492,250) | 1x Warrior Heavy Plate Helmet, 1x Rogue Heavy Plate Helmet, 1x Mage Elder Helm, 1x Priest Heavy Plate Helmet |
| 30-75 | Gathering Flesh | [Quest] Ozra | bring 2x Flesh (605500000) | 365,000 (401,500) | 1x Warrior Heavy Plate Greaves, 1x Rogue Heavy Plate Greaves, 1x Mage Elder Boots, 1x Priest Heavy Plate Boots |
| 35-75 | Drive Back The Frost Knights | [Quest] Ozra | kill 10x Frost Knight | 485,000 (533,500) | 1x Warrior Heavy Breastplate, 1x Rogue Heavy Plate Cuirass, 1x Mage Elder Chest Armor, 1x Priest Heavy Plate Cuirass |
| 35-75 | Frost Warriors Hunt | [Quest] Iceheart Harok | kill 10x Frost Warrior | 610,000 (671,000) | 100x Great mana potion, 100x Great health potion |
| 35-75 | Trouble With Matta's Ice Guards | [Quest] Iceheart Harok | kill 10x Matta's Ice Guard | 790,000 (869,000) | by class, names not read |
| 35-75 | A Bag Of Pork Rib | [Quest] Ozra | bring 3x Pork rib (607200000) | 470,000 (517,000) | 1x Warrior Heavy Plate Pants, 1x Rogue Heavy Plate Tasset, 1x Mage Elder Pants, 1x Priest Heavy Plate Pants |
| 35-75 | Frost Amulet For The Kingdom | [Quest] Iceheart Harok | bring 2x Frost amulet (605600000) | 632,500 (695,750) | none |
| 40-75 | Drive Back The Elemental Casters | [Quest] Iceheart Harok | kill 10x Elemental Caster | 832,500 (915,750) | 1x Warrior Polearm, 1x Quest Dagger, 1x Hunter Bow, 1x Magician Staff, 1x Priest Mace, 1x Paladin Shield, 1x Paladin Club |
| 40-75 | Thinning The Matta's Fire Guards | [Quest] Iceheart Harok | kill 10x Matta's Fire Guard | 1,275,000 (1,402,500) | by class, names not read |
| 40-75 | Trouble With Barbarian Orcs | [Quest] Iceheart Harok | kill 10x Barbarian Orc | 1,625,000 (1,787,500) | by class, names not read |
| 40-75 | Collecting Earth Essence | [Quest] Iceheart Harok | bring 2x Earth Essence (605100000) | 1,100,000 (1,210,000) | by class, names not read |
| 40-75 | Gathering Big Flask | [Quest] Adamar | bring 2x Big Flask (604400000) | 1,700,000 (1,870,000) | none |
| 45-75 | Barbarians Hunt | [Quest] Adamar | kill 10x Barbarian | 2,475,000 (2,722,500) | none |
| 45-75 | Thinning The Treants | [Quest] Adamar | kill 10x Treant | 2,850,000 (3,135,000) | none |
| 45-75 | Drive Back The Stalkers | [Quest] Adamar | kill 10x Stalker | 4,075,000 (4,482,500) | 100x Great mana potion, 100x Great health potion |
| 45-75 | Orlaiths Hunt | [Quest] Adamar | kill 10x Orlaith | 5,600,000 (6,160,000) | 1x Warrior Polearm, 1x Assassin Dagger, 1x Hunter Bow, 1x Magician Staff, 1x Priest Mace, 1x Paladin Shield, 1x Paladin Club |
| 45-75 | A Bag Of Wood Piece | [Quest] Adamar | bring 2x Wood piece (608500000) | 3,775,000 (4,152,500) | none |
| 50-75 | Beastman Mages And Giant Trolls | [Quest] Iceheart Harok | kill 5x Beastman Mage, 5x Giant Troll | 5,620,000 (6,182,000) | 1x Warrior Elite Gauntlets, 1x Rogue Elite Gauntlets, 1x Mage Elite Gloves, 1x Priest Elite Gauntlets |
| 50-75 | A Bag Of Orc Token | [Quest] Iceheart Harok | bring 3x Orc token (606700000) | 3,380,000 (3,718,000) | none |
| 51-75 | Drive Back The Fiery Skeletons | [Quest] Iceheart Harok | kill 10x Fiery Skeleton | 6,740,000 (7,414,000) | 1x Warrior Elite Greaves, 1x Rogue Elite Greaves, 1x Mage Elite Boots, 1x Priest Elite Boots |
| 51-75 | Collecting Flame Ring | [Quest] Iceheart Harok | bring 3x Flame ring (605300000) | 4,060,000 (4,466,000) | none |
| 52-75 | Thinning The Oracles | [Quest] Shael | kill 10x Oracle | 7,400,000 (8,140,000) | none |
| 52-75 | Drive Back Burning Treant | [Quest] Shael | kill 10x Burning Treant | 29,720,000 (32,692,000) | 1x Warrior Elite Helmet, 1x Rogue Elite Bascinet, 1x Mage Elite Helm, 1x Priest Elite Helmet |
| 52-75 | A Bag Of Purple Sash | [Quest] Shael | bring 3x Purple sash (607400000) | 4,440,000 (4,884,000) | none |
| 52-75 | Collecting Burning Wood | [Quest] Shael | bring 3x Burned wood (604700000) | 2,840,000 (3,124,000) | none |
| 53-75 | Drive Back The Cyclops | [Quest] Shael | kill 10x Cyclops | 9,370,000 (10,307,000) | none |
| 53-75 | Drive Back Bandit Mage | [Quest] Shael | kill 10x Bandit Mage | 19,100,000 (21,010,000) | 1x Warrior Elite Tasset, 1x Rogue Elite Tasset, 1x Mage Elite Pants, 1x Priest Elite Pants |
| 53-75 | Drive Back Gorgon | [Quest] Shael | kill 10x Gorgon | 17,590,000 (19,349,000) | 1x Warrior Elite Chestplate, 1x Rogue Elite Chestplate, 1x Mage Elite Chest Armor, 1x Priest Elite Chestplate |
| 53-75 | Collecting Huge Mace | [Quest] Shael | bring 2x Huge mace (606300000) | 5,620,000 (6,182,000) | none |
| 54-75 | Thinning The Harpies | [Quest] Shael | kill 10x Harpy | 14,560,000 (16,016,000) | none |
| 54-75 | A Bag Of Harpy Foot | [Quest] Shael | bring 2x Harpy foot (606200000) | 8,650,000 (9,515,000) | none |
| 54-75 | Collecting Hair | [Quest] Shael | bring 3x Hair (606100000) | 5,580,000 (6,138,000) | none |
| 55-75 | Drive Back The Soothsayers | [Quest] Shael | kill 10x Soothsayer | 19,820,000 (21,802,000) | 1x Warrior Elite Gauntlets, 1x Rogue Elite Gauntlets, 1x Mage Elite Gloves, 1x Priest Elite Gauntlets |
| 55-75 | Drive Back Saboteur | [Quest] Shael | kill 10x Saboteur | 11,200,000 (12,320,000) | 100x Great mana potion, 100x Great health potion |
| 55-75 | Collecting Soothsayers Red Sash | [Quest] Shael | bring 2x Soothsayers Red sash (608000000) | 11,750,000 (12,925,000) | 1x Warrior Elite Greaves, 1x Rogue Elite Greaves, 1x Mage Elite Boots, 1x Priest Elite Boots |
| 55-75 | Collecting Skull | [Quest] Shael | bring 3x Skull (607900000) | 6,640,000 (7,304,000) | none |
| 56-75 | Thinning The Snake Queens | [Quest] Shael | kill 10x Snake Queen | 29,720,000 (32,692,000) | 1x Warrior Elite Helmet, 1x Rogue Elite Bascinet, 1x Mage Elite Helm, 1x Priest Elite Helmet |
| 56-75 | Drive Back Manticore | [Quest] Shael | kill 10x Manticore | 35,000,000 (38,500,000) | none |
| 56-75 | A Bag Of Hair | [Quest] Shael | bring 2x Hair (606100000) | 17,590,000 (19,349,000) | 1x Warrior Elite Tasset, 1x Rogue Elite Tasset, 1x Mage Elite Pants, 1x Priest Elite Pants |
| 57-75 | Defeat Cyclops | [Quest] Shael | kill 5x Cyclops | 33,330,000 (36,663,000) | none |
| 57-75 | Drive Back Dire Troll | [Quest] Shael | kill 10x Dire Troll | 21,380,000 (23,518,000) | none |
| 57-75 | Collecting Poisonous Rock Piece | [Quest] Shael | bring 2x Poisonous rock piece (607000000) | 19,850,000 (21,835,000) | none |
| 58-75 | Thinning The Flame Rocks | [Quest] Arcaena | kill 10x Flame Rock | 56,590,000 (62,249,000) | none |
| 58-75 | Drive Back Fat Ogre | [Quest] Arcaena | kill 10x Fat Ogre | 55,200,000 (60,720,000) | none |
| 58-75 | Drive Back Oracle | [Quest] Shael | kill 10x Oracle | 56,590,000 (62,249,000) | none |
| 58-75 | A Bag Of Flame Rock Piece | [Quest] Arcaena | bring 2x Flame rock piece (605400000) | 34,250,000 (37,675,000) | none |
| 59-75 | Drive Back The Charming Centaurs | [Quest] Ozra | kill 10x Charming Centaur | 85,720,000 (94,292,000) | none |
| 59-75 | Drive Back Soothsayer | [Quest] Shael | kill 10x Soothsayer | 85,720,000 (94,292,000) | none |
| 59-75 | Drive Back Snake Queen | [Quest] Shael | kill 10x Snake Queen | 85,720,000 (94,292,000) | none |
| 59-75 | Collecting Centaur Bow | [Quest] Ozra | bring 3x Centaur Bow (604800000) | 51,830,000 (57,013,000) | none |
| 59-75 | Collecting Soothsayer Red Sash | [Quest] Shael | bring 3x Soothsayers Red sash (608000000) | 51,830,000 (57,013,000) | none |
| 59-75 | Collecting Hair II Sash | [Quest] Shael | bring 3x Hair (606100000) | 51,830,000 (57,013,000) | none |

### Changed quests

**Death Valley** (4)

| Level | Quest | Change | Offered on 2026-12-04 |
| --- | --- | --- | --- |
| 75-85 | Obtain Dorion Sigil | level 84-86 → 75-85 | yes |
| 75-85 | Objectives: Kill 50 enemies daily Weapon Quest | level 84-86 → 75-85 | yes |
| 75-85 | Obtain Dorion Sigil | level 84-86 → 75-85 | yes |
| 75-85 | Objectives: Kill 50 enemies daily Weapon Quest | level 84-86 → 75-85 | yes |

**Dorion** (11)

| Level | Quest | Change | Offered on 2026-12-04 |
| --- | --- | --- | --- |
| 1+ | Santa's Sleigh (2027) | was "Dino (2026)"; other reward items | no |
| 1+ | HP Increase Scroll (2027) | was "HP Increase Scroll (2026)" | no |
| 1+ | Physical Defense Increase Scroll (2027) | was "Physical Defense Increase Scroll (2026)" | no |
| 1+ | Puppy (2027) | was "Puppy (2026)" | no |
| 1+ | Snowman Head (2027) | was "Snowman Head (2026)" | no |
| 1+ | Xmas Costume Body Box (2027) | was "Xmas Costume Body Box (2026)" | no |
| 1+ | Xmas Costume Helmet Box (2027) | was "Xmas Costume Helmet Box (2026)" | no |
| 1+ | Xmas Hat (2027) | was "Xmas Hat (2026)" | no |
| 1+ | Xmas Health Potion (2027) | was "Xmas Health Potion (2026)" | no |
| 1+ | Xmas Mana Potion (2027) | was "Xmas Mana Potion (2026)" | no |
| 10+ | The Wandering Guide | other reward items | yes |

**Haddar** (64)

| Level | Quest | Change | Offered on 2026-12-04 |
| --- | --- | --- | --- |
| 60-75 | Defeat Black Mummies | kill 20x Black Mummy → kill 10x Black Mummy; experience 53,376,000 → 37,152,000; now with a reward item by class | yes |
| 60-75 | Defeat Mountain Harpies | kill 20x Mountain Harpie → kill 10x Mountain Harpie; experience 51,168,000 → 35,616,000 | yes |
| 60-75 | Defeat Vampiric Bats | kill 20x Vampiric Bat → kill 10x Vampiric Bat; experience 55,476,000 → 38,608,000 | yes |
| 60-75 | Repeatable Mountain Harpie | was "Repeatable Crimson Harpie"; kill 20x Crimson Harpie → kill 20x Mountain Harpie | yes |
| 60-75 | Repeatable Gloomgong | experience 2,500,000 → 1,500,000 | yes |
| 60-75 | Repeatable Soul | was "Repeatable Undead King"; kill 20x Undead King → kill 20x Soul; experience 2,500,000 → 1,500,000 | yes |
| 60-75 | Repeatable Venom Golem | was "Repeatable Wingred"; kill 20x Wingred → kill 20x Venom Golem; experience 2,500,000 → 1,500,000 | yes |
| 60-75 | Obtain Bat Wings | bring 5x Bat wing (608800000) → bring 3x Bat wing (608800000); experience 12,550,000 → 8,736,000 | yes |
| 60-75 | Obtain Waist Bands | bring 5x Waist band (610400000) → bring 3x Waist band (610400000); experience 11,620,000 → 8,088,000 | yes |
| 61-75 | Defeat Lizardmen | kill 20x Lizardman → kill 10x Lizardman; experience 58,176,000 → 56,024,000 | yes |
| 61-75 | Defeat Stingers | kill 20x Stinger → kill 10x Stinger; experience 62,640,000 → 60,320,000 | yes |
| 61-75 | Obtain Lizardman Heads | bring 5x Lizardman head (609400000) → bring 3x Lizardman head (609400000); experience 13,370,000 → 12,880,000 | yes |
| 61-75 | Obtain Stings | bring 5x Sting (610200000) → bring 3x Sting (610200000); experience 14,800,000 → 14,256,000 | yes |
| 62-75 | Defeat Cunning Harpies | kill 20x Cunning Harpie → kill 10x Cunning Harpie; experience 70,560,000 → 50,112,000 | yes |
| 62-75 | Defeat Overseers | kill 20x Overseer → kill 10x Overseer; experience 75,600,000 → 53,688,000 | yes |
| 62-75 | Defeat Venom Golems | kill 20x Venom Golem → kill 10x Venom Golem; experience 81,720,000 → 58,032,000 | yes |
| 62-75 | Obtain Rags | bring 5x Rag (609800000) → bring 3x Rag (609800000); experience 16,250,000 → 11,544,000 | yes |
| 62-75 | Obtain Red Feathers | level 63-75 → 62-75; bring 5x Red feather (609900000) → bring 3x Red feather (609900000); experience 19,700,000 → 38,224,000 | yes |
| 63-75 | Defeat Souls | was "Defeat Crimson Harpies"; kill 20x Crimson Harpie → kill 10x Soul; experience 94,560,000 → 183,472,000 | yes |
| 64-75 | Defeat Graveguards | kill 20x Graveguard → kill 10x Graveguard; experience 140,640,000 → 269,000,000 | yes |
| 64-75 | Obtain Gravestones | level 65-75 → 64-75; bring 5x Gravestone (609300000) → bring 3x Gravestone (609300000); experience 28,800,000 → 22,712,000 | yes |
| 65-75 | Defeat Runic Golems | kill 20x Runic Golem → kill 10x Runic Golem; experience 123,840,000 → 97,656,000 | yes |
| 65-75 | Sweeping Magicians | level 70-75 → 65-75; kill 15x Overseer, 15x Undead King → kill 10x Overseer; experience 220,800,000 → 116,576,000 | yes |
| 65-75 | Obtain Runic Stones | bring 5x Runic stone (610000000) → bring 3x Runic stone (610000000); experience 25,800,000 → 20,352,000 | yes |
| 66-75 | Defeat Tyrants | kill 20x Tyrants → kill 10x Tyrants; experience 171,840,000 → 395,648,000 | yes |
| 67-75 | Sweeping Harpies | level 70-75 → 67-75; experience 206,400,000 → 405,696,000 | yes |
| 68-75 | Sweeping II | experience 100,000,000 → 228,608,000 | yes |
| 68-75 | Sweeping I | experience 100,000,000 → 228,608,000 | yes |
| 69-75 | Defeat Archdemons | experience 199,999,999 → 296,456,000 | yes |
| 69-75 | Obtain Ancient Writings | experience 60,066,600 → 89,040,000 | yes |
| 69-75 | Obtain Devil Whips | experience 66,666,666 → 98,824,000 | yes |
| 70-75 | Defeat Gravecrawlers | level 65-75 → 70-75; kill 20x Gravecrawler → kill 10x Gravecrawler; experience 147,840,000 → 227,056,000 | yes |
| 70-75 | Defeat Undead Kings | level 67-75 → 70-75; kill 20x Undead King → kill 10x Undead King; experience 185,760,000 → 212,248,000 | yes |
| 70-75 | Repeatable ArchDemon | experience 6,000,000 → 2,000,000 | yes |
| 70-75 | Repeatable Hexcaller | was "Repeatable Iron Thorn"; kill 20x Iron Thorn → kill 20x Hexcaller; experience 6,000,000 → 2,000,000 | yes |
| 70-75 | Obtain Book of Corruption | level 67-75 → 70-75; experience 43,200,000 → 94,352,000 | yes |
| 70-75 | Obtain Skullhorns | level 65-75 → 70-75; bring 5x Skullhorn (610100000) → bring 3x Skullhorn (610100000); experience 30,300,000 → 23,896,000 | yes |
| 71-75 | Defeat Orc Commander | experience 153,600,000 → 338,192,000 | yes |
| 71-75 | Obtain Orc Commander's Helmet | experience 38,400,000 → 84,552,000 | yes |
| 72-75 | Defeat Bone Dragon | experience 172,800,000 → 392,944,000 | yes |
| 72-75 | Obtain Dragon's Egg | experience 43,200,000 → 98,240,000 | yes |
| 73-75 | Defeat Lord of the Undead | experience 160,000,000 → 505,112,000 | yes |
| 73-75 | Obtain Undeadlord's Staff | experience 48,000,000 → 151,536,000 | yes |
| 74-75 | Defeat Bloodspiller | experience 211,200,000 → 530,976,000 | yes |
| 74-75 | Obtain Bloodspiller's Axe | experience 52,800,000 → 132,744,000 | yes |
| 75-76 | Sweeping Undeads | kill 20x Undead King, 20x Gravecrawler, 20x Graveguard → kill 10x Undead King, 10x Gravecrawler, 10x Graveguard; experience 540,000,000 → 284,008,000 | yes |
| 75-76 | Defeat Dread Servants | experience 240,000,000 → 126,224,000 | yes |
| 75-76 | Defeat Hellfire | experience 230,400,000 → 247,000,000 | yes |
| 75-76 | Obtain Hellfire's Sword | experience 57,600,000 → 30,296,000 | yes |
| 75-76 | Obtain Lost Eyes | experience 60,000,000 → 31,560,000 | yes |
| 76-85 | Repeatable Paralyzed Dragon | level 70-75 → 76-85; experience 10,000,000 → 2,000,000 | yes |
| 76-85 | Repeatable Xayroth | level 70-75 → 76-85; experience 7,000,000 → 2,000,000 | yes |
| 77+ | Defeat Xayroth | experience 800,000,000 → 874,760,000 | yes |
| 77+ | Collecting Materials II | experience 300,000,000 → 328,040,000 | yes |
| 78+ | Visit (Bogar) | experience 100,000,000 → 144,072,000 | yes |
| 78+ | Visit (Magnid) | experience 140,000,000 → 201,704,000 | yes |
| 78+ | Visit (Milla) | experience 200,000,000 → 288,144,000 | yes |
| 78+ | Visit (Vanessa) | experience 120,000,000 → 172,888,000 | yes |
| 78+ | Enhancing Ability | experience 400,000,000 → 576,280,000 | yes |
| 79+ | Sweeping Hell Forces | experience 720,000,000 → 1,468,536,000 | yes |
| 80+ | Sweeping Mythical Creatures | experience 840,000,000 → 1,519,056,000 | yes |
| 81+ | Defeat Rhoc | experience 920,000,000 → 1,656,464,000 | yes |
| 82+ | Defeat Earth Golem | experience 1,120,000,000 → 1,717,984,000 | yes |
| 83+ | Defeat Paralyzed Dragonkin | experience 1,240,000,000 → 1,461,088,000 | yes |

**Hagard** (63)

| Level | Quest | Change | Offered on 2026-12-04 |
| --- | --- | --- | --- |
| 60-75 | Defeat Black Mummies | kill 20x Black Mummy → kill 10x Black Mummy; experience 53,376,000 → 37,152,000; now with a reward item by class | yes |
| 60-75 | Defeat Mountain Harpies | kill 20x Mountain Harpie → kill 10x Mountain Harpie; experience 51,168,000 → 35,616,000 | yes |
| 60-75 | Defeat Vampiric Bats | kill 20x Vampiric Bat → kill 10x Vampiric Bat; experience 55,476,000 → 38,608,000 | yes |
| 60-75 | Repeatable Mountain Harpie | was "Repeatable Crimson Harpie"; kill 20x Crimson Harpie → kill 20x Mountain Harpie | yes |
| 60-75 | Repeatable Gloomgong | experience 2,500,000 → 1,500,000 | yes |
| 60-75 | Repeatable Soul | was "Repeatable Undead King"; kill 20x Undead King → kill 20x Soul; experience 2,500,000 → 1,500,000 | yes |
| 60-75 | Repeatable Venom Golem | was "Repeatable Wingred"; kill 20x Wingred → kill 20x Venom Golem; experience 2,500,000 → 1,500,000 | yes |
| 60-75 | Obtain Bat Wings | bring 5x Bat wing (608800000) → bring 3x Bat wing (608800000); experience 12,550,000 → 8,736,000 | yes |
| 60-75 | Obtain Waist Bands | bring 5x Waist band (610400000) → bring 3x Waist band (610400000); experience 11,620,000 → 8,088,000 | yes |
| 61-75 | Defeat Lizardmen | kill 20x Lizardman → kill 10x Lizardman; experience 58,176,000 → 56,024,000 | yes |
| 61-75 | Defeat Stingers | kill 20x Stinger → kill 10x Stinger; experience 62,640,000 → 60,320,000 | yes |
| 61-75 | Obtain Lizardman Heads | bring 5x Lizardman head (609400000) → bring 3x Lizardman head (609400000); experience 13,370,000 → 12,880,000 | yes |
| 61-75 | Obtain Stings | bring 5x Sting (610200000) → bring 3x Sting (610200000); experience 14,800,000 → 14,256,000 | yes |
| 62-75 | Defeat Cunning Harpies | kill 20x Cunning Harpie → kill 10x Cunning Harpie; experience 70,560,000 → 50,112,000 | yes |
| 62-75 | Defeat Overseers | kill 20x Overseer → kill 10x Overseer; experience 75,600,000 → 53,688,000 | yes |
| 62-75 | Defeat Venom Golems | kill 20x Venom Golem → kill 10x Venom Golem; experience 81,720,000 → 58,032,000 | yes |
| 62-75 | Obtain Rags | bring 5x Rag (609800000) → bring 3x Rag (609800000); experience 16,250,000 → 11,544,000 | yes |
| 62-75 | Obtain Red Feathers | level 63-75 → 62-75; bring 5x Red feather (609900000) → bring 3x Red feather (609900000); experience 19,700,000 → 38,224,000 | yes |
| 63-75 | Defeat Souls | was "Defeat Crimson Harpies"; kill 20x Crimson Harpie → kill 10x Soul; experience 94,560,000 → 183,472,000 | yes |
| 64-75 | Defeat Graveguards | kill 20x Graveguard → kill 10x Graveguard; experience 140,640,000 → 269,000,000 | yes |
| 64-75 | Obtain Gravestones | level 65-75 → 64-75; bring 5x Gravestone (609300000) → bring 3x Gravestone (609300000); experience 28,800,000 → 22,712,000 | yes |
| 65-75 | Defeat Runic Golems | kill 20x Runic Golem → kill 10x Runic Golem; experience 123,840,000 → 97,656,000 | yes |
| 65-75 | Sweeping Magicians | level 70-75 → 65-75; kill 15x Overseer, 15x Undead King → kill 10x Overseer; experience 220,800,000 → 116,576,000 | yes |
| 65-75 | Obtain Runic Stones | bring 5x Runic stone (610000000) → bring 3x Runic stone (610000000); experience 25,800,000 → 20,352,000 | yes |
| 66-75 | Defeat Tyrants | kill 20x Tyrants → kill 10x Tyrants; experience 171,840,000 → 395,648,000 | yes |
| 67-75 | Sweeping Harpies | level 70-75 → 67-75; experience 206,400,000 → 405,696,000 | yes |
| 68-75 | Sweeping I | experience 100,000,000 → 457,208,000 | yes |
| 69-75 | Defeat Archdemons | experience 199,999,999 → 296,456,000 | yes |
| 69-75 | Obtain Ancient Writings | experience 60,066,600 → 89,040,000 | yes |
| 69-75 | Obtain Devil Whips | experience 66,666,666 → 98,824,000 | yes |
| 70-75 | Defeat Gravecrawlers | level 65-75 → 70-75; kill 20x Gravecrawler → kill 10x Gravecrawler; experience 147,840,000 → 227,056,000 | yes |
| 70-75 | Defeat Undead Kings | level 67-75 → 70-75; kill 20x Undead King → kill 10x Undead King; experience 185,760,000 → 212,248,000 | yes |
| 70-75 | Repeatable ArchDemon | experience 6,000,000 → 2,000,000 | yes |
| 70-75 | Repeatable Hexcaller | was "Repeatable Iron Thorn"; kill 20x Iron Thorn → kill 20x Hexcaller; experience 6,000,000 → 2,000,000 | yes |
| 70-75 | Obtain Book of Corruption | level 67-75 → 70-75; experience 43,200,000 → 94,352,000 | yes |
| 70-75 | Obtain Skullhorns | level 65-75 → 70-75; bring 5x Skullhorn (610100000) → bring 3x Skullhorn (610100000); experience 30,300,000 → 23,896,000 | yes |
| 71-75 | Defeat Orc Commander | experience 153,600,000 → 338,192,000 | yes |
| 71-75 | Obtain Orc Commander's Helmet | experience 38,400,000 → 84,552,000 | yes |
| 72-75 | Defeat Bone Dragon | experience 172,800,000 → 392,944,000 | yes |
| 72-75 | Obtain Dragon's Egg | experience 43,200,000 → 98,240,000 | yes |
| 73-75 | Defeat Lord of the Undead | experience 160,000,000 → 505,112,000 | yes |
| 73-75 | Obtain Undeadlord's Staff | experience 48,000,000 → 151,536,000 | yes |
| 74-75 | Defeat Bloodspiller | experience 211,200,000 → 530,976,000 | yes |
| 74-75 | Obtain Bloodspiller's Axe | experience 52,800,000 → 132,744,000 | yes |
| 75-76 | Sweeping Undeads | kill 20x Undead King, 20x Gravecrawler, 20x Graveguard → kill 10x Undead King, 10x Gravecrawler, 10x Graveguard; experience 540,000,000 → 284,008,000 | yes |
| 75-76 | Defeat Dread Servants | experience 240,000,000 → 126,224,000 | yes |
| 75-76 | Defeat Hellfire | experience 230,400,000 → 247,000,000 | yes |
| 75-76 | Obtain Hellfire's Sword | experience 57,600,000 → 30,296,000 | yes |
| 75-76 | Obtain Lost Eyes | experience 60,000,000 → 31,560,000 | yes |
| 76-85 | Repeatable Paralyzed Dragon | level 70-75 → 76-85; experience 10,000,000 → 2,000,000 | yes |
| 76-85 | Repeatable Xayroth | level 70-75 → 76-85; experience 7,000,000 → 2,000,000 | yes |
| 77+ | Defeat Xayroth | experience 800,000,000 → 874,760,000 | yes |
| 77+ | Collecting Materials II | experience 300,000,000 → 328,040,000 | yes |
| 78+ | Visit (Bogar) | experience 100,000,000 → 144,072,000 | yes |
| 78+ | Visit (Magnid) | experience 140,000,000 → 201,704,000 | yes |
| 78+ | Visit (Milla) | experience 200,000,000 → 288,144,000 | yes |
| 78+ | Visit (Vanessa) | experience 120,000,000 → 172,888,000 | yes |
| 78+ | Enhancing Ability | experience 400,000,000 → 576,280,000 | yes |
| 79+ | Sweeping Hell Forces | experience 720,000,000 → 1,468,536,000 | yes |
| 80+ | Sweeping Mythical Creatures | experience 840,000,000 → 1,519,056,000 | yes |
| 81+ | Defeat Rhoc | experience 920,000,000 → 1,656,464,000 | yes |
| 82+ | Defeat Earth Golem | experience 1,120,000,000 → 1,717,984,000 | yes |
| 83+ | Defeat Paralyzed Dragonkin | experience 1,240,000,000 → 1,461,088,000 | yes |
