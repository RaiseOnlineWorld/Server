# `content.quest_rule_override` — rules of a quest that we change against the data

Mapping: [`../mapping/quest_rule_override.toml`](../mapping/quest_rule_override.toml).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 5, Task 2 |
| Table status | guessed (our own table) |
| Approval | approved 2026-12-22 (K230 (3); `_approvals.md`); migration content 0201 |
| Extractor | none |
| Rows | 2, written by `ro-import import` after the import (section 2c) |

## 1. Sources

### 1a. Base sources (Rise)

none. The rule of the data is in [`quest.md`](quest.md).

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | — | integer | the quest | — | — | no | guessed | server: new |
| `repeat_hours` | — | integer | hours until the quest may be taken again, instead of `quest.repeat_hours` | hours | — | yes | guessed | server: new; NULL = the value of the data |
| `reason` | — | text | why the data is not followed | — | — | no | guessed | server: new |

### 2a. Guessed columns

All, as a table of our own.

### 2b. Source columns not imported

none

### 2c. Rows

| Quest | `repeat_hours` | Data | Reason |
|---|---:|---:|---|
| `DorionQuest/85Quest/DefeatingEliteMonstersI` | 168 | 1 | K228 (3): the title says once a week; 800 million experience |
| `DorionQuest/85Quest/DefeatingEliteMonstersII` | 168 | 1 | the same; 1 billion experience |

- `tools/ro-import/src/quest_decisions.rs` holds them by quest key and adds the ones that are missing after every import. A migration cannot: our quest numbers exist only after an import.
- A row that exists is never changed. To undo a decision, set `repeat_hours` to NULL or another value; **a deleted row comes back** with the next import.
- The client follows the server: it compares the `RepeatableDate` that the server sends. A date that is stored already is not changed by a later row.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_rule_override_pkey` | `(quest_id)` | one rule set per quest |
| Foreign key | `quest_rule_override_quest_id_fkey` | `quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | the registry never deletes a row; a patch that removes the quest must be declared (`quest_map.md` rule 5) |
| Check | `quest_rule_override_repeat_hours_check` | `repeat_hours > 0` | 0 would mean "never again" and "no change" at once |
| Check | `quest_rule_override_reason_check` | `reason <> ''` | no change without its reason |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | An own table instead of changing `content.quest` | the next import would undo the change | K228 (3), K52 |
| 2 | Only `repeat_hours` today | nothing else is changed; another rule is one more nullable column | — |
| 3 | The rows move when Phase 8 builds its general override table | one place for overrides | Phase 5 plan |

## 5. Open questions

none

## 6. Verification

`crates/ro-content/tests/quests.rs` (rule), `phase5_quests.rs` (loader, checks), `phase5_quests_real.rs` (the two rows on the real data, an import keeps them); mapping vs migration: group 14d.
