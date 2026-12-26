# Monster values measured from the official recordings

Tool: `tools/monster-stats` (`python content.py` once, then `python monster_stats.py`; `proof.py` and `rules.py` print sections 2 and 5). It reads every recording of the official server; no player name, id or address leaves it. Data files for the migration generator: `tools/monster-stats/measured/` (`monster-values.csv`, `monster-behaviour.csv`, `monster-skills.csv`, `monsters-seen.csv`, `coverage.csv`).

**Builds are never mixed** (section 2 tests the formula over both, each monster and build with its own attack). The recordings up to 2026-12-12 are from before patch 17.0.0, that of 2026-12-22 (build 2026-12-17) from after it. The patch changed HP and defence of eight monsters, made the time between two monster hits 50 % longer and took away attack on sight on five maps (`docs/research/web/2026-12-17-patch-17.0.0.md`). In the data files each value names its build; HP and defence that the patch changed are marked `outdated`.

## 1. What a record says outright

| Value | Record | Checked |
|---|---|---|
| Level, maximum HP, maximum MP | the spawn entry, s2c 0x03/0x05: a monster only has to come into sight | UDP `MaxHp` of the same actor agrees; every body of a kind has the same values |
| Which monster it is | UDP `SpawnSSid`; UDP `IRep` is the TCP actor id | without UDP: the name, only if a single monster has it |
| Regeneration | UDP `hp` | 5 % of the maximum about every 9 s |
| Speeds | s2c 0x02 positions | walking (often 50 or 75 cm/s) and running (300 or 450 cm/s, the client table's idle speed), chasing 700 cm/s where a chase was seen |
| Body scale | in no record | only the client's own table has it |

## 2. Does our damage formula fit?

### 2.1 Proven

**A monster's hit follows the ratio form, and our constants give the right hits.** `hitB = attack x 200 / (defence + 240)`, `trunc(0.85 x hitB + 0.3 x RandRange(0, hitB))`, a great success x 1.5. Each monster has one free number, its attack. 1153 hits of 24 monsters: 4 that the formula cannot give.

- Troll: 495 hits while the character's defence rose from 169 to 178: attack 151 explains all of them (61 to 83, great successes 91 to 124).
- Kobold: attack 68 at defence 67 (37 to 50) and at 169 (28 to 37 and 42 to 55).
- Mountain Harpie: attack 1812 at defence 341 and at 641; at 641 the hits predicted are 296 to 401 and 444 to 601 after the Priest's 85 % passive, seen were 296 to 597.
- The client's other form (attack minus defence, `formulas-attack-defence.md` section 7) is refuted: on the Kobold it leaves 28 of 84 hits impossible. The note in `official-session-mining.md` section 6 that the hits "suggest a subtractive form" came from averaging normal hits with great successes.
- With 0.85 held, the spread 0.30 is pinned (0.29 and 0.31 fit clearly worse), and so is x 1.5 with truncation (1.49 and 1.51 do not fit).

**Monsters do not miss.** 1252 swings, 50 of them curses in place of a hit, 3 without anything, and those are not certain. On the Troll the 460 times between two swings are 2.0 to 2.2 s or 3.4 s, none longer, so no miss is hidden. A swing of the Mountain Harpie without a hit is a curse (section 4). Every row of the nine-row hit roll misses at least 2 %, so the roll cannot make a monster's hit fail. Two characters were measured, a Rogue and a Priest.

**The own hit follows the client's body.** Arrows on the Troll, attack 253 to 289 as the server sent it: 447 hits that did not kill, one defence (159 to 161) and one poison resistance (40 to 50) explain all, and the smallest and largest hit are the predicted ones. No own hit on any monster was impossible, neither arrows nor plain attacks nor the Priest's `Superior Impact`.

**A Snowman takes a fixed 20 per hit** (10 of 10 with an attack of 19), as the client's family types 199 and 202 do; the client's own monster table gives it no such family. It has no defence to solve.

### 2.2 Not proven

- **The number 240.** It fits, but the hits do not single it out: 250 fits a little better (3.0 in log-likelihood), 260 as well as 240, 228 a little worse. The values between them are worse by tens, because each attack is a whole number, so a difference of 3 says nothing. Up to 226 and from 270 on the fit is clearly worse. 240 rests on the client's body for the own hit and on HDKO for the monster's.
- **200 and the size of 0.85.** They only scale the attack, which is fitted from the same hits. The attack values here belong to these constants.
- **What a failed roll does.** That it lands as a normal hit is inferred: nothing misses, but great successes occur.
- **The hit rates.** The share of great successes differs by monster (table below), as a roll by hit rate and evasion would make it. Our guessed hit rates do not reproduce the shares: Gnoll Worker 34 %, ours 2 %.
- **At least 1 damage.** Hits of 1 were never needed to explain anything.
- **For the own hit:** a monster's bow or weapon resistance would look like more defence and is taken as 0; of 240 and the monster's defence only the sum is known.
- **A percent defence buff** (`Undying`, displayed 641 to 698): 4 of 39 hits were too large for 698. They fit 641 to 666. These hits are left out of every fit.
- **Since K268 (2026-12-23)** the own hit carries the flat `AddDamage` of a type-1 skill (K224: `Superior Impact` 50), a hit under an own attack buff counts at the displayed attack of its moment, and a hit on a monster whose defence a buff broke by a percent (`Torture`: 70) counts with that percent; a defence lowered by an amount stays out. Event passives reach the fit only through the displayed attack. Mountain Harpie 70002 then gives 375 (375 to 378) and poison resistance 168 (134 to 173) over 144 hits, next to K267's 377 and 147, which `data/official-values/decided-values.csv` keeps in front.

### 2.3 Hits taken per monster

"Our roll" is the nine-row table with our guessed hit rate and the character's evasion.

| Id | Build | Level | Defence of the character | Hits | Attack | Not possible | Great | Share | Our roll: great | Swings | Without a hit | Our roll: miss |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 40001 | 2026-12-17 | 26 | 169 to 178 | 495 | 151 (151 to 151) | 0 | 8 | 1.6 % | 2 % | 495 | 0 | 50 % |
| 40036 | 2026-12-04 | 49 | 641 to 641 | 6 | 517 (503 to 528) | 0 | 0 | 0.0 % | 15 % | 6 | 0 | 8 % |
| 40038 | 2026-12-04 | 51 | 641 to 641 | 15 | 667 (657 to 682) | 0 | 0 | 0.0 % | 15 % | 16 | 1 | 8 % |
| 40039 | 2026-12-04 | 52 | 341 to 641 | 7 | 669 (666 to 688) | 0 | 0 | 0.0 % | 15 % | 7 | 0 | 8 % |
| 40054 | 2026-12-04 | 60 | 641 to 641 | 5 | 1698 (1674 to 1850) | 0 | 1 | 20.0 % | 15 % | 5 | 0 | 8 % |
| 40057 | 2026-12-04 | 63 | 641 to 641 | 10 | 1768 (1749 to 1806) | 0 | 3 | 30.0 % | 15 % | 10 | 0 | 8 % |
| 52002 | 2026-12-17 | 3 | 1 to 7 | 10 | 3 (3 to 3) | 0 | 0 | 0.0 % | 5 % | 10 | 0 | 34 % |
| 52003 | 2026-12-17 | 3 | 8 to 11 | 17 | 5 (5 to 5) | 0 | 0 | 0.0 % | 4 % | 17 | 0 | 40 % |
| 52004 | 2026-12-17 | 6 | 12 to 40 | 6 | 9 (9 to 9) | 0 | 0 | 0.0 % | 10 % | 6 | 0 | 10 % |
| 52006 | 2026-12-17 | 7 | 42 to 43 | 6 | 12 (12 to 14) | 0 | 0 | 0.0 % | 2 % | 6 | 0 | 50 % |
| 52008 | 2026-12-17 | 9 | 43 to 43 | 10 | 13 (13 to 14) | 0 | 0 | 0.0 % | 2 % | 10 | 0 | 50 % |
| 52009 | 2026-12-17 | 10 | 65 to 66 | 34 | 22 (22 to 22) | 0 | 0 | 0.0 % | 2 % | 34 | 0 | 50 % |
| 52010 | 2026-12-17 | 13 | 65 to 66 | 6 | 60 (57 to 64) | 0 | 0 | 0.0 % | 2 % | 6 | 0 | 50 % |
| 52011 | 2026-12-17 | 13 | 147 to 168 | 82 | 37 (37 to 37) | 0 | 28 | 34.1 % | 2 % | 82 | 0 | 50 % |
| 52012 | 2026-12-17 | 14 | 146 to 168 | 69 | 68 (68 to 68) | 0 | 3 | 4.3 % | 2 % | 69 | 0 | 50 % |
| 52013 | 2026-12-17 | 15 | 168 to 168 | 20 | 78 (78 to 79) | 0 | 0 | 0.0 % | 2 % | 20 | 0 | 50 % |
| 52014 | 2026-12-17 | 14 | 168 to 168 | 16 | 60 (58 to 61) | 0 | 0 | 0.0 % | 2 % | 16 | 0 | 50 % |
| 52015 | 2026-12-17 | 16 | 67 to 169 | 84 | 68 (68 to 68) | 0 | 4 | 4.8 % | 2 % | 85 | 1 | 50 % |
| 52021 | 2026-12-17 | 10 | 13 to 42 | 47 | 24 (23 to 24) | 0 | 0 | 0.0 % | 8 % | 47 | 0 | 19 % |
| 52022 | 2026-12-17 | 9 | 44 to 65 | 23 | 32 (31 to 32) | 0 | 2 | 8.7 % | 2 % | 23 | 0 | 50 % |
| 52023 | 2026-12-17 | 10 | 44 to 65 | 25 | 16 (16 to 16) | 0 | 1 | 4.0 % | 2 % | 25 | 0 | 50 % |
| 70002 | 2026-12-04 | 60 | 341 to 641 | 133 | 1812 (1812 to 1814) | 2 | 49 | 36.8 % | 15 % | 224 | 1 | 8 % |
| 70003 | 2026-12-04 | 63 | 641 to 641 | 19 | 1848 (1838 to 1876) | 2 | 4 | 21.1 % | 15 % | 25 | 0 | 8 % |
| 70009 | 2026-12-04 | 68 | 641 to 641 | 8 | 2561 (2543 to 2709) | 0 | 1 | 12.5 % |  | 8 | 0 |  |

The hits that are not possible are losses of 11 and 25: ticks of a curse that fell on the moment of a swing.

## 3. Measured values against ours

Attack and defence: best value (95 % interval), n = number of hits. "few" = under 5 hits, no value to rely on. Elemental resistance: only poison, the only element on the weapons used.

| Id | Monster | Build | Level / ours | HP / ours | MP / ours | Attack | n | Ours | Defence | n | Ours | Poison resistance | Ours |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 40001 | Troll | 2026-12-04 | 26 / 29 | 1250 / 589 | 1264 / 1197 | 147 (96 to 192) | 1 few | 64 | 138 (88 to 139) | 1 few | 160 | 0 to 400 | 112 |
| 40001 | Troll | 2026-12-17 | 26 / 29 | 1250 / 589 | 1264 / 1197 | 151 (151 to 151) | 495 | 64 | 160 (159 to 161) | 447 | 160 | 40 to 50 | 112 |
| 40002 | Elder Troll | 2026-12-17 | 27 / 29 | 1550 / 589 | 1440 / 1197 | - | 0 | 64 | - | 0 | 160 | - | - |
| 40008 | Zombie Hammerman | 2026-12-04 | 30 / 30 | 1050 / 1050 | 1103 / 1103 | - | 0 | 115 | - | 0 | 166 | - | - |
| 40018 | Awful Beast | 2026-12-04 | 36 / 36 | 3184 / 1152 | 4473 / 1581 | - | 0 | 126 | - | 0 | 199 | - | - |
| 40021 | Beast | 2026-12-04 | 38 / 38 | 2226 / 2226 | 2824 / 2824 | - | 0 | 243 | - | 0 | 210 | - | - |
| 40031 | Frost Soldier | 2026-12-04 | 46 / 46 | 1445 / 1445 | 5064 / 5064 | - | 0 | 158 | - | 0 | 255 | - | - |
| 40036 | Treant | 2026-12-04 | 49 / 49 | 3440 / 3440 | 5991 / 5991 | 517 (503 to 528) | 6 | 431 | 393 (232 to 395) | 6 | 272 | 0 to 400 | 190 |
| 40038 | Stalker | 2026-12-04 | 51 / 51 | 2896 / 2896 | 1440 / 1440 | 667 (657 to 682) | 15 | 564 | 366 (270 to 372) | 10 | 253 | 0 to 162 | 198 |
| 40039 | Bandit Mage | 2026-12-04 | 52 / 52 | 3296 / 3296 | 1631 / 1631 | 669 (666 to 688) | 7 | 569 | 395 (244 to 419) | 6 | 284 | 0 to 400 | 201 |
| 40042 | Axe Brute | 2026-12-04 | 53 / 53 | 4700 / 4700 | 3115 / 3115 | - | 0 | 515 | - | 0 | 294 | - | - |
| 40046 | Saboteur | 2026-12-04 | 55 / 55 | 1740 / 1740 | 5491 / 5491 | - | 0 | 190 | - | 0 | 305 | - | - |
| 40053 | Fat Ogre | 2026-12-04 | 59 / 59 | 3525 / 3525 | 5491 / 5491 | - | 0 | 386 | - | 0 | 327 | - | - |
| 40054 | Poisonous Rock | 2026-12-04 | 60 / 60 | 11370 / 11370 | 5492 / 5492 | 1698 (1674 to 1850) | 5 | 1614 | - | 0 | 333 | - | - |
| 40055 | Charming Centaur | 2026-12-04 | 61 / 61 | 18590 / 18590 | 5492 / 5492 | - | 0 | 2037 | - | 0 | 338 | - | - |
| 40057 | Flame Rock | 2026-12-04 | 63 / 63 | 16390 / 16390 | 5492 / 5492 | 1768 (1749 to 1806) | 10 | 1764 | - | 0 | 349 | - | - |
| 52001 | Turtle | 2026-12-17 | 2 / 5 | 18 / 59 | 80 / 461 | - | 0 | 6 | - | 0 | 27 | - | - |
| 52002 | Ragabound | 2026-12-17 | 3 / 5 | 30 / 59 | 143 / 461 | 3 (3 to 3) | 10 | 6 | 124 (0 to 248) | 3 few | 27 | 0 to 10 | 19 |
| 52003 | Rabbitus | 2026-12-17 | 3 / 5 | 34 / 59 | 48 / 461 | 5 (5 to 5) | 17 | 6 | 103 (0 to 206) | 1 few | 27 | 0 to 10 | 19 |
| 52004 | Slythertooth | 2026-12-17 | 6 / 9 | 46 / 87 | 120 / 541 | 9 (9 to 9) | 6 | 9 | - | 0 | 49 | - | - |
| 52006 | Lepicorn | 2026-12-17 | 7 / 11 | 55 / 105 | 443 / 586 | 12 (12 to 14) | 6 | 11 | 46 (46 to 47) | 39 | 61 | 0 to 10 | 42 |
| 52008 | Glimmerwing | 2026-12-17 | 9 / 11 | 140 / 105 | 489 / 586 | 13 (13 to 14) | 10 | 11 | 63 (61 to 66) | 39 | 61 | 0 to 21 | 42 |
| 52009 | Manki | 2026-12-04 | 10 / 10 | 210 / 210 | 642 / 642 | - | 0 | 23 | - | 0 | 55 | - | - |
| 52009 | Manki | 2026-12-17 | 10 / 10 | 210 / 210 | 642 / 642 | 22 (22 to 22) | 34 | 23 | 80 (80 to 80) | 86 | 55 | 11 to 21 | 38 |
| 52010 | Monkster | 2026-12-04 | 13 / 13 | 280 / 280 | 1182 / 1182 | - | 0 | 30 | - | 0 | 72 | - | - |
| 52010 | Monkster | 2026-12-17 | 13 / 13 | 280 / 280 | 1182 / 1182 | 60 (57 to 64) | 6 | 30 | 105 (93 to 106) | 11 | 72 | 0 to 21 | 50 |
| 52011 | Gnoll Worker | 2026-12-17 | 13 / 14 | 500 / 140 | 2000 / 660 | 37 (37 to 37) | 82 | 15 | 109 (109 to 110) | 79 | 77 | 11 to 19 | 54 |
| 52012 | Gnoll Archer | 2026-12-17 | 14 / 14 | 312 / 140 | 1731 / 660 | 68 (68 to 68) | 69 | 15 | 109 (107 to 109) | 41 | 77 | 11 to 19 | 54 |
| 52013 | Gnoll Warrior | 2026-12-17 | 15 / 14 | 380 / 140 | 1731 / 660 | 78 (78 to 79) | 20 | 15 | 141 (139 to 141) | 21 | 77 | 11 to 19 | 54 |
| 52014 | Gnoll Shaman | 2026-12-17 | 14 / 14 | 335 / 140 | 2058 / 660 | 60 (58 to 61) | 16 | 15 | 115 (115 to 116) | 15 | 77 | 11 to 19 | 54 |
| 52015 | Kobold | 2026-12-17 | 16 / 19 | 850 / 226 | 642 / 805 | 68 (68 to 68) | 84 | 24 | 174 (174 to 175) | 96 | 105 | 11 to 19 | 73 |
| 52018 | Ogre | 2026-12-17 | 22 / 24 | 1850 / 365 | 1631 / 982 | - | 0 | 39 | - | 0 | 133 | - | - |
| 52021 | Azurak | 2026-12-17 | 10 / 9 | 210 / 87 | 642 / 541 | 24 (23 to 24) | 47 | 9 | 48 (18 to 86) | 28 | 49 | 11 to 348 | 34 |
| 52022 | Dire Boar | 2026-12-17 | 9 / 11 | 153 / 105 | 1351 / 586 | 32 (31 to 32) | 23 | 11 | 70 (69 to 92) | 62 | 61 | 0 to 49 | 42 |
| 52023 | Ravenous Boar | 2026-12-17 | 10 / 11 | 176 / 105 | 537 / 586 | 16 (16 to 16) | 25 | 11 | 84 (73 to 86) | 45 | 61 | 22 to 49 | 42 |
| 55006 | Chicken | 2026-12-04 | 4 / 4 | 20 / 20 | 120 / 120 | - | 0 | 2 | - | 0 | 22 | - | - |
| 55006 | Chicken | 2026-12-17 | 4 / 4 | 20 / 20 | 120 / 120 | - | 0 | 2 | - | 0 | 22 | - | - |
| 62002 | Snowman | 2026-12-17 | 70 / - | 200 / - | 25 / - | - | 0 | - | - | 0 | - | - | - |
| 62006 | Chestmunch | 2026-12-17 | 70 / - | 200 / - | 25 / - | - | 0 | - | - | 0 | - | - | - |
| 70001 | Tyrant | 2026-12-04 | 72 / - | 54400 / - | 5492 / - | - | 0 | - | - | 0 | - | - | - |
| 70002 | Mountain Harpie | 2026-12-04 | 60 / 60 | 16480 / 16480 | 5492 / 5492 | 1812 (1812 to 1814) | 133 | 1806 | 350 (347 to 352) | 42 | 343 | 174 to 210 | 233 |
| 70003 | Cunning Harpie | 2026-12-04 | 63 / 63 | 27952 / 27952 | 5492 / 5492 | 1848 (1838 to 1876) | 19 | 1841 | 429 (409 to 459) | 24 | 410 | 19 to 269 | 244 |
| 70009 | Gloomgong | 2026-12-04 | 68 / - | 37900 / - | 641 / - | 2561 (2543 to 2709) | 8 | - | 420 (358 to 426) | 10 | - | 0 to 400 | - |
| 70011 | Venom Golem | 2026-12-04 | 65 / - | 13870 / - | 5492 / - | - | 0 | - | - | 0 | - | - | - |
| 70020 | Lizardman | 2026-12-04 | 61 / - | 21200 / - | 5491 / - | - | 0 | - | - | 0 | - | - | - |
| 70021 | Ogre | 2026-12-04 | 70 / - | 51820 / - | 5491 / - | 4996 (3331 to 5416) | 2 few | - | 1016 (793 to 1034) | 2 few | - | 0 to 400 | - |

**Good, rough, only seen** (column `confidence`): good = read outright, or the whole interval gives hits within 2 points of the best value's; rough = wider; only seen = under 5 hits.

**Time between two swings.** It depends on the animation drawn: Troll 2.05 s and 3.4 s, Gnoll Worker 2.2, 2.2 and 2.7 s, Gnoll Warrior 2.0, 2.5 and 2.9 s. One `attack_delay` per monster is a simplification; the data file has the mean. No monster was fought enough in both builds to check the patch's + 50 %.

**Who strikes first.** Counted are monsters whose first swing came within 10 m of the character. Build 2026-12-17: 0 of 140 struck before losing HP (Dorion, Protean). Before the patch: 10 of 31, 8 of them Mountain Harpies.

**Not measured:** sight and leash distances (no fight tests them); experience and respawn are in the drop statistics (`tools/drop-tables`).

## 4. Skills

| Monster | Skill | How | Seen |
|---|---|---|---|
| Snowman 62002 | 29951060, 29951061 | UDP calls below full HP | 33 and 29 casts at 5 to 95 % HP, about 2 of each per fight, middle time between two of a kind 4.3 and 3.8 s |
| Mountain Harpie 70002 | Curse I 29979225 | **instead of the swing's hit**, 0.7 s after the swing | 46 of 224 swings (21 %), at any HP (4 to 100 %) |
| Cunning Harpie 70003 | Curse II 29979224 | the same | 4 of 25 swings |

The curses were noted before as an effect on top of a hit; no hit comes with them. The ticks do not wear the armour, which is how they are told from hits.

## 5. The rule for monsters never seen (K219)

The rule is that of `docs/data/tables/npc_stat.md` section 7. "Factor" is how many times the guess is off, up or down. A fitted rule is judged on each monster with that monster left out. Event monsters and outdated values are not in it. Our own rule was fitted on some of these monsters, so its numbers are flattered.

| Column | Rule | Monsters | Fit | Middle factor | Within 1.5 x | Largest factor |
|---|---|---|---|---|---|---|
| level | our stored guesses | 18 |  | 1.11 | 0.78 | 2.5 |
| maximum_health | our stored guesses | 18 |  | 2.31 | 0.11 | 5.1 |
| maximum_health | ours, from the official level | 36 |  | 1.8 | 0.22 | 6.1 |
| maximum_health | power of the level | 36 | 1.876 x L^2.046 | 1.63 | 0.44 | 5.2 |
| maximum_health | exponential in the level | 36 | 58.77 x e^(0.0889 L) | 1.81 | 0.33 | 4.9 |
| maximum_mana | our stored guesses | 18 |  | 2.46 | 0.39 | 9.6 |
| maximum_mana | ours, from the official level | 40 |  | 1.51 | 0.5 | 8.9 |
| maximum_mana | power of the level | 40 | 39.65 x L^1.157 | 1.26 | 0.57 | 9.2 |
| maximum_mana | exponential in the level | 40 | 339.6 x e^(0.0434 L) | 1.48 | 0.5 | 12.3 |
| damage | our stored guesses | 23 |  | 1.2 | 0.57 | 5.2 |
| damage | ours, from the official level | 24 |  | 1.52 | 0.46 | 4.6 |
| damage | power of the level | 24 | 0.2269 x L^2.102 | 1.38 | 0.75 | 2.6 |
| damage | exponential in the level | 24 | 9.396 x e^(0.0859 L) | 1.44 | 0.54 | 4.6 |
| defense | our stored guesses | 16 |  | 1.42 | 0.88 | 1.8 |
| defense | ours, from the official level | 17 |  | 1.4 | 0.76 | 2.0 |
| defense | power of the level | 17 | 7.985 x L^0.980 | 1.1 | 0.94 | 1.7 |
| defense | exponential in the level | 17 | 59.02 x e^(0.0348 L) | 1.19 | 0.76 | 2.0 |
| poison_resistance | our stored guesses | 16 |  | 3.6 | 0.12 | 66.0 |
| poison_resistance | ours, from the official level | 18 |  | 3.56 | 0.17 | 66.0 |
| poison_resistance | power of the level | 18 | 8.649 x L^0.271 | 2.05 | 0.33 | 12.3 |
| poison_resistance | exponential in the level | 18 | 14.86 x e^(0.0099 L) | 2.13 | 0.33 | 11.6 |

**Judgement.**
- **Level:** the rule (lowest quest level + 4) is close, but mostly 1 to 4 too high in Dorion.
- **HP:** no rule by level is good. A power of the level is a little better than our exponential one, which is far too low between levels 13 and 27.
- **Attack:** use the level, not HP. `0.227 x L^2.10` is within 1.5 times for three of four monsters; ours, from HP, for under half.
- **Defence:** `7.99 x L^0.980` is off by 1.1 in the middle and within 1.5 times for all but one of 17; ours is about 30 % too low.
- **Resistance:** ours (3.9 per level) is far too high at low levels, where 10 to 50 was measured. Only a few monsters are known well enough for a new rule.

Proposal: change the rules for attack and defence, and those for HP and MP to the power form, for every monster that stays unseen. A monster that only comes into sight once needs no rule for HP, MP and level. The user decides.

## 6. What is missing

`measured/coverage.csv` lists every monster with what is known of it and how many hits would fill the gap. Never seen: 33 of the 40 field kinds of Haddar and Hagard (the other 7 only before the patch), all 39 of Death Valley, 55 of 71 in Protean and nearly the same ones in Lunaskar, all 18 of Narun Tower, 6 field kinds, 2 bosses and the dummies of Dorion.

What helps most while recording: come into sight of every kind (level, HP, MP); let a monster hit about 10 times; hit it 5 times without killing it; for the number 240, take 50 hits or more of one strong monster (attack above 1000) with full armour and as many without armour.
