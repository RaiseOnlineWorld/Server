# P9-123: what the level says about Narun Tower's floor 20 (static, 2026-12-29)

Source: the level export v11 of build 2026-12-23 (`data/levels/level-actors.jsonl`, `L_NarunTower.umap`), positions
from each actor's root component (`RelativeLocation`, cm). No recording, no live client.

## The floors

The tower's 20 floors lie side by side on one plane, each around its start point (`PlayerTown_C` `Floor2` to
`Floor20`, `LvlMin` 30 to 65, `LvlMax` 70; floor 1 is the zone's start, `HumanTown` / `KarusTown`, `LevelNumber`
19000). The start of floor 20 stands at about (855 774, 604 487, 140).

## The two boss points stand on floor 20

`L_NarunTower` places two `bossPoint_C` actors, `BossPointNarunTower` at (855 913, 610 331, -13) and
`BossPointNarunTower2` at (854 682, 610 331, -13), each with `Radius` 500. Both lie about 58 m from floor 20's start
and far from every other floor's, so the boss of the tower, if one comes, comes on floor 20. No other floor has a boss
point.

Floor 20 also holds three spawner slots `Devourer1` to `Devourer3` (`IsLoadDB` true, `Radius` 2500, zone 19000), seeded
by content 0922. Their monster is Devourer 30022 of `monster-info` (rank 0: no boss).

## What stays open

- Which monster the official server brings to the two boss points, when, and how often: the level holds only the
  points; the boss table is server data. Our content seeds no row for these two points, so nothing spawns there.
- The 18 monsters' values (K400 fit, guessed) and the floor gates (content 0914 and earlier, guessed where the register
  says so).

Both need the recording of step 23 (`.superpowers/sdd/plans/RECORDING-PART2.md`).
