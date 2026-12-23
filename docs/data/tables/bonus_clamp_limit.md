# `content.bonus_clamp_limit` — limits for bonuses from titles, kings, clans and ranks

Mapping: [`../mapping/bonus_clamp_limit.toml`](../mapping/bonus_clamp_limit.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 51 → 51 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `BONUS_CLAMPLIMIT` | declared columns and types | verified |
| Client memory | `dump_ram_BONUS_CLAMPLIMIT.jsonl` (51 rows) | row data | verified |
| SDK struct | `BONUS_CLAMPLIMIT`, enum `EExternalBonusTypes`, `getBonusClampLimit(BonusType)` | shape, key | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `bonus_type` | `Id` | integer | Kind of bonus; descriptions 1..50 equal the enum names | — | EExternalBonusTypes | no | verified |
| `description` | `Description` | text | Name of the bonus | — | — | no | verified |
| `minimum_clamp` | `MinClamp` | integer | Lowest total when the bonus is an absolute number | — | — | no | verified |
| `maximum_clamp` | `MaxClamp` | integer | Highest total when the bonus is an absolute number | — | — | no | verified |
| `minimum_clamp_percent` | `MinClampPercent` | integer | Lowest total when the bonus is a percentage | percent_x1 | — | no | verified |
| `maximum_clamp_percent` | `MaxClampPercent` | integer | Highest total when the bonus is a percentage | percent_x1 | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `bonus_clamp_limit_pkey` | `(bonus_type)` | 51 rows, ids 0..50 distinct |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Name `bonus_type` for `Id` | `getBonusClampLimit` takes it as `BonusType`; names agree one by one (1 AllStat .. 50 CraftingDoubleXPRateBonus) | SDK; data |
| 2 | Not merged with `bonus_max_limit` | Different key enum and different sources of bonus | SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | 0 as minimum and maximum: "no bonus of this form allowed" or "no limit"? Types 45 and 47 have 0 everywhere | titles and ranks | read the native caller of `getBonusClampLimit` or observe |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** bonus_type 7 equals the source row column by column.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
