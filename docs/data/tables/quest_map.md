# `content.quest_map` — our quest number and its Rise identities

| Field | Value |
|---|---|
| Kind | registry |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — (registry step, section 4) |
| Rows | written by the registry step: 728 after the first import |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` | asset paths, Name, QuestHash, QuestNation | verified |
| Live RAM rows | `live_ram_QUEST_MANAGER.jsonl` | one more path, only named there | verified |
| User decision | 2026-12-07: "Db de quest mapping tablosu yapılsın …; böylece id olarak saklayabiliriz" | store quests by id, with a mapping | decided |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | — | integer | our quest number; assigned once, never changed, never reused | — | — | no | verified | server: new; written by the registry step (quest_map.md section 4) |
| `quest_path` | `AssetPath` | text | current asset path `<package>.<name>`: the identity in Rise (QUEST_MANAGER.AssetPath) and on the wire (the Quest object) | — | — | no | verified | unique, also without case |
| `name` | `Name` | text | name of the asset in the last build that had it; NULL = never seen as an asset (registration only) | — | — | yes | verified | copy kept for move detection after removal |
| `quest_hash` | `QuestHash` | integer | QuestHash of the asset in the last build that had it; NULL as for name | — | — | yes | verified | copy; game.quest_progress copies it at acceptance |
| `quest_nation` | `QuestNation` | smallint | QuestNation of the asset in the last build that had it; NULL as for name | — | Nation | yes | verified | copy; separates the two nation copies of a quest, which share name and hash |
| `first_build` | — | text | client build in which the id was assigned | — | — | no | verified | server: new; written by the registry step (quest_map.md section 4) |
| `last_seen_build` | — | text | last client build in which the path occurred | — | — | no | verified | server: new; written by the registry step (quest_map.md section 4) |
| `removed_in_build` | — | text | first build without the path; NULL = present. Cleared when the path comes back | — | — | yes | verified | server: new; written by the registry step (quest_map.md section 4) |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_map_pkey` | `(quest_id)` | assigned by the registry step |
| Unique | `quest_map_quest_path_key` | `(quest_path)` | one id per path |
| Unique index | `quest_map_lower_quest_path_key` | `(lower(quest_path))` | paths differing only in case would be the same asset on a case-insensitive file system; none today |
| Index | `quest_map_quest_hash_idx` | `(quest_hash)` | move candidates, hash rule |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Integer `quest_id`, assigned by us | user decision; Rise has no quest number (`quest.md` decision 1) | user |
| 2 | The registration ids are not repeated here | `content.quest_registration` has `quest_id` and its own ids: path, our id, registration ids and hash are joined by one query | — |
| 3 | The path that only QUEST_MANAGER names gets an id too | so that all 671 registrations have a valid key; its name and hash stay NULL | data |
| 4 | Rows are never deleted | an id is never reused; progress of a removed quest keeps its meaning | user |
| 5 | `name`, `quest_hash`, `quest_nation` are copies | needed after the asset is gone (move detection, hash rule); refreshed every import | — |
| 6 | The two registry tables are history, not importable content: they are backed up together with the `game` schema, and the `content` schema must never be dropped and recreated once players exist | a fresh registry would renumber the quests and every `quest_id` in `game` would point to another quest | K50 |
| 7 | Other groups that reference quests by path use the same lookup | `DT_DungeonInfoDB.DungeonQuest` (9 dungeons, 10 references, group 14g) names quest assets by path; its mapping uses `id_map = "content.quest_map"` | pak_mmo_datatables.jsonl |

### Registry step

The quest ids are assigned by a step of `ro-import` that runs before the sync of every table whose mapping has a column with `id_map = "content.quest_map"`. It runs in one transaction and is the only writer of `content.quest_map` and `content.quest_map_former_path`. Kind `registry` and the column key `id_map` are defined in `_format.md` (sections 1 and 5). The tables whose references never block a removal (rule 5) are the tables the import writes itself (every mapping of kind `imported` or `registry` in the mapping directory) and `content.quest_map_former_path`.

**Input**
- P = the paths of the build: object paths of the quest assets (extractor `quest_asset`, part `quest`) and `AssetPath` of every `QUEST_MANAGER` row. Today 728 paths: 727 assets and 1 path that only QUEST_MANAGER names. For asset paths also `Name`, `QuestHash`, `QuestNation`.
- Optional declaration file `data/quest-map/<build>.toml`, written by the operator and committed to git (`data/builds/` is git-ignored and rewritten by the snapshot tool, so the file cannot live there). `ro-import import --build <build>` reads `data/quest-map/<build>.toml` relative to the repository root, the same root as `data/builds/`; a missing file means no declarations. Declarations of older builds are not read again: their effect is stored in the two registry tables.
  ```toml
  [[move]]
  from = "/Game/MMO/Quests/Old/Folder/X.X"
  to = "/Game/MMO/Quests/New/Folder/X.X"

  [[remove]]
  path = "/Game/MMO/Quests/Some/Quest.Quest"
  reason = "removed by the patch of <date>"

  [[new]]
  path = "/Game/MMO/Quests/Former/Path.Path"
  ```

**Rules, in this order**
1. **Declared moves.** `from` is the current path of a row of `quest_map`, removed or not. `to` must be in P and must not be the current path of another row. A former path is allowed as `to` (a quest moving back, or a path taken over by another quest). The row keeps its `quest_id`, gets `quest_path = to` and loses `removed_in_build` (a removed quest that reappears at a new path); `(from, quest_id, build)` is added to `content.quest_map_former_path`. A `from` that is still in P is an error: the old path would stay in the build without a quest number. If both paths really exist (a copy, not a move), the new path is not declared and gets a new id by rule 8. Anything else is an error.
2. **Classify.** New paths N = P without the current paths. Missing paths M = current, not removed paths that are not in P.
3. **A former path comes back undeclared** (element of N that occurs in `quest_map_former_path` and was not the `to` of a move in rule 1): error. The operator declares a move (back to the old quest, or from the quest that should take it), or gives it a new id with `[[new]] path = …`.
4. **Move candidates.** Pairs (m in M, n in N) with equal `name`, `quest_hash` and `quest_nation`. The two nation copies of a quest share name and hash, so the nation is part of the match. Candidates are only reported; nothing is moved without a declaration.
5. **Referenced removals stop the import.** A path in M is referenced when any row of a table that the import does not sync has a foreign key to its `quest_id` in `content.quest_map`: every `game` table, and every `server_owned` or override `content` table (K52). The step finds these tables at run time in `pg_catalog.pg_constraint` (`contype = 'f'` and `confrelid = 'content.quest_map'::regclass`), across all schemas, with `conrelid` and `conkey` giving the referencing table and columns. This also covers multi-column keys and keys without an index; `information_schema` is not used because it hides tables the role does not own or has no privilege on. For each found constraint the step counts rows whose key columns equal the missing `quest_id`; it needs `SELECT` on those tables. `ro-import` runs as the database owner role of the server (the role that runs the migrations; `RO_DB_URL`), which owns both schemas, so it can read every referencing table. Test idea: a test schema with a table that has a two-column foreign key to `content.quest_map` and no index is found, and a row in it blocks the removal. If a referenced path is neither moved (rule 1) nor declared in `[[remove]]`, the step stops with `QuestMapBlocked { path, tables, rows, candidates }`. The operator checks the candidates and declares a move or a removal.
6. **Removal.** Every other path in M gets `removed_in_build` = build. The row is never deleted, so the id is never reused.
7. **Return.** A path in P whose `removed_in_build` is set gets it cleared: the same id again.
8. **New ids.** Paths in N, sorted by UTF-8 byte order, get `max(quest_id) + 1`, `+ 2`, … (1, 2, … when the table is empty). The first import therefore numbers the 728 paths 1 to 728 in byte order; the same build always gives the same ids on an empty database.
9. **Refresh.** For every path in P: `last_seen_build`; for every path in P with an asset also `name`, `quest_hash`, `quest_nation` (a path without asset keeps the copies of the last build that had one). If `quest_hash` of an id changes while `game.quest_progress` rows carry the old hash, the step stops (`QuestHashChanged { quest_id, old, new }`). The copies are updated by the admin command `quest-refresh-hash <quest_id>`, owned by the quest module of the server (Phase 5) and registered in the `ro-admin` command registry (Task 15); it refuses when the new hash would collide in the partial unique index. Until Phase 5 the command does not exist and such a build is not imported (no player data exists before then).
10. **Report.** New ids, removals, returns, moves, candidates, hash changes, remaining quests whose lock quest has no asset in the build (removed, or named only by a registration; the import keeps them, K74), quests whose `is_account_quest` changed, open progress rows of removed quests, and a summary line (paths of the build, new, removed, moved, ids in all). `ro-import import` prints these lines.

**Why this order:** a renamed quest with player progress can never silently get a new id, and an unreferenced one costs nothing when it is treated as removed plus new.

### Conversion on the wire

The wire carries the Quest object, never our id.
- **Inbound** (`AcceptQuest`, `TurnInQuest`, `ServerGiveQuest`, `Server_TeleportQuestSlot`): the NetGUID of the object reference is resolved to its object path with the session's NetGUID table. The path is looked up exactly (case-sensitive) in a map `path → quest_id` built at load time from the rows of `content.quest_map` with `removed_in_build` NULL **that have a `content.quest` row**. Paths without an asset (today id 524, the path of registration 392, with NULL name and hash) are not in the map. An unknown, removed or asset-less path rejects the request.
- **Outbound** (`UpdateAcceptedCompletedQuests`, `ClinetNewAcceptQuest`, `SendClinetUpdateQuestTask`, `Client_GetRandomDynamicQuestRequest`): `quest_id → quest_path`, written as an object reference to that path (export of package and object name, as for every other asset reference). `QuestHash` in `QuestTaskStatus` comes from the progress row.
- Rows of removed quests are not sent: the client could not load the asset. They stay in the table.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | (resolved) Kind `registry` and column key `id_map` are in `_format.md`; the step is implemented in `tools/ro-import/src/registry/quest_map/` (implementation step of Task 14d) | — | — |

## 6. Verification

- **Round trip:** first import of the build 2026-12-04: 728 rows, quest_id 1 = `/Game/MMO/Quests/DeathValleyQuest/Lunaskar/50KillDevelop.50KillDevelop`, quest_id 524 = `/Game/MMO/Quests/Haggard/Kesme/DefeatTrollBeasts.DefeatTrollBeasts` (name NULL); a second import of the same build changes nothing.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value exists in `Nation` (checked against the SDK dump; the enums must be in the catalog before the import test).
- **Registry tests:** first import numbers in byte order; re-import is a no-op; a declared move keeps the id; an undeclared removal of a referenced path stops; a removed path that returns gets its old id.
