# `content.magic_effect_row_copy` — the effect row of a twin for a skill that has none

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 4, Task 38c |
| Table status | guessed |
| Approval | 2026-12-22 (K244 (2); the rows: K241 (4), K242 (3)); migration content/0134; the two `Actor Shocking Footsteps` rows content/0180 (SK-1, K244 (2)); the two beginner `Dash` rows content/0186 (K318, K241 (4)) |
| Extractor | none |
| Rows | 21, for 20 skills |

## 1. Sources

| Source | What it gives | Status |
|---|---|---|
| `content.magic` | the 16 skills name an effect type | verified |
| `content.magic_type_2`, `content.magic_type_3`, `content.magic_type_4` | no row of that type under their number, and the row of the skill with the same name | verified |

HDKO (K40): nothing taken.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `magic_id` | — | integer | the skill without a row of its own | — | — | no | guessed | |
| `effect_type` | — | smallint | 2 = `magic_type_2`, 3 = `magic_type_3`, 4 = `magic_type_4` | — | — | no | guessed | |
| `copied_from_magic_id` | — | integer | the skill whose row of that type it takes | — | — | no | guessed | |
| `row_status` | — | text | `verified`, `observed` or `guessed` | — | — | no | guessed | |

### 2a. Guessed columns

All: that the twin's row holds for the skill as well is a guess.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_effect_row_copy_pkey` | `(magic_id, effect_type)` | one row for each skill and type |
| Foreign key | none | — | the import fills the skill tables after the migrations |

A table of its own and not a column of the `*_server_setting` tables: the report lists setting rows without their parent row as left over, and here the missing parent is the point.

## 4. Rows

| Skill | Without a row | Type | Copied from | Row |
|---|---|---|---|---|
| Slam (dungeon dragon by difficulty; the last also Thunderbreath) | 29951090, 29951085, 29951080, 29951075 | 4 | 29951068 | stun 3 s, radius 1000 |
| Lightning Strike | 29951091, 29951086, 29951081, 29951076 | 4 | 29951066 | stun 3 s |
| Shocking | 29951092, 29951087, 29951082, 29951077 | 4 | 29951067 | stun 3 s |
| Hatred (Lunaskar Magician) | 30249182 | 3 | 30319179 (Protean) | -1015 fire |
| Thunder Shock (Protean Magician) | 30319608 | 3, 4 | 30162008 (Lunaskar) | -118 lightning; stun 3 s, 5 % (`magic_server_setting.success_rate_percent`) |
| Actor Shocking Footsteps (Protean pages 2097, 2107; the effect skills of the placed `Shocking Footsteps`, SK-1) | 29979086, 29924566 | 4 | 29923582, 29926342 (Lunaskar pages 1097, 1107) | pin: speed 1 % for 7 s; the text says "stunned for 3 sec", the Lunaskar rows say a 7 s pin |
| Dash (beginner Rogue, pages 1020 and 2020) | 30154405, 30311877 | 4 | 30159581, 30324861 (pages 1070 and 2070, the same text) | speed 150 % for 600 s (`BuffType` 6) |
| Thunderbolt (second job: Protean and Lunaskar Rogue pages 1075, 2075) | 30160113, 30325265 | 2 | 30161097, 30326377 (master job) | an arrow of 344 %; other second-job arrows are weaker than their master copies (`Long Shot` 215 against 248), so 344 is not certain |

The loader (`ro_content::load::magic_correction`) adds a copy only while the skill has no row of its own, so an import of 17.0.0 that brings one wins at once. Then the row here can go.

## 5. Open questions

| # | Question | Who |
|---|---|---|
| 1 | Does the running client of 2026-12-17 hold these rows? | reverse engineering |
