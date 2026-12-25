# Phase-9 static batch 4 (2026-12-24): P9-125 Lunaskar/Protean new quests

Offline (QUEST_MANAGER + quest asset paths, build-17). Closes the P9-125 [A] row (which of the 126 new
17.0.0 quests the Lunaskar/Protean NPCs offer). No player data.

## P9-125 — the new 17.0.0 Lunaskar/Protean quests + their NPCs
The 17.0.0 "new" quests live in the **`*Quest2026`** asset folders, **60 in each kingdom**, and are
**mirrored** (the same quest objects, named identically `Q25_1_ElderTrollsAndTrolls`,
`Q26_1_RawFabricForTheKingdom`, …, through the series, appear once per kingdom):
- **Lunaskar** (`LunaskarQuest2026`, `ZoneBaseNum 2000`), 60 rows — offered by **5 quest-giver NPCs**:
  `81017` (26 quests), `81004` (14), `81016` (11), `81010` (6), `81018` (3).
- **Protean** (`ProteanQuest2026`, `ZoneBaseNum 1000`), 60 rows — offered by **5 quest-giver NPCs**:
  `80019` (26), `80006` (14), `80018` (11), `80012` (6), `80020` (3).
The two kingdoms pair up by role (`81017`↔`80019`, `81004`↔`80006`, `81016`↔`80018`, `81010`↔`80012`,
`81018`↔`80020`): each pair hands out the same 2026 quest set in its own kingdom. ⇒ the ~120 mirrored rows
are the bulk of the "126 new" (the remaining few are in `NarungardDungeon` (34, zone 19000) and
`Sevenfold` (2), not the two kingdoms' quest-givers). (Zone map confirmed from the data: **Lunaskar = base
zone 2000, Protean Kingdom = base zone 1000**; Dorion = 7000, Death Valley = `DeathValleyQuest`.)

So P9-125 is answered from the client quest DB: the Lunaskar/Protean quest NPCs that offer the new 17.0.0
quests are `81004/81010/81016/81017/81018` (Lunaskar) and `80006/80012/80018/80019/80020` (Protean), each
offering the mirrored `Q25…`-series `*Quest2026` set.

---
Rows ticked: P9-125 (full). Evidence: `QUEST_MANAGER.jsonl` + quest `AssetPath` folders (build-17). NPC ids
and quest names are game data; no player/character data, no network addresses, no keys.
