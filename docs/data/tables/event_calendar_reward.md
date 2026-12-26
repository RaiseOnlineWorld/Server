# `content.event_calendar_reward` — reward items of a calendar event for winners, losers and draws

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/event_calendar_reward.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 51 elements -> 51 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Event/DT_EventCalender` (one record per path, P66) | rows | verified |
| SDK struct | `Event_CalendarDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_key` | `_row` | text | event | — | — | no | verified |  |
| `reward_list` | `_array` | text | winner, loser or draw list | — | — | no | verified | RewardWinner.GiftInfo, RewardLose.GiftInfo or RewardDraw.GiftInfo |
| `position` | `_index` | integer | order | — | — | no | verified |  |
| `item_id` | `ItemId` | integer | reward item | — | — | no | verified | full item number; 8 distinct, all exist in the dump item tables |
| `item_name` | `ItemName` | text | item name field | — | — | no | verified | empty in every row |
| `item_count` | `Count` | integer | Count field | — | — | no | guessed | SDK int32 Count; 1 everywhere except the Deathmatch winner list, where it runs 1..10 in order: there it is the place, as the official list shows (PN 9.3.0: place 1, 2-3, 4-7, 8, 9, 10 with the same chests and runes) |
| `duration` | `Duration` | integer | Duration field | — | — | no | guessed | SDK int32; 1 in every row; same field as the item Duration of other Rise reward structs |
| `expiration_time` | `ExpirationTime` | integer | expiration time | unresolved | — | no | verified | 0 in every row |
| `flag` | `bFlag` | smallint | bFlag field | — | — | no | guessed | SDK uint8 bFlag; 0 in every row; meaning not traced |

### 2a. Guessed columns

- `item_count`: SDK int32 Count; 1 everywhere except the Deathmatch winner list, where it runs 1..10 in order: there it is the place, as the official list shows (PN 9.3.0: place 1, 2-3, 4-7, 8, 9, 10 with the same chests and runes)
- `duration`: SDK int32; 1 in every row; same field as the item Duration of other Rise reward structs
- `flag`: SDK uint8 bFlag; 0 in every row; meaning not traced

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `event_calendar_reward_pkey` | `(event_key, reward_list, position)` | 51 distinct |
| Foreign key | `event_calendar_reward_event_key_fkey` | -> `content.event_calendar` | 0 violations |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)` (14b); `[[reference]]` with `expected_violations = 0` | added in the implementation step (Task 14 Step 4); the mapping note already states that all 8 items exist |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `Count` -> `item_count` (meaning guessed: rank in the Deathmatch list). | data | DataTable, SDK |
| 2 | Operator rank range and chance (user, K67) live in the companion `content.event_calendar_reward_server_setting` (same key, K52); the Rise columns here stay unchanged. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Count as rank or amount; `bFlag`. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key ('CrystalFortressWar', 'RewardWinner.GiftInfo', 0): 385053000.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
