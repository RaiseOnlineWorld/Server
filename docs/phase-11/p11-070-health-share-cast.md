# P11-070 (P9-576): does a 0.5 to 0.1 casting row cast above 50 %?

Sweep C, 2026-12-29. Source: the official recording of 2026-12-26 (`official-session-20261226-021003`, the easy Land of
Despair, build 2026-12-23) read with `tools/monster-stats` (`recording.py`: the monster's UDP skill calls, its health from
the recording player's hits) through `.superpowers/scripts/capture-lock.sh`; the casting rows from `monster-info.jsonl`
of the build snapshot `data/builds/2026-12-23`. Only times and percentages are kept.

## The question

The Snowman (62002) cast 4 of its 62 casts outside its row's share 0.9 to 0.1 (twice at 95 % with the first damage,
twice at 5 %). Two general rules fit that: (a) the share is not asked at all, any damage starts the row; (b) the share
starts the row's clock, which then fires on its waits whatever the health. They differ for the 78 casting rows whose
share is 0.5 to 0.1 (most bosses). Our server keeps the row as it stands (`HealthWindow::holds`, both ends included,
registered as guessed).

## The fight

The Lizard Dragon 91033 (the final boss of the easy Land of Despair, 46,085 HP) has three casting rows:

| Row | Trigger | Share | Waits |
|---|---|---|---|
| 29951056 `CenterRegionSkill` | random time | none | 40 to 120 s |
| 29951055 `CenterRegionSkill` | `HPTringer` | `MinHpPercent` 0.1 to `HpPercent` 0.5 | first wait 0, then 25 to 50 s |
| 29951054 `FlaySkill` (debuff mode) | time | none | range 3000, 3 to 5 s |

The recording player killed it alone in 22 s (times from the session's TCP login):

| s | What |
|---|---|
| 565.5 / 566.0 | animation call, then `AIFlyAtack` 29951054: the time row, before any damage (full health) |
| 569.1 | first hit: 95.0 % |
| 569.1 to 577.3 | 13 hits, 95.0 % down to 54.3 %: no call of 29951055 |
| 577.4 | 49.2 %: the health falls below 50 % |
| 578.1 | 44.2 % |
| 578.8 | `MultiCastAgreeAlanSkill` 29951055 (last health 44.2 %), 1.4 s after the fall below 50 % |
| 579 to 587.7 | down to 0 %; no further cast (its next wait is 25 to 50 s) |

Under (a) the row would have cast at or soon after the first hit: the Snowman's first cast came 0 to 2.9 s after its first
health loss in 13 of 15 fights, and this row has no first wait. It did not cast in the 8.3 s between 95 % and 50 %, and
cast one step (about 1.4 s, the action step seen on the Snowman) after entering its share. So **(a) is ruled out for this
row; the upper end of the share holds** (one fight). The Necromancer 60014 of the Isle of Conquest (row 29951159, 0.9 to
0.1) fits too: its 8 recorded casts of 2026-12-25 lie between 58 % and 88 % (`docs/phase-9/k357-data/k357-monster-skills.csv`).

## Result

Partly answered. The row as our server reads it (`HealthWindow::holds`) is supported at the upper end; no code changes.
The register row (`docs/phase-3/guessed-values.md`, the health share) carries the observation; the lower end stays
guessed, because (b) and the row as it stands differ only below 10 %: the Snowman's two casts at 5 % came 8 to 11 s after
a cast at 60 to 70 %.

## What still settles it

A recorded fight in which a monster with a 0.5 to 0.1 row stays some seconds below 10 % after a cast inside its share
(most bosses; let it live at low health, for example by stopping the attack at about 8 %): a cast below 10 % proves (b),
none proves the row as it stands. For `NEXT-RECORDING.md` (P11-070).
