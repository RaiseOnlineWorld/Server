# `content.gathering_tool_bonus` — gathering bonus per tool

Mapping: [`../mapping/gathering_tool_bonus.toml`](../mapping/gathering_tool_bonus.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md). Tool: [`../../tools/ro-gamedb.md`](../../tools/ro-gamedb.md).

| Field | Value |
|---|---|
| Kind | imported, from build 2026-12-17 on (`first_build`) |
| Task group | 14e |
| Table status | verified rows; the two bonuses guessed in their effect (see 2a, K265 (1)) |
| Approval | approved 2026-12-07 as an empty design (K56); rows from the game database file approved 2026-12-23 (K265 (1)) |
| Extractor | none |
| Rows | build 2026-12-17: 704 → 704; build 2026-12-04: 0 (its snapshot has no game database file) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `schema/client_schema.sql`: `GATHERING_TOOLBONUS` | declared columns and types | verified |
| Client game database file | `game_db_GATHERING_TOOLBONUS.jsonl` (origin `gamedb`: `Content/Database/pakchunk0-game.pak`, read by `tools/ro-gamedb`, K265) | row data | verified |

The client never loads this table into RAM: no loader and no SDK struct reads it (K27), so it is not in any memory dump. The server-side loader of the official server is not in the client.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_id` | `Id` | integer | The tool's item number. All 704 rows of build 2026-12-17 are an `Id` of `GATHERING_TOOLS` (`content.gathering_tool.item_id`) | — | — | no | verified |
| `item_kind` | `ItemKind` | integer | Tool kind, as in `gathering_tool` | — | EItemClass | no | guessed |
| `item_quality` | `ItemQuality` | integer | Quality class, as in `gathering_tool` | — | EItemClassQuality | no | guessed |
| `item_grade` | `ItemGrade` | integer | Upgrade grade | — | — | no | guessed |
| `speed_bonus_percent` | `SpeedBonus` | integer | Gathering speed bonus | percent_x1 | — | no | guessed |
| `experience_bonus_percent` | `XPBonus` | integer | Gathering experience bonus | percent_x1 | — | no | guessed |

### 2a. Guessed columns, and the contradiction with `gathering_tool`

| Column | Basis |
|---|---|
| `item_kind`, `item_quality`, `item_grade` | same column name as in GATHERING_TOOLS, where it is proven. For the same tool the values differ from `gathering_tool` in 11 rows (kind) and 22 rows (quality) |
| `speed_bonus_percent`, `experience_bonus_percent` | K265 (1): these bonuses apply to gathering until a recording decides |

The two tables contradict each other. For the same 704 tools, `GATHERING_TOOLS` (the table the client loads and shows in the tool's window) has another speed bonus for 315 tools and another experience bonus for 497 tools. For 280 of them `GATHERING_TOOLS` says 0, while this table gives up to 156 % speed and 60 % experience. K401 (1) (P9-264) settles the use: a tool gives its own `GATHERING_TOOLS` bonus where that names one, else this table's row, never the sum (each alone equals the official legendary tool table, forum F 30895). `ro_content::gathering::GatheringTable::bonus_of`.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_tool_bonus_pkey` | `(item_id)` | declared UNIQUE in the source |
| Check | `gathering_tool_bonus_item_grade_check` | `item_grade BETWEEN 0 AND 10` | grades of `gathering_tool` |
| Check | `gathering_tool_bonus_speed_bonus_percent_check`, `gathering_tool_bonus_experience_bonus_percent_check` | each `>= 0` | a negative bonus would slow the player down |
| Checked reference | — | `item_id` → `content.gathering_tool(item_id)`, 0 violations expected | every row is a tool; not a foreign key, so a later build may carry a tool in one table before the other |

Content 0173 renamed the key from `gathering_tool_bonus_id` (the empty design took `Id` for a row number) to `item_id`.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No unique rule on (kind, quality, grade) | the key is the tool's item number | — |
| 2 | Rows from the game database file, from build 2026-12-17 on | the table is in no memory dump | K265 (1), (3) |
| 3 | This table's bonuses apply, not those of `gathering_tool`, until a recording decides | user decision | K265 (1) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which bonus does the official server apply, this table's or `gathering_tool`'s? | the gathering speed and experience | a recording of gathering with an upgraded tool (K265 (1)) |
| 2 | Gathering nodes, node loot, profession levels and recipes are outside group 14e | — | group 14i (K60) |

## 6. Verification

- **Import:** build 2026-12-17 imports 704 rows; build 2026-12-04 empties the table and records 0 rows (`first_build`).
- **Constraints:** one refused insert per check and unique rule.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
- **Reference:** every `item_id` is a row of `content.gathering_tool`.
