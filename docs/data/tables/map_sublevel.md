# `content.map_sublevel` — the packages a level's client loads with the level

| Field | Value |
|---|---|
| Kind | server-owned seed, read from the client's level file |
| Task | Phase 5 Task 5c (K219 (2)) |
| Table status | verified |
| Approval | approved 2026-12-25 (K326), recorded in `docs/data/tables/_approvals.md` |
| Migration | `migrations/content/0280_narun_tower.sql` |
| Rows | 20, all of `/Game/Maps/NarunTower/L_NarunTower`; no other level of build 2026-12-04 streams a sublevel. On client 17.0.0 six World Partition levels stream cells, which are not rows here (section "World Partition cells") |

Source: the `LevelStreamingAlwaysLoaded` objects of the level (`docs/phase-5/narun-tower.md` section 2).

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level | no | verified |
| `package_name` | `ULevelStreaming.WorldAsset` | text | package of the sublevel; the name the client reports. Its number is not the floor's | no | verified |

Primary key `(level_path, package_name)`. Used for one thing: a visibility message that names a package that is neither a row of its level nor a cell of its level (below) is a violation.

## World Partition cells (client 17.0.0)

Client 17.0.0 cooks six maps as World Partition levels: Dorion, Lunaskar New, Protean New, Hagard New, Haddar New and Isle of Conquest (`docs/tools/level-data-17.0.0.md` section 1). Their clients stream the levels' cells and report them in `ServerUpdateLevelVisibility` by package, `<level_path>/_Generated_/<cell>` (observed for Dorion on the trial server's wire log of 2026-12-23, `map_anvil.md` section 1a). The cells are not stored here: `crates/ro-game/src/zone/streaming.rs` accepts and acknowledges any single cell under the instance's own level path, without case, and keeps the violation for a package of another level (B-2 of the Phase 5 close audit). Importing the cell list of each level from the export v7 `package` field would let the server refuse an invented cell name too; that gains nothing, because a report changes nothing on the server.

Verification: `crates/ro-content/tests/phase5_zones/narun_tower.rs`, `crates/ro-game/tests/udp_join/streaming.rs`.
