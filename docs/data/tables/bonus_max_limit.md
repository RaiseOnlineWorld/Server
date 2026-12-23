# `content.bonus_max_limit` — upper limits for bonuses from sets, items and professions

Mapping: [`../mapping/bonus_max_limit.toml`](../mapping/bonus_max_limit.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 60 → 60 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `BONUS_MAXLIMIT` | declared columns and types | verified |
| Client memory | `dump_ram_BONUS_MAXLIMIT.jsonl` (60 rows) | row data | verified |
| SDK struct | `BONUS_MAXLIMIT`, enum `EBonusMaximumLimitType`, `getBonusMaximumLimit(BonusType)` | shape, key | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `limit_type` | `Id` | integer | What is limited | — | EBonusMaximumLimitType | no | verified |
| `description` | `Description` | text | English description, stored as in the source (types 16 and 17 say "Herbalism" although the enum says Harvesting) | — | — | no | verified |
| `value` | `Value` | integer | Highest allowed total of this bonus, in the unit of the bonus itself: percent for XP and speed rows; absolute for weight (5000) | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `bonus_max_limit_pkey` | `(limit_type)` | 60 rows, ids 1..60 distinct |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No unit in the mapping | The unit differs per row; the enum value decides | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of the combat rows 40..53, 55 and 56 (attack, defense, leech, damage, points per kill, anti-defense, resistance) | Phase 3 combat | follow the caller when the stat formulas are resolved |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** limit_type 38 equals the source row column by column.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
