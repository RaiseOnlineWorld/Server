# K355: monster HP, attack, defence and skills estimated per family (2026-12-26)

**Decisions:** K355 (2026-12-26), K357 (the user's answers of 2026-12-26). The rows marked `guessed` and never measured
get values fitted per monster family (`content.npc_template.family_type`, MonstersFamilyGroup) on every measurement we
hold, so that they come as close to the official values as the measurements allow. Measured and decided values are
never touched. K357 (1): applied, by the generated migration **content 9009**, refitted on the recordings of
2026-12-25/26 (the RE peer's `docs/phase-9/k357-data/`): 99 measured values of 33 monsters, 30 K244 (3) values at
their measured levels and 281 family estimates of 148 monsters, all `guessed` but the measured ones. K357 (2): every
held HP cell that the recordings measured goes in as measured; 13 boss HP cells stay held (section 5). K357 (3):
the monster skill factors are fitted and reported, not applied (section 7).

| File | What it is |
|---|---|
| `tools/monster-family/estimate.py` | the tool; `--check` writes nothing and ends with 1 when an output would change |
| `tools/monster-family/session.py` | the per-monster file of a recording solved into values (section 8) |
| `tools/monster-family/test_estimate.py`, `test_session.py` | the tests (`python -m unittest discover -s tools/monster-family`) |
| [2026-12-26-family-estimates-report.md](2026-12-26-family-estimates-report.md) | generated: every table below in full, every measured point, every held estimate |
| `2026-12-26-family-estimates.csv` | generated: one row per estimated cell (current, estimate, change, factor, basis, held) |
| `data/official-values/family-estimates.csv` | generated: every estimate that is not held and is more than the K244 rule; `tools/capture-content/generate.py` reads it |
| `migrations/content/9009_official_values.sql` | written by `tools/capture-content/generate.py` from that file: the values in the database |

**How the values reach the database (K357 (1)).** The estimates do not get a migration of their own: they go through
the official-values generator (K238), so that a later measurement replaces an estimate the same way it replaces the
rule of K244 (3). `rules.fill` reads `family-estimates.csv` and puts an estimate in front of the rule (rule r2 of the
HP counts as a filling rule now); a measurement, a decided value, a value with a source of its own and the training
dummies stay. Run `python tools/monster-family/estimate.py`, then `python tools/capture-content/generate.py`; a second
run of either writes nothing. An estimate equal to today's value stands in the file too, so that the next run of the
generator keeps it. The status rows carry the estimate's basis (`K355 family ...`) and the date 2026-12-26.

## 1. Inputs

| Input | Where | What it gives |
|---|---|---|
| Measured monster values | `data/official-values/measured-values.csv` at phase-7-ahead `4a777ea41` (the recordings of 2026-12-06 to 2026-12-22, written by `tools/monster-stats` and `tools/capture-content/generate.py`, K238) | level, max HP, attack (`damage`) and defence; confidence `good` and `rough` enter the fit, `only seen` and `outdated` (HP and defence of the eight monsters patch 17.0.0 changed) never do |
| Decided values | `data/official-values/decided-values.csv` (K267, K268) | Mountain Harpie's defence 377 stands in front of its measurement |
| The K244 (3) fit's source | `tools/monster-stats` and `docs/phase-5/monster-stats-measured.md` section 5 (branch phase-8-ahead): attack `0.227 x L^2.10` over 24 measured monsters, defence `7.99 x L^0.98` over 17 | the same measurements as above; the rule itself is read from `tools/capture-content/rules.py`, its one place |
| Current monster rows | the hand-written `npc_stat` migrations (read by `tools/capture-content/base.py`) plus the generated overlay `monster-values.csv`, at phase-7-ahead `4a777ea41` (207 monsters) | which cells are `guessed` and what they hold today; content 0551's list of the Death Valley types (K325, + 20 % health) |
| Templates | MonsterInfoDb of client build 2026-12-17 (`data/builds/2026-12-17/data/database/monster-info.jsonl`), keyed by the row key; the RE peer's family catalog fills an id the snapshot lacks | name, `familyType`, `npcRank` (255 = boss): 1100 ids, 132 bosses |
| Monster skills | `tools/monster-stats/measured/monster-skills.csv` at phase-8-ahead `400f46b9c`; `MAGIC_TYPE3` of build 2026-12-17 | measured skill hits against the client's `FirstDamage` / `TimeDamage` |
| Recordings of 2026-12-25/26 (K357) | `docs/phase-9/k357-data/` ([re-k357-monster-combat-measured.md](../../phase-9/re-k357-monster-combat-measured.md)): `k357-monster-values.csv` (286 values of 59 monsters, tools/monster-stats' own format with a `difficulty`), `k357-monster-skills.csv` (11 rows), `k357-player-stats.csv` (the character's stat states) | level, HP and MP of 59 monsters from the server's spawn entry; attack and defence solved from the fights (most `only seen`); `field` and `conquest` (the Isle) are the open world, `easy` (Land of Despair) a dungeon |

**The family catalog of the RE peer** ([monster-family-catalog.csv](../../phase-9/monster-family-catalog.csv),
[re-k355-monster-family-catalog.md](../../phase-9/re-k355-monster-family-catalog.md), keyed by the row key since
60500504d) reads the same DataTable. The tool takes an id the snapshot lacks from it and refuses to run when the two
disagree on an id both hold; on the pinned inputs they agree on all 1100. A suffixed row key (`20005_0`) is a copy:
it counts only for an id without a plain row (5605 has only `5605_0`). The plain row 20005 is Bloodspiller, family 9,
a boss; its copy `20005_0` is Cobrak, family 0. The first version of the tool let the copy win; fixed, with a test.

The two git inputs are pinned (`CONTENT_REF`, `SKILLS_REF` in the tool), so the committed outputs are reproducible.
`--content-ref <branch>` reads a newer state.

## 2. The client has no base value for HP, attack or defence

MonsterInfoDb holds name, visuals, family, rank and title, nothing of a monster's strength (`npc_template.md`;
`npc_stat.md` section 7: "the client holds no monster value"). So the model scales against the **level** only. The
skills are different: `MAGIC_TYPE3` holds each skill's `FirstDamage` and `TimeDamage`, the value the server lands
before resistance; there the measured / table ratio is the model (section 6).

## 3. The model, and why

`value = trunc(family factor x base(level))`; a Death Valley type's HP then gets the official + 20 % of K325 (content
0551: x 6 / 5, cut), because the measured monsters are all of the open world.

- **Base.** Attack and defence: the rule of K244 (3), unchanged (`0.227 x L^2.10`, `7.99 x L^0.98`). Max HP: K244 (3)
  has no HP rule, so the base is fitted here. Two forms were compared by leave-one-out: a power of the level and a
  quadratic in log-log (`exp(c0 + c1 ln L + c2 ln^2 L)`). The log-quadratic wins (mean absolute log error 0.546
  alone, 0.340 with families, against 0.697 and 0.500 for the power): the HP of the measured monsters grows much
  faster than a power of the level above level 60 (Hellfire 70023: 280000 at level 94).
- **Death Valley.** A Death Valley type's measured HP enters the fit divided by 1.2 and its estimate gets the 1.2 back
  (K325). The recordings are mixed on that rule: Treant 60004 has exactly 1.2 times the field Treant's HP at the same
  level (4128 against 3440), Poisonous Rock 60008 exactly the field one's (11370).
- **Family factor.** The geometric mean of measured / base over the family's measured monsters, with one
  pseudo-point at factor 1: `exp(sum of log ratios / (n + 1))`. One measured monster moves its family halfway (in
  log) towards itself; five move it five sixths. A family without a measured monster keeps factor 1, which is
  K244 (3) for attack and defence.
- **Chosen by leave-one-out.** Each measured monster is predicted by a fit without it; the error is the absolute
  log of measured / predicted (0.10 is about 10 % off). The family model is used for a column only when its mean
  error is smaller than the base alone; it is, for all three. The mean, not the middle, because a monster two or
  five times too strong is what a player feels.
- **The setting.** Minimum monsters 1 to 3 and 0 to 2 pseudo-points were compared (report section 1a). A minimum
  of 1 is clearly best in every column: a family of two predicts each member from the other far better than the
  base. Zero pseudo-points fits a little better still, but trusts a single monster completely for its whole family;
  with one to five monsters per family that is too much, so 1 pseudo-point was taken (it costs 0.001 to 0.02 in
  the mean error).

| Column | Measured monsters | Base | Error, base alone: mean / middle factor / within 1.5 x | Error, with families | Used |
|---|---|---|---|---|---|
| max HP | 72 | `exp(3.9852 - 1.0407 ln L + 0.5996 ln^2 L)` | 0.546 / 1.49 / 51 % | 0.340 / 1.31 / 68 % | families |
| attack | 25 | K244 (3) `0.227 x L^2.10` | 0.313 / 1.34 / 76 % | 0.287 / 1.25 / 76 % | families |
| defence | 20 | K244 (3) `7.99 x L^0.98` | 0.152 / 1.10 / 95 % | 0.136 / 1.11 / 95 % | families |

The HP the unmeasured monsters held (fill rule r2, exponential in the level) is off by 1.61 in the middle on the same
72 monsters, within 1.5 times for 40 %, up to 6.2 times. Most new attack and defence values of the recordings were
seen in one to four fights (`only seen`): they enter no fit (report section 9 shows each next to its estimate).

## 4. The fit per family

Factor (measured monsters). Families without a measured monster are not listed: they keep 1.

| Family | Max HP | Attack | Defence | Measured monsters (HP) |
|---|---|---|---|---|
| None (0) | 1.31 (19) | 0.98 (15) | 1.02 (12) | the Dorion monsters, Elemental Caster, Bone Dragon |
| not in the enum (9) | 1.45 (1) | - | - | Orc Commander 70027 (a boss) |
| Beast (12) | 1.01 (4) | - | - | Awful Beast, Beast, Lizardman, Rhoc |
| Demon (13) | 1.61 (4) | - | - | Tyrant, Archdemon, Dread Servant, Hellfire |
| Dragon (14) | 1.10 (1) | - | - | Paralyzed Dragonkin 70036 |
| ElementalIce (16) | 0.53 (2) | - | - | Mattas Ice Guard, Frost Soldier |
| FlyingCreature (18) | 1.22 (2) | - | - | Vampiric Bat, Xayroth |
| Harpy (20) | 1.18 (5) | 1.26 (2) | 0.92 (1) | Scavenging Harpy, Mountain, Cunning and Crimson Harpie, Wingrend |
| Insectoid (22) | 1.41 (2) | - | - | Stinger, Bloodspiller 70024 |
| Magical (23) | 1.12 (5) | 0.74 (1) | - | Necromancer, Black Mummy, Gaze branch, Soul, Hexcaller |
| Mythical (24) | 1.25 (4) | 1.26 (1) | 0.94 (1) | Charming Centaur, Gloomgong, Ogre 70021, Ogre Beast |
| Nature (25) | 0.52 (4) | 0.80 (1) | 1.04 (1) | Treant (field and Isle), Chicken, Burning Treant |
| Orc (26) | 0.30 (6) | 0.82 (2) | 1.00 (2) | Stalker, Bandit Mage, Axe Brute, Saboteur, Dire Troll, Fat Ogre |
| Rock (28) | 0.83 (6) | 1.21 (2) | 1.27 (2) | Poisonous Rock (field and Isle), Flame Rock, Venom Golem, Runic Golem, Earth Golem |
| Troll (30) | 1.22 (3) | 0.84 (1) | 0.91 (1) | Troll, Elder Troll, Troll Chieftain |
| Undead (31) | 1.42 (3) | - | - | Iron Thorn, Graveguard, Lord of the Undead |
| Zombie (32) | 0.81 (1) | - | - | Zombie Hammerman |

HP factors are on the log-quadratic base. Each family's own leave-one-out error and every measured point are in the
report, sections 2 and 3. What the families say: Demons, Undead and Insectoids carry about 1.4 to 1.6 times the HP of
their level, Orcs about a third and Nature and Ice about half; Harpies and Rocks hit about a quarter harder than K244 (3), Orcs a fifth softer; Rocks have
about a quarter more defence. Attack and defence change little elsewhere: K244 (3) was fitted on these monsters.

## 5. What changes for the guessed rows

486 cells of 180 monsters are `guessed` and never measured (good or rough) after the recordings. Content 9009 changes
281 of them (148 monsters) by family estimate; 13 boss HP cells are held; the rest keep their value. Besides, content
9009 writes the recordings' 99 measured values of 33 monsters (levels, HP and MP read outright, observed; Hexcaller's
attack and two swing intervals rough, guessed with their interval) and 30 K244 (3) values at the levels now measured.
The middle and worst change per family (full table: report section 4):

| Family | Max HP: cells / changed / middle / worst | Attack | Defence |
|---|---|---|---|
| None (0) | 26 / 23 / +73 % / +226 % (Cave Worm 30001, 951 to 3105); 3 held | 30 / 27 / -2 % | 33 / 31 / +2 % |
| not in the enum (9) | 9 held (bosses) | K244 | K244 |
| Arachnida (11) | 4 / 4 / +138 % / +149 % (Pit Scorpion 40006) | K244 | K244 |
| Beast (12) | 9 / 9 / +142 % / +152 % (Mad Pig 40012) | K244 | K244 |
| Demon (13) | 7 / 7 / +117 % / +285 % (Beholder 40025, 1689 to 6502) | K244 | K244 |
| Dragon (14) | 3 / 3 / -20 % / +48 % (Draha 30012) | K244 | K244 |
| ElementalFire (15) | 4 / 4 / +99 % / +137 % (Mattas Fire Guard 40028) | K244 | K244 |
| ElementalIce (16) | 5 / 5 / +21 % / -73 % (Frost Fist 20112, 166812 to 45150) | K244 | K244 |
| FlyingCreature (18) | 1 / 1 / +93 % (Chupabat 30017) | K244 | K244 |
| Goblin (19) | 4 / 4 / +146 % (Goblin 40015) | K244 | K244 |
| Harpy (20) | 5 / 5 / +76 % (Harpy 40056, 12597 to 22127) | 8 / 8 / +26 % | 8 / 8 / -8 % / -14 % |
| Human (21) | 1 / 1 / +134 % (Barbarian 40029) | K244 | K244 |
| Insectoid (22) | 1 / 1 / +240 % (Giant Hornet 40019) | K244 | K244 |
| Magical (23) | 7 / 7 / +51 % / +94 % (Oracle 40047) | 11 / 11 / -26 % / -35 % | K244 |
| Mythical (24) | 10 / 9 / +97 % / +128 % (Cyclops 40048); 1 held | 12 / 12 / +26 % / +62 % | 12 / 12 / -6 % |
| Nature (25) | 10 / 10 / +27 % / -30 % (Bear 55003) | 13 / 13 / -20 % / -54 % | 13 / 13 / +4 % / -20 % |
| Orc (26) | 5 / 5 / -39 % / -43 % (Giant Troll 40044) | 9 / 9 / -18 % | K244 |
| Poisonous (27) | 2 / 2 / +134 % / +149 % (Poisonous Scorpion 40005) | K244 | K244 |
| Rock (28) | 4 / 4 / +12 % / +71 % (Void Golem 30016) | 8 / 8 / +21 % / +25 % | 8 / 8 / +27 % / +29 % |
| SeaCreature (29) | 2 / 2 / +145 % (Croco 40003) | K244 | K244 |
| Troll (30) | measured | 2 / 2 / -19 % / -22 % | 2 / 2 / -11 % / -12 % |
| Undead (31) | 8 / 8 / +67 % / +250 % (Wraith 20117) | K244 | K244 |
| Zombie (32) | 3 / 3 / +101 % (Zombie Axeman 40007) | K244 | K244 |

"K244": the family has no measured monster of the column, so the generator keeps the rule of K244 (3), at the
measured level where one is now known.

**The recordings against what we held** (report section 7): the high Haddar and Hagard monsters have 2 to 4 times the
HP we held (Hellfire 70023: 280000 against 70509; Orc Commander 70027: level 86, not 75, and 160000 against 48088), the
Isle's types far less than r2 with its + 20 % (Treant 60004: 4128 against 20143), and the high golems and dragons about
half (Earth Golem 70031: 79300 against 137759).

**Held (13 HP cells, K357 (2)):** the bosses (rank 255) nobody measured, all at a guessed level. The one boss the
recordings measured, Orc Commander 70027 (level 86, 160000), has the HP of an ordinary monster of its level (Bone
Dragon 70026: 164000 at 88), so the recordings show no boss multiplier. Section 6 sets each held boss's family
estimate next to the stored value.

## 6. Bosses against the K245 standard, and the held HP

The K245 standard for attack and defence is K244 (3); for HP there is none, so the stored value (r2, with K325's
+ 20 % in Death Valley) is the comparison. Every boss level here is guessed (r1b).

| Boss | Family | Level | Stored HP | Family estimate | Difference |
|---|---|---|---|---|---|
| Wyvern 20007 | not in the enum (9) | 93 | 322978 | 186716 | -136262 (-42 %) |
| Balrog 21005 | Mythical (24) | 90 | 201991 | 116144 | -85847 (-43 %) |
| Centaur Chieftain 20101, Naiad 20208, Chupabat 20209 | None (0) | 88 | 200174 | 132896 | -67278 (-34 %) |
| Razorclaw 20008, Lizard Dragon 20102, Cobra King 20103, Overlord 20104, Bloodspiller 20105, Phoenix 20106, Spider Queen 20109 | not in the enum (9) | 88 | 200174 | 146722 | -53452 (-27 %) |
| Lizard Dragon 20002 (Protean) | not in the enum (9) | 68 | 24613 | 41680 | +17067 (+69 %) |

Attack and defence of bosses follow K244 (3) with their family's factor: Balrog +764 attack (+27 %) and -41 defence;
the family-0 bosses -45 attack and +15 defence; the family-9 bosses keep K245 exactly.

**Recommendation for the 13 held HP cells.** Take the family estimate for Lizard Dragon 20002 (its stored 24613 is
below every field monster the recordings measured between levels 66 and 72, 30860 to 54400, so a boss of level 68
is hardly weaker). Keep the stored values of the twelve Death Valley bosses and Balrog: their levels are guessed (88 to 93),
the recordings' ordinary monsters of levels 88 to 94 have 160000 to 280000, and the family estimates (116144 to
186716) fall below those, so the stored values are the nearer guess until a recording names the bosses.

## 7. Monster skills (K357 (3))

Monster skill damage is client data (`MAGIC_TYPE3`), not a guessed value; what is guessed about monster skills is
which skill a swing lands and how often (`npc_swing_skill`, K243, K280). The measured hits (report section 6), first
hits against `FirstDamage`, ticks against the whole `TimeDamage`:

| Monster | Skill | Seen | Table | Ratio | Recording |
|---|---|---|---|---|---|
| Mountain Harpie 70002 | Curse I 29979225, tick | 7; 11 | 5000 | 0.0014; 0.0022 | 2026-12-12; 2026-12-26 |
| Cunning Harpie 70003 | Curse II 29979224, tick | 24; 25 | 10000 | 0.0024; 0.0025 | 2026-12-12; 2026-12-26 |
| Crimson Harpie 70004 | Curse III 29979223, tick | 38 | 15000 | 0.0025 | 2026-12-26 |
| Snowman 62002 (event) | Charcoal Throw 29951061, first hit | 20; 12.5 | 85 | 0.235; 0.147 | 2026-12-22; 2026-12-25 |
| Snowman 62002 (event) | Snowball Explosion 29951060, first hit | 23; 15 | 100 | 0.230; 0.150 | 2026-12-22; 2026-12-25 |

**Fitted:** Harpy (20), curse ticks: **x 0.0022 of `TimeDamage` per tick, over 3 monsters** (geometric mean; one
tick each in the recording of 2026-12-26, `only seen`). No other family has two measured non-event monsters: the
Snowman is one event monster, and its first hits differ by character (0.23 and 0.15), which shows the character's
resistance in them. The Necromancer 60014 and the dungeon's Lizard Dragon 91033 cast skills without a damage seen.
Nothing is applied: a skill's damage is the client's table value with no server-side scale today, so a factor needs a
decision on where it acts.

## 8. The recording of 2026-12-26: the per-monster file (`--session`)

The RE peer delivers the recording's hits in summary (`session.py`, tests in `test_session.py`):

```
python tools/monster-family/estimate.py --session <monsters.csv> --player-stats <player-stats.csv> [--write-measured <values.csv>]
```

- `monsters.csv`: `npc_id,column_name,value,observations,capture_date,build,difficulty`; `column_name` is `level`
  (optional), `max_hp`, `hit_on_player:basic`, `hit_on_player:skill:<iNum>` or `hit_by_player:<iNum|basic>`;
  `value` the median; `observations` `min/max/count` and the hit kind. `npc_id` is the MonsterInfoDb row key (the
  wire's `SpawnSSid`).
- `player-stats.csv`: the character (`capture_date,build,difficulty,level,class,attack,defence,...`;
  `docs/phase-9/k357-data/k357-player-stats.csv`, one row per stat state of the panel, `attack` total_atack_power,
  `defence` total_defanse). A summary of hits has no time, so the dominant state of the capture (the most frequent
  attack and defence pair) stands for all its fights.
- **Solving.** With the forms K244 (3) was fitted with (tools/monster-stats): a monster's swing gives its attack
  (hitB = attack x 200 / (defence + 240), normal hits 0.85 to 1.15 hitB around hitB, a great success x 1.5); the
  character's plain hits give the monster's defence (0.85 to 0.91 hitB; a weapon element is taken as none). The file
  holds only the median, the extremes and the count, not every hit, so a solved value is `rough` with its interval,
  never `good`; under 5 hits it is `only seen` and enters nothing. HP is read outright.
- **Open world.** The values enter the fit (a newer value replaces an older one; a decided value still wins) and
  their cells stop being targets. `--write-measured` writes them in the columns of `generate.py --monsters`, the
  K238 path into the database.
- **Dungeons, by difficulty.** A row with a difficulty (the Land of Despair recording of 2026-12-26 is `easy`; a
  `medium` recording follows) enters no fit and no migration: one `npc_stat` row cannot hold an easy and a medium
  value. The report (section 9) lists each with its ratio to the open-world model at the level we hold, which is
  that difficulty's scale; easy and medium stay apart.
- **Skill hits** (`hit_on_player:skill:<iNum>`) are compared with the client's `FirstDamage` (report sections 6
  and 9); a skill's hit on the monster (`hit_by_player:<iNum>`) is only listed.

The peer delivered the recordings of 2026-12-25/26 as tools/monster-stats' own output (`--measured`, the default
`docs/phase-9/k357-data/k357-monster-values.csv` and `k357-monster-skills.csv`), with the attack and defence solved
by monster-stats itself; the raw summary format above stays for a later recording. The 13 MaxHp values of the
first decode are all named there now (79300 is Earth Golem 70031, 159580 Dread Servant 70018; the dungeon's 7011,
8999 and 9304 are its Ogre, Barbarian Human and Zombie Axeman).

**The easy dungeon (Land of Despair, 9 monsters, levels 44 to 64):** against the open-world model at the same level
its HP is the same (middle ratio 1.00), its attack about half (0.47) and its defence a little lower (0.88) (report
section 9). The medium recording gives the second scale; until then no dungeon value is written.

## 9. What is guessed

- **Every estimate** is `guessed`, with its family, factor, number of measured monsters, base and measurement dates
  in its basis; its level may itself be guessed (marked "level guessed" in the basis).
- **The model** (one factor per family on a level curve) is an assumption; the leave-one-out errors above are its
  only evidence. Families with one measured monster rest on that monster alone (halfway).
- **Region is not in the model.** The Haddar monsters measured (Tyrant, Gloomgong, Ogre 70021) all carry about 2.5 to
  3.5 times the HP of the base; the family factor takes this up only where a Haddar monster was measured.
- **Patch 17.0.0** changed HP and defence of Crimson Harpie, Black Mummy, Vampiric Bat and Stinger, among others,
  in a direction not given; their estimates know nothing of it.
- **Excluded from every fit:** the event monsters Snowman 62002 and Chestmunch 62006 (a fixed 200 HP at level 70),
  the training dummies and every dungeon row (by difficulty).

## 10. Open, for the user

1. **The 13 held boss HP cells:** the recommendation of section 6 (Lizard Dragon 20002 to its estimate 41680, the
   other twelve keep their stored values), or all thirteen to the family estimate, or all keep.
2. **Seven measurements conflict with a value that has a source of its own** (K238: listed, not written): HP of
   Mountain Harpie 70002 21200 (ours 16480, observed before patch 17.0.0, which changed its HP), Venom Golem 70011
   15870 (ours 13870, also patched) and Fat Ogre 40053 2700 (ours 3525); the swing intervals of Stalker 40038, Bandit
   Mage 40039 and Mountain Harpie 70002 (K162's 1170, 1520 and 1240 ms against 1732, 2268 and 2077) and Mountain
   Harpie's gold (1613 against 1638). The newer recording is after the patch: take them?
3. **K325's + 20 % in Death Valley:** the recordings show it on Treant 60004 and not on Poisonous Rock 60008.
4. **Monster skills:** the Harpy curse tick factor 0.0022 (3 monsters) is known; where a skill factor would act.
