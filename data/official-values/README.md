# Official values from recordings (K238, K239)

What our recordings of the official server and the decisions built on them say about monsters: drop chances, level, HP, MP, attack, defence, experience and gold. These files are the source. The database gets them by migration.

## One command

```
python tools/capture-content/generate.py ^
    --chances  <tools/drop-tables output>/proposed-chances.csv ^
    --exp-gold <tools/drop-tables output>/proposed-exp-gold.csv ^
    --monsters <tools/monster-stats output>/monster-values.csv <tools/drop-tables output>/proposed-level-limits.csv
```

It reads what the two capture tools measured, merges it into the files below, and writes **one** new migration, `migrations/content/9NNN_official_values.sql`, with the differences against the last state. Same input, same bytes. No difference: nothing is written. It never touches a database and never edits an older migration. `--check` writes nothing and ends with 1 when a run would change something. A second recording is: run the capture tools, run this again, commit the files and the new migration together.

After a change of `decided-chances.csv`, or after a merge that brought new `npc_stat` rows, run it without inputs.

Tests (plain Python): `python -m unittest discover -s tools/capture-content`. In the database: `crates/ro-content/tests/official_values.rs`, `tools/ro-import/tests/drop_copy.rs`.

## Files

| File | Written by | Holds |
|---|---|---|
| `family-estimates.csv` | `tools/monster-family/estimate.py` | the K355 estimates of the guessed values nobody measured (K357 (1)): HP, attack and defence by monster family; they stand in front of the rule of K244 (3) and behind any measurement |
| `calibrated-values.csv`, `calibration/` | `tools/monster-calibration/calibrate.py` | the K400 calibration: every HP, attack, defence, attack delay, MP, experience and gold nobody measured, refitted from all measurements after each recording; they stand in front of the family estimates and the rule, behind any measurement or decision; `calibration/floors.csv` the floors of the heavy test, `calibration/last-run.md` the fit (docs/tools/monster-calibration.md) |
| `decided-values.csv` | hand | monster values with a source other than a measurement (K268): the M1 fit of K267, the later measurements of K362, the Harpies' experience calculated from the recording of 2026-12-22 (K242 (5), content 0161). A decided value stands in front of a measurement, the outdated rule and the filling rule |
| `decided-chances.csv` | hand | chances with a source other than a count of looted boxes: the Skill Book (K236, patch notes), the publisher's lists for the Snowman and Ayaz Ata (patch 17.0.0, forum), Aarvad Essence at 15 % everywhere (K243 (3)), and the quest item slots (`last-run.md` counts them) that keep the 50 % of K172 (`placeholder`) |
| `research-stone-slots.csv`, `research-stone-weights.csv` | hand | the rare-stone boss chances of the official forum of 2023 (F 17981 / F 17980, K411 (6)): one slot 12 per boss naming its tier group (client pools 15001..15005) and the tier shares as member weights (S+A half and half, K412 (4)), all `guessed`, `verified_on` NULL. The client's lists name no stone group for a boss, so these slots are not in the copy and cannot stand in `decided-chances.csv`; the hand-written migration content 1002 holds the same rows (`tools/capture-content/test_research_stones.py`; `docs/phase-11/rare-stone-boss-chances.md`) |
| `measured-chances.csv`, `measured-values.csv` | generator | every measurement kept so far, the better one where two exist |
| `drop-chances.csv` | generator | the chance each named slot has now; a slot without a row has 0. `ro-import copy-drops` starts new slots with it |
| `monster-values.csv` | generator | each monster value and what became of it (`status`) |
| `last-run.md` | generator | before and after, readable: what changed, what was refused, what is only listed |

## Rules

- **Without premium.** Every value is what a player without premium and without any other bonus gets. A row whose premium state or bonus is not proven is refused.
- **Confidence.** `official table` and `good`: taken, status `observed`. `rough`: taken, status `guessed`, with its interval. `only seen`, `outdated` (a patch changed the monster afterwards) and less: listed, never written.
- **A better measurement replaces a weaker one:** first the confidence, then the newer client build, then the larger sample. The same recordings read again replace the older reading.
- **Outdated:** a patch changed the monster after the recording. Never written; a value written before the patch stays, marked `guessed`.
- **`verified_on`** (K239) is the last day of the recordings a chance was measured in. A value from patch notes or research is no recording: it goes into `decided-chances.csv` with its source and an empty `recorded_on`, and `verified_on` stays NULL.
- **A quest item keeps the 50 % of K172** when a quest needs it and only monsters drop it (K239 (2)), also when the quest is switched off or has no registration in the official data, because each can be switched on (K219 (3)).
- **Order of the sources for a chance:** a decision with a source, then a measurement, then a quest item's placeholder, then 0.
- **A monster value with a source of its own** (status other than `guessed` in the hand-written migrations) is never overwritten: `conflict`, listed. `confirmed`: both agree. `no row`: we have no `npc_stat` row yet; the value waits here and comes with the first run after the row exists.
- **A resistance is taken only together with the defence** it was solved with.
- **An operator's change stays.** The migration changes a row only while it holds the value this repository wrote before; every other row is named in a WARNING of the migration.
- **A row the capture tool marks with a warning** waits for a decision: refused until it is entered in `decided-chances.csv`.
- **Experience is the base**, before the cut for a character far above the monster. The server makes that cut itself (`LEVEL_STEPS` in `crates/ro-game/src/progression/exp.rs`, branch phase-4/level-difference, merged together with these values): 75 % from 8 levels above, 50 % from 10, 25 % from 20, nothing from 31.
- **Two slots of one monster that give the same** cannot be told apart in a box: refused.
- **A decided value** (`decided-values.csv`, K268) wins over a measurement, over the outdated rule and over the rule of K244 (3). It needs a source and a status (`observed`, `verified` or `guessed`) and a monster we have a row of; its basis in the migration is `decided: <source>`. The measurement stays in `measured-values.csv`.
- **Attack and defence nobody measured** follow the rule of K244 (3), `tools/capture-content/rules.py`: `confidence` `rule`, status `guessed`. A measurement replaces it.
- **A family estimate** (K355, K357 (1); `family-estimates.csv`) stands in front of that rule, for HP (rule r2) too: `confidence` `family`, status `guessed`, its basis starting with `K355`, dated 2026-12-26. Run `python tools/monster-family/estimate.py` before this generator; a measurement, a decided value and a value with a source of its own win over an estimate (`docs/research/monster-stats/2026-12-26-family-estimates.md`).
- **The calibration** (K400; `calibrated-values.csv`) stands in front of the family estimates and the rule: `confidence` `calibrated`, status `guessed`, its basis starting with `K400 fit to <day>`, dated with the newest measurement the fit used. `tools/monster-calibration/calibrate.py` writes the file, runs this generator's plan and writes the migration `9NNN_monster_calibration.sql` itself; run it after this generator. It also fits the drop chances of every unmeasured slot of the served lists (`build-2026-12-17/fitted-chances.csv`, merged into that folder's `drop-chances.csv`).
- **A gold level limit** is written only when the measured range refutes ours; the general rule (none from 31 levels above) is in code.
- **No private data:** the generator refuses a text with an address, a file name or a key.

## The lists of client build 2026-12-17 (`build-2026-12-17/`)

The files above hold the slots of the older lists (build 2026-12-04). The lists of build 2026-12-17 (RATE_INFO_MONSTER,
RATE_INFO_MONSTER_POOL of `data/builds/2026-12-17`) number some slots differently, so their measured chances have a
folder and a migration of their own, written by `tools/drop-list-chances/generate.py` (its first migration is content 9004; a later run whose migration differs takes the next free number of the block, so an applied migration is never rewritten):

```
bash C:/rizeonline/.superpowers/scripts/capture-lock.sh droprates python tools/drop-list-chances/export_boxes.py ^
    --tool <checkout with tools/drop-tables>/tools/drop-tables --out tools/drop-list-chances/out/boxes-2026-12-17.json
python tools/drop-list-chances/generate.py --summary tools/drop-list-chances/out/boxes-2026-12-17.json
```

| File | Holds |
|---|---|
| `recorded-boxes.json` | the recording summary the run read: per own looted box monster, day, premium, items, gold and the items the box could not show; nothing private (the generator refuses any other key) |
| `list-chances.csv` | per (monster, list entry) of every monster with a kill: kills, looted boxes, boxes that could show the entry, finds, the pooled sample, the chance without premium, its interval, confidence and whether it is written |
| `member-weights.csv` | per (group, item) of every group that fired: fires, finds, share, interval; written only for a group whose every member is measured |
| `not-in-lists.csv` | items the boxes held that no entry of the monster gives: reported, never imported |
| `drop-chances.csv` | the copy's chance file on the 2026-12-17 lists (same columns as the one above): its rows that still name the same slot, the hand-set rows on the slot their item or group moved to, and the measured rows. `ro-import copy-drops` must read it instead of the one above from the build switch on |
| `fitted-chances.csv` | written by `tools/monster-calibration` (K400): the chances its fit gave the slots without a measured or sourced one, merged into `drop-chances.csv` as `guessed` rows whose basis starts with `K400 fit`; `generate.py` keeps such a row until a measurement or a decision names its slot |
| `renamed-targets.csv` | hand-kept, with a source: entries whose item itself changed in the new list (the Snowman's slot 7: 800653000 became 800655000, K266 (3)) |
| `last-run.md` | the readable report, with the moved chances and the entries that most need more recording |

The migration `migrations/content/9004_measured_list_chances.sql` (moved from `migrations/build-2026-12-17/content` with the build switch, K272 (2), K335) changes a slot only where the
imported list row is the build's own (id, monster, item) and the slot still holds what the copy gave it, and a
group member only where it still holds the copy's placeholder; it moves to `migrations/content` with the build switch
(as content 0171). It also sets the evidence columns of content 0174 (K266 (1): `measured_kills`, `measured_boxes`,
`measured_finds` of the slot; `verified_on` of a measured group member) and moves the 20 hand-set chances whose slot
moved in 17.0.0 (18 Narun quest items, Spider 50036's 0.3 %, the Snowman's slot 7; K266 (3)) to their new slots.
Dependent weights of one group take the group's weakest status (K266 (2)). The rules are the ones above: good is `observed`, rough `guessed` with its interval, one find
or none is listed and never written; a decision with a source wins, a quest item's placeholder does not. Tests:
`python -m unittest discover -s tools/drop-list-chances`; in the database
`crates/ro-content/tests/official_values.rs`.

## How it fits the import

Drop slots are operator rows: a new database gets them from `ro-import copy-drops`, after the migrations. So the copy reads `drop-chances.csv` (built into `ro-import`), and the migration changes a database that was copied before. A chance names a slot by its number in one build's display list, so the copy takes the file of the build its lists were imported from (`content.import_meta`): `drop-chances.csv` for 2026-12-04, `build-2026-12-17/drop-chances.csv` for 2026-12-17 (written by `tools/drop-list-chances`, see the branch `phase-4/drop-rates-17`). Lists of two builds, or of a build without a file, are refused. Both end with the same chances. `npc_stat` rows come from migrations alone, so there the migration is enough. The snapshot in `data/builds/` is only read, to check that a slot exists and gives what the row says. No import writes these columns.

## Migration numbers

Generated migrations use the block **9000 to 9999**. No phase plan uses it, and on a new database they run after every hand-written migration, so the `npc_stat` rows exist. The generator takes the next number that is free here **and on every other local branch**. Run it on the integration branch only: two branches that both run it write the same difference twice. A hand-written migration must not change a value that stands in `monster-values.csv`.

Not merged yet and a wrong input? Delete the new migration, restore this folder from git, run again.
