# `game.character_collection_race_kill_counter` — collection race progress of a character: kills per monster and party size

Mapping: `docs/data/mapping/character_collection_race_kill_counter.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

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
| SDK struct | `CollectionRacePlusKillCounter` in `CollectionRacePlusCurrentStatus.{Warrior,Rogue,Mage,Priest}KillCounters` | all columns | verified |

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint |  | — | — | no | verified |  |
| `event_serial` | — | integer |  | — | — | no | verified |  |
| `character_class` | — | smallint | which of the four class arrays the counter is in (WarriorKillCounters = 0 .. PriestKillCounters = 3) | — | CharacterClass | no | verified |  |
| `rule_id` | `KillId` | integer | rule of the scenario (CollectionRacePlusKillRule.KillId) | — | — | no | verified |  |
| `npc_id` | `Ssid` | integer | monster to kill (KillTarget.Ssid); the same Rise SSid that 14h spawn_point_entry maps to npc_id; checked against content.npc_template and content.npc_server_template (14f) | — | — | no | verified |  |
| `solo_count` | `Solo` | integer | kills made alone | — | — | no | verified |  |
| `party2_count` | `Party2` | integer | kills made in a party of 2 | — | — | no | verified |  |
| `party3_count` | `Party3` | integer |  | — | — | no | verified |  |
| `party4_count` | `Party4` | integer |  | — | — | no | verified |  |
| `party5_count` | `Party5` | integer |  | — | — | no | verified |  |
| `party6_count` | `Party6` | integer |  | — | — | no | verified |  |
| `party7_count` | `Party7` | integer |  | — | — | no | verified |  |
| `party8_count` | `Party8` | integer |  | — | — | no | verified |  |

### 2a. Guessed columns

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_collection_race_kill_counter_pkey` | `(character_id, event_serial, character_class, rule_id, npc_id)` | one counter per rule and target |
| Foreign key | `character_collection_race_kill_counter_character_id_fkey` | `(character_id, event_serial)` -> `game.character_collection_race` ON DELETE RESTRICT | |
| Check | `character_collection_race_kill_counter_count_check` | all counts `>= 0` | |
| Checked reference | none (no database key) | `npc_id` -> `content.npc_template(npc_id)` or `content.npc_server_template(npc_id)` (14f); `[[reference]]` with `expected_violations = 0` | |

The foreign key name is shortened from `character_collection_race_kill_counter_character_id_event_serial_fkey`, which exceeds the PostgreSQL identifier limit of 63 bytes.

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
