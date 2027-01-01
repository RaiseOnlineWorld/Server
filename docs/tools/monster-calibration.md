# tools/monster-calibration

The K400 calibration (2026-12-28): no monster may be left without drops or with too little health or attack. Every
monster value and drop chance nobody measured is set from a fit over **all** measurements, by level and family; each
such value is `guessed`, a measured, decided or sourced value always wins. After every official recording the fit is
recalculated and the guessed values are regenerated: one run, one migration (K238), drop chances with the date of
the measurements they come from (K239).

```
python tools/monster-calibration/calibrate.py            # refit, write the files and ONE new migration
python tools/monster-calibration/calibrate.py --check    # write nothing; exit 1 when a run would change something
python -m unittest discover -s tools/monster-calibration # its tests (the CI runs both in the codegen scope)
```

It never touches a database and never edits an older migration. Same inputs, same bytes; nothing new, nothing written.

`dungeon_rows.py` (P11, 2026-12-30) writes the hand rows of the dungeon monsters (content 0927, `npc_stat.md` section
11) the calibration then fits; `python tools/monster-calibration/dungeon_rows.py --check` and its tests
(`test_dungeon_rows.py`, run with the others) hold the migration to a fresh run.

## After a new recording (the capture workflow)

1. `python tools/recording-pipeline/new_recording.py` (the capture tools; [recording-pipeline.md](recording-pipeline.md)).
2. On the integration branch: `python tools/capture-content/generate.py --chances … --exp-gold … --monsters …`, and,
   for measured drop chances of the served lists, `python tools/drop-list-chances/generate.py --summary …`
   (`data/official-values/README.md`). They take the measurements in; the calibration refuses to run while
   `tools/capture-content` still has drop chances to write.
3. **Then** `python tools/monster-calibration/calibrate.py`. It refits from every measurement now tracked and writes
   `migrations/content/9NNN_monster_calibration.sql` with the differences: a value or chance a recording measured
   since leaves the fit (its cell is no target any more), every other guessed one moves to the new fit.
4. Commit the changed files of `data/official-values/` and the new migration together. Read
   `data/official-values/calibration/last-run.md`: the curves, the factors, the outliers and the measured bosses
   against the standard formula (K245 (4): report every new measured boss to the user).

## What it reads

| Input | Where |
|---|---|
| hand-written monster rows | the `npc_stat` migrations, read by `tools/capture-content/base.py` |
| what the generated migrations wrote | `data/official-values/monster-values.csv` |
| measurements | `data/official-values/measured-values.csv`, `docs/phase-9/k357-data/k357-monster-values.csv` (difficulty of each monster), `data/official-values/decided-values.csv` |
| drop chances of the served lists | `data/official-values/build-2026-12-17/drop-chances.csv` (the file `ro-import copy-drops` reads for builds 2026-12-17 and 2026-12-23) |
| family, rank, drop lists, item kinds | the snapshot of the served build (`monster-info.jsonl`, `RATE_INFO_MONSTER(_POOL)`, `ITEMBASE`), looked for upwards from the checkout |

## What it writes

| File | Holds |
|---|---|
| `data/official-values/calibrated-values.csv` | the combat values and rewards of the fit; `tools/capture-content` puts them in front of the family estimates (K355) and the rule (K244 (3)), behind any measurement or decision, and tracks them in `monster-values.csv` (confidence `calibrated`) |
| `data/official-values/calibration/floors.csv` | per monster with a level: half of its fitted HP and attack; the heavy test `ro-content::phase5_zones` `calibration` holds every spawnable monster's guessed values to it |
| `data/official-values/calibration/last-run.md` | the readable fit |
| `data/official-values/build-2026-12-17/fitted-chances.csv` | the chances of the fit, with the rule that gave each; the next run's migration starts from them |
| `data/official-values/build-2026-12-17/drop-chances.csv` | the copy's chance file, the fitted rows merged in (status `guessed`, no `verified_on`; a slot whose own count saw it once or never keeps that count behind `; own count:` and its upper bound caps the fit) |
| `migrations/content/9NNN_monster_calibration.sql` | `npc_stat` values with their status rows (dated with the newest measurement the fit used), and the drop chances of the served lists; each changes a row only where it still holds what the repository wrote before, anything else is an operator's and named in a WARNING |

## The fits

**Monster values** (HP, attack = `damage`, defence, attack delay, MP, experience, gold): value = base(level) x family
factor x band factor. The base is a weighted least-squares curve of ln(value): a power law or a log-quadratic (HP,
attack, defence, gold), a constant, a power law or a log-quadratic (MP), a constant or a power law (attack delay),
whichever has the smaller leave-one-out error. Experience is fitted as a share of the monster's own HP (the shape of
the fill rule r9): the recordings measure it only up to level 26, and the share carries it to every level the HP fit
reaches; the monster's HP after the run (the fit's, or its measured value) is the whole. A reward of 0 written by hand
(training dummies, the seasonal Santa Claus) is a decision and no target. Hit and evade rates and the resistances
keep the rule of `npc_stat.md` section 7: no recording measures them independently. The family factor
(MonsterInfoDb `familyType`) and then the level-band factor (1-29, 30-59, 60-79, 80+) are geometric means of what is
left, shrunk towards 1. Weights: good 1, rough 0.7, only seen 0.4, decided 1. Left out, and listed: event monsters
with fixed values (Snowman, Chestmunch), training dummies, the EASY dungeon's monsters (K357 (9)), defences at the
solver's bound. The Death Valley + 20 % (K325) is taken out of a measurement and put back on an estimate. Bosses
follow the same fit (K245 (4)); the report compares each measured boss with the standard formula.

**Drop chances**: a slot of the served lists without a measured, decided or placeholder chance gets, in this order,
the chance of the same item or group measured or sourced on other monsters; the median over the measured targets of
its class (equipment, potion, scroll or other; item or group), refined by the monster's family or level band where
two targets of the class were measured there; of its category; of every target. Event lists (Santa Claus, Snowman,
Chestmunch, Ayaz Ata) and the boxes of an EASY dungeon (K357 (9)) are no evidence, nor is a chance sourced for named monsters only (`OWN_ONLY`: K236's 15 %
Skill Book of the four Death Valley mini bosses, K404 (4)); the Skill Book counts as a scroll item (`CLASS_OVERRIDE`). The butchery animals 55001 to 55009 take half the fit (`BUTCHERY_ANIMALS`, `BUTCHERY_SHARE`): they drop a box now and then, not every kill (K402 (1)). Never fitted: monsters whose family the client never drops a box for (180,
181, 252) or whose box mode is "no drops", groups without members, and a slot whose number names something else in
the lists of 2026-12-17 (the two builds share one chance file). A monster without any client list gets nothing: no
list is made up.

`tools/drop-list-chances/generate.py` keeps a fitted row on its slot until a measurement or a decision names the
slot; run the calibration after it.
