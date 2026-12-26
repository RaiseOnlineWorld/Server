# `game.account_sign_in` — an account's place in a daily sign-in list

Mapping: [`../mapping/account_sign_in.toml`](../mapping/account_sign_in.toml). Lists: [`sign_in_event`](sign_in_event.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7, Task 27 (K217, K250; closes the sign-in part of G-P7-10) |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P5 of the Phase 7 plan), per account 2026-12-23 (K250); migration `migrations/game/0330_account_sign_in.sql` |
| Extractor | none |
| Rows | none at install; one row per account and event from the first gift on |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `PlayerSequentialRewards` | the count and the time the client shows | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `account_id` | — | bigint | Owner | — | — | no | verified | K250; the official function `GetUserDailySignStatus(AccountID)` |
| `sign_in_event_id` | — | integer | The event | — | — | no | guessed | server: new |
| `claimed_count` | `DailyRewardIndex` | smallint | Gifts received, so also the index of the next one | — | — | no | verified | RE 7-30 |
| `last_claimed_day` | — | integer | Game day of the last gift, in days since 1970-01-01; a day begins at 22:00 Turkish time. A record only since K303 (2): the rule reads `last_claimed_at` | — | — | no | guessed | K219 (5) |
| `last_claimed_at` | `LastDailyRewardTime` | timestamptz | When the last gift was given; the next one opens 24 hours later (K303 (2)) | — | — | no | verified | RE 7-30 |

### 2a. Guessed columns

`sign_in_event_id`, `last_claimed_day`.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `TransactionCode` | 0 in the capture; the client does not read it |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `account_sign_in_pkey` | `(account_id, sign_in_event_id)` | one place per list; of two first claims at one moment, also of two characters of one account, the second waits here and is refused |
| Foreign key | `account_sign_in_account_id_fkey` | `→ game.account(account_id)` `ON DELETE RESTRICT` | |
| Foreign key | `account_sign_in_sign_in_event_id_fkey` | `→ content.sign_in_event(sign_in_event_id)` `ON DELETE RESTRICT` | an event somebody took a gift of is switched off, not deleted |
| Check | `account_sign_in_claimed_count_check` | `claimed_count > 0` | |
| Index | `account_sign_in_sign_in_event_id_idx` | `(sign_in_event_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Written only by the item transaction that gives the gift, in the same database transaction, where the count is the one the server read and the last gift is at least 24 hours old (K303 (2); before: the day is later than the stored one) | a gift never without its place, a place never without its gift, none twice; after a lost commit answer the next entry reads which of the two happened | Phase 7 plan, anti-dupe rules 1 and 3 |
| 1a | One gift a day for the whole account, into the bag of the character that takes it. The upsert locks the row of the account until the commit; a second claim, by whichever character or session, waits for it, then finds the new count and day and refuses its own transaction with the item | two characters of one account could take 28 gifts each before | K250 |
| 2 | The character save never writes the row | a late save would bring an old place back | K171 |
| 3 | 24 hours after the last gift, not at a reset hour: the next gift opens a full day after the last claim, and the player takes it by a click in the window; nothing is given at the login (`ro_db::SIGN_IN_GAP`) | the official rule (forum, Game Master, 3 Feb 2024); a clock that steps back opens nothing | K303 (2) |
| 4 | The day is a number, not a date | a mapping has no type `date`, and nothing reads the calendar date | |
| 5 | A missed day needs nothing: the place stays, the next claim takes the next gift | K217 (4) | user 2026-12-22 |
| 6 | A deleted character takes no gift; the row stays with the account, so a new character goes on where the account stands | | server: new |

## 5. Open questions

None.

## 6. Verification

`ro-db::item_repo` and `ro-db::repo_memory` run the same steps (order, day, claims of two characters of one account in turn and at one moment, a refused transaction, a deleted character); `ro-game::item_services` (`sign_in.rs`) drives the claim through the instance.
