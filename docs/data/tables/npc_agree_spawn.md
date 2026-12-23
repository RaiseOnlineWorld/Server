# `content.npc_agree_spawn` — a monster spawned by an agree mode (SpawnAIList)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7), part `npc_agree_spawn` |
| Rows | 144 -> 144 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| MonsterInfoDb (DataTable) | `data/database/monster-info.jsonl` (1104 rows; flattened from `/Game/MMO/Database/MonsterInfoDb`, row struct `MonsterStructe`) | row data | verified |
| Live client | authoritative-source-map 9c: 1104 rows in the running client | row count | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `row_name` | `RowName` | text | MonsterInfoDb row key ("7101", "8325_0"); covers npc_template and npc_template_variant | — | — | no | verified |  |
| `npc_id` | `NpcId` | integer | number of the row key (= npc_template.npc_id for unsuffixed rows) | — | — | no | verified |  |
| `turn_index` | `TurnIndex` | smallint | npc_agree_mode.turn_index | — | — | no | verified |  |
| `mode_index` | `ModeIndex` | smallint | npc_agree_mode.mode_index | — | — | no | verified |  |
| `spawn_index` | `SpawnIndex` | smallint | 0-based index in SpawnAIList | — | — | no | verified |  |
| `lifetime` | `Lifetime` | real | life time of the spawned monster (3600 typical) | unresolved | — | no | verified |  |
| `random_rate` | `RandomPercent` | real | RandomPercent (1000 typical); a real, so no percent name (N-22) | unresolved | — | no | guessed | scale unresolved (1000 = 100 %?) |
| `spawn_monster_count` | `SpawnMonsterCount` | integer | number of monsters | — | — | no | verified |  |
| `spawn_npc_id` | `SpawnMonsterID` | integer | monster spawned (content.npc_template.npc_id; 144/144 resolve) | — | — | no | verified |  |
| `spawn_radius` | `SpawnRadius` | integer | spawn radius (UE units) | — | — | no | verified |  |
| `wait_time` | `WaitTime` | real | WaitTime before the spawn | unresolved | — | no | verified |  |

### 2a. Guessed columns

- `random_rate`: scale unresolved (1000 = 100 %?)

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `TringerNotityfFx, TringerNotityfNiagra` | effect assets, client presentation |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_agree_spawn_pkey` | (row_name, turn_index, mode_index, spawn_index) | 144 distinct |
| Foreign key | `none on row_name` | would point to npc_template or npc_template_variant | a column cannot reference two tables; all 1104 row names exist in one of them (test) |
| Foreign key | `npc_agree_spawn_spawn_npc_id_fkey` | -> content.npc_template(npc_id) ON DELETE RESTRICT | 144/144 resolve |
| Index | `npc_agree_spawn_spawn_npc_id_fk_idx` | (spawn_npc_id) | covering index of the foreign key (K109; content 0015) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Summons belong to the template row (K62) | keyed by the MonsterInfoDb row; the summoned monster is referenced by npc_id, not copied | data / SDK |
| 2 | Owned by 14f, not 14h | it is part of the monster template (a boss calls helpers), not a spawn definition of a zone; 14h is told | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Scale of RandomPercent (1000) | boss AI | client code |

## 6. Verification

- **Parity:** source rows = DB rows (144 -> 144); `ro-import report` diff 0.
- **Sample row:** row_name "11001", 0/0/0: spawn_npc_id 12002, spawn_monster_count 1, spawn_radius 1000, lifetime 3600.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
