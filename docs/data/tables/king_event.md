# `game.king_event` — an event a king paid from the treasury

Mapping: [`../mapping/king_event.toml`](../mapping/king_event.toml). Treasury: [`kingdom_treasury`](kingdom_treasury.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 11 forum work packages, WP-2.2 |
| Table status | observed (kinds, 3 hours), guessed (value, price) |
| Approval | 2026-12-30, K412 (5); migration `migrations/game/1006_kingdom_treasury.sql` |

The king guide F 18550: XP, gold and battle point events (active) and gathering XP and crafting XP events (passive);
the amount by a slider; each lasts at most 3 hours; paid from the treasury. The prices and the ranges are not known
(RE-2.4): they are mechanic settings (guessed). Kept so that a restart keeps a running event.
An event still running when a new reign begins runs to its end, and the new king cannot start a second one of its
kind meanwhile (K424 (2)): the server reads the running events of every reign of the nation (`KingdomRepo::running_events`).

| Column | Type | Meaning | Null | Status |
|---|---|---|---|---|
| `king_event_id` | bigint | identity | no | guessed |
| `king_election_id` | bigint | the reign, foreign key to the treasury | no | guessed |
| `kind` | smallint | 1 experience, 2 gold, 3 battle points, 4 gathering experience, 5 crafting experience | no | observed |
| `value` | integer | how much more (percent; points for battle points) | no | guessed |
| `price` | bigint | the gold paid, at least 0 | no | guessed |
| `starts_at` | timestamptz | when it began | no | guessed |
| `ends_at` | timestamptz | when it ends, at most 3 hours later (check) | no | observed |
