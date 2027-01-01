# `game.kingdom_treasury` — the treasury and the tax of a kingdom during a reign

Mapping: [`../mapping/kingdom_treasury.toml`](../mapping/kingdom_treasury.toml). Events: [`king_event`](king_event.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 11 forum work packages, WP-2.2 |
| Table status | observed (the rules), guessed (the keys) |
| Approval | 2026-12-30, K412 (5); migration `migrations/game/1006_kingdom_treasury.sql` |

## Sources
The king guide F 18550 (2023-09-26) and F 19669 note 2 (`docs/research/guide/forum-2026-12-29.md`, King and kingdom
G6 to G8): the king sets a tax of 0 to 3 % on purchases from NPCs in the own kingdom and in Hagard; it fills the
treasury; the treasury is reset at every election to 20 Golden Bars = 2,000,000,000 gold (K411 (11)); the king spends
it on events and on gold sent to a named player.

## Columns
| Column | Type | Meaning | Null | Status |
|---|---|---|---|---|
| `king_election_id` | bigint | the election whose count began the reign; primary key, foreign key | no | guessed |
| `nation` | integer | enum Nation, 1 or 2 | no | guessed |
| `tax_percent` | smallint | the tax, 0 to 3 | no | observed |
| `gold` | bigint | the treasury, never below 0 | no | observed |
| `updated_at` | timestamptz | the last change | no | guessed |

## Decisions
| # | Decision | Reason |
|---|---|---|
| 1 | One row a reign, written by the count's transaction with 2,000,000,000 | the reset at each election needs no job |
| 2 | The tax starts at 0 (guessed) | the guide says only that the treasury is reset |
| 3 | Taxes are added in memory and written every minute and at the stop (as the castle's share) | K171: no write per purchase |
| 4 | The tax income is kept as one total (`gold`); no column per kind | K415 (4): the client's `KingSystemTaxInfo` {Total, Repair, Gate, NpcBuy} never reaches the client (RE 1444b32a6) |
| 5 | Only purchases from NPCs pay the tax; repairs and gates pay none | K415 (5), K412 (7); the client computes no repair or gate tax (RE 1444b32a6) |
