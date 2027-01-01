# K400 monster calibration: the last run

Written by `tools/monster-calibration/calibrate.py`; never edited by hand. Migration: `9021_monster_calibration.sql`.

## Monster values

value = base(level) x family factor x band factor; weights: good 1, rough 0.7, only seen 0.4, decided 1; factors shrunk towards 1 by 1 pseudo-point(s), kept inside 0.2 to 5.

| Value | Points | Base | Leave-one-out error of each form | Error of K244 (3) | Measured |
|---|---|---|---|---|---|
| HP | 72 | logquad exp(3.9852 + -1.0407 ln(level) + 0.5996 ln(level)^2) | logquad 0.292, power 0.397 | none | 2026-12-06 to 2026-12-26 |
| attack | 42 | logquad exp(0.4250 + 0.5662 ln(level) + 0.2745 ln(level)^2) | logquad 0.339, power 0.358 | 0.403 | 2026-12-12 to 2026-12-26 |
| defence | 38 | power 5.259 x level^1.150 | logquad 0.202, power 0.189 | 0.234 | 2026-12-12 to 2026-12-26 |
| attack delay | 37 | constant 2338 | constant 0.171, power 0.178 | none | 2026-12-12 to 2026-12-26 |
| MP | 72 | power 30.53 x level^1.265 | constant 0.713, logquad 0.413, power 0.408 | none | 2026-12-06 to 2026-12-26 |
| experience | 17 | constant 0.3954 | constant 0.192, power 0.200 | none | 2026-12-22 to 2026-12-22 |
| gold | 17 | logquad exp(1.3852 + 1.1265 ln(level) + 0.0832 ln(level)^2) | logquad 0.159, power 0.170 | none | 2026-12-12 to 2026-12-22 |

Errors are mean absolute natural-log errors (0.405 = off by a factor 1.5).

### HP: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 1.309 | 19 |
| not in the enum (9) | 1.445 | 1 |
| Beast (12) | 1.008 | 4 |
| Demon (13) | 1.607 | 4 |
| Dragon (14) | 1.098 | 1 |
| ElementalIce (16) | 0.534 | 2 |
| FlyingCreature (18) | 1.219 | 2 |
| Harpy (20) | 1.179 | 5 |
| Insectoid (22) | 1.406 | 2 |
| Magical (23) | 1.122 | 5 |
| Mythical (24) | 1.245 | 4 |
| Nature (25) | 0.516 | 4 |
| Orc (26) | 0.302 | 6 |
| Rock (28) | 0.828 | 6 |
| Troll (30) | 1.220 | 3 |
| Undead (31) | 1.423 | 3 |
| Zombie (32) | 0.808 | 1 |
| band 1-29 | 1.052 | 21 |
| band 30-59 | 0.775 | 15 |
| band 60-79 | 1.002 | 27 |
| band 80-255 | 1.325 | 9 |

### attack: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 1.049 | 15 |
| Demon (13) | 1.214 | 4 |
| ElementalIce (16) | 0.730 | 1 |
| FlyingCreature (18) | 1.295 | 2 |
| Harpy (20) | 1.077 | 3 |
| Insectoid (22) | 0.744 | 1 |
| Magical (23) | 0.691 | 4 |
| Mythical (24) | 1.207 | 2 |
| Nature (25) | 0.931 | 2 |
| Orc (26) | 0.784 | 2 |
| Rock (28) | 1.068 | 3 |
| Troll (30) | 0.915 | 2 |
| Undead (31) | 1.281 | 1 |
| band 1-29 | 0.998 | 17 |
| band 30-59 | 0.851 | 5 |
| band 60-79 | 1.044 | 18 |
| band 80-255 | 0.965 | 2 |

### defence: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 1.039 | 12 |
| Beast (12) | 1.129 | 1 |
| Demon (13) | 1.123 | 1 |
| ElementalIce (16) | 0.978 | 1 |
| FlyingCreature (18) | 1.139 | 2 |
| Harpy (20) | 0.956 | 4 |
| Insectoid (22) | 1.019 | 1 |
| Magical (23) | 0.875 | 4 |
| Mythical (24) | 0.949 | 2 |
| Nature (25) | 0.935 | 1 |
| Orc (26) | 0.863 | 2 |
| Rock (28) | 1.058 | 3 |
| Troll (30) | 0.852 | 2 |
| Undead (31) | 1.145 | 2 |
| band 1-29 | 0.991 | 14 |
| band 30-59 | 0.935 | 4 |
| band 60-79 | 1.023 | 19 |
| band 80-255 | 1.091 | 1 |

### attack delay: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 0.931 | 16 |
| Beast (12) | 1.058 | 2 |
| ElementalIce (16) | 1.027 | 1 |
| Harpy (20) | 0.895 | 2 |
| Magical (23) | 1.314 | 3 |
| Mythical (24) | 1.076 | 2 |
| Nature (25) | 1.022 | 1 |
| Orc (26) | 0.891 | 3 |
| Rock (28) | 1.032 | 4 |
| Troll (30) | 1.063 | 2 |
| Undead (31) | 1.237 | 1 |
| band 1-29 | 0.999 | 18 |
| band 30-59 | 0.987 | 6 |
| band 60-79 | 1.069 | 13 |

### MP: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 1.207 | 19 |
| not in the enum (9) | 1.345 | 1 |
| Beast (12) | 1.174 | 4 |
| Demon (13) | 1.210 | 4 |
| Dragon (14) | 1.202 | 1 |
| ElementalIce (16) | 1.221 | 2 |
| FlyingCreature (18) | 1.176 | 2 |
| Harpy (20) | 0.939 | 5 |
| Insectoid (22) | 0.407 | 2 |
| Magical (23) | 1.044 | 5 |
| Mythical (24) | 0.582 | 4 |
| Nature (25) | 1.124 | 4 |
| Orc (26) | 0.719 | 6 |
| Rock (28) | 1.015 | 6 |
| Troll (30) | 0.788 | 3 |
| Undead (31) | 1.364 | 3 |
| Zombie (32) | 0.699 | 1 |
| band 1-29 | 0.958 | 21 |
| band 30-59 | 1.014 | 15 |
| band 60-79 | 0.898 | 27 |
| band 80-255 | 1.374 | 9 |

### experience: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 0.972 | 14 |
| Harpy (20) | 1.066 | 2 |
| Troll (30) | 1.109 | 1 |
| band 1-29 | 1.005 | 15 |
| band 60-79 | 1.022 | 2 |

### gold: family and band factors

| Family or band | Factor | Points |
|---|---|---|
| None (0) | 0.996 | 14 |
| Harpy (20) | 0.971 | 2 |
| Troll (30) | 1.066 | 1 |
| band 1-29 | 1.004 | 15 |
| band 60-79 | 0.988 | 2 |

### Measured bosses against the standard formula (K245 (4))

| Monster | Value | Level | Measured | K244 (3) | Fit's base | Measured / base |
|---|---|---|---|---|---|---|
| 70027 | HP | 86 | 160000 | none (no rule) | 76622 | 2.09 |
| 70027 | MP | 86 | 15458 | none (no rule) | 8551 | 1.81 |

### Outliers: measured more than twice or less than half the fit

| Monster | Value | Level | Measured | Fit | Measured / fit | Confidence |
|---|---|---|---|---|---|---|
| 40027 Elemental Caster | HP | 42 | 2120 | 4849 | 0.44 | good |
| 52001 Turtle | HP | 2 | 18 | 48 | 0.37 | good |
| 52015 Kobold | HP | 16 | 850 | 415 | 2.05 | good |
| 52018 Ogre | HP | 22 | 1850 | 914 | 2.02 | good |
| 60005 Burning Treant | attack | 53 | 1931 | 869 | 2.22 | only seen |
| 70015 Stinger | attack | 62 | 603 | 1319 | 0.46 | only seen |
| 70018 Dread Servant | attack | 90 | 2357 | 5940 | 0.40 | only seen |
| 70023 Hellfire | attack | 94 | 15635 | 6782 | 2.31 | only seen |
| 40038 Stalker | MP | 51 | 1440 | 3220 | 0.45 | good |
| 40039 Bandit Mage | MP | 52 | 1631 | 3300 | 0.49 | good |
| 52003 Rabbitus | MP | 3 | 48 | 142 | 0.34 | good |
| 52004 Slythertooth | MP | 6 | 120 | 340 | 0.35 | good |
| 52011 Gnoll Worker | MP | 13 | 2000 | 905 | 2.21 | good |
| 52014 Gnoll Shaman | MP | 14 | 2058 | 994 | 2.07 | good |
| 52022 Dire Boar | MP | 9 | 1351 | 568 | 2.38 | good |
| 70009 Gloomgong | MP | 68 | 641 | 3324 | 0.19 | good |
| 70015 Stinger | MP | 62 | 230 | 2068 | 0.11 | good |
| 70024 Bloodspiller | MP | 92 | 15458 | 5212 | 2.97 | good |

### Not in the fit

| Monster | Value | Measured | Why |
|---|---|---|---|
| 52002 | defense | 124 | at the bound of the solver (re-k357): no measurement |
| 52003 | defense | 103 | at the bound of the solver (re-k357): no measurement |
| 62002 | attack_delay | 2255 | event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken |
| 62002 | damage | 107 | event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken |
| 62002 | experience | 6 | event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken |
| 62002 | maximum_health | 200 | event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken |
| 62002 | maximum_mana | 25 | event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken |
| 62006 | defense | 750 | event monster (Chestmunch): a fixed 200 HP at level 70, as the Snowman |
| 62006 | maximum_health | 200 | event monster (Chestmunch): a fixed 200 HP at level 70, as the Snowman |
| 62006 | maximum_mana | 25 | event monster (Chestmunch): a fixed 200 HP at level 70, as the Snowman |
| 70008 | defense | 1495 | at the bound of the solver (re-k357): no measurement |
| 70018 | defense | 750 | at the bound of the solver (re-k357): no measurement |
| 70023 | defense | 1495 | at the bound of the solver (re-k357): no measurement |
| 70031 | defense | 1473 | at the bound of the solver (re-k357): no measurement |
| 91001 | attack_delay | 3068 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91001 | damage | 279 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91001 | defense | 244 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91001 | maximum_health | 7011 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91001 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91005 | attack_delay | 2137 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91005 | damage | 359 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91005 | defense | 274 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91005 | maximum_health | 8999 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91005 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91009 | attack_delay | 1550 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91009 | damage | 407 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91009 | defense | 304 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91009 | maximum_health | 9304 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91009 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91013 | attack_delay | 2244 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91013 | damage | 429 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91013 | defense | 324 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91013 | maximum_health | 10416 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91013 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91017 | attack_delay | 1995 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91017 | damage | 1050 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91017 | defense | 335 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91017 | maximum_health | 10732 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91017 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91021 | attack_delay | 2272 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91021 | damage | 464 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91021 | defense | 353 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91021 | maximum_health | 10990 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91021 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91025 | attack_delay | 2123 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91025 | damage | 535 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91025 | defense | 390 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91025 | maximum_health | 14084 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91025 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91029 | attack_delay | 1936 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91029 | damage | 676 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91029 | defense | 394 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91029 | maximum_health | 18718 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91029 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91033 | attack_delay | 2020 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91033 | damage | 724 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91033 | defense | 506 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91033 | maximum_health | 46085 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |
| 91033 | maximum_mana | 5492 | a dungeon monster of the EASY mode (K357 (9)): reported, not fitted |

### Guessed values of the fit

2628 value(s) of 428 monster(s): HP 328, attack 379, defence 380, attack delay 378, MP 328, experience 418, gold 417. Changed in the database by this run: 3.
Floors (`floors.csv`): 0.5 of the fitted HP and attack of each of the 437 monsters with a level.

## Drop chances

Evidence: 96 measured or sourced slot(s) of 6 target(s) (event lists left out: 62001 Santa Claus, 62002 Snowman, 62006 Chestmunch, 62018 Ayaz Ata, 62020 Santa Claus; lists with chances of their own left out: 21005 Balrog of Titan's Arena).

| Class | Targets | Median chance | Targets and chances |
|---|---|---|---|
| equipment group | 3 | 7.17 % | group 1 8.47 %, group 2 7.17 %, group 3 3 % |
| potion group | 1 | 4.5 % | group 67001 4.5 % |
| potion item | 1 | 15 % | item 614200000 15 % |
| scroll group | 1 | 0.3 % | group 8001 0.3 % |

Fitted: 2932 slot(s) of 728 monster(s), by level of the fit: category 202, class 2452, class and band 13, class and family 65, every target 89, target 111. Changed in the database by this run: 0.

Left without a fit: a group without members 5, a slot number that names something else in the lists of 2026-12-17 3.

Monsters of ours without any list in the client (nothing can drop; no list is made up): 12034, 12037, 12038, 12039, 65001, 70036, 84008, 90041, 95011, 95025, 100000.
