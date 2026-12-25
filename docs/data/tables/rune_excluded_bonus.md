# `content.rune_excluded_bonus` — bonuses a permanent rune never gets

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 5, Task 3 |
| Table status | verified (the rule is official) |
| Approval | approved 2026-12-22 (K234 (1)); migration content 0230 |
| Extractor | none |
| Rows | 4 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official patch notes 10.0.4 | `docs/research/web/tables/05-rune-rules.csv` | Max Weight, Int Bonus, Curse Resistance and MP Bonus were removed from the rune pools | official |

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `rune_type` | — | smallint | the bonus that is left out | — | ERuinType | no | verified |
| `reason` | — | text | why, with the source | — | — | no | verified |

### 2a. Guessed columns

None. The rule holds for the permanent runes only: the pools of temporary and shoulder runes are newer than the patch and list MP and Max Weight again, so they are used as they are (`guessed`).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rune_excluded_bonus_pkey` | `(rune_type)` | one row per bonus |
| Check | `rune_excluded_bonus_rune_type_check` | `rune_type >= 2` | 0 and 1 are the locked and the empty socket |
| Check | `rune_excluded_bonus_reason_check` | `reason <> ''` | a row names its source |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | A table, not deleted rows of `content.rune_stone_type` | an import would bring the rows back (R-DATA-4) |
| 2 | A table, not a setting | `content.mechanic_setting` holds one number per key, this is a list |

## 5. Open questions

None.

## 6. Verification

`ro_content::rune` (`removed_bonuses_never_come`), `ro-content/tests/phase3_items_real/runes.rs` (heavy, real snapshot).
