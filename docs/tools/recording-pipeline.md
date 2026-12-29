# tools/recording-pipeline

One command for a new recording of the official server: what it holds, what it changes in our values, what is unknown, what is still missing.

```
python tools/recording-pipeline/new_recording.py                 everything that is not read yet
python tools/recording-pipeline/new_recording.py <file> [...]    only these recordings
python -m unittest discover -s tools/recording-pipeline
```

It takes `capture-lock.sh` itself, once, for everything that touches a recording; with nothing new it needs no lock. Start it again after every new file: what was read is cached by content.

| Step | Tool | Result in `tools/recording-pipeline/out/` |
|---|---|---|
| Drops, gold, exp, level limits | `tools/drop-tables` | `drops/` (with the Turkish `index.html`) |
| Unknown messages, clients from 2026-12-17 on | `tools/capture-inventory` | `tally/`, named in the summary |
| Monster values, skills, coverage | `tools/monster-stats` | `coverage.csv`, `monster-skills.csv`, `monsters-seen.csv`, `monster-behaviour.csv` |
| Input of the generator | `tools/capture-content` | `for-generator/` |
| Measured attack and defence against the filling rule (K245 (4)) | `rule_check.py` | `rule-check.csv` |
| Summary for the user, Turkish | `summary.py` | `ozet.md`, also printed |

Then, on the integration branch only:

```
python tools/capture-content/generate.py --chances out/for-generator/proposed-chances.csv --exp-gold out/for-generator/proposed-exp-gold.csv --monsters out/for-generator/monster-values.csv out/for-generator/proposed-level-limits.csv
```

and, last, the K400 calibration, which refits every monster value and drop chance nobody measured from all the
measurements and writes one migration ([monster-calibration.md](monster-calibration.md)):

```
python tools/monster-calibration/calibrate.py
```

## Rules

- **Nothing is written to a database, and no migration is made here.** The summary shows what the generator would change (`generate.plan`), compared with the tracked files of `--root`.
- **A recording that is still being written:** a file that another program holds open is left out and named. Of a ring (`dumpcap -b`) the whole files are read and the open one follows with the next run.
- **Holes:** the next file of one ring (number + 1) continues without a gap. A recorder that was started again begins at 00001: a gap. Boxes and fights across a gap count as unknown.
- **Copies** (`official-drop-backup-*`, `*-MERGED.*`) are left out, the same session in two files counts once.
- **Messages** are compared only for recordings without a session of our own server.
- **Boss and elite** in `rule-check.csv`: boss = final boss of one of our spawn points, elite = `npc_rank` 255 otherwise (`guessed` names). The file decides nothing; a multiplier is the user's decision.
- One recording at a time, one process, low priority, streaming.
