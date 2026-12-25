# `game.market_stall` — hired merchants

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0233_market.sql` |
| Rows | one per hired merchant |

## 1. Sources

| Source | What it gives |
|---|---|
| SDK struct `PazarAIinfo` | items, owner, place, name, time |
| PN 14.0.0 | 24 or 8 hours |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `character_id` | `PazarAIinfo.OwnerPlayerID` | bigint | — | no | verified |
| `zone_id` | — | integer | — | no | guessed |
| `channel` | — | smallint | the channel of the zone it stands on | no | guessed |
| `position_x` | `PazarAIinfo.SpawnLocation` | integer | whole centimetres | no | verified |
| `position_y` | `PazarAIinfo.SpawnLocation` | integer | whole centimetres | no | verified |
| `position_z` | `PazarAIinfo.SpawnLocation` | integer | whole centimetres | no | verified |
| `yaw` | `PazarAIinfo.SpawnLocation` | real | degrees | no | verified |
| `title` | `the message of the stall` | text | — | no | verified |
| `opened_at` | — | timestamptz | — | no | guessed |
| `closes_at` | — | timestamptz | fixed at the opening (PN 14.0.0) | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `market_stall_pkey` | PRIMARY KEY (character_id) |
| `market_stall_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `market_stall_zone_id_fkey` | FOREIGN KEY (zone_id) REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT |
| `market_stall_channel_check` | CHECK (channel >= 1) |
| `market_stall_closes_at_check` | CHECK (closes_at > opened_at) |
| `market_stall_zone_id_idx` | index (zone_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Only the hired merchant has a row; a stall the player stands behind has none | it ends with the player, and its goods never leave the bag |
| 2 | `closes_at` is fixed at the opening, and every line ends with it | a premium that ends does not shorten it; the end is reached across a restart |
| 3 | The stall and its lines are one transaction, at the opening and at the end | no merchant without goods and no goods without a merchant |

## 5. Open questions

None.

## 6. Verification

`crates/ro-db/tests/market_repo.rs`: `a_hired_merchant_ends_with_all_its_lines`.
