# P11-048 — Sigil of Monster Summon (type-18 action 10, action_id 1): no monster list in client data

**Row (was P9-174, G-P3-136):** The monster summon is not built (Task 31): `Sigil of Monster
Summon` (type-18 action 10, `action_id` 1, "summons random boss monsters") names no monster
list in any Rise table; `Mark the Weakling` (action 255) is open. Confirm no monster list is
named in any Rise data table (so it's server-side).

**Build:** 2026-12-23/17.0.1 (offline SQLite game tables + `dump_ram_*`). **Method:** static —
`MAGIC`, `MAGIC_TYPE18`, `ITEMEXT_22`, full-table grep; prior RE
(`re-provoke-magic-type18-action-254.md`). Skill/item ids are game data; no player data, no
live addresses.

## The sigil's rows (client data)

`MAGIC` master — **iNum 30076814 "Sigil of Monster Summon"**: Description **"Summons random
boss monsters."**, `MagicIcon 491345`, `TargetEffect 1702`, `Moral 1`, `ItemGroup 9`,
**`UseItem 800028000`**, `ReCastTime 2.0`, **`Type1 18`**.

`MAGIC_TYPE18` — the matching action row: **`iNum 30076814, skillID 1, skillType 10,
lifreTime 0, radious 0`**. So "type-18 action 10, `action_id` 1" = this single row
(`skillType 10` occurs exactly once in `MAGIC_TYPE18`; `skillID` = the `action_id`). `lifreTime
0, radious 0` ⇒ not an area/duration effect — it is the summon trigger, nothing more.

It is cast by consuming item **800028000** (the sigil item in `ITEMEXT_22`).

## The monster list — absent from every client table (confirmed)

Grepping the sigil's id `30076814` across the whole decrypted DB set returns references **only**
in `MAGIC`, `MAGIC_TYPE18`, and `ITEMEXT_22` (its UseItem) — **no fourth table.** None of those
rows carries:
- a `SpawnAIList` / `SpawnMonsterID` / boss-id array (the `agreeHpTurns` summon modes that other
  monsters use to add minions do **not** appear on this skill — it is a player-cast item skill,
  not a monster AI turn),
- any field naming which bosses are "the random boss monsters".

There is no object-requirement / summon-pool table in the client DB (only `EVENTGIFT_MANAGER` /
`MAGIC_TRIGGER` exist, neither keyed to 30076814 or 800028000). So the pool of "random open-world
bosses" the sigil draws from is **not named anywhere in the shipped client data** — it is
**server-side** (consistent with the open-world boss catalog living in the server config). This
matches `K325`: the sigil stays refused until the king system, then a list of open-world bosses
is chosen server-side and the result goes to the user.

Companion row `Mark the Weakling` (TYPE18 action **255**) is likewise **unassigned** in the
client data — a threat-mark sentinel action with no caster table (`re-provoke-magic-type18-action-254`,
which also tabulates action 254 = `Provoke` taunt). Both 254/255 are a new threat-manipulation
class outside the normal TYPE18 actions 1–10.

## Verdict

**settled** (as a negative, which is the row's ask). **The Sigil of Monster Summon (MAGIC
30076814 / MAGIC_TYPE18 skillType 10 skillID 1, item 800028000) names no monster list in any
Rise client data table** — the "random boss monsters" pool is server-side config. The client
row drives only the cast (consume item 800028000, `TargetEffect 1702`, `ReCastTime 2.0`); the
actual summon + its boss pool is server-authoritative. **needs recording / server config:** the
official boss pool the server summons (and whether it is king-gated). `Mark the Weakling` (255)
has no client caster assignment either — server/WIP.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
