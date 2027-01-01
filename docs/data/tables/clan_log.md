# `game.clan_log` — the diary of a clan

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written), append-only |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0230_clan.sql` |
| Rows | one per event or changed balance |

## 1. Sources

| Source | What it gives |
|---|---|
| client events `clan-logs`, `store {action: 'history', page}` (P6-R2) | the client shows a history of donations |
| catalog server enums `ClanLogEvent`, `ClanCurrency` (`catalog/enums/server/social.toml`) | the codes |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `clan_log_id` | — | bigint identity | — | no | guessed |
| `clan_id` | — | integer | — | no | guessed |
| `character_id` | — | bigint | who the entry is about; NULL = the server | yes | guessed |
| `event_kind` | — | smallint | enum: ClanLogEvent | no | guessed |
| `currency_kind` | — | smallint | enum: ClanCurrency; NULL = no balance changed | yes | guessed |
| `delta` | — | bigint | signed change of the balance or of the material | yes | guessed |
| `balance_after` | — | bigint | the balance or the pieces of the material after it | yes | guessed |
| `item_id` | — | integer | the material of the Warehouse; NULL = none | yes | guessed |
| `happened_at` | — | timestamptz | server time of the commit | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_log_pkey` | PRIMARY KEY (clan_log_id) |
| `clan_log_clan_id_fkey` | FOREIGN KEY (clan_id) REFERENCES game.clan (clan_id) ON DELETE RESTRICT |
| `clan_log_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `clan_log_item_id_fkey` | FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT |
| `clan_log_payload_check` | CHECK ( (currency_kind IS NULL OR item_id IS NULL) AND (delta IS NULL) = (currency_kind IS NULL AND item_id IS NULL) AND (delta IS NULL) = (balance_after IS NULL) AND delta <> 0 AND balance_after >= 0) |
| `clan_log_clan_id_happened_at_idx` | index (clan_id, happened_at) |
| `clan_log_character_id_idx` | index (character_id) |
| `clan_log_item_id_idx` | index (item_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One table for events, balances and materials | one order of events; the audit adds up a currency with one query |
| 2 | A row changes a balance or a material, never both | `clan_log_payload_check` |
| 3 | `item_id` is added to the columns of the plan | without it "who donated what" cannot name the material |
| 4 | Not `game.economy_log` | that table holds what a character carries; the character's side of a donation has its row there |

Codes added on 2026-12-22: `ClanCurrency` 5 `BankGold`; `ClanLogEvent` 24 `CoinsDeposited`, 25 `CoinsWithdrawn` (`clan.md` section 7), 26 `SpedUp` (`clan_building.md` section 7).

Codes added on 2026-12-27 (K391 (2), K392): `ClanLogEvent` 27 `NationChanged` (the clan moved to the other nation; its
Rise Cash row), 28 `NameShown` (the bought name shows; no amount). `Renamed` (8) is now the purchase of a name, with the
Rise Cash row when the clan pays (`clan.md` section 8).

The official player log numbers the operations of the Clan Bank with `EClanBankaLogOpType` (101 to 110, client 17.0.0, denied tries included). They are written to the server's log line `clan bank`, not to this table, whose codes stay ours.

## 5. Open questions

- Retention: none is planned; a row per donation is small.

## 6. Verification

`crates/ro-db/tests/clan_repo.rs`: the sum of the rows equals the balances after every step (`money_steps`).

Code added on 2026-12-29 (WP-2.9, official F 17974): `ClanLogEvent` 29 `MaterialDestroyed` (the leader or an assistant
destroyed a material of the Warehouse; its row has the material, the pieces taken as a negative delta and 0 after it).
