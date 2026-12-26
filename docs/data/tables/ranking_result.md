# `game.ranking_result` — the places at the end of a season

Mapping: [`../mapping/ranking_result.toml`](../mapping/ranking_result.toml). Rules: `crates/ro-game/src/world/ranking/service.rs`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 25 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P11, P12, P19 of the Phase 7 plan); migration `migrations/game/0541_ranking.sql` |
| Extractor | none |
| Rows | at most 100 per season |

## 1. Sources

### 1a. Base sources (Rise)

None. That a season of battle points starts again every month, next to a ranking that never does, is official ([open rules](../../research/web/2026-12-22-open-rules.md) section 9).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `ranking_period_id` | — | bigint | The season | — | — | no | guessed | server: new |
| `nation` | — | integer | The nation | — | Nation | no | guessed | server: new |
| `placement` | — | integer | The place in the nation, from 1 | — | — | no | guessed | server: new |
| `character_id` | — | bigint | Who held it | — | — | no | guessed | server: new |
| `battle_points` | — | bigint | With how many points of the season | — | — | no | guessed | server: new |

### 2a. Guessed columns

All.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `ranking_result_pkey` | `(ranking_period_id, nation, placement)` | one holder per place |
| Unique | `ranking_result_character_key` | `(character_id, ranking_period_id)` | one place per character; covers the foreign key |
| Foreign key | `ranking_result_ranking_period_id_fkey` | → `game.ranking_period` ON DELETE RESTRICT |  |
| Foreign key | `ranking_result_character_id_fkey` | → `game.character` ON DELETE RESTRICT |  |
| Check | `ranking_result_value_check` | `nation IN (1, 2) AND placement >= 1 AND battle_points > 0` |  |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The first 50 places of each nation are kept | those with a title (official: 1 Legend to 50 Rookie) | F 21724 |
| 2 | Nothing reads it yet | the record of a season, and the base of rewards once they are decided | Phase 7 plan, Task 25 |

## 5. Open questions

The day a season ends by itself (question U13 of the Phase 7 plan). Until then the operator ends it (`ranking_end_season`).

## 6. Verification

`ro-import::sign_in_tables` (columns, comments, keys, checks, indexes), `ro-db::event_rooms` (`ranking.rs`).
