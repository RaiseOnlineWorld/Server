# `content.zone_map` — level(s) a zone definition can load; one zone number is carried by several levels (6000: three), one level can serve several zones

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned; seed in Step 4) |
| Rows | seed: 34 rows (one per level with a ChatArea zone number); content migration 0016 (K122) sets the default level of 2000, 1000 and 6000 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | ChatArea*_C."Zone Info".m_nZoneNumber of 34 levels | zone of each level | verified (as defaults) |
| pcap | Dorion NMT_Welcome level | live level of 7000 | observed |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | — | integer | zone (content.zone_definition) | — | — | no | verified |  |
| `level_path` | — | text | level package the client loads (NMT_Welcome LevelName), e.g. /Game/Maps/Dorion/L_Dorion | — | — | no | verified |  |
| `map_name` | — | text | world map of the level (content.map); NULL for levels without one (L_JailIsland, the REMAKE/New levels) | — | — | yes | verified |  |
| `level_selection` | — | text | how the zone uses this level: only (the single level of the zone), event (the event run picks the level; 14h event definitions reference (zone_id, level_path), e.g. 18000 DeathMatch / SnowBall), rotation (the server alternates levels, e.g. war maps), candidate (which of several is live is unresolved) | — | — | no | guessed | only, for 7000 (L_Dorion), is observed; event and rotation follow from levels sharing one zone number; the rest is unresolved |
| `is_default` | — | boolean | level used when nothing else selects one (one per zone) | — | — | no | guessed | observed for 7000, 2000 and 6000, verified for 1000 (decision 5); the other zones with several levels have none |
| `row_status` | — | text | observed / verified / guessed | — | — | no | verified |  |
| `row_basis` | — | text | evidence | — | — | no | verified |  |

### 2a. Guessed columns

- `level_selection`: only, for 7000 (L_Dorion), is observed; event and rotation follow from levels sharing one zone number; the rest is unresolved
- `is_default`: observed for 7000, 2000 and 6000, verified for 1000 (decision 5); the other zones with several levels have none

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `zone_map_pkey` | (zone_id, level_path) | target of the composite FK of 14h zone_spawn_group |
| Foreign key | `zone_map_zone_id_fkey` | -> content.zone_definition(zone_id) ON DELETE RESTRICT |  |
| Checked reference (no key) | `none on map_name` | map_name -> content.map(map_name), expected violations 0 | controller ruling P70: content.map is imported, so it is empty when the migration seeds this table; a foreign key would refuse the seed rows. The import report counts the violations (0 after an import) |
| Unique index (partial) | `zone_map_zone_id_is_default_idx` | UNIQUE (zone_id) WHERE is_default | one default level per zone |
| Index | `zone_map_level_path_idx` | (level_path) | zone of a level |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No NPC data per level (K62) | levels hold placement geometry only; NPCs are referenced by npc_id elsewhere | data / SDK |
| 2 | Keyed by level_path, not map_name | content.map is keyed by world map; one level has up to 20 world maps (Narun Tower) and some levels have none, so map_name cannot be the zone-level key 14h asked for | data / SDK |
| 4 | Seed map names | map_name is the single world map of the level; NULL for levels without one and for L_NarunTower, whose one level has 20 world maps (NarunTower_Kat1..20), so none of them is the level's map | data / SDK |
| 5 | A default for a candidate zone only with proof (rewritten 2026-12-10, K122 G8) | is_default is true where the zone has one level (level_selection only), and on one candidate level where a capture or the client data proves the live level; the other candidates keep `candidate` without a default. Migration 0016: 2000 L_LunaskarKingdom and 6000 L_IsleOfConquest_Revize observed (the c2s 0x05/0x03 gate request of each capture carries the GateGUID of a gate only that level holds; the GUID is the one of the gate clicked in the current level, map_gate.md decision 3), 1000 L_ProteanKingdom verified (its world map DA_WorldMap_ProteanKingdomNew points to this level, WorldGlobalSettings lists only it, the gates of L_ProteanKingdomNew have no destination). Zones 3000, 4000 (candidates) and 18000 (event) still have no default level; the server cannot open such a zone without one. Whether 6000 rotates its levels is not known | capture; data / SDK |
| 6 | L_HaddarLighlands belongs to zone 3000 (K190, 2026-12-20) | migration 0051 moves the row (and its `zone_spawn_group` row) from the guessed 4000 to 3000, `observed`: the official session of 2026-12-12 sent `ZoneNumber` 3000, "Haddar Lighlands 1", with the NPCs of this level. It stays `candidate` without a default, so zone 3000 does not open; zone 4000 has no known level | observation |
| 3 | level_selection instead of a live flag | a zone may load one level (only), let the event pick one (event: 18000 DeathMatch / SnowBall), alternate levels (rotation: war maps) or be unresolved (candidate: Protean/Lunaskar/Hagard old vs New, the three zone-6000 levels). A boolean cannot say this; 14h event definitions reference (zone_id, level_path) for event selection (approval D4) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Live level of each zone: settled for 7000, 2000, 6000 (observed) and 1000 (verified, decision 5); open for 4000 (no known level since K190), for the role of the two Hagard levels that are still candidates of 3000, and whether 6000 rotates | spawns (14h), teleport | capture NMT_Welcome or a gate request per zone |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** (7000, /Game/Maps/Dorion/L_Dorion, Dorion, only, true, observed); after migration 0016 the default levels of 2000, 1000 and 6000 (`crates/ro-content/tests/phase2_zones.rs`).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
