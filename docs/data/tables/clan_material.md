# `game.clan_material` — the building materials of a clan (the Warehouse)

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0231_clan_building.sql` |
| Rows | one per kind of material |

## 1. Sources

| Source | What it gives |
|---|---|
| client record `{type, id, resource_id, resource_quantity}` (RE 7-28) | item and quantity, no serial, no runes |
| client window `ClanBluildingBuy`, text `9C4247914C4570795C095085C2FF454D` | "Your donation will be added to your clan's warehouse. You can't get your materials back." |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `clan_id` | — | integer | — | no | guessed |
| `item_id` | `resource_id` | integer | — | no | verified |
| `amount` | `resource_quantity` | bigint | — | no | verified |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_material_pkey` | PRIMARY KEY (clan_id, item_id) |
| `clan_material_clan_id_fkey` | FOREIGN KEY (clan_id) REFERENCES game.clan (clan_id) ON DELETE RESTRICT |
| `clan_material_item_id_fkey` | FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT |
| `clan_material_amount_check` | CHECK (amount > 0) |
| `clan_material_item_id_idx` | index (item_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | A count per material instead of items with serials | a donation never comes back, so no item needs its identity |
| 2 | The number of kinds is limited by the caller's number, under the clan's lock | the Warehouse level gives the places (4 to 26) |

## 5. Open questions

- The Clan Bank (items that can be taken out again) is a separate store; its table change is asked for later (Task 12c).

## 6. Verification

`crates/ro-db/tests/clan_repo.rs`: `an_upgrade_takes_gold_and_materials_together`.
