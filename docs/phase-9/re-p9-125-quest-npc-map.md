# P9-125 — which quests the Lunaskar / Protean NPCs offer (2026-12-25)

Step 15. RESOLVED statically from the quest assets — each quest carries its giver NPC in **`OwnerNpcName`**.
No recording needed. Script: `tools/parse_quest_npc_map.py` (reusable). No player data (NPC/quest names are
game data).

## Method
`cue4parse-export export "Quests/Lunaskar"` (and Protean) dumps each quest's properties: `Name`,
**`OwnerNpcName`** (the giver), `OtherNpc`/`OtherNpcName` (target), `MinLevel/MaxLevel`, `QuestZones`,
`QuestNation`, `exp`, `QuestHash`. Filtering to the `NewQuest/` directory (the 17.0.0 additions) and grouping
by `OwnerNpcName` gives the NPC→quest map. (Each quest name appears twice — the Chat/ + Kesme/ asset pair — so
126 Lunaskar entries = 63 unique new quests.)

## Lunaskar — 126 NewQuest entries (63 unique), 10 giver NPCs
| NPC | unique quests | sample |
|---|---|---|
| **Zurock** | 15 | Cleaning Up The Road/Shore, Croco Threat, Daily Challenge, Hell Hounds, Sweeping Trolls… |
| **Ulreg** | 14 | A Ring With Power, Barbarians Of Exile, Cleansing The Forest, Don't Get Poisoned… |
| **Grasha** | 12 | Clanguards Among Us, Deadly Saboteurs, Into The Beast's Lair… |
| **Khal** | 6 | Assisting To Eliminate Orcs, Battle Brawlers, Collecting Orc Tokens… |
| **Atah** | 6 | Eye For Eye, Guardians Of Matta, Saber-toothed Cats… |
| **Chaka** | 2 | Greedy Goblins, Shining Gold |
| **Nambra** | 2 | Old Lads II, True Mythic Sash |
| **Nakhaz** | 2 | Pigs Gone Mad, We're Having A Feast! |
| **Theron** | 1 | For The Peace Of The Kingdom! |
| **Vartan** | 1 | Voices In The Night |

**Registration correction (Phase-5 test-writer cross-check):** the server **registration**, not the asset's
`OwnerNpcName`, is authoritative for the giver. For **122 of 124** new quests they agree; the two exceptions are
**Captain Awaits** and **Harpy Hunt** — Lunaskar quests whose assets still name the *Protean* NPCs **Adamar
(80012)** / **Shael (80019)**, but whose registrations give **Khal (81010)** and **Grasha (81017)**. So Adamar
and Shael are **not** Lunaskar givers (Captain Awaits → Khal, Harpy Hunt → Grasha), leaving **10** Lunaskar
givers. Lunaskar **DailyChallenge has no registration** (not a live quest). Use the registration, not the stale
`OwnerNpcName`, for these two.

## Protean — 124 NewQuest entries (62 unique), 10 giver NPCs
| NPC | quests | sample |
|---|---|---|
| **Iceheart Harok** | ~14 | Barbarians Of Exile, Cleansing The Forest, Don't Get Poisoned… |
| **Ozra** | ~14 | Cleaning Up The Road/Shore, Croco Threat… |
| **Shael** | ~13 | Clanguards Among Us, Deadly Saboteurs, Harpy Hunt… |
| **Adamar** | ~7 | Assisting To Eliminate Orcs, Battle Brawlers, Captain Awaits… |
| **Alec** | ~6 | Eye For Eye, Guardians Of Matta, Saber-toothed Cats… |
| **Duarte** | 2 | Greedy Goblins, Shining Gold |
| **Arcaena** | 2 | Old Lads II, True Mythic Sash |
| **Lexia** | 2 | Pigs Gone Mad, We're Having A Feast! |
| **Captain Leonar** | 1 | For The Peace Of The Kingdom! |
| **Darmus** | 1 | Voices In The Night |

⇒ **P9-125 answered:** the giver NPC of every new 17.0.0 Lunaskar/Protean quest is in the quest asset's
`OwnerNpcName`; the two kingdoms mirror the same quest set under different NPC names (e.g. Lunaskar Zurock ↔
Protean Ozra for the clean-up chain; Ulreg ↔ Iceheart Harok; Grasha ↔ Shael). Run
`tools/parse_quest_npc_map.py <export.jsonl> --new-only` for the complete per-NPC quest list. No recording
needed.

---
Row answered: P9-125 — new-quest giver NPCs = quest `OwnerNpcName` (server registration authoritative; 122/124
match, Captain Awaits→Khal / Harpy Hunt→Grasha are the 2 asset mis-names); Lunaskar 10 NPCs (Zurock/Ulreg/Grasha…),
Protean 10 NPCs (Iceheart Harok/Ozra/Shael…); full list via `tools/parse_quest_npc_map.py`. Evidence: quest
assets (`Content/MMO/Quests/{Lunaskar,Protean}Quest/NewQuest/`, cue4parse export). Game data only; no player
data, no network addresses, no keys.
