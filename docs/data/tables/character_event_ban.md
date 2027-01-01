# `game.character_event_ban` — per character and event zone: how often the character left an event early and how often it was banned for it

Mapping: [`../mapping/character_event_ban.toml`](../mapping/character_event_ban.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h |
| Table status | guessed (fields verified (SDK); time unit and the ban rule not proven) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md`. `banned_after_run_id` approved 2026-12-22 (K240 (1), migration game 0540) |
| Extractor | none |
| Rows | written by the server |
| Depends on | game.character (14a); 14f content.zone_definition |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | Events_Ban {map_port, escape_count, ban_count, last_operation_time, last_escape_time}; PlayerControllerNative.Events_BanDb in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | Character (foreign key, 14a) | — | — | no | verified | owner of the Events_BanDb array |
| `zone_id` | `map_port` | integer | Event zone; Rise uses the zone port, which is the zone number (Dorion 7000 = ZonePort 7000) | — | — | no | verified | int32 |
| `escape_count` | `escape_count` | integer | Times the character left the event early | — | — | no | guessed | meaning from the name |
| `ban_count` | `ban_count` | integer | Bans received for it | — | — | no | guessed | meaning from the name |
| `last_operation_at` | `last_operation_time` | timestamptz | Last update (Unix seconds in Rise, N-12) | — | — | no | guessed | int32; unit assumed |
| `last_escape_at` | `last_escape_time` | timestamptz | Last early leave | — | — | yes | guessed | int32; unit assumed |
| `banned_after_run_id` | — | bigint | The occurrence (`game.event_run`) of the leave that brought the last ban; NULL = never banned | — | — | yes | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `escape_count` | meaning from the name |
| `ban_count` | meaning from the name |
| `last_operation_at` | int32; unit assumed |
| `last_escape_at` | int32; unit assumed |
| `banned_after_run_id` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | character_event_ban_pkey | (character_id, zone_id) |  |
| Foreign key | character_event_ban_character_id_fkey | → game.character ON DELETE RESTRICT | 14a |
| Foreign key | character_event_ban_zone_id_fkey | zone_id → content.zone_definition ON DELETE RESTRICT | 14f (negative provisional ids allowed there); created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | character_event_ban_banned_after_run_id_fkey | → game.event_run ON DELETE RESTRICT | decision 2 |
| Check | character_event_ban_count_check | escape_count >= 0 AND ban_count >= 0 |  |
| Index | character_event_ban_zone_id_idx | (zone_id) | N-28; game 0010 (P64) |
| Index | character_event_ban_banned_after_run_id_idx | (banned_after_run_id) | N-28 |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Owned here, not in 14a | 14a report section 6 hands event data to 14h | 14a report |
| 2 | `banned_after_run_id` (Phase 7 Task 14, migration game 0540) | the official ban counts events: barred from the next three. The occurrences after this one are counted when the character registers, so nothing is written while a ban runs down; cancelled ones do not count | PN 4.2.0 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of last_operation_time / last_escape_time and the ban rule | Phase 7 | leave an official event early |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- Negative counts are refused.

## The GM's ban counted in events (`game.character_event_ban_by_count`, K413 (3))

Approved by the user on 2026-12-30 (K413 (3)); game migration 1023. The official punishment ladder (F 19955, rules L and
P) bars a player from the next 3 or 5 events: one row per character with `events_left` (> 0), `given_by_account_id`
(the full GM), `given_at` and `reason` (never empty). The admin route `event_ban` gives it (`ro_server::moderation::event_ban`;
the GM verified in the transaction); every event occurrence that ends, except a cancelled one, counts every row down
whose `given_at` is not after the occurrence's `started_at`, joined or not, and a row whose last event passed goes
(`ro_db::EventRunRepo::close`, one statement with the end): an occurrence already under way when the GM gave the ban
never kept the character out (its registration closed at its start) and is none of "the next events" (review db-3).
Every event registration refuses the character while the row stands (`MemberRefusal::Barred`). A second ban keeps the
larger number of events left (guessed); the larger ban stands whole, its GM, time and reason with it, and a new one at
least as large replaces it (guessed, so an older larger ban is still counted down by the occurrence it predates).
