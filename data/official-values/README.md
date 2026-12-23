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
| `decided-values.csv` | hand | monster values with a source other than a measurement (K268): the M1 fit of K267. A decided value stands in front of a measurement, the outdated rule and the filling rule |
| `decided-chances.csv` | hand | chances with a source other than a count of looted boxes: the Skill Book (K236, patch notes), the publisher's lists for the Snowman and Ayaz Ata (patch 17.0.0, forum), Aarvad Essence at 15 % everywhere (K243 (3)), and the quest item slots (`last-run.md` counts them) that keep the 50 % of K172 (`placeholder`) |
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
- **A gold level limit** is written only when the measured range refutes ours; the general rule (none from 31 levels above) is in code.
- **No private data:** the generator refuses a text with an address, a file name or a key.

## How it fits the import

Drop slots are operator rows: a new database gets them from `ro-import copy-drops`, after the migrations. So the copy reads `drop-chances.csv` (built into `ro-import`), and the migration changes a database that was copied before. Both end with the same chances. `npc_stat` rows come from migrations alone, so there the migration is enough. The snapshot in `data/builds/` is only read, to check that a slot exists and gives what the row says. No import writes these columns.

## Migration numbers

Generated migrations use the block **9000 to 9999**. No phase plan uses it, and on a new database they run after every hand-written migration, so the `npc_stat` rows exist. The generator takes the next number that is free here **and on every other local branch**. Run it on the integration branch only: two branches that both run it write the same difference twice. A hand-written migration must not change a value that stands in `monster-values.csv`.

Not merged yet and a wrong input? Delete the new migration, restore this folder from git, run again.
