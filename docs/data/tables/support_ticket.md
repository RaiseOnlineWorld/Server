# `game.support_ticket`, `game.support_ticket_message` — support tickets and their messages

What the feature does, its pages and its protection: [`../../phase-8/support-tickets.md`](../../phase-8/support-tickets.md).

| Field | Value |
|---|---|
| Kind | dynamic (server-written); the messages append-only |
| Task group | Phase 8 (K301 (3), K308 (6)) |
| Table status | guessed (our own tables) |
| Approval | approved 2026-12-24 (K308 (6); `_approvals.md`), migration game/0458 |
| Extractor | none |
| Rows | none at install; one ticket per request of a player, one message per text written |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client UI | `UserInterface/WebShop/WebTicketSystem` (`docs/phase-9/re-p9-static-batch10.md` P8-T1, batch 13) | the ticket window is a web page like the web shop, opened with `?sessionKey=&user_id=`; no game record carries ticket text | verified |

The official server's ticket store is not visible to the client: the columns are ours.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

### `game.support_ticket`

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `support_ticket_id` | — | bigint | the ticket's number, shown to the player and the GM | — | — | no | guessed | identity |
| `account_id` | — | bigint | the account that opened it | — | — | no | guessed | FK `game.account`; nobody else but a GM sees it |
| `character_id` | — | bigint | the character in the game when it was opened | — | — | yes | guessed | FK `game.character`; a character is never deleted (`deleted_at`) |
| `category` | — | smallint | what it is about | — | `ro_db::support_ticket::TicketCategory`: 1 account, 2 items, 3 bug, 4 report a player, 5 other | no | guessed | our own list |
| `status` | — | smallint | 1 open (waits for a GM), 2 answered (waits for the player), 3 closed | — | `TicketStatus` | no | guessed | a player's message makes it open again, a GM's answer answered |
| `created_at`, `updated_at` | — | timestamptz | opened; last message or change | — | — | no | guessed | server clock |
| `closed_at`, `closed_by_account_id` | — | timestamptz, bigint | when and by whom it was closed | — | — | yes | guessed | both or neither, exactly when the status is 3 |
| `player_unread` | — | boolean | a GM answered or closed it and the player has not looked since | — | — | no | guessed | the page marks it; meant for the badge count too (see section 5) |
| `gm_unread` | — | boolean | the player wrote and no GM has looked since | — | — | no | guessed | the GM's list puts these first |

### `game.support_ticket_message`

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `support_ticket_message_id` | — | bigint | row number; a later message has a higher one | — | — | no | guessed | identity |
| `support_ticket_id` | — | bigint | its ticket | — | — | no | guessed | FK |
| `written_at` | — | timestamptz | server time | — | — | no | guessed | — |
| `author_account_id` | — | bigint | the player's account or the GM's | — | — | no | guessed | FK `game.account` |
| `from_gm` | — | boolean | written by a GM in the web panel | — | — | no | guessed | — |
| `body` | — | text | the text | characters | — | no | guessed | 1 to 2000 characters (guessed); personal data: never logged, never in a `Debug` output |

### 2a. Guessed columns

All, as tables of our own.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary keys | `support_ticket_pkey`, `support_ticket_message_pkey` | identity | — |
| Foreign keys | `support_ticket_account_id_fkey`, `support_ticket_character_id_fkey`, `support_ticket_closed_by_account_id_fkey`, `support_ticket_message_support_ticket_id_fkey`, `support_ticket_message_author_account_id_fkey` | `ON DELETE RESTRICT` | — |
| Checks | `support_ticket_category_check`, `support_ticket_status_check`, `support_ticket_closed_check`, `support_ticket_updated_at_check`, `support_ticket_message_body_check` | 1 to 5; 1 to 3; closed exactly with its time and closer; not changed before opened; 1 to 2000 characters | — |
| Indexes | `support_ticket_account_id_updated_at_idx`, `support_ticket_status_updated_at_idx`, `support_ticket_character_id_idx`, `support_ticket_closed_by_account_id_idx`, `support_ticket_message_support_ticket_id_written_at_idx`, `support_ticket_message_author_account_id_written_at_idx` | — | the player's list; the GM's list by state; the foreign keys; a ticket's messages in order; a player's messages of the last hour |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | At most 3 tickets of an account that are not closed, at most 10 messages of a player an hour (guessed) | a player cannot fill the GMs' list; counted under a lock of the account row, so two requests at once cannot both pass | `ro_db::support_ticket` |
| 2 | Every GM answer and close writes a `game.account_event` row (kind `GmCommand`, source `Gm`, actor the GM, detail `support ticket <n> answered`/`closed`) in the same transaction | K240 (5), plan T21: every GM action audited; the text is never in it | the same |
| 3 | The server role may only insert and read the messages; a ticket row is never deleted | the record of what was said | `scripts/db/grants.sql` |
| 4 | A closed ticket takes no message and is not opened again; the player opens a new one | simple, and the limit of open tickets stays meaningful | the same |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does `Client_UpdateClientTicketCount(NewTicketCount)` carry the support badge (P9 batch 13 leans so, by its name) or the lucky draw's tickets (Phase 4 Task 34: the client's native body writes `NativePlayerState.LuckyDrawTicketCount`)? | the badge push from `player_unread` | RE (a live read of the badge, or of the native body again); then the user |
| 2 | The URL the client opens for the ticket window (`GetURLToBrowserByType(<ticket type>)` is not clear text in the dump) | where the page is served; configurable meanwhile | live RE read (Phase 9, "needs live") |

## 6. Verification

`crates/ro-db/tests/support_ticket.rs` (db), unit tests of `ro_db::support_ticket`; the role tests `crates/ro-db/tests/roles.rs`.
