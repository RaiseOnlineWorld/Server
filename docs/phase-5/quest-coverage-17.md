# The quests of client 17.0.0 on our server

Build 2026-12-17: its quest packages, `QUEST_MANAGER` and levels, compared quest by quest with the scripts of
`scripts/lua/quests-2026-12-17`, the served zones and every source of an item (Phase 5 Task 19). Build 2026-12-04 has
its own page, [quest-coverage.md](quest-coverage.md).

| File | Content |
|---|---|
| [quest-coverage-17.csv](quest-coverage-17.csv) | one row per quest: key, zone, state, reason, script file, script kind |
| [quest-item-chances-17.csv](quest-item-chances-17.csv) | the drop slots of this build's lists that give an item a playable quest needs and only monsters give, as rows of `data/official-values/decided-chances.csv` (K239 (2)), with a last column `change` against that file |

Both are written by `python tools/quest-scripts/coverage.py` (`--check` writes nothing and fails on a difference);
do not edit them by hand. The heavy test `ro-server::all_quests_17` imports the same snapshot and refuses every row
whose zone, state or script its own content says otherwise.

## 1. The states

| State | Count | Meaning |
|---|---:|---|
| playable | 427 | offered, and its NPC, targets, items and areas are in a served zone |
| not offered | 414 | no NPC and no wheel offers it: 273 have only disabled registrations, 98 none (K219 (3)); 33 sponsor quests (K230 (2), K236 (2)) and the ten New Year quests of Dorion (K271: until Phase 7 Task 6) are switched off by us |
| waits for a zone | 9 | its monsters or items are only in Darkness Cavern or the clan dungeon (Phase 7 Task 11: the two elite quests, *Collecting Materials I*, the four *Sweeping* quests of level 85), or it needs Sevenfold 7500 (Phase 7 Task 6: the two Christmas quests of Ayaz Ata) |
| waits for its event NPC | 3 | the Ramadan quests of NPC 8325 (K219 (4)) |
| not possible | 0 | |

Served zones: Protean 1000, Lunaskar 2000, Haddar 3000, Arden Valley 3500, Hagard 4000, Narungard 5000, Death
Valley 6000, Dorion 7000 and Narun Tower 19000, the nation zones with their renewed levels (content 0171). Every quest
has exactly one script, and every script is the plain `quest.simple`.

## 2. What changed against 2026-12-04

- **Known difference to the official server (K271):** the official data disables all 34 quests of Narun Tower; on our
  server they stay offered. `quest_decisions.rs` writes a switch row that is on for every disabled start registration
  of zone 19000 (`SWITCHED_ON_ZONES`), and their rows in the table say so. If needed they are closed again by removing
  the zone from that list (and the rows from `content.quest_offer_switch`). All 34 are playable.

- **The official server switched off 170 quests and on ten.** Off: the old lines of Lunaskar and Protean (124; their
  new lines of 2026 replace them), all 34 quests of Narun Tower, and twelve of Haddar and Hagard. On: the ten New Year
  quests of Santa 62019 in Dorion. The 126 new quests have registrations: 92 are on, 34 off (17 of each new line).
- **All 120 new quests of Lunaskar and Protean that are on can be played**: their NPC and monsters stand in the
  renewed level, and every item they ask for drops from a monster there or comes from a node.
- **The New Year quests stay off until Phase 7 Task 6** (K271, `quest_decisions.rs`): the Snowman (650005200) that each
  of them asks for has no source in this build, neither a drop list nor a shop, chest or recipe. The official server
  must give it through its event.
- **Hexcaller 70037 is a new monster** of both renewed castle maps, and the two new quests `RepeatableIT` of Haddar and
  Hagard ask for it. It had no `npc_stat` row and would not have spawned: content 0173 of the build
  (`migrations/build-2026-12-17/content`) gives it the row of the fill rule at level 74, all guessed.
- **Its drop list** holds Ancient writings and Devil whip, which two playable quests need: the two `new` rows of the
  item file. `decided-chances.csv` cannot take them yet, because it is checked against the lists of 2026-12-04, where
  Hexcaller has none; they go in when that file itself follows the lists of 2026-12-17 (K266 (3), P4-C1). Until then
  Hexcaller's two slots get no chance on a database of this build, and the two quests take their items from the
  monsters that drop them in both builds (70008, and 60018 for the whip). 57 rows stand in the same slot in both
  builds. **18 moved** (`change` = `moved from slot N`): the Narun quest items of the 18 Narun Tower monsters. Their
  chances follow them: `tools/drop-list-chances/generate.py` re-keys the rows of `decided-chances.csv` and
  `drop-chances.csv` to the slots of 2026-12-17 (K266 (3)) and writes
  `data/official-values/build-2026-12-17/drop-chances.csv`, which the drop copy reads on a database of this build,
  so the 18 slots hold their 50 % placeholder (K239 (2)) and the four Narun Tower collect quests have a source. A slot
  the copy gives no chance (stored 0 or NULL) is no source for the heavy tests (`DropSlotDef::can_fire`), so a lost
  re-keying would show there as a quest that cannot be finished (P9-354).
- A target of *Sweeping Mythical Creatures* of Hagard, 900554, exists in neither build (probably a typo of 90054 in
  the official data); the task has three other targets.

## 3. How the reading is done

`coverage.py` follows the rules of the heavy tests (`crates/ro-server/tests/all_quests/verdict.rs`, `sources.rs`):
a start registration is active with status 1 for every server; our switch rows take one away; a giver or a delivery's
receiver must stand in the level of its zone; a kill target must stand in a spawner of a served level and have a
combat-ready `npc_stat` row (the hand-written migrations, read as `tools/capture-content/base.py` reads them); a
quest area must be in a served level; a bring item needs a source: a drop list (with its groups) of a monster that
spawns, a shop list, a node or a fishing spot of a served level, the reward of a quest that can be finished, a chest
of an item that has a source, or a recipe of such items. A quest behind one that cannot be finished cannot be
finished either. Coarser than the server: a shop counts when any selling list has the item, a recipe when the build
has it; the test with the database checks both exactly.
