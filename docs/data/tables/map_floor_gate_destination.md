# `content.map_floor_gate_destination` — where a floor gate leads (AbysActor_C.AbsList)

| Field | Value |
|---|---|
| Kind | server-owned seed, read from the client's level file |
| Task | Phase 5 Task 5c (K219 (2)) |
| Table status | verified |
| Approval | approved 2026-12-25 (K326), recorded in `docs/data/tables/_approvals.md` |
| Migration | `migrations/content/0280_narun_tower.sql`; `0914_floor_gates_17_0_1.sql` (P9-539) |
| Rows | 47: Narun Tower's 39 (up and down of the gates 2 to 19, up and "Go Dorion" of gate 1, down of gate 20); content 0914's 2 (Death Valley's two gates, one Tarron Camp point each); content 1030's 6 (Blood Valley's two gates, "Top Left", "Center", "Top Right" each, `map_floor_gate.md` section 6) |

Source and evidence: `map_floor_gate.md` section 1.

## 1. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `level_path`, `actor_name` | — | text | the gate | no | verified |
| `list_index` | position in `AbsList` | smallint | menu order, from 0; the index of c2s 0x05/0x03 | no | verified |
| `start_point_name` | `absStruct.PlayerTown` | text | the start point of the same level a player lands on; its `minimum_level` is the floor's | no | verified |
| `zone_id` | `absStruct.zoneNumber` | integer | 0 = the gate's own zone; 7000 = out to Dorion | no | verified |

Not taken: the menu text (`Go upstairs?`, shown by the client) and `absStruct.Item`, which is 0 in every row and whose meaning is not known.

## 2. Keys

Primary key `(level_path, actor_name, list_index)`; foreign key to `map_floor_gate`, ON DELETE RESTRICT. `start_point_name` names a row of the imported `map_start_point`: no foreign key. The loader refuses an unknown name; in a database whose start points were not imported it loads no floor gate.

## 3. Verification

`crates/ro-content/tests/phase5_zones/narun_tower.rs`: the gates chain 20 different floors up and down; every floor asks for its level.
