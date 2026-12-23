# `content.quest_reset_hash` — quests cleared by the daily reset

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
| Client strings | `quest.addresetquesthash`, `quest.clearresetquesthash`, `quest.dumpresetquesthash` ("Total Added Quest Num : %d") | a server-side set of quest hashes | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_hash` | `QuestHash` | integer | quest hash that the daily reset clears | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_reset_hash_pkey` | `(quest_hash)` | a set |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Schema only (K27) | the client has the commands but no values | — |
| 2 | Keyed by hash, not by quest_id | the commands take hashes, and a hash covers every quest of that name | client strings |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which hashes the official server resets, and whether per character, account or both | content of the table | observation |

## 6. Verification

- **Round trip:** none (no rows in Phase 0).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
