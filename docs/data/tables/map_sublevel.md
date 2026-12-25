# `content.map_sublevel` — the packages a level's client loads with the level

| Field | Value |
|---|---|
| Kind | server-owned seed, read from the client's level file |
| Task | Phase 5 Task 5c (K219 (2)) |
| Table status | verified |
| Approval | **not approved yet** (proposal, 2026-12-22) |
| Migration | `migrations/content/0280_narun_tower.sql` |
| Rows | 20, all of `/Game/Maps/NarunTower/L_NarunTower`; no other level of the build streams a sublevel |

Source: the `LevelStreamingAlwaysLoaded` objects of the level (`docs/phase-5/narun-tower.md` section 2).

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level | no | verified |
| `package_name` | `ULevelStreaming.WorldAsset` | text | package of the sublevel; the name the client reports. Its number is not the floor's | no | verified |

Primary key `(level_path, package_name)`. Used for one thing: a visibility message that names another package is a violation.

Verification: `crates/ro-content/tests/phase5_zones/narun_tower.rs`, `crates/ro-game/tests/udp_join/streaming.rs`.
