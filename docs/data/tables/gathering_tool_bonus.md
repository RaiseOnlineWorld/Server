# `content.gathering_tool_bonus` — gathering bonus per tool kind, quality and grade

Mapping: [`../mapping/gathering_tool_bonus.toml`](../mapping/gathering_tool_bonus.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | schema_only |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 as an empty design (K56; `_approvals.md`) |
| Extractor | none |
| Rows | 0 (no source rows) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `GATHERING_TOOLBONUS` | declared columns and types | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `gathering_tool_bonus_id` | `Id` | integer | Row number | — | — | no | verified |
| `item_kind` | `ItemKind` | integer | Tool kind, as in `gathering_tool` | — | EItemClass | no | guessed |
| `item_quality` | `ItemQuality` | integer | Quality class, as in `gathering_tool` | — | EItemClassQuality | no | guessed |
| `item_grade` | `ItemGrade` | integer | Upgrade grade | — | — | no | guessed |
| `speed_bonus_percent` | `SpeedBonus` | integer | Gathering speed bonus | percent_x1 | — | no | guessed |
| `experience_bonus_percent` | `XPBonus` | integer | Gathering experience bonus | percent_x1 | — | no | guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `item_kind` | same column name as in GATHERING_TOOLS, where it is proven |
| `item_quality` | same column name as in GATHERING_TOOLS, where it is proven |
| `item_grade` | same column name as in GATHERING_TOOLS, where it is proven |
| `speed_bonus_percent` | same column name as in GATHERING_TOOLS, where it is proven |
| `experience_bonus_percent` | same column name as in GATHERING_TOOLS, where it is proven |

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_tool_bonus_pkey` | `(gathering_tool_bonus_id)` | declared UNIQUE in the source |
| Check | `gathering_tool_bonus_item_grade_check` | `item_grade BETWEEN 0 AND 10` | grades of `gathering_tool` |
| Check | `gathering_tool_bonus_speed_bonus_percent_check`, `gathering_tool_bonus_experience_bonus_percent_check` | each `>= 0` | a negative bonus would slow the player down |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No unique rule on (kind, quality, grade) | Likely, but the lookup is unknown | — |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is it added to the bonus in `gathering_tool`, or an older form of it? `gathering_tool` already has both bonuses per item | whether it is needed at all | decide in the gathering phase; until then it stays empty |
| 2 | Gathering nodes, node loot, profession levels and recipes are outside group 14e | — | group 14i (K60) |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
