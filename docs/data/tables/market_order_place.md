# `game.market_order_place` — where a character's marketplace orders stand

> **Approved by the user on 2026-12-22 (K246).** Phase 6 Task 17.

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 17 |
| Approval | approved 2026-12-22 (K246) |
| Migration | `migrations/game/0521_market_order_place.sql` |
| Rows | at most one per character that ever made an order |

## 1. Sources

| Source | What it gives |
|---|---|
| server body `Create or Update AHProxy` of `ModularPlayerCharacter_C` | orders of the marketplace put a figure (`MerchantProxyLite_C`) where the player stands |
| official recording of 2026-12-22 | 387 such figures in 100 minutes, 338 of them without their owner: they outlive the visit |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `character_id` | `MerchantProxyLite_C.PlayerID` | bigint | whose orders | no | verified |
| `zone_id` | — | integer | — | no | guessed |
| `channel` | — | smallint | the channel of the zone it stands on | no | guessed |
| `position_x` | — | integer | whole centimetres | no | guessed |
| `position_y` | — | integer | whole centimetres | no | guessed |
| `position_z` | — | integer | whole centimetres | no | guessed |
| `yaw` | — | real | degrees | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `market_order_place_pkey` | PRIMARY KEY (character_id) |
| `market_order_place_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `market_order_place_zone_id_fkey` | FOREIGN KEY (zone_id) REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT |
| `market_order_place_channel_check` | CHECK (channel >= 1) |
| `market_order_place_zone_id_idx` | INDEX (zone_id), the foreign key's covering index |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One row per character, not per kind | the client's window makes new orders only while no other is open, so a player has sales or buy orders, never both |
| 2 | The row stays when the last order is gone | what stands is decided by the open orders; the next one takes the row |
| 3 | A table of its own, not columns of `market_listing` | up to 20 orders share one place |

## 5. Open questions

None.

## 6. Verification

`crates/ro-db/tests/market_repo.rs`: `the_place_of_the_orders_is_written_with_them`.
