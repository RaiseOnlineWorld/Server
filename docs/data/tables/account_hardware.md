# `game.account_hardware` — the machines an account played on

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 8, Task 20 (P2 of the Phase 8 plan) |
| Table status | guessed (Rise shows nothing of such a table) |
| Approval | 2026-12-22, K234 (2): the ids as a keyed hash only; migration game/0444 |
| Extractor | none |
| Rows | none at install; at most 5 for each account (guessed) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client | `Server_SetMyMacAddressAndHardwareID(MacAddrStr, HardwareIDStr)` after each join | a digest of the network adapter's address and the machine's hardware id | verified |
| Approved column | `game.character_punishment.is_hardware_affected` | a punishment can hold for the machine | — |

Inspiration (HDKO, K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `account_id` | — | bigint | the account | — | — | no | guessed | |
| `hardware_hash` | `HardwareIDStr` | bytea | HMAC-SHA256 of the reported id, 32 bytes | — | — | no | guessed | key `RO_HARDWARE_KEY`, never in the database |
| `mac_hash` | `MacAddrStr` | bytea | the same of the adapter's value | — | — | yes | guessed | NULL: not reported |
| `first_seen_at`, `last_seen_at` | — | timestamptz | server time | — | — | no | guessed | injected clock (R-ARCH-8) |
| `sightings` | — | integer | in how many stays it was reported | — | — | no | guessed | at most one for each stay |

**Not stored:** the id and the address themselves. An id that every machine without a serial number has (empty, one
character repeated) is not stored either.

## 3. Keys, constraints, indexes

| Object | Definition | Reason |
|---|---|---|
| Primary key | `(account_id, hardware_hash)` | |
| Foreign key | `account_id`, `ON DELETE RESTRICT` | accounts are never deleted |
| Checks | hashes of 32 bytes; the last time not before the first; sightings above 0 | |
| Index | `(hardware_hash)` | which accounts share a machine |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The hash is keyed | without the key nobody can try out ids against a stolen copy | K234 (2) |
| 2 | One write for each stay; a sixth machine takes the place of the one not seen the longest | a client that repeats the call must not grow the table | plan, Task 20 |
| 3 | The id is a claim of the client. More than 5 accounts with one id (guessed) make it doubtful: a line for the GMs, and no punishment may compare with it | a machine without a serial, or an internet cafe | plan, Task 20 |
| 4 | **Machine bans** (Q6): a punishment of an account with `is_hardware_affected` holds for every other account that has a row here with one of the punished account's hashes (`ro_db::moderation::machine_bans`), as that account's own. It is read with the account's punishments (the selection, the entry, World after a change); once a machine is noted during a stay the account is asked again (`PgAccountHardware::is_banned_elsewhere`) and shut out. A new machine ban does not end the stays already running on that machine: it holds from each account's next login or next machine report (K364 (4)). A doubtful hash (decision 3) and a GM's account (authority 0 or 250) are never matched. The flag is set by the admin command `punish … account <id> <kind> <minutes|forever> machine` | the id comes after the join, so the login can only know machines of earlier stays | Q6, plan Task 20 |

## 5. Open questions

| # | Question | Blocks | Who |
|---|---|---|---|
| 1 | Answered by K301 (1): a row is kept 12 months after the last login; the server's daily purge (`ro-server` `economy_purge.rs`, `PgAccountHardware::forget_unseen(now)`) deletes it then, by the server's injected clock | – | – |
| 2 | Answered (G-P8-61, 2026-12-26): a machine ban compares with this table, see decision 4 | – | – |

## 6. Verification

`crates/ro-db/tests/phase8_tables.rs` (`a_machine_unseen_for_twelve_months_is_forgotten`, with an injected clock);
`crates/ro-db/tests/moderation_repo.rs` (`a_machine_ban_refuses_another_account_on_that_machine_until_it_is_lifted`).
