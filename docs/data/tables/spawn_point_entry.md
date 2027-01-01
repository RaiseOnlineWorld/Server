# `content.spawn_point_entry` — what a spawn point spawns: monster or NPC, how many, respawn time with random spread, corpse time, difficulty

Mapping: [`../mapping/spawn_point_entry.toml`](../mapping/spawn_point_entry.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (level value; for spawners with IsLoadDB = true the official server replaces monster, count and times from its own rows (LoadSlotDb, key ZoneID + SlotName), so the row is guessed until observed; rows of actors that do not load (246 spawners with IsLoadDB = false: 235 dungeon slots, 10 Clan Dungeon bosses, the Kaleb arena; 30 event-room actors and 237 towers have no such switch) are verified) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none; seed tool `level_spawner` (spawn_point.md section 7) |
| Rows | seed: 3461 entries (3224 spawner entries + 237 towers) |
| Depends on | spawn_point; 14f content.npc_template and content.npc_server_template |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | SIDSlotAIList elements of 2227 spawners, SpawnSId of 30 event-room actors, SSid of 237 towers | monster, count, times | verified |
| SDK struct | SlotAIInfo {SSid, Count, Name, RegTime, DisappearTime, MaxRegTime}, SpawnMosterSlotInfo in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields and types (int32, float) | verified |
| Blueprint bytecode | BP_NPC_Base LoadMonsterInfo: RespawnTime = MaxRegTime > RegTime ? random(RegTime, MaxRegTime) : RegTime; boss_NPC_Base_Child: delay after death = random(RespawnTime, BossMaxRegTime); GameManeger.LoadSlotSpawn / LoadSlotDb replaces SSid, Count and times when IsLoadDB | meaning, unit, override scope | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| npc_positions.number_npc, regtime; monster_boss_random_spawns.reloadtime | count and respawn seconds | HDKO has no random spread; Rise has RegTime..MaxRegTime | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | — | text | Level package the point stands in, as 14f `content.zone_map.level_path` (`/Game/Maps/Dorion/L_Dorion`) | — | — | no | verified | level package of the actor |
| `slot_object_name` | — | text | Spawn point (with level_path) | — | — | no | verified |  |
| `entry_number` | — | smallint | Position in the Rise list, 0-based; for EgyptionEventSpawner_C continued across its five lists | — | — | no | verified | server: new; list position written by the seed tool |
| `npc_id` | `SSid` | integer | Monster or NPC to spawn: a row of 14f `content.npc_template` or `content.npc_server_template` (checked by the validation command; a database foreign key cannot point to either of two tables) | — | — | no | verified | SlotAIInfo.SSid / SpawnMosterSlotInfo.MonsterId; 3427 of 3461 in MonsterInfoDb, the other 34 are the 10 server-only ids of 14f |
| `count` | `Count` | integer | How many are alive from this entry at the same time (1..20 in the data) | — | — | no | verified | int32; SpawnMosterSlotTask spawns Count actors |
| `difficulty` | — | smallint | Dungeon difficulty of this entry; NULL = every difficulty. Set for dungeonSpawner_C (index = difficulty: SpawnMosterSlotTask compares the index with MMOGameState.DungeonDifficulty) and EgyptionEventSpawner_C | — | EDungeonDifficulty | yes | verified | derived by the seed tool from the list position; server: new column |
| `respawn_time_seconds` | `RegTime` | real | Respawn time after death, seconds. Field monsters: fixed RegTime, or random(RegTime, MaxRegTime) when MaxRegTime is larger. Bosses: RespawnTime = that random value, drawn once, then each death waits random(RespawnTime, MaxRegTime) (double random, not uniform). NULL = no respawn timer (time bosses); a placed tower's is the character's `RespawnTime` (20 s on every tower, guessed as a placed pawn's; Phase 11 BATCH21-M, content 1040), unused since its point never respawns (no slot, `is_map_npc` false) | sec | — | yes | guessed | unit verified (timer seconds); value: IsLoadDB basis |
| `maximum_respawn_time_seconds` | `MaxRegTime` | real | Upper bound of the random respawn time, seconds; 0 or not larger than respawn_time_seconds = fixed time | sec | — | yes | guessed | BP_NPC_Base: random only if MaxRegTime > RegTime |
| `disappear_time_seconds` | `DisappearTime` | real | Seconds the dead body stays (OnDeathDisappearTime); values 5, 6, 10, 60 | sec | — | yes | guessed | BP_NPC_Base |
| `announce_spawn` | — | boolean | true = a shout goes out when it spawns (EShoutTargetInfoType SpecisificMonsterRespawn; ClanSend_SendMonsterSpawnShoutMsg) | — | — | no | guessed | server: new; which monsters shout is not in the client |
| `announce_death` | — | boolean | true = a shout goes out when it dies (EShoutTargetInfoType SpecisificMonsterDeath) | — | — | no | guessed | server: new |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `respawn_time_seconds` | unit verified (timer seconds); value: IsLoadDB basis |
| `maximum_respawn_time_seconds` | BP_NPC_Base: random only if MaxRegTime > RegTime |
| `disappear_time_seconds` | BP_NPC_Base |
| `announce_spawn` | server: new; which monsters shout is not in the client |
| `announce_death` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| Name | yes | editor label copied from the template (`test1`, `test2` in the Kaleb arena); the name comes from the NPC template |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | spawn_point_entry_pkey | (level_path, slot_object_name, entry_number) | unique in the export |
| Foreign key | spawn_point_entry_level_path_fkey | (level_path, slot_object_name) → content.spawn_point ON DELETE RESTRICT |  |
| Check | spawn_point_entry_count_check | count >= 1 | min 1 in the data |
| Check | spawn_point_entry_time_check | respawn_time_seconds, maximum_respawn_time_seconds, disappear_time_seconds each NULL or >= 0 | one row has MaxRegTime 14400 with DisappearTime 320 (Lizardflame): allowed |
| Check | spawn_point_entry_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | spawn_point_entry_npc_id_idx | (npc_id) | N-28 |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One NPC definition, referenced by id (K62) | an entry stores only which npc_id it spawns, how many and when; stats, AI, drops, name and visuals stay in the single 14f definition (npc_template ∪ npc_server_template, drops in 14e by npc_id). The same NPC in another zone, level or event is another entry with the same npc_id, never a copy. IsLoadDB overrides of the official server replace only npc_id, count and times of a slot. Event-only monsters are NPC definitions too and are referenced by id | K62 |
| 2 | Times keep the Rise numbers in seconds | K33; RegTime/MaxRegTime are min/max only when MaxRegTime is larger | BP_NPC_Base |
| 3 | Row status by IsLoadDB | the official server replaces monster, count and times only where IsLoadDB is true | BP LoadSlotDb |
| 4 | Difficulty as a column instead of five lists | dungeonSpawner_C has exactly 5 entries per point (36/36 in Kaleb), one per difficulty | export |
| 5 | npc_id checked by the validation command, not by a foreign key | 14f splits templates into npc_template (imported) and npc_server_template (server-owned) and leaves the foreign key to consumers | 14f npc_server_template.md decision 1 |
| 6 | Summoned helpers and chain spawns are not here | Rise defines them in MonsterInfoDb AgreeHpTurns (132 SpawnMonster, 7 DeadSpawnMonster, e.g. 84101 → 84102 → 84103 → 84104 → 84101; portal 65014 → 24413); owner 14f npc_agree_spawn | monster-info.jsonl |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Official monsters, counts and respawn times of IsLoadDB spawners | Phase 3 | observation |
| 2 | Which monsters shout on spawn and death | Phase 3/7 | official chat observation |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- Sample: `/Game/Maps/DeathValley/L_IsleOfConquest_Revize`/`BossBloodspiller_0` entry 0 = 20105 × 1, 3600..14400 s, corpse 10 s.
