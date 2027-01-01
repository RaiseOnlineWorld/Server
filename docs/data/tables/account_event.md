# `game.account_event` — what happened to an account

| Field | Value |
|---|---|
| Kind | dynamic (server-written, append-only) |
| Task group | Phase 8, Tasks 12 and 19 (P1 of the Phase 8 plan) |
| Table status | guessed (Rise shows nothing of such a table) |
| Approval | 2026-12-22, K234 (2); migration game/0440; kind 22 2026-12-27, K387 (5); kinds 23 to 25 2026-12-30, K414 (2) |
| Extractor | none |
| Rows | none at install; one per login and per rare decision about an account |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Decisions | K193 (2), K223 (2), K233 (3), K234 (2) | what the owner of an account must be able to read, and the reset of a forgotten protection password | — |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `account_event_id` | — | bigint | the order of the events of one account | — | — | no | guessed | identity |
| `occurred_at` | — | timestamptz | server time | — | — | no | guessed | injected clock (R-ARCH-8) |
| `account_id` | — | bigint | the account it happened to | — | — | no | guessed | |
| `character_id` | — | bigint | its character, if the event names one | — | — | yes | guessed | not written by Task 12 |
| `kind` | — | smallint | what happened | — | `ro_db::AccountEventKind` (2c) | no | guessed | |
| `source` | — | smallint | where it came from | — | `ro_db::AccountEventSource` (2c) | no | guessed | |
| `actor_account_id` | — | bigint | the GM who did it, or the player who reported (kind 7); NULL = the owner or the server | — | — | yes | guessed | not written by Task 12 |
| `violation_kind` | — | smallint | the violation behind a kick | — | AccountViolationKind | yes | guessed | `catalog/enums/server/moderation.toml`; Task 19 |
| `count` | — | integer | how often, for an event that stands for several | — | — | yes | guessed | Task 19 |
| `detail` | — | text | at most 200 characters, never a secret | — | — | yes | guessed | not written by Task 12 |

### 2a. Guessed columns

All of them: the table is ours.

### 2b. Not stored

No password or hash, no network address, no hardware id, no account name.

### 2c. Numbers

A number is never given out twice; a new kind is added here and in `crates/ro-db/src/repo/account_event.rs`.

| `kind` | Meaning | Owner reads it |
|---:|---|---|
| 1 to 4 | Kick, PunishmentGiven, PunishmentLifted (Exile Island writes both), AuthorityChanged | no |
| 5, 6 | CaptchaPassed, CaptchaFailed: a captcha a GM started; `detail` names its kind (Task 20) | no |
| 7 | PlayerReport: another player reported the account; `actor_account_id` is the reporter, whom the reported player never learns (Task 20) | no |
| 8 | SealPasswordChanged: the item protection password, with the old one | yes |
| 9 | PasswordChanged: the account password | yes |
| 10, 11 | GmCommand, ContentEdited (later tasks) | no |
| 12, 13 | GameLogin, PanelLogin | yes |
| 14, 15, 16 | SealResetRequested, SealResetStopped, SealResetDone | yes |
| 17 | GiftRefused | yes |
| 18, 19 | CharacterGiven, CharacterTakenBack: a transfer code was made, or its character taken back (K245) | yes |
| 20, 21 | CharacterLeft, CharacterCame: the character changed the account; one line for each side | yes |
| 22 | KicksCleared: a GM found the account's kicks up to this time to be our fault (G-P8-53); `actor_account_id` is the GM, `detail` the reason. Those kicks stay on the GMs' list, marked, and no longer count at a start | no |
| 23, 24, 25 | TwoFactorSetupStarted, TwoFactorEnabled, TwoFactorDisabled: the two-factor authentication of the item lock (K412 (2), approved K414 (2)): a setup began in the panel (a new secret waits for its first code), it was switched on, it was switched off. Kind 25 with source 2 (Gm) is a full GM's switch-off for a player who lost the phone (K414 (3)): `actor_account_id` is the GM, `detail` the reason. No secret and no code is stored here | yes |

`source`: 1 Policy, 2 Gm, 3 Panel, 4 Admin, 5 Game.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `account_event_pkey` | `(account_event_id)` | |
| Foreign keys | `account_event_account_id_fkey`, `account_event_character_id_fkey`, `account_event_actor_account_id_fkey` | `ON DELETE RESTRICT` | accounts and characters are never deleted |
| Checks | `account_event_kind_check`, `account_event_source_check`, `account_event_count_check` | above 0 | a new kind needs no migration |
| Check | `account_event_detail_check` | 1 to 200 characters | |
| Index | `account_event_account_id_occurred_at_idx` | `(account_id, occurred_at)` | the owner's history |
| Indexes | `account_event_character_id_idx`, `account_event_actor_account_id_idx` | | the foreign keys |
| Index | `account_event_kick_occurred_at_idx` | `(occurred_at) WHERE kind = 1 AND source = 1` | the kicks read at the server's start (K302 (1), migration game 0456) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Append-only: the code only inserts and reads; the server role gets no UPDATE and no DELETE (`scripts/db/grants.sql`, Task 5) | an audit | plan, Task 5 |
| 2 | **The reset of a forgotten protection password has no column.** The newest event of kinds 8, 9, 14, 15 and 16 is its state (`ro_db::seal_reset`) | the history the owner reads and the rule cannot disagree; no further table | K233 (3) |
| 3 | An event that belongs to a change is written in the change's transaction, under the lock of the account's row | the number order is then the order of the events | R-ARCH-7 |
| 4 | One row per login of the game and of the panel, written beside the login | rare compared with play (K171); the owner recognises a login that was not its own | the task |
| 5 | The kicks of the rules (`kind` 1, `source` 1) of the last day are read once at the server's start, through the partial index `account_event_kick_occurred_at_idx` (approved by K302 (1)); a kick with a later kind 22 row of its account is left out (G-P8-53) | a restart must not forget them, and no login asks the database (K171); the rules are in [`violation-policy.md`](../../phase-8/violation-policy.md) | Task 19 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | How long are login rows kept? | nothing yet | the user |
| 2 | May the history show a shortened address of each login? | nothing; today only time and place (game or page) | the user |

## 6. Verification

`crates/ro-db/tests/phase8_tables.rs` and `crates/ro-db/tests/bank_repo/panel.rs`: the constraints, the owner's view, every step of the reset.
