# `content.map_gate_destination` — destination offered by a gate (GateListName); the destination row is in DT_TeleportGateInfoDB (14g)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | verified |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor` (specified in `map_start_point.md` section 7), part `gate_destination` |
| Rows | 140 -> 140 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client levels | 35 `.umap` levels in the client paks, exported read-only with CUE4Parse; proposed snapshot file `data/levels/level-actors.jsonl` | placed actors and their components | verified |
| Pak DataTable | `DT_TeleportGateInfoDB` row names | resolution of destination_name | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level (/Game/Maps/Dorion/L_Dorion); = content.map.map_package where a world map exists | — | — | no | verified |  |
| `actor_name` | `ActorName` | text | actor name in the level (unique per level) | — | — | no | verified |  |
| `list_index` | `GateListIndex` | smallint | 0-based position in GateListName (menu order) | — | — | no | verified |  |
| `destination_name` | `GateListName` | text | name of the destination row in DT_TeleportGateInfoDB, spelled as in the level (case differs in 37 entries of build 2026-12-23, 34 of 12-04) | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `other gate values` | every other property of the gate actor and its components: content.map_gate (part gate) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gate_destination_pkey` | (level_path, actor_name, list_index) | 140 distinct |
| Foreign key | `map_gate_destination_level_path_actor_name_fkey` | -> content.map_gate(level_path, actor_name) ON DELETE RESTRICT | all resolve |
| Checked reference (no key) | `none on destination_name` | destination_name -> 14g content.teleport_gate(gate_name), compared case-insensitively | spelling differs in case in 37 rows (build 2026-12-23; 34 in 12-04); Rise compares case-insensitively (FName). Test: 165/165 resolve ignoring case |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Gate teleport chain (K63: the gate-destination table is imported) | map_gate (actor) -> map_gate_destination.destination_name (140 rows, all resolve ignoring case) -> content.teleport_gate (14g, DT_TeleportGateInfoDB, 25 rows: level range, cost, zone number LevelNumber; imported by group 14g) -> map_start_point.gate_name (arrival point; 46/46 PlayerTown GateName values resolve ignoring case and spaces). 11 of the 25 DataTable rows have no arrival point by name (ProteanKingdom, LunaskarKingdom, Haddar, Hagard, Narungard, DeathValley, ArdenValley, DarkValleyWAR, NarunDungeons, Greenmore, DorionSwamp): they lead to another zone, whose own start points apply. 4 rows are offered by no gate (ArdenValley, DarkValleyWAR, Greenmore, DorionSwamp) | data / SDK |
| 2 | Spelling kept | K33: values are not fixed; the lookup is case-insensitive like FName | data / SDK |

## 5. Open questions

none.

## 6. Verification

- **Parity:** source rows = DB rows (140 -> 140); `ro-import report` diff 0.
- **Sample row:** (/Game/Maps/ArdenValley/L_65LVLMap, GateActor_Child1_2, 0): destination_name "LunaskarKingdom".
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
