# `game.character_collection_race_gather_counter` — collection race progress of a character: gathered objects

Mapping: `docs/data/mapping/character_collection_race_gather_counter.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K67) |
| Extractor | none (not imported) |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `CollectionRacePlusGatherCounter` in `CollectionRacePlusCurrentStatus.{Warrior,Rogue,Mage,Priest}GatherCounters` | all columns | verified |

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint |  | — | — | no | verified |  |
| `event_serial` | — | integer |  | — | — | no | verified |  |
| `character_class` | — | smallint | class array of the counter | — | CharacterClass | no | verified |  |
| `rule_id` | `KillId` | integer |  | — | — | no | verified |  |
| `gathering_object_id` | `ObjectId` | integer | gatherable object (DT_GatheringObjectInfo ID, table owned by 14i) | — | — | no | verified |  |
| `gathered_count` | `Count` | integer |  | — | — | no | verified |  |

### 2a. Guessed columns

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_collection_race_gather_counter_pkey` | `(character_id, event_serial, character_class, rule_id, gathering_object_id)` | one counter per rule and target |
| Foreign key | `character_collection_race_gather_counter_character_id_fkey` | `(character_id, event_serial)` -> `game.character_collection_race` ON DELETE RESTRICT | |
| Check | `character_collection_race_gather_counter_count_check` | all counts `>= 0` | |
| Checked reference | none (no database key) | `gathering_object_id` -> `content.gathering_object(gathering_object_id)` (14i); `[[reference]]` with `expected_violations = 0` | pending until 14i merges |

The foreign key name is shortened from `character_collection_race_gather_counter_character_id_event_serial_fkey`, which exceeds the PostgreSQL identifier limit of 63 bytes.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The four class arrays of the Rise struct become one column `character_class` (CharacterClass value of the array). | evidence above | SDK, RPC list |
| 2 | The server increments counters itself on kills, gathering or fishing; the client sends no counter values (no RPC carries them). | evidence above | SDK, RPC list |

**Logout, crash, misuse:** Saved with the character (write-behind, spec 11.4); a crash loses at most the unsaved increments since the last save, like other progress.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Constraints:** a second grant or completion for the same key is rejected by the primary key or check.
