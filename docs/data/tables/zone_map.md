# `content.zone_map` — level(s) a zone definition can load; one zone number is carried by several levels (6000: three), one level can serve several zones

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned; seed in Step 4) |
| Rows | seed: 34 rows (one per level with a ChatArea zone number); content migration 0016 (K122) sets the default level of 2000, 1000 and 6000, 0110 (K219) of 3000 and 4000; 0300 adds `landing_level_number`, 0302 to 0304 set it for 3500, 5500 and 7500 (Phase 5 T5b), 0319 for the closed zones' levels (the number their town points carry), 0331 for Haddar's renewed level (4000); 0171 makes the 17.0.0 levels the defaults of 1000 to 4000 |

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
| `is_default` | — | boolean | level used when nothing else selects one (one per zone) | — | — | no | guessed | observed for 7000, 2000, 3000 and 6000, verified for 1000 (decision 5) and 4000 (decision 7); 18000 has none |
| `row_status` | — | text | observed / verified / guessed | — | — | no | verified |  |
| `row_basis` | — | text | evidence | — | — | no | verified |  |
| `landing_level_number` | — | integer | `PlayerTown_C.LevelNumber` of the town points the zone lands a player on in this level (gate arrival with the zone start, GM transfer without a position, town return, revive); NULL = the zone's own number. Added last (content 0300) | — | — | yes | guessed | decision 8 |

### 2a. Guessed columns

- `level_selection`: only, for 7000 (L_Dorion), is observed; event and rotation follow from levels sharing one zone number; the rest is unresolved
- `is_default`: observed for 7000, 2000, 3000 and 6000, verified for 1000 (decision 5) and 4000 (decision 7); 18000 has none
- `landing_level_number`: decision 8; no landing in a level whose points carry another number was recorded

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
| 5 | A default for a candidate zone only with proof (rewritten 2026-12-10, K122 G8) | is_default is true where the zone has one level (level_selection only), and on one candidate level where a capture or the client data proves the live level; the other candidates keep `candidate` without a default. Migration 0016: 2000 L_LunaskarKingdom and 6000 L_IsleOfConquest_Revize observed (the c2s 0x05/0x03 gate request of each capture carries the GateGUID of a gate only that level holds; the GUID is the one of the gate clicked in the current level, map_gate.md decision 3), 1000 L_ProteanKingdom verified (its world map DA_WorldMap_ProteanKingdomNew points to this level, WorldGlobalSettings lists only it, the gates of L_ProteanKingdomNew have no destination). Zone 18000 (event) still has no default level (3000 and 4000: decision 7); the server cannot open such a zone without one. Whether 6000 rotates its levels is not known | capture; data / SDK |
| 6 | L_HaddarLighlands belongs to zone 3000 (K190, 2026-12-20) | migration 0051 moves the row (and its `zone_spawn_group` row) from the guessed 4000 to 3000, `observed`: the official session of 2026-12-12 sent `ZoneNumber` 3000, "Haddar Lighlands 1", with the NPCs of this level. It got its default with decision 7 | observation |
| 7 | Haddar and Hagard open (K219, 2026-12-22) | migration 0110: L_HaddarLighlands is the only level and the default of 3000. L_HagardCastle and L_HagardCastleNew move from 3000 to **4000, verified**: the client's gate table (DT_TeleportGateInfoDB) names Hagard 4000 and the town points of both levels have LevelNumber 4000; the levels' own Zone Info says 3000, as Haddar's says 4000 where the server sent 3000. L_HagardCastle is the default, as the old levels of the kingdoms are; which one is live was not observed (the candidate row stays guessed) | data / observation |
| 8 | The landing rule (Phase 5 T5b package 0, K219 (2), `docs/phase-5/maps.md`; the column approved with K270 (1), 2026-12-23) | `ZoneTable::town_points` takes the points whose `LevelNumber` is the zone's landing number and whose `TownNation` is the player's nation **or 0** (both nations). 21 of the 34 levels carry another zone's number (21, 5000, 6000, 8000, 9000, 22000) or 0 on their town points, so without the column those zones boot but land nobody. Set by the package of each zone: 3500, 5500 and 7500 take 21 (content 0302 to 0304); the dungeons and arenas (packages 3 and 4) take the number their own town points carry (content 0319); Haddar's renewed level `L_HaddarLighlandsNew` takes 4000, the number its town points copied from the Hagard level (content 0331, Phase 5 T1c). A gate arrival by name (`gate_arrival_points`) keeps the exact nation | data |
| 3 | level_selection instead of a live flag | a zone may load one level (only), let the event pick one (event: 18000 DeathMatch / SnowBall), alternate levels (rotation: war maps) or be unresolved (candidate: Protean/Lunaskar/Hagard old vs New, the three zone-6000 levels). A boolean cannot say this; 14h event definitions reference (zone_id, level_path) for event selection (approval D4) | data / SDK |

**Notes on applied migrations** (they stay as they are, R-DATA-3; these notes supersede their comments):
- Content 0303 (Exile Island) and 0304 (Sevenfold) say the two zones "get no endpoint in the development rows". Superseded: both are served, closed, on the development endpoints 11 and 12 (`tools/ro-import/src/seed.rs`), and K271 (2) is read as covering them (K326, 2026-12-25).
- Content 0301 (Narungard) writes "as observed for Haddar (content 0301)" into `zone_definition.row_basis`; the Haddar observation is content 0110's.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Live level of each zone: settled for 7000, 2000, 6000 (observed) and 1000 (verified, decision 5); settled for 3000 (observed); verified for 4000 (decision 7), open whether 6000 rotates | spawns (14h), teleport | capture NMT_Welcome or a gate request per zone |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** (7000, /Game/Maps/Dorion/L_Dorion, Dorion, only, true, observed); after migration 0016 the default levels of 2000, 1000 and 6000 (`crates/ro-content/tests/phase2_zones.rs`).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
