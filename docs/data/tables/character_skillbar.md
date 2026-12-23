# `game.character_skillbar` — skills on the shortcut bars

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14a |
| Table status | verified |
| Approval | 2026-12-07, K68 (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | at most 80 per character |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `SKILLSHOTCUT` (`uint8 Colum`, `uint8 slot`, `int32 SkillNo`), list `PlayerControllerNative.SkillShortCutDb` | columns | verified |
| TCP | 0x31 `skillShortcuts`, 3 logins | 80 entries each: 8 bars × 10 slots, every pair once; 56 or 59 of them empty (`SkillNo` 0) | observed |
| RPC | `ServerSaveShortCut(SkillShortCut: Array)` | the client saves the list as a whole | verified |
| Live RAM rows | `live_ram_DMCharacterData.jsonl` `SkillBarData` (48 bars) | same 8 × 10 layout | verified |

### 1b. Inspiration (HDKO, K40)

none. `user_skill_shortcuts` stores one binary block per character.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | owner | — | — | no | verified | |
| `bar` | `Colum` | smallint | bar, 0–7 | — | — | no | verified | |
| `slot` | `slot` | smallint | position in the bar, 0–9 | — | — | no | verified | |
| `magic_id` | `SkillNo` | integer | skill, the obfuscated Rise number of `content.magic` | — | — | no | verified | named after the referenced table (N-9); 14c keeps the Rise table name `magic` (K53) |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_skillbar_pkey` | `(character_id, bar, slot)` | no pair occurs twice in 3 × 80 entries |
| Foreign key | `character_skillbar_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Foreign key | `character_skillbar_magic_id_fkey` | `→ content.magic(magic_id)` `ON DELETE RESTRICT` | table of 14c (content 0003), created by game 0002. Violations: 0 of 45 non-empty entries of two captured characters and 0 of 1473 template entries; also potions on the bar have an id in `MAGIC`. Spelled out: `Colum` → `bar` (decision 1), `SkillNo` → `magic_id` |
| Check | `character_skillbar_bar_check` | `bar BETWEEN 0 AND 7` | the fixed size of the list |
| Check | `character_skillbar_slot_check` | `slot BETWEEN 0 AND 9` | the fixed size of the list |
| Index | `character_skillbar_magic_id_idx` | `(magic_id)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `Colum` → `bar` | misspelled `Column`, which is a reserved word (N-20, N-23); the value selects one of the eight bars | SDK, captures |
| 2 | Empty slots have no row; the encoder fills up to 80 entries in the order bar, slot | 0 is not a skill, so the foreign key can hold | captures |
| 3 | Saving replaces all rows of the character in one transaction. Before that the server checks the list from the client: at most 80 entries, bar 0–7, slot 0–9, no pair twice, every non-zero id present in `content.magic`. An invalid list is refused with a violation record (R-PROTO-7, R-SEC-3); it never reaches the foreign key | the client sends the whole list | RPC registry |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Round trip:** the 80 entries of a captured 0x31, written and read, give the same 80 entries in the same order.
