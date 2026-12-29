# `content.pet` — the NPC a pet item brings out

Mapping: [`../mapping/pet.toml`](../mapping/pet.toml).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 13 |
| Table status | verified |
| Approval | **proposed 2026-12-22, waits for the user** (R-DATA-5); migration content 0150 |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md) |
| Rows | 45 -> 45 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `/Game/MMO/DataTables/Pet/DT_PetInfoDB` | rows | verified |
| Captures | the `SpawnSSid` of 40 official `Pet_C` actors: 100211 and 100031 (`docs/phase-4/re-mount-pet.md` section 24) | that `PetID` is the NPC id on the wire | observed |

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `item_id` | `ItemNum` | integer | the pet item | — | — | no | verified | 45, all in `content.item` |
| `npc_id` | `PetID` | integer | the NPC template of the pet's actor (its mesh and size) | — | — | no | verified | 100001 to 100033, 100210, 100211; 45 of 45 in `content.npc_template` |
| `loot_radius` | `Radius` | real | how far the pet looks for boxes | cm | — | no | verified | 2300 (21), 3000 (2), 3500 (4), 4000 (4), 4500 (5), 5000 (5), 5500 (2), 6000 (2) |

Not stored: `PetName`, `NameShow`, `Star`, the pictures (the window's) and `Status` (true for the 12 pets of the NFT items; question 3).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `pet_pkey` | `(item_id)` | one pet per item |
| Checked references | none (no database key) | `item_id` -> `content.item`, `npc_id` -> `content.npc_template` | 0 violations |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The server keeps one loot range, 6000 cm from the pet, for every pet | K238 (4); the column is loaded, not used |

## 5. Open questions

| # | Question | Who |
|---|---|---|
| 2 | 26 pet items (`Kind` 221) have no row here. 20 of them share their summon skill with an item that has one and take its NPC (guessed); for the 6 others (508149410 to 508149460, "Otto") no actor comes out. Which NPC are they? Researched for K407 (1) (2026-12-29): no source names one. `DT_PetInfoDB` has no row for them in builds 2026-12-04, 2026-12-17 and 2026-12-23 nor in the prototype's copies; each has its own summon skill (MAGIC_TYPE18 skillID 491032 to 491036 and 491136), which no other table names; the client's asset list (prototype `assets_catalog.csv`, build 2026-12-04) holds neither their item icons (50814941 to 50814946) nor their skill icons, while those of the real Otto (50817900, skill 491031) are there. The client spawns its pet by the `DT_PetInfoDB` row of the item (`re-mount-pet.md` section 22), so these six could not bring out a pet before the server spawned pets either. No guess is made (K407 (1)); test `loot::pet::an_item_without_a_row_takes_the_pet_of_its_skill`. Left: what the client does on a missing row (W1-RE1) | RE peer |
| 3 | What `Status` says of a pet (true for the 12 NFT items). | RE peer (the reader in `Mount_Pets`) |

## 6. Verification

Import report: 45 rows, difference 0. Sample row: 508149190 -> NPC 100211, 2300 cm.
