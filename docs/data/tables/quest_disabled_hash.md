# `content.quest_disabled_hash` — quests that may not be turned in, by hash

| Field | Value |
|---|---|
| Kind | schema_only |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — |
| Rows | none in Phase 0 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | list at 0x14C33F8E8, read by 0x1455E7060 and 0x1455CDA00, changed by a console command (hash, on/off) at 0x14570B760 | turn-in refused with `QuestHasBeenDisabled` | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_hash` | `QuestHash` | integer | quest hash that may not be turned in (EQuestTurnStatus QuestHasBeenDisabled) | — | — | no | verified | client code 0x1455E7060, 0x1455CDA00 |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_disabled_hash_pkey` | `(quest_hash)` | a set |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Schema only (K27) | no values in the client | — |
| 2 | Kept apart from the disabled registrations | those act per path and nation, this one per hash | client code |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Name of the console command; is the list ever filled on the official server? | nothing until used | observation |

## 6. Verification

- **Round trip:** none (no rows in Phase 0).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
