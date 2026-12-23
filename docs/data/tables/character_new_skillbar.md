# `content.character_new_skillbar` — start skill bar of a new character per nation and class (start template, K98 O-2)

One row per shortcut a new character of a nation and class starts with. Character creation copies the rows of the request's nation and class into `game.character_skillbar` inside the K68 creation transaction. Companion of `content.character_new_value`. `docs/phase-1/character-values.md` §3c lists the skill bar among the start values; the user kept the table (K101). Mapping: `docs/data/mapping/character_new_skillbar.toml`; migration `migrations/content/0013_character_new.sql`.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 1 Task 20 (K98 O-2, K101) |
| Table status | guessed (server-owned; every column is `server: new`) |
| Approval | 2026-12-08, K101 (`docs/data/tables/_approvals.md`) |
| Extractor | none (not imported) |
| Rows | 0 by default (K98 O-2: the normal start is empty); written by the operator |

## 1. Sources

### 1a. Base sources (Rise)

No Rise source names a start skill bar; the captured level-1 characters were not seen with their own 0x31 (`character-values.md` §3c). Rise defines the target only:

| Source | Location | What it gives | Status |
|---|---|---|---|
| Approved table | `game.character_skillbar` (`character_skillbar.md`): `bar` 0–7, `slot` 0–9, `magic_id` | layout of the bar; empty slots have no row | verified |
| Imported table | `content.magic` (14c): `magic_id` | skill existence (potions on the bar also have a `magic_id`) | verified |

### 1b. Inspiration (HDKO, K40)

none. HDKO writes an empty `user_skill_shortcuts` block at creation (`CREATE_NEW_CHAR`) and has no template for it.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `nation` | — | integer | part of the primary key: nation of the new character | — | Nation | no | guessed | server: new; as `content.character_new_value` |
| `character_class` | — | integer | part of the primary key: class as the client sends it (0–3) | — | CharacterClass | no | guessed | server: new; as `content.character_new_value` |
| `bar` | — | smallint | part of the primary key: bar, 0–7 | — | — | no | guessed | server: new; same type and range as `game.character_skillbar.bar` |
| `slot` | — | smallint | part of the primary key: position in the bar, 0–9 | — | — | no | guessed | server: new; same type and range as `game.character_skillbar.slot` |
| `magic_id` | — | integer | skill or usable item on the shortcut, `content.magic.magic_id` | — | — | no | guessed | server: new; as `game.character_skillbar.magic_id` |

### 2a. Guessed columns

All five: server-owned, no Rise counterpart.

### 2b. Source columns not imported

Not an imported table.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_new_skillbar_pkey` | `(nation, character_class, bar, slot)` | as `character_skillbar_pkey` |
| Check | `character_new_skillbar_bar_check` | `bar BETWEEN 0 AND 7` | the target's check (fixed list size, not an enum) |
| Check | `character_new_skillbar_slot_check` | `slot BETWEEN 0 AND 9` | same |

No foreign key to `content.magic` (K52, K69: a server-owned table never ties the import). The content loader checks at server start and refuses to start on a failure: `magic_id` exists in `content.magic`. A row of a pair that is not creatable is never read.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Same layout as `game.character_skillbar`, so creation copies rows one to one | one shape for the bar | `character_skillbar.md` |
| 2 | Whether the skill on the bar is usable by the class at level 1 is not checked: the bar only holds shortcuts, the skill use is checked when it is cast | the client stores any shortcut the player drags | `character_skillbar.md` |

## 5. Open questions

none. The table stays (K101).

## 6. Verification

- **Default:** after the migration the table is empty (db test).
- **Loader:** a test per loader check, with a vacuum guard (R-TEST-3).
- **Creation:** a character created for a pair with rows has exactly those shortcuts (in-memory repository; db test of the K68 transaction).
- **Constraints:** a positive and a negative test per CHECK.
