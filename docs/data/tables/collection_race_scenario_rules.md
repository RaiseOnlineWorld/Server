# Collection Race Plus scenario rules (plan P16, P17): approved (K391 (1))

**Status: approved (K391 (1), 2026-12-27), built.** Proposed by best guess at the user's request (K387 (3)) and approved as proposed: the profession requirement is the craft type, reward chances are out of 10 000, rental times are in hours, the consume counter is keyed like the three approved counters, and a guessed first scenario is seeded. Migrations content 0910 and game 0910; mappings `docs/data/mapping/collection_race_scenario_*.toml` and `character_collection_race_consume_counter.toml`; loader `ro-content` `collection_race`. Every column and every seeded value is `guessed`.

The naming standard (N-13) puts the unit into a column name: the reward's `rate` of the proposal is `rate_basis_points`.

The scenario header `content.collection_race_scenario` (approved 2026-12-07, K67) has no rules: decision 2 of its document gives the rule lists to child tables. These seven tables are those children (plan Phase 7, migrations P16 and P17), shaped like the client's `CollectionRacePlusScenario`.

| Field | Value |
|---|---|
| Kind | server_owned (content: operator-written scenarios; game: player counters) |
| Task group | Phase 7 Task 31 (P16, P17); proposed in Phase 9 (K383 group G2) |
| Table status | guessed |
| Approval | approved 2026-12-27 (K391 (1)); proposed the same day (K387 (3)) |
| Extractor | none (not imported: the client has no scenario, `Dorion_Kill_Basic` is an empty example, `docs/data/event-configuration.md`) |
| Rows | written by an operator (admin panel or migration) after approval; none proposed for the database |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK structs | `CollectionRacePlusScenario` and its rule structs (`docs/phase-9/re-p7-event-records-luckydraw-collectionrace-deathmatch.md`) | the rule lists and their members | verified (names), guessed (units) |
| RE Q4 | `docs/phase-9/re-p7-batch-autoparty-kingtitle-collectionrace-deathmatch-trigger.md` | `KillTarget{BowlOnly, Ssid, Solo, Party2..Party8}`, `ConsumeTarget{Num, Solo, Party2..Party8}`, `GatherTarget{ObjectId, Count}`, `FishRule{KillId, CatchCount, EscapeCount}`, `ReqProfession{Profession, MinLevel, MaxLevel}`, `RewardRule{KillId, rewards[]}`, `Reward{Type, Rate, Item, Items[]}`, `RewardItem{Rate, Num, Count, Duration, Flag, Expiration}` | verified (names) |
| RE 7-25 | `docs/phase-7/re-events.md` | kills counted per party size by the server; result codes | verified |
| Game counters | `game.character_collection_race_kill_counter`, `…_gather_counter`, `…_fish_counter` (approved) | the counter key `(character_id, event_serial, character_class, rule_id, …)` that P17 follows | approved |

### 1b. Inspiration (HDKO, K40)

None used: the SDK structs define the shape.

## 2. Tables and columns

`kill_id` is the client's rule number (`KillId` in every rule struct, `rule_id` in the approved counter tables): one scenario has several rules, each with its own number.

### 2.1 `content.collection_race_scenario_profession` (`ReqProfessions[]`)

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `scenario_id` | `CollectionRacePlusScenario.ID` | integer | the scenario; FK `content.collection_race_scenario` | — | no | guessed |
| `crafting_type` | `Profession` | smallint | the profession a participant needs: the craft type (enum `CraftSytemType`, K391 (1)); no foreign key, because `content.profession` is keyed by its asset and the import replaces its rows by that key | enum | no | guessed (that `Profession` is the craft type is not traced) |
| `minimum_level` | `MinLevel` | integer | the lowest level of that profession | level | no | guessed |
| `maximum_level` | `MaxLevel` | integer | the highest level of that profession | level | no | guessed |

### 2.2 `content.collection_race_scenario_kill_target` (`KillRules[].Targets[]`)

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `scenario_id` | — | integer | the scenario; FK | — | no | guessed |
| `kill_id` | `KillRule.KillId` | integer | the rule number | — | no | guessed |
| `target_number` | (array position) | smallint | the place of the target in its rule, from 1 | — | no | guessed |
| `npc_id` | `KillTarget.Ssid` | integer | the monster to kill; FK `content.npc_template(npc_id)` (K62: one NPC definition) | — | no | guessed |
| `is_bowl_only` | `BowlOnly` | boolean | only kills inside the bowl count | — | no | guessed (the bowl is not traced; as `bIsBowlRanking`) |
| `solo_count` | `Solo` | integer | kills needed alone | kills | no | guessed |
| `party2_count` … `party8_count` | `Party2` … `Party8` | integer | kills needed in a party of 2 … 8 (seven columns) | kills | no | guessed |

### 2.3 `content.collection_race_scenario_consume_target` (`ConsumeRules[].Targets[]`)

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `scenario_id`, `kill_id`, `target_number` | as 2.2 | | | | no | guessed |
| `item_id` | `ConsumeTarget.Num` | integer | the item used up; FK `content.item` | — | no | guessed |
| `solo_count`, `party2_count` … `party8_count` | `Solo`, `Party2` … `Party8` | integer | pieces needed alone and per party size | pieces | no | guessed (the client has the party columns; no evidence explains them) |

### 2.4 `content.collection_race_scenario_gather_target` (`GatherRules[].Targets[]`)

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `scenario_id`, `kill_id`, `target_number` | as 2.2 | | | | no | guessed |
| `gathering_object_id` | `GatherTarget.ObjectId` | integer | the gathering object; FK `content.gathering_object` | — | no | guessed |
| `required_count` | `Count` | integer | gatherings needed | gatherings | no | guessed |

### 2.5 `content.collection_race_scenario_fish_rule` (`FishRules[]`)

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `scenario_id`, `kill_id` | as 2.2 | | | | no | guessed |
| `catch_count` | `FishRule.CatchCount` | integer | fish to catch | fish | no | guessed |
| `escape_count` | `EscapeCount` | integer | fish that must get away | fish | no | guessed |

### 2.6 `content.collection_race_scenario_reward` (`RewardRules[].rewards[]`, flattened with `Reward.Items[]`)

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `scenario_id`, `kill_id` | `RewardRule.KillId` | integer | the scenario and the rule the reward belongs to | — | no | guessed |
| `line_number` | (array position) | smallint | the line of the reward, from 1 | — | no | guessed |
| `reward_type` | `Reward.Type` | smallint | `ECollectionRacePlusRewardType`: 0 item, 1 pool | enum | no | guessed |
| `rate_basis_points` | `Reward.Rate` / `RewardItem.Rate` | integer | the chance of the line, per 10 000 | basis points | no | guessed (scale not read; 10 000 = certain, K391 (1)) |
| `item_id` | `RewardItem.Num` | integer | the item; FK `content.item` | — | no | guessed |
| `item_count` | `RewardItem.Count` | integer | the pieces | pieces | no | guessed |
| `duration_hours` | `RewardItem.Duration` | integer | the rental time; 0 = for good | hours | no | guessed |
| `item_flag` | `RewardItem.Flag` | smallint | the item flag, as `InventorySlotInfo.bFlag` | — | no | guessed |
| `pool_number` | (`Reward.Items[]` group) | smallint | the pool a line of type 1 belongs to; one line of a pool is drawn; NULL for type 0 | — | yes | guessed |

`RewardItem.Expiration` gets no column: a reward made at the completion counts its end from `duration_hours` (guessed).

### 2.7 `game.character_collection_race_consume_counter` (P17)

The fourth counter, beside the approved kill, gather and fish counters.

| New name | Original | Type | Meaning | Unit | Null | Status |
|---|---|---|---|---|---|---|
| `character_id` | — | bigint | the character | — | no | guessed |
| `event_serial` | `EventSerial` | integer | the race run; FK with `character_id` to `game.character_collection_race` | — | no | guessed |
| `character_class` | — | smallint | the class the counter belongs to (as the other counters) | enum | no | guessed |
| `rule_id` | `KillId` | integer | the rule number | — | no | guessed |
| `item_id` | `ConsumeTarget.Num` | integer | the item used up | — | no | guessed |
| `consumed_count` | — | integer | the pieces used up so far | pieces | no | guessed |

The plan named the key `(character_id, collection_race_run_id, kill_id, item_id)` and the column `counter`; the proposal follows the three approved counters instead (`event_serial`, `character_class`, `rule_id`), so the four counters are keyed alike.

## 3. Keys, constraints, indexes

| Table | Primary key | Constraints |
|---|---|---|
| `collection_race_scenario_profession` | `(scenario_id, crafting_type)` | `minimum_level <= maximum_level` |
| `collection_race_scenario_kill_target` | `(scenario_id, kill_id, target_number)` | counts `>= 0`; unique `(scenario_id, kill_id, npc_id)` |
| `collection_race_scenario_consume_target` | `(scenario_id, kill_id, target_number)` | counts `>= 0`; unique `(scenario_id, kill_id, item_id)` |
| `collection_race_scenario_gather_target` | `(scenario_id, kill_id, target_number)` | `required_count > 0` |
| `collection_race_scenario_fish_rule` | `(scenario_id, kill_id)` | counts `>= 0`, not both 0 |
| `collection_race_scenario_reward` | `(scenario_id, kill_id, line_number)` | `rate_basis_points` 1..=10 000; `item_count > 0`; `pool_number` NULL exactly when `reward_type = 0` |
| `character_collection_race_consume_counter` | `(character_id, event_serial, character_class, rule_id, item_id)` | `consumed_count >= 0`; FK `(character_id, event_serial)` → `game.character_collection_race` |

Every FK is `ON DELETE RESTRICT` (R-DATA-2). Each content table has an index on `scenario_id` through its key.

## 4. The seeded first scenario (all guessed; K391 (1))

Migration content 0910 seeds scenario 1 "Dorion Hunt" and the event that runs it (`content.event_definition` -104 `dorion_collection_race`, module `collection_race`, configuration `{"scenario_id": 1}`, weekly from Monday 00:00 like the weekly hunting race). The header: 7 days (604 800 s), 500 completions in all, 1 per player (since content 1016 as many as the total: the same character may finish it more than once, F 31119, 2026-11-06), 1 per completion, level 60..85, awake level 0..100, every authority (0..255), every gear score, a completion notice.

| Table | Rows | Note |
|---|---|---|
| `collection_race_scenario_kill_target` | rule 1: Earth Worm (`npc_id` 50001) 100 alone, Wolf (55001) 50 alone; the party columns 1.5, 2, 2.5 … 4.5 times the solo count | monsters of the low Dorion fields |
| `collection_race_scenario_gather_target` | rule 2: 20 times the gathering object of the lowest `object_level` (the lowest id among them) | |
| `collection_race_scenario_fish_rule` | rule 3: 10 fish caught, none must escape | |
| `collection_race_scenario_reward` | rule 1, line 1: one Royal Chest (385 054 000), certain (10 000), type 0 | the prize item of the weekly hunting race |
| `collection_race_scenario_profession`, `…_consume_target` | none | |

The rule rows name imported rows (monsters, a gathering object, an item), so they are written with a join: a database migrated before its import has the header alone. Such a race runs without targets and nobody finishes it; the next migration of an imported database, or the content editor, gives it its rules.

## 5. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Built after the user's approval (K391 (1)); proposed by best guess first (K387 (3)). | R-DATA-5, K46 | user |
| 2 | Targets get a `target_number` of their own: the client's targets are array members without an id. | a stable key | SDK |
| 3 | A pool is a group of reward lines (`pool_number`), not a table of its own: `Reward.Items[]` is a short list. | fewer tables | SDK |
| 4 | While no race runs the server answers the race window `NotRunning` and the status request not at all (K387 (3)). | no scenario | `ro_game::event::collection_race::plus` |

## 6. Open questions

None: the five questions of the proposal were answered by K391 (1).
