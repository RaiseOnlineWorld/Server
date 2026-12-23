# `game.character_event_reward` — record that a character received the rewards of an event run (exactly once)

Mapping: `docs/data/mapping/character_event_reward.toml`. Added in the 14g rounds of 2026-12-07 at the user's request (event reward and collection race state on the game side).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K67) |
| Extractor | none (not imported) |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Rise structs | `EVENTGIFTS_STATUS` (Win/Lose/DrawRewards, `_Group1..5`), `Event_Calendar_RewardInfo`, `LevelBasedGift`, `GearScoreBasedGift` | rewards are given by the server at the end of a run, by result, group and place | verified |
| RPC list | `c2s-rpc-registry.json` (359 RPCs) | no RPC claims an event or calendar reward: there is nothing for the player to claim | verified |

### 1b. Inspiration (HDKO, K40)

HDKO keeps event results in logs only; not used.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | Character (foreign key to game.character, 14a): event participation and rewards are per character (game.character_event_room, 14h) | — | — | no | guessed |  |
| `event_run_id` | — | bigint | Run that ended (foreign key to game.event_run, 14h); the run carries the event, its calendar time and the winner | — | — | no | guessed |  |
| `team_number` | `TeamNumber` | smallint | team of the character in the run (copy of game.character_event_room.team_number at the end); NULL for events without teams | — | — | yes | guessed |  |
| `placement` | — | integer | achieved place (1 = first) that selected the rank-range rewards (content.event_completion_reward and content.event_calendar_reward_server_setting minimum_rank / maximum_rank); NULL when the event has no ranking | — | — | yes | guessed |  |
| `reward_group` | — | smallint | level or gear score group the reward was taken from (Rise: WinRewards_Group1..5, LevelBasedGift, GearScoreBasedGift); NULL = no grouping | — | — | yes | guessed |  |
| `granted_at` | — | timestamptz | when the items were put into the inventory or mail; written in the same transaction as the items (spec 11.4 lock-then-commit) | — | — | no | guessed |  |

### 2a. Guessed columns

- whole table: server: new. Rise gives event rewards at the end of a run (EVENTGIFTS_STATUS Win/Lose/DrawRewards and _Group1..5, Event_Calendar_RewardInfo, LevelBasedGift, GearScoreBasedGift); none of the 359 client-to-server RPCs claims an event reward, so there is no claim state in Rise. The server needs a grant record so a reward is given exactly once (crash, restart, reconnect)

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_event_reward_pkey` | `(character_id, event_run_id)` | one grant per character and run: a second grant attempt fails on the key |
| Foreign key | `character_event_reward_character_id_fkey` | -> `game.character(character_id)` ON DELETE RESTRICT | 14a |
| Foreign key | `character_event_reward_event_run_id_fkey` | -> `game.event_run(event_run_id)` ON DELETE RESTRICT | 14h (game 0007, before this migration) |
| Index | `character_event_reward_event_run_id_idx` | `(event_run_id)` | list the receivers of a run |
| Check | `character_event_reward_placement_check` | `placement IS NULL OR placement >= 1` | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Answer to "has the person received the reward": Rise has no claim step; the table records the grant itself. Written in the same transaction as the reward items (spec 11.4), so a crash either has both or neither. | evidence above | SDK, RPC list |
| 2 | Owner is the character (participation is per character, 14h `character_event_room`); calendar rewards are not per account. | evidence above | SDK, RPC list |
| 3 | The reward rows themselves are not copied: they follow from the run (event, winner) and `content.event_completion_reward` / `event_calendar_reward`; `team_number`, `placement`, `reward_group` keep what decided the choice. | evidence above | SDK, RPC list |

**Logout, crash, misuse:** At logout or crash nothing is lost: the grant and the items commit together. Without the table a restart during the end of a run could grant twice (dupe). A client cannot write it.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Whether Rise sends rewards by mail or straight into the inventory (observation, Phase 7). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Constraints:** a second grant or completion for the same key is rejected by the primary key or check.
