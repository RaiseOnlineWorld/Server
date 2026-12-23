# `content.gathering_tool` — requirements and bonuses of gathering tools

Mapping: [`../mapping/gathering_tool.toml`](../mapping/gathering_tool.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 979 → 979 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `GATHERING_TOOLS` | declared columns and types | verified |
| Client memory | `dump_ram_GATHERING_TOOLS.jsonl` (979 rows) | row data | verified |
| SDK struct | `GatheringTools` (13 x int32, same order) | member names | verified |
| Client code | `getGatheringToolData`; widget `KarakterMenuText` (E-9) | unit of the speed bonus | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_id` | `Id` | integer | Full item number of the tool | — | — | no | verified |
| `item_kind` | `ItemKind` | integer | Tool kind, 150 mining .. 157 herbalism; equals the item Kind | — | EItemClass | no | verified |
| `item_quality` | `ItemQuality` | integer | Quality class; equals the item ItemClass | — | EItemClassQuality | no | verified |
| `item_grade` | `ItemGrade` | integer | Upgrade grade +0..+10; equals the "(+n)" of the item name | — | — | no | verified |
| `item_level` | `ItemLevel` | integer | Tool level 1..50 | — | — | no | verified |
| `player_level_minimum` | `PlayerLevelMin` | integer | Lowest character level that may use the tool | — | — | no | verified |
| `player_level_maximum` | `PlayerLevelMax` | integer | Highest character level (100 in all rows) | — | — | no | verified |
| `gathering_level_minimum` | `GatheringLevelMin` | integer | Lowest level in the gathering profession | — | — | no | verified |
| `gathering_level_maximum` | `GatheringLevelMax` | integer | Highest level in the gathering profession (60 in all rows) | — | — | no | verified |
| `crafting_type` | `CraftingType` | integer | Profession the tool is for | — | CraftSytemType | no | verified |
| `speed_bonus_percent` | `SpeedBonus` | integer | Gathering speed bonus; the character window adds it to the class and premium percentages | percent_x1 | — | no | verified |
| `experience_bonus_percent` | `XPBonus` | integer | Gathering experience bonus | percent_x1 | — | no | verified |
| `can_upgradeable` | `CanUpgradeable` | integer | 1 = the tool can be upgraded, 0 = not | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_tool_pkey` | `(item_id)` | 979 rows, 979 distinct items |
| Foreign key | `gathering_tool_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | 0 of 979 rows violate it |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Primary key `item_id` instead of `gathering_tool_id` | `Id` is the item number in all rows (kind, quality and grade equal the item in 979 of 979) | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What does the server do when a tool is used outside the level range? | gathering phase | client error codes EquipLevelNotInRange and ObjectLevelError exist; observe |
| 2 | Gathering nodes, node loot, profession levels and recipes are outside group 14e | — | group 14i (K60) |
| 3 | 14i `fishing_rod` also holds the fishing rods; its 49 tool assets are the +0 items of this table and the bonuses agree | — | reconciled by group 14i |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** item_id 191331000 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
