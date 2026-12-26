# `content.sign_in_event` — the daily sign-in events

Mapping: [`../mapping/sign_in_event.toml`](../mapping/sign_in_event.toml). Gifts: [`sign_in_reward`](sign_in_reward.md). An account's place: [`account_sign_in`](account_sign_in.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 27 (K217) |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P3 of the Phase 7 plan); migration `migrations/content/0320_sign_in.sql` |
| Extractor | none |
| Rows | 1: the list of the official session of 2026-12-04, switched on, without start or end |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `SequentialRewardModule`, `PlayerSequentialRewards` in RiseOnline-Win64-Shipping_SDK-Ingame.h | an event has a hash and a list | verified |
| Capture | `tests/golden/2026-12-04/udp-bunches.jsonl` rows 44 to 47 | `EventHash` 0 | observed |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `sign_in_event_id` | — | integer | Surrogate key; a character's place in the list is kept under it | — | — | no | guessed | server: new |
| `event_name` | — | text | The operator's name of the event; never sent | — | — | no | guessed | server: new |
| `event_hash` | `EventHash` | integer | Sent with the list; the client does not read it | — | — | no | observed | 0 in the capture |
| `starts_at` | — | timestamptz | Start; NULL = has always run | — | — | yes | guessed | server: new |
| `completes_at` | — | timestamptz | From here on the event no longer runs; NULL = does not end | — | — | yes | guessed | server: new |
| `is_enabled` | — | boolean | false = as if the event did not exist | — | — | no | guessed | server: new |

### 2a. Guessed columns

All but `event_hash`.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `SequentialRewardModule.ExtraRewardDetails` | never sent to a client, and no window of the build shows it (RE 7-35) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `sign_in_event_pkey` | `(sign_in_event_id)` | |
| Unique | `sign_in_event_event_hash_key` | `(event_hash)` | two events are never sent as one |
| Check | `sign_in_event_event_name_check` | `btrim(event_name) <> ''` | |
| Check | `sign_in_event_completes_at_check` | `completes_at > starts_at` | not checked when one is NULL |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A new cycle is a new row with a new hash; the old one is switched off or gets an end | a character's place belongs to a row, so nobody's old place is touched and everybody starts at the first gift | the official patches start a new list |
| 2 | Two events that are switched on may not overlap; the server does not start with such rows | the client's window shows one list | server: new |
| 3 | An event whose list holds an item that cannot be given does not run, and the boot log names it | the gifts after that one would never come; a wrong gift is no reason to stop the server | as `cash_shop_product` |

## 5. Open questions

None.

## 6. Verification

`ro-import::sign_in_tables` (columns, comments, keys, checks), `ro-content::events` (`sign_in.rs`), `ro-content::phase7_events_real`.
