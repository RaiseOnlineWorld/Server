# `game.chat_report` — reports about chat

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0236_chat_report.sql` |
| Rows | one per report |

## 1. Sources

| Source | What it gives |
|---|---|
| client RPC `ReportPMChat(TargetUserName, LogTitle, LogBody)` | who, a title and the text |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `chat_report_id` | — | bigint identity | — | no | guessed |
| `reporter_character_id` | — | bigint | who reports | no | guessed |
| `target_character_id` | `ReportPMChat.TargetUserName` | bigint | — | no | verified |
| `title` | `ReportPMChat.LogTitle` | text | — | no | verified |
| `body` | `ReportPMChat.LogBody` | text | — | no | verified |
| `created_at` | — | timestamptz | — | no | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `chat_report_pkey` | PRIMARY KEY (chat_report_id) |
| `chat_report_reporter_character_id_fkey` | FOREIGN KEY (reporter_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `chat_report_target_character_id_fkey` | FOREIGN KEY (target_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `chat_report_length_check` | CHECK (char_length(title) <= 200 AND char_length(body) <= 4000) |
| `chat_report_created_at_idx` | index (created_at) |
| `chat_report_reporter_character_id_idx` | index (reporter_character_id) |
| `chat_report_target_character_id_idx` | index (target_character_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The target is stored as a character, not as the name | names change |
| 2 | The text is personal: it is in no log line, and the type's `Debug` hides it | R-SEC-1 |

## 5. Open questions

- How long reports are kept is not decided.

## 6. Verification

Task 19.
