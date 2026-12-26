# `content.map_floor_gate` — the gates between the floors of a level (AbysActor_C)

| Field | Value |
|---|---|
| Kind | server-owned seed, read from the client's level file |
| Task | Phase 5 Task 5c (K219 (2)) |
| Table status | verified (but the columns in 2a) |
| Approval | approved 2026-12-25 (K326), recorded in `docs/data/tables/_approvals.md` |
| Migration | `migrations/content/0280_narun_tower.sql` |
| Rows | 20, all in `/Game/Maps/NarunTower/L_NarunTower` |

## 1. Sources

`L_NarunTower.umap` of build 2026-12-04: the exports of class `/Game/MMO/Blueprints/GateActor/AbysActor`; evidence in `docs/phase-5/narun-tower.md` section 3. The level export v6 does not hold the class. `ro-uexport` now lists it, so the next export will; an import of these rows can then replace the seed. HDKO: none.

**Client 17.0.0 (checked 2026-12-25, Phase 5 close audit B-4).** The 17.0.0 `L_NarunTower.umap` is another file (sourceSha256 `9ce3ce48…` against `a19ba79d…`). What the data of build 2026-12-17 already holds agrees with the seed: the level export v7 (`data/builds/2026-12-17/data/levels/level-actors.jsonl`) has the same 592 exports of the level as 2026-12-04, equal but for the NPCs' `bNetLoadOnClient` (the change of every 17.0.0 level), so all 21 start points the destinations name are there unchanged; the heightmap manifest `data/zones/2026-12-17/manifest.json` names the same 20 sublevel packages `L_NarunTowerKat1_P` … `Kat20_P` as `map_sublevel`, and the ground grid is identical. Not checked: the 20 `AbysActor_C` themselves (GateGUID, location, nation, click distance, menu), because that export was made before `ro-uexport` selected the class. A run of `ro-uexport levels --build 2026-12-17` and a diff against content 0280 close it (G-P5-22).

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level | — | — | no | verified |
| `actor_name` | `ActorName` | text | actor name in the level; `Gate<n>` stands on floor n | — | — | no | verified |
| `gate_guid` | `GateGUID` | text | what the client sends in c2s 0x05/0x03 | — | — | no | verified |
| `location_x`, `_y`, `_z` | `Location` | double precision | place of the gate | cm | — | no | verified |
| `nation` | `Nation` | smallint | who may use it; 0 = every nation | — | Nation | no | verified (not set in the level or the class) |
| `click_distance` | `ClickDistance` | real | use range; the class default 2000 | cm | — | no | guessed as a server rule, as for `map_gate` (K75) |

## 3. Keys

Primary key `(level_path, actor_name)`; unique `(level_path, gate_guid)`: the server finds a gate by both.

## 4. Decision

A table of its own, not rows in `map_gate`: that table is imported whole from the export, and its destinations are names of `DT_TeleportGateInfoDB` rows, which a floor gate does not have.

## 5. Verification

`crates/ro-content/tests/phase5_zones/narun_tower.rs`: 20 gates, each on its own floor and in reach of that floor's landing.
