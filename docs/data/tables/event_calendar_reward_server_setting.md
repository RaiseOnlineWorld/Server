# `content.event_calendar_reward_server_setting` — operator rank range and chance for a calendar event reward (companion of content.event_calendar_reward)

Mapping: `docs/data/mapping/event_calendar_reward_server_setting.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K67, confirmed by K69) |
| Extractor | none (not imported) |
| Rows | written by the server / admin panel |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Imported table | `content.event_calendar_reward` (DT_EventCalender gift lists) | the rewards this setting applies to (same key) | verified |
| 14h | `content.event_completion_reward` (K64) | rank columns and rank check copied here | — |
| 14e | `content.exchange_reward.chance_basis_points` | chance column and its check (ruling P58) | — |

### 1b. Inspiration (HDKO, K40)

HDKO `event_chaos_rewards` (rank_id) and `cindwar_rewards` (irankd) also give rewards by rank; not used beyond the idea, the shape is the 14h one.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_key` | — | text | part of the primary key; the row of content.event_calendar_reward this setting applies to (event_key, reward_list, position) | — | — | no | guessed |  |
| `reward_list` | — | text | RewardWinner.GiftInfo, RewardLose.GiftInfo or RewardDraw.GiftInfo | — | — | no | guessed |  |
| `position` | — | integer | position of the reward in its list | — | — | no | guessed |  |
| `minimum_rank` | — | smallint | Best placement (1 = first) that receives this reward; NULL = every participant. Same column as content.event_completion_reward (14h) | — | — | yes | guessed |  |
| `maximum_rank` | — | smallint | Worst placement that receives this reward (equal to minimum_rank for a single place); NULL together with minimum_rank | — | — | yes | guessed |  |
| `chance_basis_points` | — | integer | Chance of the reward in basis points: 10000 = always, 5000 = 50 %; NULL = given without a draw. Same name and check as content.exchange_reward.chance_basis_points (14e, ruling P58) | basis_points | — | yes | guessed |  |

### 2a. Guessed columns

- whole table: no Rise counterpart (Rise gives calendar rewards by result only); added by user decision K67 (2026-12-07): event rewards keep a rank range and a chance; rank columns and rank check copied from content.event_completion_reward (14h, K64), chance column as content.exchange_reward (14e, ruling P58); kept apart from the imported content.event_calendar_reward by K52

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `event_calendar_reward_server_setting_pkey` | `(event_key, reward_list, position)` | at most one setting per imported reward |
| Checked reference | none (no database key) | `(event_key, reward_list, position)` -> `content.event_calendar_reward`; `[[reference]]` with `expected_violations = 0` (no setting rows yet) | like 14c `magic_server_setting`: the import must not depend on operator tables (R-DATA-4); the import report lists settings whose reward no longer exists |
| Check | `event_calendar_reward_server_setting_chance_basis_points_check` | `chance_basis_points BETWEEN 1 AND 10000` (NULL passes) | as 14e `exchange_reward_chance_basis_points_check` (ruling P58) |
| Check | `event_calendar_reward_server_setting_rank_check` | `(minimum_rank IS NULL) = (maximum_rank IS NULL) AND (minimum_rank IS NULL OR (minimum_rank >= 1 AND maximum_rank >= minimum_rank))` | as 14h: both or neither, ranges in order |
| Check | `event_calendar_reward_server_setting_kind_check` | `minimum_rank IS NOT NULL OR chance_basis_points IS NOT NULL` | as 14h (with the chance column): a setting row must restrict something; no row = the Rise behaviour (every participant of the result, no draw) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Companion table (K52): the imported Rise columns of `content.event_calendar_reward` stay unchanged; the import never writes this table. | evidence above | SDK, RPC list |
| 2 | `minimum_rank`, `maximum_rank` and the rank check are those of `content.event_completion_reward` (14h); no `row_status` column because every row here is operator data (table status guessed). | evidence above | SDK, RPC list |
| 3 | The chance is `chance_basis_points` (1..10000), the name and check of 14e `exchange_reward` (controller ruling P58); 14h `drop_rate` stays as it is because it carries Rise `Droprate` with an unproven unit. | evidence above | SDK, RPC list |
| 4 | Without a row the reward is given as in Rise: to every participant with that result, without a draw. | evidence above | SDK, RPC list |

**Logout, crash, misuse:** Operator data; nothing per player.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Constraints:** a second grant or completion for the same key is rejected by the primary key or check.
