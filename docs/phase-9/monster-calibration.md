# K400 monster calibration: findings of the first run (2026-12-28)

K399 (4) and K400 (user, 2026-12-28): no monster may be left without drops or with too low health or attack; every
value nobody measured is fitted by level and family from all measurements, `guessed`, and regenerated after each
recording. Tool and workflow: [../tools/monster-calibration.md](../tools/monster-calibration.md). The full numbers of
the run: `data/official-values/calibration/last-run.md`. Migration: content `9010_monster_calibration.sql`.

## Inputs

- Monster values: 72 measured HP, 42 attacks, 38 defences, 37 attack delays (recorded 2026-12-06 to 2026-12-26), from
  `measured-values.csv`, the K357 per-monster file and `decided-values.csv`. Left out and listed: the Snowman and the
  Chestmunch (fixed event values), the training dummies, the nine EASY solo-dungeon monsters 91001 to 91033 (K357 (9):
  dungeon difficulty is reported, not fitted), and six defences at the solver's bound of 1500 or with a lower bound
  of 0 (52002, 52003, 70008, 70018, 70023, 70031).
- Drop chances: 96 measured or sourced slots of 6 targets in the served lists (the 2026-12-22 tally of the Dorion
  monsters, Spider 50036's official table of 2026-12-12, K243 (3)'s Aarvad Essence). K236's 15 % Skill Book holds for
  the four Death Valley mini bosses only (K404 (4)) and is no evidence for any other monster. The tally of
  2026-12-26 is not decoded yet (P9-262), so the drop fit stands on low-level monsters only.

## The fitted curves (P9-260, K399 (4))

Mean absolute natural-log error, leave one out (0.405 = a factor 1.5):

| Value | Base | Error of the fit | Error of K244 (3) |
|---|---|---|---|
| HP | exp(3.9852 - 1.0407 ln L + 0.5996 ln² L) (log-quadratic) | 0.292 (power law 0.397) | no HP rule |
| attack | exp(0.4250 + 0.5662 ln L + 0.2745 ln² L) (log-quadratic) | 0.339 (power law 0.358) | 0.403 |
| defence | 5.259 x L^1.150 (power law) | 0.189 (log-quadratic 0.202) | 0.234 |
| attack delay | 2338 ms (constant) | 0.171 (power law 0.178) | none (1240 ms guessed before, K162) |

The refit beats the K244 (3) rule for attack and defence. Of the R2 note's field monsters of 60 to 94 with 1.3 to
2.6 times the rule's defence, four sit at the solver's bound and are left out; with the rest the new defence curve
rises faster than the rule (exponent 1.15 against 0.98) and stands above it from about level 12 (at level 72: 719
against 528). The attack delay
everybody had (1240 ms) is about half of what the recordings show (1550 to 4920 ms, middle 2338 ms).

## Family and band factors

On top of the base (shrunk towards 1 by one pseudo-point; a family nobody measured keeps 1):

| Family | HP | attack | defence | attack delay |
|---|---|---|---|---|
| None (0) | 1.309 (19) | 1.049 (15) | 1.039 (12) | 0.931 (16) |
| boss family 9 | 1.445 (1) | 1 | 1 | 1 |
| Beast (12) | 1.008 (4) | 1 | 1.129 (1) | 1.058 (2) |
| Demon (13) | 1.607 (4) | 1.214 (4) | 1.123 (1) | 1 |
| Dragon (14) | 1.098 (1) | 1 | 1 | 1 |
| ElementalIce (16) | 0.534 (2) | 0.730 (1) | 0.978 (1) | 1.027 (1) |
| FlyingCreature (18) | 1.219 (2) | 1.295 (2) | 1.139 (2) | 1 |
| Harpy (20) | 1.179 (5) | 1.077 (3) | 0.956 (4) | 0.895 (2) |
| Insectoid (22) | 1.406 (2) | 0.744 (1) | 1.019 (1) | 1 |
| Magical (23) | 1.122 (5) | 0.691 (4) | 0.875 (4) | 1.314 (3) |
| Mythical (24) | 1.245 (4) | 1.207 (2) | 0.949 (2) | 1.076 (2) |
| Nature (25) | 0.516 (4) | 0.931 (2) | 0.935 (1) | 1.022 (1) |
| Orc (26) | 0.302 (6) | 0.784 (2) | 0.863 (2) | 0.891 (3) |
| Rock (28) | 0.828 (6) | 1.068 (3) | 1.058 (3) | 1.032 (4) |
| Troll (30) | 1.220 (3) | 0.915 (2) | 0.852 (2) | 1.063 (2) |
| Undead (31) | 1.423 (3) | 1.281 (1) | 1.145 (2) | 1.237 (1) |
| Zombie (32) | 0.808 (1) | 1 | 1 | 1 |

| Level band | HP | attack | defence | attack delay |
|---|---|---|---|---|
| 1-29 | 1.052 (21) | 0.998 (17) | 0.991 (14) | 0.999 (18) |
| 30-59 | 0.775 (15) | 0.851 (5) | 0.935 (4) | 0.987 (6) |
| 60-79 | 1.002 (27) | 1.044 (18) | 1.023 (19) | 1.069 (13) |
| 80+ | 1.325 (9) | 0.965 (2) | 1.091 (1) | 1 |

(In brackets: measured monsters behind the factor.)

## What got guessed values

- **Monster values:** 666 values of 186 monsters (HP 130, attack 176, defence 181, attack delay 179); 656 of them
  change in the database. This includes the 45 HP cells K357 (2) had held (bosses and monsters above level 72):
  K400 fills them too. Not targets: every measured, decided or sourced value, Hexcaller's and the Harpies' measured
  values, 70021's and 70009's values fitted to recorded hits (content 0111), the event monsters and the dummies.
  MP, hit and evade rates, resistances, experience and gold keep their rules (no or too few independent
  measurements; see the questions in `.superpowers/sdd/notes/sweep-D1.md`).
- **Drop chances:** 2943 slots of 731 monsters. Before the run 173 of 753 listed monsters could drop anything; now all
  753. By rule: class 2460 (equipment groups 7.17 %, potion groups 4.5 %, scroll groups 0.3 %, potion items 15 %, the
  Aarvad Essence's rate), same target 111, category 202 (equipment items 7.17 %, scroll items 0.3 %), class and
  family 65, class and band 13, every target 92 (5.84 %). The Skill Book (ITEMBASE kind 97, a potion) is counted as a
  scroll item (K404 (4)): its slots on the other 55 monsters take the scroll rate of 0.3 % (guessed); the four mini
  bosses keep K236's 15 %. Kind 100 (the enum's "launcher") is Rise's gathering materials (Raw Meat, Oak Wood ...)
  and counts as "other". The nine butchery animals 55001 to 55009 drop a box now and then, not every kill (K402 (1)):
  their fitted chances are halved (guessed, e.g. 2.92 % per slot instead of 5.84 %). A slot whose own count saw it
  once or never is capped at that count's upper bound. Left out: 5 slots naming a group without members, 3 slots of
  Hexcaller 70037 whose numbers name something else in the 2026-12-17 lists.
- **Monsters without drops:** 70036 and 84008 have no list at all in the client: nothing can drop, and no list is
  made up (question in the sweep notes).

## Outliers (measured more than twice or less than half the fit)

| Monster | Value | Level | Measured | Fit | Ratio |
|---|---|---|---|---|---|
| 40027 Elemental Caster | HP | 42 | 2120 | 4849 | 0.44 |
| 52001 Turtle | HP | 2 | 18 | 48 | 0.37 |
| 52015 Kobold | HP | 16 | 850 | 415 | 2.05 |
| 52018 Ogre | HP | 22 | 1850 | 914 | 2.02 |
| 60005 Burning Treant | attack | 53 | 1931 | 869 | 2.22 (only seen) |
| 70015 Stinger | attack | 62 | 603 | 1319 | 0.46 (only seen) |
| 70018 Dread Servant | attack | 90 | 2357 | 5940 | 0.40 (only seen) |
| 70023 Hellfire | attack | 94 | 15635 | 6782 | 2.31 (only seen) |

The four HP outliers are good measurements (their own values stand); the attack outliers are single sightings.

## Bosses against the standard formula (K245 (4))

Only one boss (rank 255) has a measured value: 70027 (level 86) HP 160000, 2.09 times the fit's base (76622); the
boss family's factor is therefore 1.445 (one monster, shrunk). No boss attack or defence is measured, so K244 (3)
cannot be compared for bosses yet. The EASY dungeon's attacks are about half the field fit (reported, not used).

## Checks

- `python -m unittest discover -s tools/monster-calibration`: the fits, the chance rules, and that the tracked files
  are what a run gives; every guessed value nobody measured has a value of the fit; every monster of ours with a list
  drops something.
- Heavy `ro-content::phase5_zones` `calibration::every_spawnable_monster_drops_and_fights_at_least_at_its_floor`: on
  the imported 17.0.1 snapshot with the drop copy, every spawnable monster of the served zones drops (except the two
  without a list and the no-box families), its guessed HP and attack are at least its floor, and a database copied
  before the calibration equals a fresh copy once the calibration migrations ran.

## Second run (2026-12-29): rewards, MP and the drop tally of 2026-12-26

Migrations: content `9011_measured_list_chances.sql` (tools/drop-list-chances, the new tally) and
`9012_monster_calibration.sql` (this calibration).

**MP, experience and gold** (Q2 of the first run, K400) are fitted the same way, measured values winning:

| Value | Base | Points | Error of the fit |
|---|---|---|---|
| MP | 30.53 x L^1.265 (power law) | 72 | 0.408 (constant 0.713, log-quadratic 0.413) |
| experience | 0.39 x the monster's own HP (constant share) | 15 | 0.217 (power law 0.235) |
| gold | exp(1.3852 + 1.1265 ln L + 0.0832 ln² L) (log-quadratic) | 17 | 0.159 (power law 0.170) |

Experience is measured only up to level 26, so it is fitted as a share of the HP (the shape of the fill rule r9,
0.349 x HP) rather than over the level. A reward of 0 written by hand (training dummies, the seasonal Santa Claus,
K161) stays. Hit and evade rates and the resistances keep the rule: no recording measures them independently. MP is
the noisiest value (several monsters at 0.1 to 0.5 or 2 to 3 times the fit, all good measurements that stand as
measured). Now 1165 values of 194 monsters are the fit's (HP 130, attack 176, defence 181, attack delay 179, MP 130,
experience 186, gold 183); 499 change in this run.

**The drop tally of 2026-12-26 (P9-262).** All recordings were read again through tools/drop-tables
(`tools/drop-list-chances/export_boxes.py`, under the readers' lock). The recordings of 2026-12-26 hold 26 own kills
(16 looted boxes), all in the EASY solo dungeon (91009 to 91033); those of 2026-12-25 hold no own kill in front of
the level gate. Measured: the potion group 67004 at 36.46 % (rough, 7 finds in 16 boxes over five monsters, without
the premium's + 20 %), the other entries not seen. These chances are written for the dungeon monsters' own slots,
dated 2026-12-26 (K239), but they are no evidence for the open world: a dungeon's boxes are tagged by difficulty and
reported (K357 (9)), as its monsters' combat values are. The field drop fit is therefore unchanged; the fit now
covers 2938 slots (the five measured ones left it). A MEDIUM dungeon recording or a longer field farm is what the drop
fit needs next.


**The Harpies' experience (batch 13 fix, 2026-12-29).** The second run took the experience of Mountain Harpie 70002
(9384) and Cunning Harpie 70003 (11956) as targets, since content 0161 wrote them `guessed`, and gave them the fit
(8268 and 10901). Those two are no guess of a rule: K242 (5) calculated them from what a level-82 character got in the
recording of 2026-12-22 (4692 and 11956, the level-difference share and the 17.0.0 halving taken off), so they
reproduce that recording and the fit does not. They are entered in `decided-values.csv` with that source: content
`9013_official_values.sql` (tools/capture-content) writes them back, and as decided values they are now two points of
the experience fit (17 points instead of 15, the first two above level 26; share 0.3954 instead of 0.39, Harpy factor 1.066,
band 60-79 factor 1.022), which moves 174 fitted experience values a little (content `9014_monster_calibration.sql`).
