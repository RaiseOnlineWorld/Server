# `content.npc_server_template` — NPC/monster ids that exist only on the server (event crystals, towers, PvP actors); not in the client MonsterInfoDb

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | guessed: ids verified (EvennRoomActorSpawner_C.SpawnSId), class guessed (column actor_class_path, 2a) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned) |
| Rows | seed: 10 ids from the level event spawners (14h) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | EvennRoomActorSpawner_C.SpawnSId and ObjeType in event levels (level export) | ids (verified); class through the EventObjeType display names (guessed) | verified / guessed |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `npc_id` | — | integer | server-only NPC id (never equal to a content.npc_template.npc_id; test) | — | — | no | verified |  |
| `actor_class_path` | — | text | Blueprint class the server spawns | — | — | no | guessed | the spawner's EventObjeType display name (BuyukKristal, TeamAKristal, TeamBKristal, TeamAKule, TeamBKule) matched to the classes the spawner Blueprint imports; the spawn graph is not decoded. 4311 has ObjeType 2 (TeamAKristal) in 1 of its 5 spawners (L_KalebDungeon) |
| `name` | — | text | name as sent to the client (observed), NULL until seen | — | — | yes | verified |  |
| `row_status` | — | text | observed / verified / guessed | — | — | no | verified |  |
| `row_basis` | — | text | evidence (level actor, capture) | — | — | no | verified |  |

### 2a. Guessed columns

- `actor_class_path`: the spawner's EventObjeType display name matched to the classes the spawner Blueprint imports; the spawn graph is not decoded

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_server_template_pkey` | (npc_id) | 10 ids |
| Check (test) | `-` | npc_id not in content.npc_template | ids must stay disjoint |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One NPC definition (K62, user rule) | the same NPC used in different zones, maps or events never duplicates its drops or properties: spawns (14h), events, zones, POIs, quests (14d) and drops (14e) reference the one definition by npc_id (npc_template or npc_server_template); no table of this design holds per-zone copies of stats, AI or drops | data / SDK |
| 2 | Separate server-owned table | npc_template is imported and synced from MonsterInfoDb; ids not in the client would be deleted by the sync (R-DATA-4). Foreign keys that may point to either table are a decision for 14h (two nullable columns or no FK) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Names, stats and behaviour of the event actors | events (Phase 7) | observation |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** npc_id 4311: class Buyuk_Kristal_C.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
