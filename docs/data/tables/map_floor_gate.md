# `content.map_floor_gate` — the gates between the floors of a level (AbysActor_C)

| Field | Value |
|---|---|
| Kind | server-owned seed, read from the client's level file |
| Task | Phase 5 Task 5c (K219 (2)) |
| Table status | verified (but the columns in 2a) |
| Approval | approved 2026-12-25 (K326); the column `is_floor_level` and the 17.0.1 rows 2026-12-28 (K397 (7)); recorded in `docs/data/tables/_approvals.md` |
| Migration | `migrations/content/0280_narun_tower.sql`; `0914_floor_gates_17_0_1.sql` (P9-539); `1030_blood_valley_gates.sql` (RE E2/A4, 2026-12-30) |
| Rows | 24: 20 in `/Game/Maps/NarunTower/L_NarunTower`; 2 in `/Game/Maps/DeathValley/L_IsleOfConquest_Revize` (content 0914); 2 in `/Game/Maps/BloodValley/L_BloodValley` (content 1030, section 6) |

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
| `is_floor_level` | — (server: new, K397 (7)) | boolean | the gate's level is a level of floors: its landings keep to the ground and a fall below its lowest ground is caught (`ro_game::teleport::floor`); true for Narun Tower's 20, false for a gate inside an open map | — | — | no | verified (a server rule, K397 (7)) |

## 3. Keys

Primary key `(level_path, actor_name)`; unique `(level_path, gate_guid)`: the server finds a gate by both.

## 4. Decision

A table of its own, not rows in `map_gate`: that table is imported whole from the export, and its destinations are names of `DT_TeleportGateInfoDB` rows, which a floor gate does not have.

## 5. Verification

`crates/ro-content/tests/phase5_zones/narun_tower.rs`: 20 gates, each on its own floor and in reach of that floor's landing. `crates/ro-content/tests/phase8_zones.rs` `the_floor_gates_17_0_1_named_resolve_on_the_served_build`: the four gates of contents 0914 and 1030 by their GUIDs, places and menus, Death Valley and Blood Valley without the floor rules; `ro-content` `gate::floor` `a_gate_of_an_open_map_leads_to_its_point_without_the_floor_rules`.

## 6. The floor gates of client 17.0.1 (P9-539, K387 controller ruling, K397 (7), 2026-12-28)

Client 17.0.1 gives four more `AbysActor_C` a `GateGUID` (they had none before, so no client could use them):
`Gate1_0` and `Gate1_1` of Blood Valley, `Gate3_0` and `Gate3_1` ("Dungeon Gate") of Death Valley. Every value is read
from the level export v9 of build 2026-12-23 (which, since `ro-uexport` selects the class, holds the actors):
`GateGUID`, `Nation` (`Nation::ALL`), `ClickDistance` (2000), the root's location. Their menus lead to points of their
own level (zone number 0).

Content 0914 seeds Death Valley's two with `is_floor_level` false: they lead to their points, but Death Valley keeps the
rules of an open map (K397 (7): the fall catch and the landing clip stay on Narun Tower). Blood Valley's two come with
the Five Clan event that uses the map (K397 (7), group G5); content 1030 (Phase 11 BATCH17-A, 2026-12-30) seeds them
after RE E2 and A4 (`docs/phase-11/re-p11-e2-bloodvalley-gates.md`, `re-p11-a4-bloodvalley-gate-props.md`): the two
`AbysActor_C` are Blood Valley's only gates, each instance carries only `GateMesh` and `GateGUID` (`GateName` and
`GatePlayetTown` stay at the class default), and the "Pass through" menu goes out as the ordinary gate request c2s
0x05/0x03. PN 11.0.3: a gate takes a player near the left, central or right monument. The rows:

| `actor_name` | `gate_guid` | location (x, y, z) | menu (`start_point_name`, zone 0) |
|---|---|---|---|
| `Gate1_0` | `42F47A26-4C9264AC-DB0BB7BB-804012F5` | -345152.3125, -434688.15625, -46117.95703125 | `CzHumanGate_6` "Top Left", `CzHumanGate_7` "Center", `CzHumanGate_8` "Top Right" (the Karus points) |
| `Gate1_1` | `CF7961EA-44942059-352A9F94-78644579` | -375379.28125, -402102.59375, -46237.95703125 | `CzHumanGate_0` "Top Left", `CzHumanGate_1` "Center", `CzHumanGate_2` "Top Right" (the El Morad points) |

Both `Nation` 0, `ClickDistance` 2000, `is_floor_level` false.
