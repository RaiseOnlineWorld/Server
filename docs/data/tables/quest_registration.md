# `content.quest_registration` — which NPC starts or ends which quest

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (plain JSONL) |
| Rows | 671 → 671 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `data/sqlite-extracted/signature_scan/sqlite_master_game_db.sql`: `QUEST_MANAGER` | 8 columns, primary key `ID` | verified |
| Live RAM rows | `dump_ram_QUEST_MANAGER.jsonl` (671 rows, 8 keys) | row data | verified |
| SDK struct | `QUEST_MANAGER` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | same 8 fields | verified |
| Live client | `data/quests/live_npc_quest_registrations.jsonl` (31 NPCs) | check: start and end quests of all 31 NPCs equal the active rows | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

`quests_joined.jsonl` repeats these rows with the prefix `qm_`; it is not read (see `quest.md` section 4).

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_registration_id` | `ID` | integer | identity of the registration row. **Not** a quest number: 41 quests have two rows, 98 have none | — | — | no | verified | schema INTEGER PRIMARY KEY |
| `server_id` | `ServerID` | text | game server the row applies to: `0` = all, otherwise one number or a comma-separated list | — | — | no | verified | client code 0x14573CB00 splits at the comma, so text and not a number |
| `zone_base_id` | `ZoneBaseNum` | integer | zone family, compared with zone / 1000 * 1000 of the NPC; 0 = any zone | — | — | no | verified | client code 0x14573CB00; not a zone_id |
| `npc_id` | `NpcID` | integer | NPC that offers (quest_type 1) or finishes (2) the quest; 0 = no NPC (wheel) | — | — | no | verified | client code 0x14573CB00 |
| `nation` | `Nation` | integer | nation whose disabled list gets a row with status 0 (0 = both). Who may take a quest is decided by content.quest.quest_nation | — | Nation | no | verified | schema INTEGER; riseonlinepoc docs/sqlite-ram-extraction.md |
| `quest_type` | `Type` | integer | 1 start, 2 end (turn-in), 10 dynamic wheel solo, 11 dynamic wheel party, 12 collection race (no rows) | — | — | no | verified | enum unresolved: no SDK enum; values from client code 0x14573CB00 |
| `quest_id` | `AssetPath` | integer | the quest; foreign key to content.quest_map, which resolves 671 of 671 rows because the registry also numbers the one path without asset (ID 392). content.quest has 670 of them | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `status` | `Status` | integer | 1 active, 0 disabled | — | — | no | verified | schema INTEGER DEFAULT 0, not declared as a flag (N-11) |

### 2a. Guessed columns

none

### 2b. Source columns not imported

| Source column | In the source rows | In schema / struct | Reason |
|---|---|---|---|
| `_containers` | yes | no | added by the RAM reader; computable from three other columns (section 4) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_registration_pkey` | `(quest_registration_id)` | declared in the schema; 671 distinct values |
| Foreign key | `quest_registration_quest_id_fkey` | `quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | 671 of 671 resolve. A key to content.quest would fail once: ID 392 (disabled) names `Haggard/Kesme/DefeatTrollBeasts`, which is not in the paks; the registry gives that path an id without a quest row |
| Foreign key | none on `npc_id`; checked reference to `content.npc_template` | — | 40 rows hold 0 (wheel rows without an NPC), which a key cannot express without changing the value; all 631 others exist in `monster-info.jsonl` |
| Index | `quest_registration_npc_id_idx` | `(npc_id)` | quests of an NPC |
| Index | `quest_registration_quest_id_idx` | `(quest_id)` | registrations of a quest |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table next to `content.quest` | 41 quests have two rows: 32 a start and an end NPC, 9 two start NPCs; 98 quests have none. The columns describe the link, not the quest | data |
| 2 | Name `quest_registration` | the SDK calls the same thing `NpcQuestRegistration`; wheel rows have no NPC, so not `npc_quest` | SDK |
| 3 | `_containers` is ignored and gets no table and no extractor | see below | data |
| 4 | `server_id` stays text | the client also accepts a list such as `1,2` | 0x14573CB00 |
| 5 | Disabled rows are imported | the client refuses a disabled quest at turn-in as well (`QuestHasBeenDisabled`) | 0x1455E7060 |

### The seven containers

(Since 2026-12-22 the rows come from `ro-ramtables`, whose file has no `_containers`. What follows describes the older file of the prototype, `live_ram_QUEST_MANAGER.jsonl`.)

The plan expected lists of required items, kills or rewards in `_containers`. They are not. Each entry is a plain text label that names the client variable in which the RAM reader found the row. The seven files `live_ram_QUEST_MANAGER_<LABEL>.jsonl` contain the same rows again, without any additional value.

| Label | Rows | Rule |
|---|---|---|
| `START` | 485 | status 1, type 1 |
| `END` | 18 | status 1, type 2 |
| `WHEEL_SOLO` | 20 | status 1, type 10 |
| `WHEEL_PARTY` | 20 | status 1, type 11 |
| `COLLECTION_RACE` | 0 | status 1, type 12 |
| `DISABLED_LUNASKAR` | 105 | status 0, nation 0 or 1 |
| `DISABLED_PROTEAN` | 94 | status 0, nation 0 or 2 |

The rule reproduces `_containers` in 671 of 671 rows, and each of the seven files equals the rows with its label. Order has no meaning. The merged file `live_ram_QUEST_MANAGER.jsonl` is in ID order; the seven container files are in the order of the client's SELECT (ServerID, ZoneBaseNum, NpcID, Type), checked for all of them. The extractor `quest_list` planned in `_format.md` section 4 is therefore not needed. The real lists are in the pak assets and are read by `quest_asset`.

### Zones

`zone_base_id` and the display name in the asset agree: 1000 Protean Kingdom, 2000 Lunaskar Kingdom, 3000 Haddar Castle, 4000 Hagard Castle, 5000 Castle Defence War, 6000 Death Valley, 7000 Dorion (or `0`), 19000 Narun Dungeons. 42 rows have 0 (40 wheel rows, 2 Christmas quests). No source with numeric zone ids exists to check them against; group 14f can use this list.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | RAM has only rows of types 1, 2, 10, 11 and 12; the client drops others while loading. IDs reach 1704, 671 exist. Are there other rows in the original table? | nothing known | only with the decrypted pak database |
| 2 | Server numbers: `server_id` 1 is used in 8 disabled rows whose assets are called `...Aarvard`. Is our server 0 or 1? | nothing while the rows are disabled | server list, group 14a/14f |

## 6. Verification

- **Parity:** 671 source rows = 671 DB rows; `ro-import report` diff 0.
- **Sample row:** `quest_registration_id` = 11: server_id `0`, zone_base_id 7000, npc_id 7102, nation 2, quest_type 2, status 1, quest_id = id of `/Game/MMO/Quests/DorionRework/ProteanChats/ChampionsAscent.ChampionsAscent`.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value exists in `Nation` (checked against the SDK dump; the enums must be in the catalog before the import test).
- **Container rule:** the group test recomputes `_containers` from status, nation and quest_type for all rows.
