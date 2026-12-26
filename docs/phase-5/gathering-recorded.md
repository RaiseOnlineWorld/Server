# Gathering nodes in the official recordings (K285, K288)

What the recordings of client 17.0.0 show of the gathering nodes, and how it reaches the database. Tool: `tools/gathering-stats` (export of the recordings, generator of the tracked files and the migration). Tables: [`gathering_point_seen`](../data/tables/gathering_point_seen.md), [`gathering_respawn_measured`](../data/tables/gathering_respawn_measured.md).

## 1. What was read

The recordings of 2026-12-22 (client 2026-12-17), passively, through the readers' lock: every node channel (a dynamic actor of a `NativeObjectBaseActor_C` subclass) with its spawn place and its status tapes (`ObjeStatus`, `TurnItemCurrentCount`, `TurnItemMaxCount`). All 432 node appearances were read; every tape read to its end. The summary holds them as **one recording entry** of 2026-12-22, and the generated migration and `last-run.md` count entries ("1 recording(s)"): `export.py` joins the parts of a recording into one entry and leaves out a recording in which it saw no node. The summary keeps no file names, so it does not say which of these made the four files of that day read here. No recording, address, name or account value is in the repository: the summary (`data/official-values/gathering/recorded-nodes.json`) holds levels, classes, places and seconds from the first node of a recording.

23 node classes were seen: woodcutting (trees, Christmas trees), herbalism (rosehip, wormwood, dill, rose petals, sea moss, sea shell), harvesting (cotton, tomato, carrot, potato, corn, asparagus, onion), quarrying (sandstone), mining (copper), archaeology (excavation sites) and skinning (deer, zebra). No fishing spot.

## 2. The points

The official server moves a node to a random point of its own spawn type at every spawn (`re-gathering.md` section 3). The recordings confirm it without exception:

| Level (17.0.0) | Node appearances | Random points of the level data | Points seen in use | Node templates in the level | In no sphere of a point of its type |
|---|---|---|---|---|---|
| L_Dorion | 407 | 414 | 162 | 393 | 0 |
| L_ProteanKingdomNew | 25 | 607 | 11 | 403 | 0 |
| every other level | not in the recordings | | | | |

All 432 appearances lie within the 10 m sphere of a point of their own spawn type (median 5.3 m, at most 9.8 m). So the level data's points are the official ones; no point is missing. A point no recording showed yet stays in `map_gathering_point` as it is: the level data is its source, and `gathering_point_seen` has no row for it.

## 3. Respawn

A sample is the time from a node's breaking (`ObjeStatus` 2) to its next appearance. The recordings hold none: every broken node was out of view before it came back. What they hold is how long a broken node was still seen away: a lower bound.

| Node class | Lower bound (s) | Level `SpawnTime` (s) |
|---|---|---|
| Lv_1_Agac_1_C (tree) | 10.8 | 600 |
| Skin_Geyik_C (deer) | 95.0 | 800 |
| Toplama_Domates_Lv1_C (tomato) | 354.1 | 600 |
| Skin_Zebra_C (zebra) | 365.0 | 800 and 1200 |

The server takes a class's measured median when one exists, else each node's `SpawnTime` (`ro-content` `read_nodes`); the lower bounds are stored as `guessed` and not used. A recording that stays beside a broken node until it comes back gives the first sample.

## 4. A new recording

```
bash C:/rizeonline/.superpowers/scripts/capture-lock.sh gathering ^
    python tools/gathering-stats/export.py --tool <checkout with tools/drop-tables>/tools/drop-tables --build 2026-12-17 --out <file>
python tools/gathering-stats/generate.py --summary <file>
```

The generator merges nothing by hand: it computes the tracked files from the whole summary and writes one migration with the rows that differ (`--check` says whether files and migrations are in step). Tests: `python -m unittest discover -s tools/gathering-stats`.
