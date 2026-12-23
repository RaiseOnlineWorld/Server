# `content.specific_title_bonus` — titles that give bonuses

Mapping: [`../mapping/specific_title_bonus.toml`](../mapping/specific_title_bonus.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 21 → 21 (the client loads only rows with `status = 1`; ids 12 and 14 are missing) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `SPESIFIC_TITLE_BONUS` | declared columns and types | verified |
| Client memory | `dump_ram_SPESIFIC_TITLE_BONUS.jsonl` (21 rows) | row data | verified |
| SDK struct | `SPESIFIC_TITLE_BONUS`, enum `EPlayerRankingGroups` | shape, rank type | verified |
| Client code | loader filters "status = 1" and "status = 1 AND rank_type = n", n = 1..4 (E-12) | row filter | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `specific_title_bonus_id` | `Id` | integer | Row number | — | — | no | verified |
| `title` | `title` | text | Internal title name, for example Legend_PrimaryRank | — | — | no | verified |
| `rank_index` | `rank_idx` | integer | Place or grade within the ranking (1 = best; for grandmaster titles 1 = lowest grade) | — | — | no | verified |
| `rank_type` | `rank_type` | integer | Ranking: 1 primary and 2 secondary battle points, 3 clan, 4 grandmaster | — | EPlayerRankingGroups | no | verified |
| `description` | `description` | text | English text for players; differs from the bonus list in places (row 1 says magic +7, the list says 10) | — | — | no | verified |
| `status` | `status` | integer | 1 = active; 1 in all rows | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `bonus` | JSON list; stored row by row in content.specific_title_bonus_effect |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `specific_title_bonus_pkey` | `(specific_title_bonus_id)` | 21 rows, 21 distinct ids |
| Unique | `specific_title_bonus_rank_type_rank_index_key` | `(rank_type, rank_index)` | 21 distinct pairs; the lookup the server needs |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The JSON column becomes a child table | The server needs the single values; a JSON text cannot be checked or edited safely | N-2 |
| 2 | `rank_idx` → `rank_index` | N-10: Rise spells the word out in `RankingIndex` | SDK |
| 3 | The bonus list wins over the description | The list is the machine-readable form | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Rows with another status or rank type (EPlayerRankingGroups also has 5 VerifyRank) are unknown | Phase 7 rankings | not in the recovered containers |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** specific_title_bonus_id 1 equals the source row column by column.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
