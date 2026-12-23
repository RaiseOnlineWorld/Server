# `content.map_npc_presentation` — what a placed NPC shows beside its state (K238 (3), K248)

Approved 2026-12-23 (K253 (1)). Needed only by client build 2026-12-17: there the server opens a town NPC as a spawned actor, so the client no longer has the values its own level gave the NPC, and the server must send them. Migration `migrations/content/0170_map_npc_presentation.sql`.

| Field | Value |
|---|---|
| Kind | imported |
| Table status | verified |
| Approval | 2026-12-23 (K253 (1)), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor`, part `npc_presentation` (`tools/ro-import/src/extract/level_actor/npc_presentation.rs`): every `NPC_C`; a row only when one value is not the class default |
| Rows | 202 of 394 placed NPCs in build 2026-12-04: 141 with a window, 57 with a description and the tutorial flag, 28 with a nation. Build 2026-12-17: 208 of 403 (147, 58, 28) |

## 1. Sources

| Source | What it gives | Status |
|---|---|---|
| Level export, `data/levels/level-actors.jsonl` | the instance values of each placed NPC | verified |
| Recording of 2026-12-22 (build 2026-12-17), 63 NPC opens | the official server sends window, description and tutorial flag. All 70 recorded values (24 windows, 46 texts with their keys) equal the level export of 2026-12-17 for the same NPC id. The export of 2026-12-04 has the same windows and text but other keys: the new build saved the levels again | observed |
| Inspiration (HDKO, K40) | none | |

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, as `content.map_replicated_actor` | no | verified |
| `actor_name` | `ActorName` | text | actor name in the level | no | verified |
| `window_path` | `NpcWidget` | text | asset path of the window class the NPC opens | yes: none | verified |
| `nation` | `NpcNation` | smallint, enum `Nation` | nation the NPC belongs to | yes: `ALL`, the class default | verified |
| `description_key` | `NpcDescriptionMsg.Key` | text | localization key of the description | yes: no description | verified |
| `description` | `NpcDescriptionMsg.SourceString` | text | source text of the description | yes: no description | verified |
| `is_tutorial` | `isTutorialNpc` | boolean | whether the NPC belongs to the tutorial | no | verified |

Not imported: `GreetingsSound` (the class default on all 394) and `NpcDescriptionEmptyMsg` (empty on all 394; a value stops the import).

## 3. Keys, constraints, indexes

| Object | Definition | Reason |
|---|---|---|
| `map_npc_presentation_pkey` | `(level_path, actor_name)` | one NPC id can stand several times with another key (7109 to 7112) |

## 4. Notes

- The key is the actor name although names changed between the builds (`Atah` is `Atah_0` now): this table and `content.map_replicated_actor` are imported from the same export, so the names agree within a build. The NPC id cannot be the key: several actors share one, with other text keys.
- NPC 62019 (L_Dorion) and 80006 (both Protean levels), recorded as `NPC_C`, are placed in the levels of 2026-12-17. No open question is left.
