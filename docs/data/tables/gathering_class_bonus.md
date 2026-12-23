# `content.gathering_class_bonus` — gathering and crafting speed bonus per profession and class

Mapping: [`../mapping/gathering_class_bonus.toml`](../mapping/gathering_class_bonus.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 18 → 18 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `GATHERING_BONUS` | declared columns and types | verified |
| Client memory | `dump_ram_GATHERING_BONUS.jsonl` (18 rows) | row data | verified |
| SDK struct | `GATHERING_BONUS` | shape | verified |
| Client code | `getTurnBonusPercentByClass` (E-9) | lookup by profession; class 1..4; otherwise 0 | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `gathering_class_bonus_id` | `Id` | integer | Row number; equals `gathering_type` in all rows | — | — | no | verified |
| `description` | `description` | text | English name of the profession | — | — | no | verified |
| `gathering_type` | `gathering_type` | integer | Profession | — | CraftSytemType | no | verified |
| `warrior_turn_speed_percent` | `warrior_turn_speed_percent` | integer | Speed bonus of warriors | percent_x1 | — | no | verified |
| `rogue_turn_speed_percent` | `rogue_turn_speed_percent` | integer | Speed bonus of rogues | percent_x1 | — | no | verified |
| `mage_turn_speed_percent` | `mage_turn_speed_percent` | integer | Speed bonus of mages | percent_x1 | — | no | verified |
| `priest_turn_speed_percent` | `priest_turn_speed_percent` | integer | Speed bonus of priests | percent_x1 | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_class_bonus_pkey` | `(gathering_type)` | 18 rows, 18 distinct `gathering_type`; the schema declares it UNIQUE |
| Unique | `gathering_class_bonus_gathering_class_bonus_id_key` | `(gathering_class_bonus_id)` | the schema declares `Id` as primary key |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Name `gathering_class_bonus` | The table is a bonus per class; `gathering_bonus` would not say so and would be confused with `gathering_tool_bonus` | N-2 |
| 2 | Primary key `gathering_type` | The only key the client looks up | E-9 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Kurian has no column. The client function returns 0 for every class other than these four | gathering phase | observe a Kurian |
| 2 | Gathering nodes, node loot, profession levels and recipes are outside group 14e | — | group 14i (K60) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** gathering_type 8 equals the source row column by column.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
