# K355 family estimates: the generated tables

Written by `tools/monster-family/estimate.py`; never edited by hand. Method and judgement: [2026-12-26-family-estimates.md](2026-12-26-family-estimates.md). Inputs: content `4a777ea41`, skills `400f46b9c`, client build 2026-12-17, measured files: k357-monster-values.csv, session files: none.

## 1. The fit per column

Leave-one-out: each measured monster predicted by a fit without it. Factor = how many times off, up or down; the model is chosen by the mean absolute log error.

| Column | Measured | Base | LOO base: mean log error | middle | within 1.5 x | largest | LOO family: mean log error | middle | within 1.5 x | largest | Used |
|---|---|---|---|---|---|---|---|---|---|---|---|
| max HP | 72 | exp(3.9852 + -1.0407 ln(level) + 0.5996 ln(level)^2) (log-quadratic fit over 72 measured) | 0.546 | 1.49 | 51 % | 7.51 | 0.340 | 1.31 | 68 % | 3.95 | family factors |
| attack | 25 | 0.227 x level^2.100 (K244 (3)) | 0.313 | 1.34 | 76 % | 2.19 | 0.287 | 1.25 | 76 % | 2.35 | family factors |
| defence | 20 | 7.99 x level^0.980 (K244 (3)) | 0.152 | 1.10 | 95 % | 1.59 | 0.136 | 1.11 | 95 % | 1.69 | family factors |

Max HP base forms, leave-one-out mean absolute log error: power fit alone 0.697; power fit with family factors 0.500; log-quadratic fit alone 0.546; log-quadratic fit with family factors 0.340. Used: the smallest.

The HP every unmeasured monster holds today (fill rule r2, exp(3.6048 + 0.09568 x L)), on the same 72 measured monsters (not left out: r2 was fitted on 22 of them, so this flatters it): middle 1.61, within 1.5 x 40 %, largest 6.15.

### 1a. The two settings, by leave-one-out

Mean and middle absolute log error of the family model for each (minimum monsters, pseudo-points); smaller is better. Used: minimum 1, pseudo-points 1.

| Minimum | Pseudo-points | max HP mean / middle | attack mean / middle | defence mean / middle |
|---|---|---|---|---|
| 1 | 0 | 0.342 / 0.246 | 0.265 / 0.191 | 0.122 / 0.079 |
| 1 | 0.5 | 0.335 / 0.251 | 0.275 / 0.190 | 0.131 / 0.093 |
| 1 | 1 | 0.340 / 0.272 | 0.287 / 0.221 | 0.136 / 0.102 |
| 1 | 2 | 0.361 / 0.275 | 0.298 / 0.235 | 0.142 / 0.101 |
| 2 | 0 | 0.336 / 0.246 | 0.325 / 0.304 | 0.153 / 0.103 |
| 2 | 1 | 0.348 / 0.272 | 0.324 / 0.304 | 0.153 / 0.102 |
| 3 | 1 | 0.368 / 0.287 | 0.324 / 0.304 | 0.153 / 0.102 |
| base only | - | 0.546 / 0.400 | 0.313 / 0.293 | 0.152 / 0.098 |

## 2. The fit per family

Factor = exp(sum of log(measured / base) / (n + 1)); a family with fewer than 1 measured monster(s) keeps 1: the K244 (3) curve for attack and defence, the HP base for max HP. Error = the leave-one-out middle factor of the family's own monsters, base / family model.

| Family | Column | Measured monsters | Levels | Factor | Error base | Error family | Monsters |
|---|---|---|---|---|---|---|---|
| None (0) | max HP | 19 | 2 to 88 | 1.31 | 1.53 | 1.40 | Elemental Caster 40027, Turtle 52001, Ragabound 52002, Rabbitus 52003, Slythertooth 52004, Lepicorn 52006, Glimmerwing 52008, Manki 52009, Monkster 52010, Gnoll Worker 52011, Gnoll Archer 52012, Gnoll Warrior 52013, Gnoll Shaman 52014, Kobold 52015, Ogre 52018, Azurak 52021, Dire Boar 52022, Ravenous Boar 52023, Bone Dragon 70026 |
| not in the enum (9) | max HP | 1 | 86 to 86 | 1.45 | 2.15 | 2.15 | Orc Commander 70027 |
| Beast (12) | max HP | 4 | 36 to 80 | 1.01 | 1.20 | 1.24 | Awful Beast 40018, Beast 40021, Lizardman 70020, Rhoc 70030 |
| Demon (13) | max HP | 4 | 72 to 94 | 1.61 | 1.73 | 1.09 | Tyrant 70001, Archdemon 70008, Dread Servant 70018, Hellfire 70023 |
| Dragon (14) | max HP | 1 | 84 to 84 | 1.10 | 1.21 | 1.21 | Paralyzed Dragonkin 70036 |
| ElementalIce (16) | max HP | 2 | 41 to 46 | 0.53 | 2.62 | 2.37 | Mattas Ice Guard 40026, Frost Soldier 40031 |
| FlyingCreature (18) | max HP | 2 | 60 to 78 | 1.22 | 1.36 | 1.17 | Vampiric Bat 70014, Xayroth 70029 |
| Harpy (20) | max HP | 5 | 60 to 69 | 1.18 | 1.32 | 1.24 | Scavenging Harpy 60012, Mountain Harpie 70002, Cunning Harpie 70003, Crimson Harpie 70004, Wingrend 70005 |
| Insectoid (22) | max HP | 2 | 62 to 92 | 1.41 | 1.71 | 1.69 | Stinger 70015, Bloodspiller 70024 |
| Magical (23) | max HP | 5 | 60 to 70 | 1.12 | 1.28 | 1.17 | Necromancer 60014, Black Mummy 70006, Gaze branch 70012, Soul 70034, Hexcaller 70037 |
| Mythical (24) | max HP | 4 | 61 to 72 | 1.25 | 1.39 | 1.26 | Charming Centaur 40055, Gloomgong 70009, Ogre 70021, Ogre Beast 70022 |
| Nature (25) | max HP | 4 | 4 to 53 | 0.52 | 2.41 | 1.30 | Treant 40036, Chicken 55006, Treant 60004, Burning Treant 60005 |
| Orc (26) | max HP | 6 | 51 to 59 | 0.30 | 3.78 | 1.39 | Stalker 40038, Bandit Mage 40039, Axe Brute 40042, Saboteur 40046, Dire Troll 40051, Fat Ogre 40053 |
| Rock (28) | max HP | 6 | 60 to 82 | 0.83 | 1.41 | 1.43 | Poisonous Rock 40054, Flame Rock 40057, Poisonous Rock 60008, Venom Golem 70011, Runic Golem 70019, Earth Golem 70031 |
| Troll (30) | max HP | 3 | 26 to 28 | 1.22 | 1.33 | 1.11 | Troll 40001, Elder Troll 40002, Troll Chieftain 40004 |
| Undead (31) | max HP | 3 | 70 to 90 | 1.42 | 1.49 | 1.05 | Iron Thorn 70013, Graveguard 70017, Lord of the Undead 70025 |
| Zombie (32) | max HP | 1 | 30 to 30 | 0.81 | 1.55 | 1.55 | Zombie Hammerman 40008 |
| None (0) | attack | 15 | 3 to 16 | 0.98 | 1.21 | 1.25 | Ragabound 52002, Rabbitus 52003, Slythertooth 52004, Lepicorn 52006, Glimmerwing 52008, Manki 52009, Monkster 52010, Gnoll Worker 52011, Gnoll Archer 52012, Gnoll Warrior 52013, Gnoll Shaman 52014, Kobold 52015, Azurak 52021, Dire Boar 52022, Ravenous Boar 52023 |
| Harpy (20) | attack | 2 | 60 to 63 | 1.26 | 1.41 | 1.19 | Mountain Harpie 70002, Cunning Harpie 70003 |
| Magical (23) | attack | 1 | 70 to 70 | 0.74 | 1.82 | 1.82 | Hexcaller 70037 |
| Mythical (24) | attack | 1 | 68 to 68 | 1.26 | 1.60 | 1.60 | Gloomgong 70009 |
| Nature (25) | attack | 1 | 49 to 49 | 0.80 | 1.56 | 1.56 | Treant 40036 |
| Orc (26) | attack | 2 | 51 to 52 | 0.82 | 1.34 | 1.16 | Stalker 40038, Bandit Mage 40039 |
| Rock (28) | attack | 2 | 60 to 63 | 1.21 | 1.34 | 1.16 | Poisonous Rock 40054, Flame Rock 40057 |
| Troll (30) | attack | 1 | 26 to 26 | 0.84 | 1.41 | 1.41 | Troll 40001 |
| None (0) | defence | 12 | 7 to 16 | 1.02 | 1.10 | 1.08 | Lepicorn 52006, Glimmerwing 52008, Manki 52009, Monkster 52010, Gnoll Worker 52011, Gnoll Archer 52012, Gnoll Warrior 52013, Gnoll Shaman 52014, Kobold 52015, Azurak 52021, Dire Boar 52022, Ravenous Boar 52023 |
| Harpy (20) | defence | 1 | 60 to 60 | 0.92 | 1.17 | 1.17 | Mountain Harpie 70002 |
| Mythical (24) | defence | 1 | 68 to 68 | 0.94 | 1.13 | 1.13 | Gloomgong 70009 |
| Nature (25) | defence | 1 | 49 to 49 | 1.04 | 1.09 | 1.09 | Treant 40036 |
| Orc (26) | defence | 2 | 51 to 52 | 1.00 | 1.03 | 1.04 | Stalker 40038, Bandit Mage 40039 |
| Rock (28) | defence | 2 | 60 to 63 | 1.27 | 1.43 | 1.19 | Poisonous Rock 40054, Flame Rock 40057 |
| Troll (30) | defence | 1 | 26 to 26 | 0.91 | 1.22 | 1.22 | Troll 40001 |

## 3. The measured points

| Id | Monster | Family | Rank | Column | Level | Measured | Base | Ratio | Source | Dates |
|---|---|---|---|---|---|---|---|---|---|---|
| 40001 | Troll | Troll (30) | 0 | max HP | 26 | 1250 | 1053 | 1.19 | session (good, 1 hits) | 2026-12-25 |
| 40002 | Elder Troll | Troll (30) | 0 | max HP | 27 | 1550 | 1174 | 1.32 | session (good, 13 hits) | 2026-12-25 |
| 40004 | Troll Chieftain | Troll (30) | 0 | max HP | 28 | 1850 | 1306 | 1.42 | session (good, 3 hits) | 2026-12-25 |
| 40008 | Zombie Hammerman | Zombie (32) | 0 | max HP | 30 | 1050 | 1606 | 0.65 | measured (good, 4 hits or sightings) | 2026-12-12 |
| 40018 | Awful Beast | Beast (12) | 0 | max HP | 36 | 3184 | 2852 | 1.12 | measured (good, 15 hits or sightings) | 2026-12-12 |
| 40021 | Beast | Beast (12) | 0 | max HP | 38 | 2226 | 3407 | 0.65 | measured (good, 1 hits or sightings) | 2026-12-06 |
| 40026 | Mattas Ice Guard | ElementalIce (16) | 0 | max HP | 41 | 3040 | 4400 | 0.69 | session (good, 10 hits) | 2026-12-25 |
| 40027 | Elemental Caster | None (0) | 0 | max HP | 42 | 2120 | 4779 | 0.44 | session (good, 5 hits) | 2026-12-25 |
| 40031 | Frost Soldier | ElementalIce (16) | 0 | max HP | 46 | 1445 | 6569 | 0.22 | measured (good, 3 hits or sightings) | 2026-12-12 |
| 40036 | Treant | Nature (25) | 0 | max HP | 49 | 3440 | 8241 | 0.42 | measured (good, 6 hits or sightings) | 2026-12-12 |
| 40038 | Stalker | Orc (26) | 0 | max HP | 51 | 2896 | 9536 | 0.30 | measured (good, 10 hits or sightings) | 2026-12-12 |
| 40039 | Bandit Mage | Orc (26) | 0 | max HP | 52 | 3296 | 10244 | 0.32 | session (good, 20 hits) | 2026-12-25;2026-12-26 |
| 40042 | Axe Brute | Orc (26) | 0 | max HP | 53 | 4700 | 10994 | 0.43 | measured (good, 5 hits or sightings) | 2026-12-12 |
| 40046 | Saboteur | Orc (26) | 0 | max HP | 55 | 1740 | 12629 | 0.14 | session (good, 10 hits) | 2026-12-26 |
| 40051 | Dire Troll | Orc (26) | 0 | max HP | 57 | 3500 | 14458 | 0.24 | session (good, 10 hits) | 2026-12-26 |
| 40053 | Fat Ogre | Orc (26) | 0 | max HP | 59 | 2700 | 16499 | 0.16 | session (good, 10 hits) | 2026-12-26 |
| 40054 | Poisonous Rock | Rock (28) | 0 | max HP | 60 | 11370 | 17604 | 0.65 | session (good, 5 hits) | 2026-12-26 |
| 40055 | Charming Centaur | Mythical (24) | 0 | max HP | 61 | 18590 | 18770 | 0.99 | session (good, 2 hits) | 2026-12-26 |
| 40057 | Flame Rock | Rock (28) | 0 | max HP | 63 | 16390 | 21293 | 0.77 | measured (good, 5 hits or sightings) | 2026-12-12 |
| 52001 | Turtle | None (0) | 0 | max HP | 2 | 18 | 34 | 0.52 | measured (good, 20 hits or sightings) | 2026-12-22 |
| 52002 | Ragabound | None (0) | 0 | max HP | 3 | 30 | 35 | 0.85 | measured (good, 24 hits or sightings) | 2026-12-22 |
| 52003 | Rabbitus | None (0) | 0 | max HP | 3 | 34 | 35 | 0.96 | measured (good, 17 hits or sightings) | 2026-12-22 |
| 52004 | Slythertooth | None (0) | 0 | max HP | 6 | 46 | 57 | 0.81 | measured (good, 28 hits or sightings) | 2026-12-22 |
| 52006 | Lepicorn | None (0) | 0 | max HP | 7 | 55 | 68 | 0.80 | measured (good, 26 hits or sightings) | 2026-12-22 |
| 52008 | Glimmerwing | None (0) | 0 | max HP | 9 | 140 | 98 | 1.42 | measured (good, 9 hits or sightings) | 2026-12-22 |
| 52009 | Manki | None (0) | 0 | max HP | 10 | 210 | 117 | 1.78 | session (good, 8 hits) | 2026-12-25 |
| 52010 | Monkster | None (0) | 0 | max HP | 13 | 280 | 192 | 1.45 | measured (good, 1 hits or sightings) | 2026-12-22 |
| 52011 | Gnoll Worker | None (0) | 0 | max HP | 13 | 500 | 192 | 2.60 | measured (good, 7 hits or sightings) | 2026-12-22 |
| 52012 | Gnoll Archer | None (0) | 0 | max HP | 14 | 312 | 224 | 1.39 | measured (good, 5 hits or sightings) | 2026-12-22 |
| 52013 | Gnoll Warrior | None (0) | 0 | max HP | 15 | 380 | 260 | 1.46 | measured (good, 4 hits or sightings) | 2026-12-22 |
| 52014 | Gnoll Shaman | None (0) | 0 | max HP | 14 | 335 | 224 | 1.49 | measured (good, 4 hits or sightings) | 2026-12-22 |
| 52015 | Kobold | None (0) | 0 | max HP | 16 | 850 | 301 | 2.82 | measured (good, 5 hits or sightings) | 2026-12-22 |
| 52018 | Ogre | None (0) | 0 | max HP | 22 | 1850 | 663 | 2.79 | measured (good, 1 hits or sightings) | 2026-12-22 |
| 52021 | Azurak | None (0) | 0 | max HP | 10 | 210 | 117 | 1.78 | measured (good, 2 hits or sightings) | 2026-12-22 |
| 52022 | Dire Boar | None (0) | 0 | max HP | 9 | 153 | 98 | 1.55 | measured (good, 6 hits or sightings) | 2026-12-22 |
| 52023 | Ravenous Boar | None (0) | 0 | max HP | 10 | 176 | 117 | 1.50 | measured (good, 6 hits or sightings) | 2026-12-22 |
| 55006 | Chicken | Nature (25) | 0 | max HP | 4 | 20 | 40 | 0.50 | session (good, 42 hits) | 2026-12-25;2026-12-26 |
| 60004 | Treant | Nature (25) | 0 | max HP | 49 | 3440 | 8241 | 0.42 | session (good, 10 hits); / 1.2 (K325, Death Valley type) | 2026-12-25 |
| 60005 | Burning Treant | Nature (25) | 0 | max HP | 53 | 4665 | 10994 | 0.42 | session (good, 10 hits); / 1.2 (K325, Death Valley type) | 2026-12-25 |
| 60008 | Poisonous Rock | Rock (28) | 0 | max HP | 60 | 9475 | 17604 | 0.54 | session (good, 10 hits); / 1.2 (K325, Death Valley type) | 2026-12-25 |
| 60012 | Scavenging Harpy | Harpy (20) | 0 | max HP | 64 | 18460 | 22655 | 0.81 | session (good, 2 hits); / 1.2 (K325, Death Valley type) | 2026-12-25 |
| 60014 | Necromancer | Magical (23) | 0 | max HP | 66 | 18710 | 25595 | 0.73 | session (good, 10 hits); / 1.2 (K325, Death Valley type) | 2026-12-25 |
| 70001 | Tyrant | Demon (13) | 0 | max HP | 72 | 54400 | 36364 | 1.50 | session (good, 10 hits) | 2026-12-26 |
| 70002 | Mountain Harpie | Harpy (20) | 0 | max HP | 60 | 21200 | 17604 | 1.20 | session (good, 34 hits) | 2026-12-26 |
| 70003 | Cunning Harpie | Harpy (20) | 0 | max HP | 63 | 27952 | 21293 | 1.31 | session (good, 10 hits) | 2026-12-26 |
| 70004 | Crimson Harpie | Harpy (20) | 0 | max HP | 66 | 36000 | 25595 | 1.41 | session (good, 15 hits) | 2026-12-26 |
| 70005 | Wingrend | Harpy (20) | 0 | max HP | 69 | 45316 | 30590 | 1.48 | session (good, 14 hits) | 2026-12-26 |
| 70006 | Black Mummy | Magical (23) | 0 | max HP | 60 | 22440 | 17604 | 1.27 | session (good, 5 hits) | 2026-12-26 |
| 70008 | Archdemon | Demon (13) | 0 | max HP | 76 | 76666 | 45438 | 1.69 | session (good, 5 hits) | 2026-12-26 |
| 70009 | Gloomgong | Mythical (24) | 0 | max HP | 68 | 37900 | 28843 | 1.31 | session (good, 15 hits) | 2026-12-26 |
| 70011 | Venom Golem | Rock (28) | 0 | max HP | 65 | 15870 | 24088 | 0.66 | session (good, 14 hits) | 2026-12-26 |
| 70012 | Gaze branch | Magical (23) | 0 | max HP | 66 | 32710 | 25595 | 1.28 | session (good, 10 hits) | 2026-12-26 |
| 70013 | Iron Thorn | Undead (31) | 0 | max HP | 75 | 63440 | 43011 | 1.47 | session (good, 5 hits) | 2026-12-26 |
| 70014 | Vampiric Bat | FlyingCreature (18) | 0 | max HP | 60 | 21660 | 17604 | 1.23 | session (good, 5 hits) | 2026-12-26 |
| 70015 | Stinger | Insectoid (22) | 0 | max HP | 62 | 23800 | 19999 | 1.19 | session (good, 5 hits) | 2026-12-26 |
| 70017 | Graveguard | Undead (31) | 0 | max HP | 70 | 46760 | 32423 | 1.44 | session (good, 15 hits) | 2026-12-26 |
| 70018 | Dread Servant | Demon (13) | 0 | max HP | 90 | 159580 | 93284 | 1.71 | session (good, 15 hits) | 2026-12-26 |
| 70019 | Runic Golem | Rock (28) | 0 | max HP | 70 | 38800 | 32423 | 1.20 | session (good, 13 hits) | 2026-12-26 |
| 70020 | Lizardman | Beast (12) | 0 | max HP | 61 | 21200 | 18770 | 1.13 | session (good, 10 hits) | 2026-12-26 |
| 70021 | Ogre | Mythical (24) | 0 | max HP | 70 | 51820 | 32423 | 1.60 | session (good, 5 hits) | 2026-12-26 |
| 70022 | Ogre Beast | Mythical (24) | 0 | max HP | 72 | 52310 | 36364 | 1.44 | session (good, 4 hits) | 2026-12-26 |
| 70023 | Hellfire | Demon (13) | 0 | max HP | 94 | 280000 | 112865 | 2.48 | session (good, 1 hits) | 2026-12-26 |
| 70024 | Bloodspiller | Insectoid (22) | 0 | max HP | 92 | 240000 | 102686 | 2.34 | session (good, 1 hits) | 2026-12-26 |
| 70025 | Lord of the Undead | Undead (31) | 0 | max HP | 90 | 180000 | 93284 | 1.93 | session (good, 1 hits) | 2026-12-26 |
| 70026 | Bone Dragon | None (0) | 0 | max HP | 88 | 164000 | 84612 | 1.94 | session (good, 1 hits) | 2026-12-26 |
| 70027 | Orc Commander | not in the enum (9) | 255 | max HP | 86 | 160000 | 76621 | 2.09 | session (good, 1 hits) | 2026-12-26 |
| 70029 | Xayroth | FlyingCreature (18) | 0 | max HP | 78 | 74600 | 50634 | 1.47 | session (good, 5 hits) | 2026-12-26 |
| 70030 | Rhoc | Beast (12) | 0 | max HP | 80 | 71250 | 56314 | 1.27 | session (good, 5 hits) | 2026-12-26 |
| 70031 | Earth Golem | Rock (28) | 0 | max HP | 82 | 79300 | 62513 | 1.27 | session (good, 10 hits) | 2026-12-26 |
| 70034 | Soul | Magical (23) | 0 | max HP | 66 | 30860 | 25595 | 1.21 | session (good, 10 hits) | 2026-12-26 |
| 70036 | Paralyzed Dragonkin | Dragon (14) | 0 | max HP | 84 | 83500 | 69269 | 1.21 | session (good, 5 hits) | 2026-12-26 |
| 70037 | Hexcaller | Magical (23) | 0 | max HP | 70 | 45000 | 32423 | 1.39 | session (good, 10 hits) | 2026-12-26 |
| 40001 | Troll | Troll (30) | 0 | attack | 26 | 151 | 212 | 0.71 | measured (good, 495 hits or sightings) | 2026-12-22 |
| 40036 | Treant | Nature (25) | 0 | attack | 49 | 517 | 804 | 0.64 | measured (rough, 6 hits or sightings) | 2026-12-12 |
| 40038 | Stalker | Orc (26) | 0 | attack | 51 | 667 | 874 | 0.76 | measured (rough, 15 hits or sightings) | 2026-12-12 |
| 40039 | Bandit Mage | Orc (26) | 0 | attack | 52 | 669 | 911 | 0.73 | measured (rough, 7 hits or sightings) | 2026-12-12 |
| 40054 | Poisonous Rock | Rock (28) | 0 | attack | 60 | 1698 | 1230 | 1.38 | measured (rough, 5 hits or sightings) | 2026-12-12 |
| 40057 | Flame Rock | Rock (28) | 0 | attack | 63 | 1768 | 1363 | 1.30 | measured (rough, 10 hits or sightings) | 2026-12-12 |
| 52002 | Ragabound | None (0) | 0 | attack | 3 | 3 | 2 | 1.32 | measured (good, 10 hits or sightings) | 2026-12-22 |
| 52003 | Rabbitus | None (0) | 0 | attack | 3 | 5 | 2 | 2.19 | measured (good, 17 hits or sightings) | 2026-12-22 |
| 52004 | Slythertooth | None (0) | 0 | attack | 6 | 9 | 9 | 0.92 | measured (good, 6 hits or sightings) | 2026-12-22 |
| 52006 | Lepicorn | None (0) | 0 | attack | 7 | 12 | 13 | 0.89 | measured (good, 6 hits or sightings) | 2026-12-22 |
| 52008 | Glimmerwing | None (0) | 0 | attack | 9 | 13 | 22 | 0.57 | measured (good, 10 hits or sightings) | 2026-12-22 |
| 52009 | Manki | None (0) | 0 | attack | 10 | 22 | 28 | 0.77 | measured (good, 34 hits or sightings) | 2026-12-22 |
| 52010 | Monkster | None (0) | 0 | attack | 13 | 60 | 49 | 1.21 | measured (good, 6 hits or sightings) | 2026-12-22 |
| 52011 | Gnoll Worker | None (0) | 0 | attack | 13 | 37 | 49 | 0.75 | measured (good, 82 hits or sightings) | 2026-12-22 |
| 52012 | Gnoll Archer | None (0) | 0 | attack | 14 | 68 | 57 | 1.17 | measured (good, 69 hits or sightings) | 2026-12-22 |
| 52013 | Gnoll Warrior | None (0) | 0 | attack | 15 | 78 | 66 | 1.16 | measured (good, 20 hits or sightings) | 2026-12-22 |
| 52014 | Gnoll Shaman | None (0) | 0 | attack | 14 | 60 | 57 | 1.04 | measured (good, 16 hits or sightings) | 2026-12-22 |
| 52015 | Kobold | None (0) | 0 | attack | 16 | 68 | 76 | 0.89 | measured (good, 84 hits or sightings) | 2026-12-22 |
| 52021 | Azurak | None (0) | 0 | attack | 10 | 24 | 28 | 0.84 | measured (good, 47 hits or sightings) | 2026-12-22 |
| 52022 | Dire Boar | None (0) | 0 | attack | 9 | 32 | 22 | 1.40 | measured (good, 23 hits or sightings) | 2026-12-22 |
| 52023 | Ravenous Boar | None (0) | 0 | attack | 10 | 16 | 28 | 0.56 | measured (good, 25 hits or sightings) | 2026-12-22 |
| 70002 | Mountain Harpie | Harpy (20) | 0 | attack | 60 | 1812 | 1230 | 1.47 | measured (rough, 133 hits or sightings) | 2026-12-12 |
| 70003 | Cunning Harpie | Harpy (20) | 0 | attack | 63 | 1848 | 1363 | 1.36 | measured (rough, 19 hits or sightings) | 2026-12-12 |
| 70009 | Gloomgong | Mythical (24) | 0 | attack | 68 | 2561 | 1600 | 1.60 | measured (rough, 8 hits or sightings) | 2026-12-12 |
| 70037 | Hexcaller | Magical (23) | 0 | attack | 70 | 933 | 1701 | 0.55 | session (rough, 10 hits) | 2026-12-26 |
| 40001 | Troll | Troll (30) | 0 | defence | 26 | 160 | 194 | 0.82 | measured (good, 447 hits or sightings) | 2026-12-22 |
| 40036 | Treant | Nature (25) | 0 | defence | 49 | 393 | 362 | 1.09 | measured (rough, 6 hits or sightings) | 2026-12-12 |
| 40038 | Stalker | Orc (26) | 0 | defence | 51 | 366 | 376 | 0.97 | measured (rough, 10 hits or sightings) | 2026-12-12 |
| 40039 | Bandit Mage | Orc (26) | 0 | defence | 52 | 395 | 383 | 1.03 | measured (rough, 6 hits or sightings) | 2026-12-12 |
| 40054 | Poisonous Rock | Rock (28) | 0 | defence | 60 | 625 | 441 | 1.41 | measured (rough, 6 hits or sightings) | 2026-12-12 |
| 40057 | Flame Rock | Rock (28) | 0 | defence | 63 | 667 | 463 | 1.44 | measured (rough, 10 hits or sightings) | 2026-12-12 |
| 52006 | Lepicorn | None (0) | 0 | defence | 7 | 46 | 53 | 0.86 | measured (good, 39 hits or sightings) | 2026-12-22 |
| 52008 | Glimmerwing | None (0) | 0 | defence | 9 | 63 | 68 | 0.92 | measured (good, 39 hits or sightings) | 2026-12-22 |
| 52009 | Manki | None (0) | 0 | defence | 10 | 80 | 76 | 1.05 | measured (good, 86 hits or sightings) | 2026-12-22 |
| 52010 | Monkster | None (0) | 0 | defence | 13 | 105 | 98 | 1.06 | measured (good, 11 hits or sightings) | 2026-12-22 |
| 52011 | Gnoll Worker | None (0) | 0 | defence | 13 | 109 | 98 | 1.10 | measured (good, 79 hits or sightings) | 2026-12-22 |
| 52012 | Gnoll Archer | None (0) | 0 | defence | 14 | 109 | 106 | 1.03 | measured (good, 41 hits or sightings) | 2026-12-22 |
| 52013 | Gnoll Warrior | None (0) | 0 | defence | 15 | 141 | 113 | 1.24 | measured (good, 21 hits or sightings) | 2026-12-22 |
| 52014 | Gnoll Shaman | None (0) | 0 | defence | 14 | 115 | 106 | 1.08 | measured (good, 15 hits or sightings) | 2026-12-22 |
| 52015 | Kobold | None (0) | 0 | defence | 16 | 174 | 120 | 1.44 | measured (good, 96 hits or sightings) | 2026-12-22 |
| 52021 | Azurak | None (0) | 0 | defence | 10 | 48 | 76 | 0.63 | measured (rough, 28 hits or sightings) | 2026-12-22 |
| 52022 | Dire Boar | None (0) | 0 | defence | 9 | 70 | 68 | 1.02 | measured (good, 62 hits or sightings) | 2026-12-22 |
| 52023 | Ravenous Boar | None (0) | 0 | defence | 10 | 84 | 76 | 1.10 | measured (good, 45 hits or sightings) | 2026-12-22 |
| 70002 | Mountain Harpie | Harpy (20) | 0 | defence | 60 | 377 | 441 | 0.85 | decided (K267) |  |
| 70009 | Gloomgong | Mythical (24) | 0 | defence | 68 | 440 | 499 | 0.88 | measured (rough, 10 hits or sightings) | 2026-12-12 |

Not in the fit: 40002 damage 174 (only seen); 40002 defense 205 (only seen); 40002 poison_resistance 2 (only seen); 40026 attack_delay 2570 (only seen); 40026 damage 183 (only seen); 40026 defense 349 (only seen); 40026 poison_resistance 9 (only seen); 40053 attack_delay 1992 (only seen); 52002 defense 124 (only seen); 52003 defense 103 (only seen); 60005 damage 1931 (only seen); 60008 attack_delay 2945 (only seen); 62002 damage 107 (only seen); 62006 defense 750 (only seen); 62006 poison_resistance 200 (only seen); 70001 damage 3986 (only seen); 70001 defense 1082 (only seen); 70001 poison_resistance 25 (only seen); 70002 defense 375 (outdated); 70002 defense 568 (only seen); 70002 maximum_health 16480 (outdated); 70002 poison_resistance 40 (only seen); 70003 defense 433 (outdated); 70003 defense 745 (only seen); 70003 maximum_health 27952 (outdated); 70003 poison_resistance 2 (only seen); 70004 defense 782 (only seen); 70004 poison_resistance 12 (only seen); 70005 damage 2758 (only seen); 70005 defense 988 (only seen); 70005 poison_resistance 2 (only seen); 70006 attack_delay 4310 (only seen); 70006 damage 1358 (only seen); 70006 defense 639 (only seen); 70006 poison_resistance 9 (only seen); 70008 damage 5630 (only seen); 70008 defense 1495 (only seen); 70008 poison_resistance 159 (only seen); 70011 maximum_health 13870 (outdated); 70012 damage 1544 (only seen); 70012 defense 476 (only seen); 70012 poison_resistance 16 (only seen); 70013 damage 7000 (only seen); 70013 defense 1119 (only seen); 70013 poison_resistance 9 (only seen); 70014 damage 2497 (only seen); 70014 defense 618 (only seen); 70014 poison_resistance 2 (only seen); 70015 damage 603 (only seen); 70015 defense 647 (only seen); 70015 poison_resistance 12 (only seen); 70017 attack_delay 4920 (only seen); 70017 defense 865 (only seen); 70017 poison_resistance 25 (only seen); 70018 damage 2357 (only seen); 70018 defense 750 (only seen); 70018 poison_resistance 200 (only seen); 70019 damage 3264 (only seen); 70019 defense 804 (only seen); 70019 poison_resistance 9 (only seen); 70020 attack_delay 2855 (only seen); 70020 maximum_health 21200 (outdated); 70021 damage 4996 (only seen); 70021 defense 1116 (only seen); 70023 damage 15635 (only seen); 70023 defense 1495 (only seen); 70023 poison_resistance 363 (only seen); 70029 damage 6540 (only seen); 70029 defense 1341 (only seen); 70029 poison_resistance 0 (only seen); 70030 defense 1244 (only seen); 70030 poison_resistance 0 (only seen); 70031 defense 1473 (only seen); 70031 poison_resistance 7 (only seen); 70034 attack_delay 3120 (only seen); 70034 damage 1099 (only seen); 70034 defense 367 (only seen); 70034 poison_resistance 9 (only seen); 70037 defense 652 (only seen); 70037 poison_resistance 0 (only seen). Excluded monsters: 62002 event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken; 62006 event monster (Chestmunch): a fixed 200 HP at level 70, as the Snowman.

## 4. What changes for the guessed rows, per family

Change = (estimate - current) / current over the guessed, never-measured cells. A cell whose estimate equals its current value is counted; "changed" counts what the generator changes (family-estimates.csv).

| Family | Column | Guessed cells | Changed | Middle change | Largest change (monster) | Held |
|---|---|---|---|---|---|---|
| None (0) | max HP | 26 | 15 | +163 % | +226 % (Cave Worm 30001, 951 to 3105) | 11 |
| None (0) | attack | 30 | 27 | -2 % | +34 % (Bone Dragon 70026, 2021 to 2705) | 0 |
| None (0) | defence | 33 | 31 | +2 % | +18 % (Bone Dragon 70026, 556 to 657) | 0 |
| not in the enum (9) | max HP | 9 | 0 | - | - | 9 |
| not in the enum (9) | attack | 10 | 0 | +0 % | +33 % (Orc Commander 70027, 1966 to 2621) | 0 |
| not in the enum (9) | defence | 10 | 0 | +0 % | +14 % (Orc Commander 70027, 549 to 628) | 0 |
| Arachnida (11) | max HP | 4 | 4 | +138 % | +149 % (Pit Scorpion 40006, 714 to 1776) | 0 |
| Arachnida (11) | attack | 4 | 0 | +0 % | +0 % (Giant Spider 30011, 641 to 641) | 0 |
| Arachnida (11) | defence | 4 | 0 | +0 % | +0 % (Giant Spider 30011, 325 to 325) | 0 |
| Beast (12) | max HP | 9 | 5 | +150 % | +152 % (Mad Pig 40012, 951 to 2392) | 4 |
| Beast (12) | attack | 13 | 0 | +0 % | -12 % (Rhoc 70030, 2557 to 2251) | 0 |
| Beast (12) | defence | 13 | 0 | +0 % | -6 % (Rhoc 70030, 621 to 585) | 0 |
| Demon (13) | max HP | 7 | 6 | +121 % | +285 % (Beholder 40025, 1689 to 6502) | 1 |
| Demon (13) | attack | 11 | 0 | +0 % | +44 % (Hellfire 70023, 2193 to 3159) | 0 |
| Demon (13) | defence | 11 | 0 | +0 % | +19 % (Hellfire 70023, 578 to 685) | 0 |
| Dragon (14) | max HP | 3 | 1 | +48 % | +48 % (Draha 30012, 16786 to 24873) | 2 |
| Dragon (14) | attack | 4 | 0 | +0 % | -7 % (Paralyzed Dragonkin 70036, 2685 to 2494) | 0 |
| Dragon (14) | defence | 4 | 0 | +0 % | -3 % (Paralyzed Dragonkin 70036, 635 to 614) | 0 |
| ElementalFire (15) | max HP | 4 | 3 | +115 % | +137 % (Mattas Fire Guard 40028, 1858 to 4400) | 1 |
| ElementalFire (15) | attack | 4 | 0 | +0 % | +0 % (Fire Fist 20113, 2750 to 2750) | 0 |
| ElementalFire (15) | defence | 4 | 0 | +0 % | +0 % (Fire Fist 20113, 642 to 642) | 0 |
| ElementalIce (16) | max HP | 5 | 4 | +21 % | +21 % (Frost Warrior 40033, 2476 to 2997) | 1 |
| ElementalIce (16) | attack | 7 | 0 | +0 % | +0 % (Frost Fist 20112, 2750 to 2750) | 0 |
| ElementalIce (16) | defence | 7 | 0 | +0 % | +0 % (Frost Fist 20112, 642 to 642) | 0 |
| FlyingCreature (18) | max HP | 1 | 1 | +93 % | +93 % (Chupabat 30017, 10403 to 20117) | 0 |
| FlyingCreature (18) | attack | 3 | 0 | -5 % | -13 % (Vampiric Bat 70014, 1409 to 1230) | 0 |
| FlyingCreature (18) | defence | 3 | 0 | -2 % | -6 % (Vampiric Bat 70014, 470 to 441) | 0 |
| Goblin (19) | max HP | 4 | 4 | +146 % | +146 % (Goblin 40015, 1267 to 3119) | 0 |
| Goblin (19) | attack | 4 | 0 | +0 % | +0 % (Goblin 40015, 445 to 445) | 0 |
| Goblin (19) | defence | 4 | 0 | +0 % | +0 % (Goblin 40015, 275 to 275) | 0 |
| Harpy (20) | max HP | 5 | 5 | +76 % | +76 % (Harpy 40056, 12597 to 22127) | 0 |
| Harpy (20) | attack | 8 | 8 | +26 % | +26 % (Ravenous Harpy 60013, 1455 to 1833) | 0 |
| Harpy (20) | defence | 8 | 8 | -8 % | -14 % (Crimson Harpie 70004, 520 to 448) | 0 |
| Human (21) | max HP | 1 | 1 | +134 % | +134 % (Barbarian 40029, 2045 to 4779) | 0 |
| Human (21) | attack | 1 | 0 | +0 % | +0 % (Barbarian 40029, 581 to 581) | 0 |
| Human (21) | defence | 1 | 0 | +0 % | +0 % (Barbarian 40029, 311 to 311) | 0 |
| Insectoid (22) | max HP | 1 | 1 | +240 % | +240 % (Giant Hornet 40019, 1535 to 5225) | 0 |
| Insectoid (22) | attack | 3 | 0 | +0 % | +41 % (Bloodspiller 70024, 2135 to 3019) | 0 |
| Insectoid (22) | defence | 3 | 0 | +0 % | +18 % (Bloodspiller 70024, 571 to 671) | 0 |
| Magical (23) | max HP | 7 | 7 | +51 % | +94 % (Oracle 40047, 7807 to 15164) | 0 |
| Magical (23) | attack | 11 | 11 | -26 % | -35 % (Black Mummy 70006, 1409 to 911) | 0 |
| Magical (23) | defence | 12 | 0 | +0 % | -6 % (Black Mummy 70006, 470 to 441) | 0 |
| Mythical (24) | max HP | 10 | 8 | +110 % | +128 % (Cyclops 40048, 6447 to 14677) | 2 |
| Mythical (24) | attack | 12 | 12 | +26 % | +62 % (Ogre Beast 70022, 1409 to 2282) | 0 |
| Mythical (24) | defence | 12 | 12 | -6 % | -6 % (Cyclops 40048, 398 to 373) | 0 |
| Nature (25) | max HP | 10 | 10 | +27 % | -30 % (Bear 55003, 16786 to 11700) | 0 |
| Nature (25) | attack | 13 | 13 | -20 % | -54 % (Treant 60004, 1409 to 644) | 0 |
| Nature (25) | defence | 13 | 13 | +4 % | -20 % (Treant 60004, 470 to 377) | 0 |
| Orc (26) | max HP | 5 | 5 | -39 % | -43 % (Giant Troll 40044, 5859 to 3317) | 0 |
| Orc (26) | attack | 9 | 9 | -18 % | -18 % (Bladesmen 30004, 804 to 662) | 0 |
| Orc (26) | defence | 9 | 0 | +0 % | +0 % (Bladesmen 30004, 362 to 362) | 0 |
| Poisonous (27) | max HP | 2 | 2 | +134 % | +149 % (Poisonous Scorpion 40005, 714 to 1776) | 0 |
| Poisonous (27) | attack | 2 | 0 | +0 % | +0 % (Poisonous Scorpion 40005, 307 to 307) | 0 |
| Poisonous (27) | defence | 2 | 0 | +0 % | +0 % (Poisonous Scorpion 40005, 231 to 231) | 0 |
| Rock (28) | max HP | 4 | 3 | +12 % | +71 % (Void Golem 30016, 3996 to 6826) | 1 |
| Rock (28) | attack | 8 | 8 | +21 % | +25 % (Runic Golem 70019, 1650 to 2065) | 0 |
| Rock (28) | defence | 8 | 8 | +27 % | +29 % (Runic Golem 70019, 506 to 651) | 0 |
| SeaCreature (29) | max HP | 2 | 2 | +145 % | +146 % (Croco 40003, 589 to 1450) | 0 |
| SeaCreature (29) | attack | 2 | 0 | +0 % | +0 % (Croco 40003, 267 to 267) | 0 |
| SeaCreature (29) | defence | 2 | 0 | +0 % | +0 % (Croco 40003, 216 to 216) | 0 |
| Troll (30) | attack | 2 | 2 | -19 % | -22 % (Troll Chieftain 40004, 267 to 209) | 0 |
| Troll (30) | defence | 2 | 2 | -11 % | -12 % (Troll Chieftain 40004, 216 to 189) | 0 |
| Undead (31) | max HP | 8 | 7 | +67 % | +250 % (Wraith 20117, 589 to 2064) | 1 |
| Undead (31) | attack | 11 | 0 | +0 % | +39 % (Lord of the Undead 70025, 2078 to 2883) | 0 |
| Undead (31) | defence | 11 | 0 | +0 % | +16 % (Lord of the Undead 70025, 564 to 657) | 0 |
| Zombie (32) | max HP | 3 | 3 | +101 % | +101 % (Zombie Axeman 40007, 714 to 1435) | 0 |
| Zombie (32) | attack | 4 | 0 | +0 % | +0 % (Zombie Axeman 40007, 307 to 307) | 0 |
| Zombie (32) | defence | 4 | 0 | +0 % | +0 % (Zombie Axeman 40007, 231 to 231) | 0 |

Held, listed only (33 cells): estimates family-estimates.csv does not carry.

| Id | Monster | Family | Rank | Level | Column | Current | Estimate | Change | Why held |
|---|---|---|---|---|---|---|---|---|---|
| 20002 | Lizard Dragon | not in the enum (9) | 255 | 68 | max HP | 24613 | 41680 | +69 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20007 | Wyvern | not in the enum (9) | 255 | 93 | max HP | 322978 | 186716 | -42 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20008 | Razorclaw | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20101 | Centaur Chieftain | None (0) | 255 | 88 | max HP | 200174 | 132896 | -34 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20102 | Lizard Dragon | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20103 | Cobra King | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20104 | Overlord | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20105 | Bloodspiller | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20106 | Phoenix | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20109 | Spider Queen | not in the enum (9) | 255 | 88 | max HP | 200174 | 146722 | -27 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20112 | Frost Fist | ElementalIce (16) | 0 | 88 | max HP | 166812 | 45150 | -73 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 20113 | Fire Fist | ElementalFire (15) | 0 | 88 | max HP | 166812 | 84612 | -49 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 20208 | Naiad | None (0) | 255 | 88 | max HP | 200174 | 132896 | -34 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 20209 | Chupabat | None (0) | 255 | 88 | max HP | 200174 | 132896 | -34 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 21005 | Balrog | Mythical (24) | 255 | 90 | max HP | 201991 | 116144 | -43 % | boss (rank 255): waits for a recording that names it (K357 (2)) |
| 60023 | Draha | Dragon (14) | 0 | 88 | max HP | 200174 | 111476 | -44 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 61001 | Manticlaw | Demon (13) | 0 | 88 | max HP | 200174 | 163149 | -18 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 62010 | Lizardbane | Beast (12) | 0 | 93 | max HP | 322978 | 130282 | -60 % | level 93 above 72: waits for a recording that names it (K357 (2)) |
| 62011 | Lizardflame | Beast (12) | 0 | 93 | max HP | 322978 | 130282 | -60 % | level 93 above 72: waits for a recording that names it (K357 (2)) |
| 62012 | Lizardblade | Beast (12) | 0 | 93 | max HP | 322978 | 130282 | -60 % | level 93 above 72: waits for a recording that names it (K357 (2)) |
| 62013 | Wyrmcaster | Beast (12) | 0 | 93 | max HP | 322978 | 130282 | -60 % | level 93 above 72: waits for a recording that names it (K357 (2)) |
| 70010 | Undead King | Undead (31) | 0 | 74 | max HP | 43700 | 57919 | +33 % | level 74 above 72: waits for a recording that names it (K357 (2)) |
| 70016 | Gravecrawler | Rock (28) | 0 | 74 | max HP | 43700 | 33706 | -23 % | level 74 above 72: waits for a recording that names it (K357 (2)) |
| 70032 | Paralyzed Dragonkin | Dragon (14) | 0 | 80 | max HP | 77589 | 61829 | -20 % | level 80 above 72: waits for a recording that names it (K357 (2)) |
| 70033 | Bael | Mythical (24) | 0 | 79 | max HP | 84610 | 79800 | -6 % | level 79 above 72: waits for a recording that names it (K357 (2)) |
| 84001 | Oakenna | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84002 | Slythera | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84003 | Aqualon | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84004 | Nightwatcher | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84005 | Nysira | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84006 | Kalemor | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84007 | Lightwarden | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |
| 84008 | DarKhan | None (0) | 0 | 88 | max HP | 166812 | 110747 | -34 % | level 88 above 72: waits for a recording that names it (K357 (2)) |

## 5. Bosses against the standard formula of K245

Bosses are the rows of rank 255 (EMonsterRankTypes::BossMonster). For attack and defence the K245 standard is the rule of K244 (3); for max HP there is no standard formula, so the stored value (the fill rule r2) is the comparison.

| Id | Boss | Family | Level | Column | K245 / stored | Estimate | Difference | % |
|---|---|---|---|---|---|---|---|---|
| 20007 | Wyvern | not in the enum (9) | 93 g | max HP | 322978 | 186716 | -136262 | -42 % |
| 21005 | Balrog | Mythical (24) | 90 g | max HP | 201991 | 116144 | -85847 | -43 % |
| 20101 | Centaur Chieftain | None (0) | 88 g | max HP | 200174 | 132896 | -67278 | -34 % |
| 20208 | Naiad | None (0) | 88 g | max HP | 200174 | 132896 | -67278 | -34 % |
| 20209 | Chupabat | None (0) | 88 g | max HP | 200174 | 132896 | -67278 | -34 % |
| 20008 | Razorclaw | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20102 | Lizard Dragon | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20103 | Cobra King | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20104 | Overlord | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20105 | Bloodspiller | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20106 | Phoenix | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20109 | Spider Queen | not in the enum (9) | 88 g | max HP | 200174 | 146722 | -53452 | -27 % |
| 20002 | Lizard Dragon | not in the enum (9) | 68 g | max HP | 24613 | 41680 | +17067 | +69 % |
| 21005 | Balrog | Mythical (24) | 90 g | attack | 2883 | 3647 | +764 | +27 % |
| 20101 | Centaur Chieftain | None (0) | 88 g | attack | 2750 | 2705 | -45 | -2 % |
| 20208 | Naiad | None (0) | 88 g | attack | 2750 | 2705 | -45 | -2 % |
| 20209 | Chupabat | None (0) | 88 g | attack | 2750 | 2705 | -45 | -2 % |
| 21005 | Balrog | Mythical (24) | 90 g | defence | 657 | 616 | -41 | -6 % |
| 20101 | Centaur Chieftain | None (0) | 88 g | defence | 642 | 657 | +15 | +2 % |
| 20208 | Naiad | None (0) | 88 g | defence | 642 | 657 | +15 | +2 % |
| 20209 | Chupabat | None (0) | 88 g | defence | 642 | 657 | +15 | +2 % |
| 20002 | Lizard Dragon | not in the enum (9) | 68 g | attack | 1600 | 1600 | +0 | +0 % |
| 20002 | Lizard Dragon | not in the enum (9) | 68 g | defence | 499 | 499 | +0 | +0 % |
| 20007 | Wyvern | not in the enum (9) | 93 g | attack | 3089 | 3089 | +0 | +0 % |
| 20007 | Wyvern | not in the enum (9) | 93 g | defence | 678 | 678 | +0 | +0 % |
| 20008 | Razorclaw | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20008 | Razorclaw | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 20102 | Lizard Dragon | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20102 | Lizard Dragon | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 20103 | Cobra King | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20103 | Cobra King | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 20104 | Overlord | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20104 | Overlord | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 20105 | Bloodspiller | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20105 | Bloodspiller | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 20106 | Phoenix | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20106 | Phoenix | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 20109 | Spider Queen | not in the enum (9) | 88 g | attack | 2750 | 2750 | +0 | +0 % |
| 20109 | Spider Queen | not in the enum (9) | 88 g | defence | 642 | 642 | +0 | +0 % |
| 70027 | Orc Commander | not in the enum (9) | 86 | attack | 2621 | 2621 | +0 | +0 % |
| 70027 | Orc Commander | not in the enum (9) | 86 | defence | 628 | 628 | +0 | +0 % |

`g`: the level itself is guessed (fill rule r1b: the highest level of its map + 5).

## 6. Monster skills

Measured skill hits on the character against the client's `MAGIC_TYPE3` (the value the server lands before resistance): a first hit against `FirstDamage`, one tick against the whole `TimeDamage`. A family gets a factor of a kind only with 2 measured monsters that are not event monsters (their geometric mean); nothing is applied (K357 (3)).

| Id | Monster | Family | Skill | Kind | Seen | Table | Ratio | Confidence | Dates |
|---|---|---|---|---|---|---|---|---|---|
| 62002 | Snowman | None (0) | 29951061 | first | 20 | 85 | 0.2353 | good | 2026-12-22 |
| 62002 | Snowman | None (0) | 29951060 | first | 23 | 100 | 0.2300 | good | 2026-12-22 |
| 70002 | Mountain Harpie | Harpy (20) | 29979225 | tick | 7 | 5000 | 0.0014 | good | 2026-12-12 |
| 70003 | Cunning Harpie | Harpy (20) | 29979224 | tick | 24 | 10000 | 0.0024 | only seen | 2026-12-12 |
| 62002 | Snowman | None (0) | 29951061 | first | 12.5 | 85 | 0.1471 | good | 2026-12-25 |
| 62002 | Snowman | None (0) | 29951060 | first | 15 | 100 | 0.1500 | good | 2026-12-25 |
| 70002 | Mountain Harpie | Harpy (20) | 29979225 | tick | 11 | 5000 | 0.0022 | only seen | 2026-12-26 |
| 70003 | Cunning Harpie | Harpy (20) | 29979224 | tick | 25 | 10000 | 0.0025 | only seen | 2026-12-26 |
| 70004 | Crimson Harpie | Harpy (20) | 29979223 | tick | 38 | 15000 | 0.0025 | only seen | 2026-12-26 |

Skill factors: Harpy (20) tick x0.0022 over 3 monsters

## 7. What the measurements say about the values we held

Every open-world value of the fit that was a guess in our content before (the pinned content ref). A Death Valley type's HP is shown divided by 1.2, as it enters the fit (K325).

| Id | Monster | Family | Rank | Level | Column | Held before | Measured | Ratio |
|---|---|---|---|---|---|---|---|---|
| 40004 | Troll Chieftain | Troll (30) | 0 | 28 | max HP | 589 | 1850 | 3.14 |
| 40026 | Mattas Ice Guard | ElementalIce (16) | 0 | 41 | max HP | 1858 | 3040 | 1.64 |
| 40027 | Elemental Caster | None (0) | 0 | 42 | max HP | 1858 | 2120 | 1.14 |
| 40051 | Dire Troll | Orc (26) | 0 | 57 | max HP | 8591 | 3500 | 0.41 |
| 60004 | Treant | Nature (25) | 0 | 49 | max HP | 20143 | 3440 | 0.17 |
| 60005 | Burning Treant | Nature (25) | 0 | 53 | max HP | 20143 | 4665 | 0.23 |
| 60008 | Poisonous Rock | Rock (28) | 0 | 60 | max HP | 20143 | 9475 | 0.47 |
| 60012 | Scavenging Harpy | Harpy (20) | 0 | 64 | max HP | 22165 | 18460 | 0.83 |
| 60014 | Necromancer | Magical (23) | 0 | 66 | max HP | 32500 | 18710 | 0.58 |
| 70004 | Crimson Harpie | Harpy (20) | 0 | 66 | max HP | 32796 | 36000 | 1.10 |
| 70005 | Wingrend | Harpy (20) | 0 | 69 | max HP | 27084 | 45316 | 1.67 |
| 70006 | Black Mummy | Magical (23) | 0 | 60 | max HP | 16786 | 22440 | 1.34 |
| 70008 | Archdemon | Demon (13) | 0 | 76 | max HP | 39712 | 76666 | 1.93 |
| 70012 | Gaze branch | Magical (23) | 0 | 66 | max HP | 22367 | 32710 | 1.46 |
| 70013 | Iron Thorn | Undead (31) | 0 | 75 | max HP | 36089 | 63440 | 1.76 |
| 70014 | Vampiric Bat | FlyingCreature (18) | 0 | 60 | max HP | 16786 | 21660 | 1.29 |
| 70015 | Stinger | Insectoid (22) | 0 | 62 | max HP | 18471 | 23800 | 1.29 |
| 70017 | Graveguard | Undead (31) | 0 | 70 | max HP | 24613 | 46760 | 1.90 |
| 70018 | Dread Servant | Demon (13) | 0 | 90 | max HP | 70509 | 159580 | 2.26 |
| 70019 | Runic Golem | Rock (28) | 0 | 70 | max HP | 27084 | 38800 | 1.43 |
| 70022 | Ogre Beast | Mythical (24) | 0 | 72 | max HP | 16786 | 52310 | 3.12 |
| 70023 | Hellfire | Demon (13) | 0 | 94 | max HP | 70509 | 280000 | 3.97 |
| 70024 | Bloodspiller | Insectoid (22) | 0 | 92 | max HP | 64076 | 240000 | 3.75 |
| 70025 | Lord of the Undead | Undead (31) | 0 | 90 | max HP | 58229 | 180000 | 3.09 |
| 70026 | Bone Dragon | None (0) | 0 | 88 | max HP | 52916 | 164000 | 3.10 |
| 70027 | Orc Commander | not in the enum (9) | 255 | 86 | max HP | 48088 | 160000 | 3.33 |
| 70029 | Xayroth | FlyingCreature (18) | 0 | 78 | max HP | 77589 | 74600 | 0.96 |
| 70030 | Rhoc | Beast (12) | 0 | 80 | max HP | 125189 | 71250 | 0.57 |
| 70031 | Earth Golem | Rock (28) | 0 | 82 | max HP | 137759 | 79300 | 0.58 |
| 70034 | Soul | Magical (23) | 0 | 66 | max HP | 16786 | 30860 | 1.84 |
| 70036 | Paralyzed Dragonkin | Dragon (14) | 0 | 84 | max HP | 151591 | 83500 | 0.55 |
| 70037 | Hexcaller | Magical (23) | 0 | 70 | max HP | 43700 | 45000 | 1.03 |
| 70037 | Hexcaller | Magical (23) | 0 | 70 | attack | 1911 | 933 | 0.49 |

## 8. Counts

- monsters with an `npc_stat` row on the content ref: 207; with at least one estimated cell: 180 (bosses: 14)
- estimated cells: 486 (different from today: 261; held: 33)
- client templates with a family or the boss rank but no `npc_stat` row (no level, so no estimate): 629

## 9. Recordings: dungeon rows by difficulty, and open-world values seen too rarely

| Difficulty | Id | Monster | Level | Column | Value | Interval | Hits | Confidence | Open-world model | Ratio |
|---|---|---|---|---|---|---|---|---|---|---|
| easy | 91001 | Ogre | 44 | attack | 279 | 260 to 325 | 4 | only seen | 811 | 0.34 |
| easy | 91001 | Ogre | 44 | defence | 244 | 210 to 248 | 15 | rough | 305 | 0.80 |
| easy | 91001 | Ogre | 44 | max HP | 7011 | 7011 to 7011 | 5 | good | 6993 | 1.00 |
| easy | 91005 | Barbarian Human | 48 | attack | 359 | 353 to 396 | 11 | rough | 770 | 0.47 |
| easy | 91005 | Barbarian Human | 48 | defence | 274 | 234 to 274 | 20 | rough | 354 | 0.77 |
| easy | 91005 | Barbarian Human | 48 | max HP | 8999 | 8999 to 8999 | 5 | good | 7649 | 1.18 |
| easy | 91009 | Zombie Axeman | 49 | attack | 407 | 406 to 418 | 16 | good | 804 | 0.51 |
| easy | 91009 | Zombie Axeman | 49 | defence | 304 | 289 to 304 | 28 | rough | 362 | 0.84 |
| easy | 91009 | Zombie Axeman | 49 | max HP | 9304 | 9304 to 9304 | 5 | good | 6661 | 1.40 |
| easy | 91013 | Sting | 50 | attack | 429 | 423 to 449 | 9 | rough | 839 | 0.51 |
| easy | 91013 | Sting | 50 | defence | 324 | 307 to 325 | 29 | rough | 369 | 0.88 |
| easy | 91013 | Sting | 50 | max HP | 10416 | 10416 to 10416 | 5 | good | 12473 | 0.84 |
| easy | 91017 | Lizardman | 52 | attack | 1050 | 996 to 1215 | 9 | rough | 911 | 1.15 |
| easy | 91017 | Lizardman | 52 | defence | 335 | 333 to 335 | 28 | rough | 383 | 0.87 |
| easy | 91017 | Lizardman | 52 | max HP | 10732 | 10732 to 10732 | 5 | good | 10329 | 1.04 |
| easy | 91021 | Guardfish | 54 | attack | 464 | 459 to 484 | 14 | rough | 986 | 0.47 |
| easy | 91021 | Guardfish | 54 | defence | 353 | 353 to 358 | 29 | rough | 398 | 0.89 |
| easy | 91021 | Guardfish | 54 | max HP | 10990 | 10990 to 10990 | 5 | good | 11788 | 0.93 |
| easy | 91025 | Spider Queen | 58 | attack | 535 | 529 to 546 | 22 | good | 1146 | 0.47 |
| easy | 91025 | Spider Queen | 58 | defence | 390 | 349 to 392 | 33 | rough | 427 | 0.91 |
| easy | 91025 | Spider Queen | 58 | max HP | 14084 | 14084 to 14084 | 5 | good | 15451 | 0.91 |
| easy | 91029 | Wumbat | 60 | attack | 676 | 674 to 687 | 27 | good | 1230 | 0.55 |
| easy | 91029 | Wumbat | 60 | defence | 394 | 393 to 394 | 36 | rough | 441 | 0.89 |
| easy | 91029 | Wumbat | 60 | max HP | 18718 | 18718 to 18718 | 5 | good | 21465 | 0.87 |
| easy | 91033 | Lizard Dragon | 64 | attack | 724 | 719 to 779 | 9 | rough | 1782 | 0.41 |
| easy | 91033 | Lizard Dragon | 64 | defence | 506 | 505 to 507 | 28 | rough | 441 | 1.15 |
| easy | 91033 | Lizard Dragon | 64 | max HP | 46085 | 46085 to 46085 | 1 | good | 28207 | 1.63 |
| open world | 40002 | Elder Troll | 27 | attack | 174 | 115 to 212 | 2 | only seen | 193 | 0.90 |
| open world | 40002 | Elder Troll | 27 | defence | 205 | 126 to 208 | 2 | only seen | 183 | 1.12 |
| open world | 40026 | Mattas Ice Guard | 41 | attack | 183 | 179 to 242 | 3 | only seen | 553 | 0.33 |
| open world | 40026 | Mattas Ice Guard | 41 | defence | 349 | 271 to 356 | 2 | only seen | 304 | 1.15 |
| open world | 60005 | Burning Treant | 53 | attack | 1931 | 1286 to 2613 | 1 | only seen | 760 | 2.54 |
| open world | 62002 | Snowman | 70 | attack | 107 | 64 to 111 | 2 | only seen | 1673 | 0.06 |
| open world | 62006 | Chestmunch | 70 | defence | 750 | 0 to 1500 | 1 | only seen | 513 | 1.46 |
| open world | 70001 | Tyrant | 72 | attack | 3986 | 2656 to 5390 | 1 | only seen | 1804 | 2.21 |
| open world | 70001 | Tyrant | 72 | defence | 1082 | 861 to 1147 | 2 | only seen | 528 | 2.05 |
| open world | 70002 | Mountain Harpie | 60 | defence | 568 | 456 to 592 | 1 | only seen | 408 | 1.39 |
| open world | 70003 | Cunning Harpie | 63 | defence | 745 | 575 to 757 | 1 | only seen | 428 | 1.74 |
| open world | 70004 | Crimson Harpie | 66 | defence | 782 | 606 to 800 | 1 | only seen | 448 | 1.75 |
| open world | 70005 | Wingrend | 69 | attack | 2758 | 2752 to 3724 | 1 | only seen | 2077 | 1.33 |
| open world | 70005 | Wingrend | 69 | defence | 988 | 736 to 993 | 1 | only seen | 467 | 2.12 |
| open world | 70006 | Black Mummy | 60 | attack | 1358 | 895 to 1818 | 1 | only seen | 911 | 1.49 |
| open world | 70006 | Black Mummy | 60 | defence | 639 | 498 to 650 | 1 | only seen | 441 | 1.45 |
| open world | 70008 | Archdemon | 76 | attack | 5630 | 3752 to 7614 | 1 | only seen | 2021 | 2.79 |
| open world | 70008 | Archdemon | 76 | defence | 1495 | 1274 to 1500 | 1 | only seen | 556 | 2.69 |
| open world | 70012 | Gaze branch | 66 | attack | 1544 | 1023 to 2077 | 1 | only seen | 1113 | 1.39 |
| open world | 70012 | Gaze branch | 66 | defence | 476 | 379 to 489 | 1 | only seen | 484 | 0.98 |
| open world | 70013 | Iron Thorn | 75 | attack | 7000 | 4660 to 9460 | 1 | only seen | 1966 | 3.56 |
| open world | 70013 | Iron Thorn | 75 | defence | 1119 | 835 to 1140 | 1 | only seen | 549 | 2.04 |
| open world | 70014 | Vampiric Bat | 60 | attack | 2497 | 2484 to 3363 | 1 | only seen | 1230 | 2.03 |
| open world | 70014 | Vampiric Bat | 60 | defence | 618 | 482 to 627 | 1 | only seen | 441 | 1.40 |
| open world | 70015 | Stinger | 62 | attack | 603 | 401 to 801 | 2 | only seen | 1318 | 0.46 |
| open world | 70015 | Stinger | 62 | defence | 647 | 507 to 663 | 1 | only seen | 456 | 1.42 |
| open world | 70017 | Graveguard | 70 | defence | 865 | 715 to 898 | 4 | only seen | 513 | 1.69 |
| open world | 70018 | Dread Servant | 90 | attack | 2357 | 2348 to 3180 | 1 | only seen | 2883 | 0.82 |
| open world | 70018 | Dread Servant | 90 | defence | 750 | 0 to 1500 | 1 | only seen | 657 | 1.14 |
| open world | 70019 | Runic Golem | 70 | attack | 3264 | 3257 to 4409 | 1 | only seen | 2065 | 1.58 |
| open world | 70019 | Runic Golem | 70 | defence | 804 | 620 to 821 | 1 | only seen | 651 | 1.24 |
| open world | 70023 | Hellfire | 94 | attack | 15635 | 10387 to 21059 | 1 | only seen | 3159 | 4.95 |
| open world | 70023 | Hellfire | 94 | defence | 1495 | 1457 to 1500 | 1 | only seen | 685 | 2.18 |
| open world | 70029 | Xayroth | 78 | attack | 6540 | 6531 to 8838 | 1 | only seen | 2135 | 3.06 |
| open world | 70029 | Xayroth | 78 | defence | 1341 | 961 to 1345 | 1 | only seen | 571 | 2.35 |
| open world | 70030 | Rhoc | 80 | defence | 1244 | 904 to 1248 | 2 | only seen | 585 | 2.13 |
| open world | 70031 | Earth Golem | 82 | defence | 1473 | 1060 to 1500 | 2 | only seen | 760 | 1.94 |
| open world | 70034 | Soul | 66 | attack | 1099 | 1096 to 1426 | 4 | only seen | 1113 | 0.99 |
| open world | 70034 | Soul | 66 | defence | 367 | 295 to 371 | 2 | only seen | 484 | 0.76 |
| open world | 70037 | Hexcaller | 70 | defence | 652 | 505 to 653 | 2 | only seen | 513 | 1.27 |

Scale of a difficulty (middle ratio to the open-world model, monsters): easy attack 0.47 (9); easy defence 0.88 (9); easy max HP 1.00 (9).

A dungeon row keeps its difficulty: it enters no fit and no migration (one `npc_stat` row cannot hold an easy and a medium value); its ratio to the open-world model is the difficulty's scale. An open-world value seen under 5 times (`only seen`) is shown against the estimate the cell gets.

No dungeon skill hit.
