# `content.premium_exp` — experience bonus per premium kind and level bracket

Mapping: [`../mapping/premium_exp.toml`](../mapping/premium_exp.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 31 → 31 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `PREMIUM_ITEM_EXP` | declared columns and types | verified |
| Client memory | `dump_ram_PREMIUM_ITEM_EXP.jsonl` (31 rows) | row data | verified |
| SDK struct | `PREMIUM_ITEM_EXP : TableRowBase` | shape | verified |
| Client code | `GetPremiumPropertyBP`, case 6 (E-7) | lookup rule | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `premium_exp_id` | `nIndex` | integer | Row number | — | — | no | verified |
| `premium_type` | `Type` | smallint | Premium kind, see `premium_type` | — | — | no | verified |
| `minimum_level` | `MinLevel` | smallint | First character level of the bracket (inclusive) | — | — | no | verified |
| `maximum_level` | `MaxLevel` | smallint | Last character level of the bracket (inclusive) | — | — | no | verified |
| `percent` | `sPercent` | integer | Experience bonus in this bracket | percent_x1 | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

**Figures.** Brackets of one premium kind never overlap (checked for all 9 kinds). Row 0 is `(0, 0, 0, 0)`.

### 2c. Override (K52, K189)

`content.premium_exp_override` (migration `content/0050`, Phase 4 Task 14) has the form of `premium_type.md` 2c: key `premium_exp_id`, every other column nullable with NULL = the imported value, `source`, no foreign key. An import never touches it.

| `premium_exp_id` | Imported (type 1 Elite) | Override | Source |
|---|---|---|---|
| 3 | 51-65: 20 % | **51-60: 20 %** | K189: official shop text of 2026-12-19 |
| 4 | 66-75: 15 % | **61-75: 10 %** | same |
| 5 | 76-80: 10 % | **76-85: 5 %** | same |
| 6 | 81-85: 5 % | none | lies inside row 5 and says the same |

The key is the client's row number, so a client build that numbers its rows anew could put a change on another band. The loader refuses to start when two bands of one kind share a level with different percents, or when an override names a row the import no longer has; after an import of a new build, compare this table with the rows it names.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `premium_exp_pkey` | `(premium_exp_id)` | 31 rows, 31 distinct `nIndex` |
| Foreign key | `premium_exp_premium_type_fkey` | → `content.premium_type(premium_type)` `ON DELETE RESTRICT` | 0 of 31 rows violate it |
| Index | `premium_exp_premium_type_idx` | `(premium_type)` | lookup by premium kind; foreign key |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Lookup rule: the first row with equal premium kind and minimum_level <= level <= maximum_level; no row = 0 % | Client code | E-7 |
| 2 | `premium_exp_id` keeps the table name | N-9: the primary key of table t is `t_id`; `premium_exp` is the table name the user approved (K55), so the column follows it rather than K53's full-word rule | K55; naming standard N-9 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | All brackets end at level 85, `LEVEL_UP` goes to 100. Levels 86..100 get no bonus in the client. Intended? | none (the rule is followed as is) | observe a premium character above level 85 |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** premium_exp_id 7 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
