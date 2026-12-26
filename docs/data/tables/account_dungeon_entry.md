# `game.account_dungeon_entry` — per account and dungeon: entries used on the last dungeon day

Mapping: [`../mapping/account_dungeon_entry.toml`](../mapping/account_dungeon_entry.toml). Model: [../event-spawn-model.md](../event-spawn-model.md). Migration `game/0375`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Table status | guessed (the counter is the client's, the day and the account are ours) |
| Approval | approved 2026-12-22 (K240 (1); Phase 7 plan P2). That entries count per account is decided (K229 (1)) |
| Rows | written by the server (`crates/ro-db/src/repo/dungeon_entry.rs`), read when a player asks or enters |
| Depends on | game.account, content.dungeon |

## 1. Columns

| Name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `account_id` | — | bigint | whose entries | no | server: new |
| `zone_id` | `ZonePort` | integer | the dungeon | no | verified |
| `counted_day` | — | integer | the dungeon day of the last entry, in days since 1970-01-01. A day begins at 12:00 Turkish time (K226 (1), a setting) | no | server: new |
| `entry_count` | `counter` | integer | entries used on that day | no | guessed (meaning inferred) |
| `updated_at` | — | timestamptz | the last change | no | server: new |

Keys: primary key (`account_id`, `zone_id`); foreign keys to `game.account` and `content.dungeon`, both RESTRICT; `entry_count >= 0`; index on `zone_id`.

## 2. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | A table of its own instead of a day in `game.character_dungeon_entry` | the key is the account; the approved table keeps its key and its columns, stays empty and is not removed |
| 2 | The day is a number, not a `date` | the mapping has no type `date`; `character_event_room.charge_day` is the same number |
| 3 | No row = no entry used | an account that never entered needs none |
| 4 | The count starts again by comparing days when it is read or written, no job at 12:00 | a server that is down at 12:00 misses nothing (K171) |
| 5 | The day never goes back | a clock that steps back opens no entry |
| 6 | Without a premium the count of an earlier day stays (official, a setting) | the row keeps the count and takes the new day |

## 3. Integrity

- **Taking** is one conditional write: it adds one only while the count of the day is below the limit. Two characters of one account that enter at once wait for each other at the row; the second one finds the limit reached, and nobody of its group enters.
- **Giving back** lowers the count only while the row still belongs to the day that was charged. It runs in the transaction that deletes the room record, so it happens once.
- **Lock order:** the room run, the room records by character, then these rows by account.
