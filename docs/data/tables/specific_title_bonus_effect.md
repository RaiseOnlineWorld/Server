# `content.specific_title_bonus_effect` — single bonuses of each title

Mapping: [`../mapping/specific_title_bonus_effect.toml`](../mapping/specific_title_bonus_effect.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | `title_bonus_effect`, see 2c |
| Rows | 21 → 160 (one per list entry) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `SPESIFIC_TITLE_BONUS` | declared columns and types | verified |
| Client memory | `dump_ram_SPESIFIC_TITLE_BONUS.jsonl` (21 rows) | row data | verified |
| Enum | `EExternalBonusTypes`: the tags agree with the descriptions (7 = Max HP, 22 = gold) | tag meaning | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `specific_title_bonus_id` | `Id` | integer | Title the effect belongs to | — | — | no | verified |
| `bonus_type` | `tag` | integer | Kind of bonus | — | EExternalBonusTypes | no | verified |
| `value` | `value` | integer | Size of the bonus: percent if `is_percent`, else absolute; `bonus_clamp_limit` has the limits per kind | — | — | no | verified |
| `is_percent` | `isPercent` | boolean | Whether `value` is a percentage | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

### 2c. Extractor `title_bonus_effect`

| Item | Definition |
|---|---|
| Input | exactly one file, `dump_ram_SPESIFIC_TITLE_BONUS.jsonl`; no params |
| Output | one row per element of `bonus.titleBonuses`, in file order, then list order: `Id` (integer, from the line), `tag` (integer), `value` (integer), `isPercent` (bool) |
| Location | `<line>:$.bonus.titleBonuses[<index>]` |
| Dropped paths | `title`, `rank_idx`, `rank_type`, `description`, `status`: imported by `content.specific_title_bonus` from the same file |
| Errors (row error with location) | `bonus` is not a string or not valid JSON; the object has a key other than `titleBonuses`; an element lacks one of its three keys, has another key, or has a wrong type; the line has a key that is neither used nor dropped |
| Not an error | an empty `titleBonuses` list (no output row for that title) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `specific_title_bonus_effect_pkey` | `(specific_title_bonus_id, bonus_type)` | 160 entries, 160 distinct (Id, tag) pairs |
| Foreign key | `specific_title_bonus_effect_specific_title_bonus_id_fkey` | → `content.specific_title_bonus(specific_title_bonus_id)` `ON DELETE RESTRICT` | 0 of 160 violate it |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Key (title, bonus type) | Each type occurs at most once per title; a second one would be ambiguous and stops the import | data |

## 5. Open questions

None.

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** (1, 7) equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
