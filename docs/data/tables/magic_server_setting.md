# `content.magic_server_setting` — operator settings for `content.magic`

Pattern and reasons: [magic.md](magic.md) 4.7.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14c |
| Table comment | `server: operator settings for magic, inspired by HDKO; never written by the import` |
| Table status | guessed (proposal, K40) |
| Approval | 2026-12-07 (K69; HDKO-inspired columns of K53, placed apart by K52), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 2 after content 0134 (K244 (1)), which keeps an operator's own row for one of them and only fills in its new column; else one row per magic only when the operator sets a value |

## 1. Sources

### 1a. Base sources (Rise)

none. Rise has no such column; the server needs the values as operator settings.

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `magics.ice_light_rate` | `ice_lightning_status_rate` | Rise has no column for it | guessed |
| `magics.isopskill` | `is_operator_skill` | Rise has no column for it | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `magic_id` | — | integer | Magic the setting applies to (`content.magic.magic_id`) | — | — | no | guessed | primary key |
| `ice_lightning_status_rate` | — | integer | Chance that an ice or lightning skill also slows or stuns; NULL = no extra roll | — | — | yes | guessed | inspired by HDKO magics.ice_light_rate (124 of 4558 HDKO rows set it; HDKO MagicEngine CheckIceLightSpeed). Rise puts slow and stun into MAGIC_TYPE4 rows that 80 damage spells do not name (open question 2), so the server may need such a chance |
| `is_operator_skill` | — | boolean | Skill only for game masters; NULL = not marked | — | — | yes | guessed | inspired by HDKO magics.isopskill (383 HDKO rows). Rise has GM authorities (AuthorityTypes 0, 250) and GM skills such as "Sigil of Monster Summon", but no flag in MAGIC |
| `success_rate_percent` | — | integer | Stands in for `content.magic.success_rate`, the chance of a debuff | percent | — | yes | guessed | K244 (1), content 0134: `Thunder Shock` 30162008 and 30319608 hold 100 in the build and stun for 3 s at a cooldown of 0.3 s; 5, as the skill's two other copies 30154928 and 30320592 |

NULL in a column = not set: the server uses the Rise behavior. Column comments: `HDKO: <table.column>` (N-24).

### 2a. Guessed columns

all; the table is a proposal until the combat phase uses it.

### 2b. Source columns not imported

none (no source).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_server_setting_pkey` | `(magic_id)` | at most one setting row per magic |
| Foreign key | none | planned `magic_id` → `content.magic(magic_id)` | a client patch may remove a magic; a constraint would then block the import (R-DATA-4: the import must not depend on operator tables). The import report lists setting rows whose magic no longer exists |
| Index | none | | read completely at boot with its parent |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Separate table instead of columns in `magic` | K52 and R-DATA-4: the import rewrites imported tables; operator values must survive a re-import | K52 |
| 2 | One row only when the operator sets something; NULL columns mean "use Rise" | no copy of 1891 rows; a missing row and a NULL behave the same | K52 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does the official server use such a value at all (observation) | combat phase | observation (K33); the KO behavior is the reference (magic.md 4.6) |

## 6. Verification

- **Mapping vs migration:** the columns, types and nullability of the mapping equal `information_schema.columns`.
- **Import independence:** an import of the 14c tables leaves this table unchanged.
