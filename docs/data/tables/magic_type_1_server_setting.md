# `content.magic_type_1_server_setting` — operator settings for `content.magic_type_1`

Pattern and reasons: [magic.md](magic.md) 4.7.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14c |
| Table comment | `server: operator settings for magic_type_1, inspired by HDKO; never written by the import` |
| Table status | guessed (proposal, K40) |
| Approval | 2026-12-07 (K69; HDKO-inspired columns of K53, placed apart by K52), recorded in `_approvals.md` |
| Extractor | none |
| Rows | none after the migration; one row per magic only when the operator sets a value |

## 1. Sources

### 1a. Base sources (Rise)

none. Rise has no such column; the server needs the values as operator settings.

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `magic_type1.adddmgperctouser` | `player_damage_percent` | Rise has no column for it | guessed |
| `magic_type1.adddmgperctonpc` | `monster_damage_percent` | Rise has no column for it | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `magic_id` | — | integer | Magic the setting applies to (`content.magic_type_1.magic_id`) | — | — | no | guessed | primary key |
| `player_damage_percent` | — | integer | Damage factor against players in percent; NULL = unchanged | percent_x1 | — | yes | guessed | inspired by HDKO magic_type1.adddmgperctouser (PvP multiplier, 38 HDKO rows not 100). A server balance setting for PvP |
| `monster_damage_percent` | — | integer | Damage factor against monsters in percent; NULL = unchanged | percent_x1 | — | yes | guessed | inspired by HDKO magic_type1.adddmgperctonpc (PvE multiplier) |

NULL in a column = not set: the server uses the Rise behavior. Column comments: `HDKO: <table.column>` (N-24).

### 2a. Guessed columns

all; the table is a proposal until the combat phase uses it.

### 2b. Source columns not imported

none (no source).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_1_server_setting_pkey` | `(magic_id)` | at most one setting row per magic |
| Foreign key | none | planned `magic_id` → `content.magic_type_1(magic_id)` | a client patch may remove a magic; a constraint would then block the import (R-DATA-4: the import must not depend on operator tables). The import report lists setting rows whose magic no longer exists |
| Index | none | | read completely at boot with its parent |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Separate table instead of columns in `magic_type_1` | K52 and R-DATA-4: the import rewrites imported tables; operator values must survive a re-import | K52 |
| 2 | One row only when the operator sets something; NULL columns mean "use Rise" | no copy of 1891 rows; a missing row and a NULL behave the same | K52 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does the official server use such a value at all (observation) | combat phase | observation (K33); the KO behavior is the reference (magic.md 4.6) |

## 6. Verification

- **Mapping vs migration:** the columns, types and nullability of the mapping equal `information_schema.columns`.
- **Import independence:** an import of the 14c tables leaves this table unchanged.
