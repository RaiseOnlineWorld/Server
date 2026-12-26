# `game.ranking_period` — the seasons of the battle points

Mapping: [`../mapping/ranking_period.toml`](../mapping/ranking_period.toml). Rules: `crates/ro-game/src/world/ranking/service.rs`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 25 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P11, P12, P19 of the Phase 7 plan); migration `migrations/game/0541_ranking.sql` |
| Extractor | none |
| Rows | one per season |

## 1. Sources

### 1a. Base sources (Rise)

None. That a season of battle points starts again every month, next to a ranking that never does, is official ([open rules](../../research/web/2026-12-22-open-rules.md) section 9).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `ranking_period_id` | — | bigint | A season; a later one has a higher number | — | — | no | guessed | server: new |
| `started_at` | — | timestamptz | When it opened | — | — | no | guessed | server: new |
| `ends_at` | — | timestamptz | Its planned end; NULL = an operator ends it | — | — | yes | guessed | server: new |
| `closed_at` | — | timestamptz | When it ended; NULL = open | — | — | yes | guessed | server: new |

### 2a. Guessed columns

All.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `ranking_period_pkey` | `(ranking_period_id)` | identity |
| Unique index | `ranking_period_open_key` | `((closed_at IS NULL)) WHERE closed_at IS NULL` | one open season |
| Check | `ranking_period_time_check` | `(ends_at IS NULL OR ends_at > started_at) AND (closed_at IS NULL OR closed_at >= started_at)` |  |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The end is computed when the season opens and kept | a setting changed later holds from the next season on | server: new |
| 2 | The end is one transaction: season closed, places written, next season open, `character.loyalty_monthly` 0 | it happens once, also after a crash or a lost answer | R-DB rules |
| 3 | `character.loyalty_period_id` names the season of the points | a save that waited over the end must not bring the points back | server: new |

## 5. Open questions

The day a season ends by itself (question U13 of the Phase 7 plan). Until then the operator ends it (`ranking_end_season`).

## 6. Verification

`ro-import::sign_in_tables` (columns, comments, keys, checks, indexes), `ro-db::event_rooms` (`ranking.rs`).
