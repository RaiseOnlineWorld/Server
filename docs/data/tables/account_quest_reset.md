# `game.account_quest_reset` — last daily quest reset of an account

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK function | `GameManeger.GetUserQuestDataJson(character_id, QuestList, ResetedQuestInfo, ResetQuestCharacter, ResetQuestAccount)` | the loader resets per character and per account | verified |
| Enum | `EQuestDailyResetType` {All 0, Character 1, Account 2} | the two scopes | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `account_id` | — | bigint | owner | — | — | no | verified | server: new |
| `reset_at` | — | timestamptz | last daily quest reset of the account scope (EQuestDailyResetType Account) | — | — | no | guessed | server: new. The loader GetUserQuestDataJson(character_id, QuestList, ResetedQuestInfo, ResetQuestCharacter, ResetQuestAccount) reports whether a character and an account reset happened, so the last reset must be known per character and per account; no Rise column holds it |

### 2a. Guessed columns

- `reset_at`: server: new. The loader GetUserQuestDataJson(character_id, QuestList, ResetedQuestInfo, ResetQuestCharacter, ResetQuestAccount) reports whether a character and an account reset happened, so the last reset must be known per character and per account; no Rise column holds it.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `account_quest_reset_pkey` | `(account_id)` | one marker per owner |
| Foreign key | `account_quest_reset_account_id_fkey` | `account_id → game.account(account_id)` `ON DELETE RESTRICT` | group 14a; created by the cross-group migration game 0010 (ruling P64) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Separate tables for the two scopes | each can have a foreign key; `All` resets both | — |
| 2 | Not a column of `game.account` | keeps group 14a unchanged; can be merged into it at approval | — |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Time zone and time of the reset~~ decided: 22:00 Turkish time (K219 (5), `crates/ro-game/src/game_day.rs`). Which quests it clears (`quest_reset_hash`, empty) | content of `quest_reset_hash` | observation |

## 6. Verification

- **Round trip:** reset once; the marker equals the reset time.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
