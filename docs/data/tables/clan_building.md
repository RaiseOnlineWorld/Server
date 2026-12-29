# `game.clan_building` — the buildings of a clan

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0231_clan_building.sql`, `migrations/game/0512_clan_building_speed_up.sql` |
| Rows | up to 15 per clan |

## 1. Sources

| Source | What it gives |
|---|---|
| client window `ClanBuildings`, `DT_ClanBuildingInfo` | 15 buildings with levels |
| F 31129 | each level takes time |
| recorded clan socket, `message` with `event` `buffs` (read 2026-12-22) | a bonus lasts `time` = 10,800 s (3 hours), can be activated again after `couldown` = 86,400 s (as F 17974 says), and `max_buff_use` = 3 times; with `used_buff_count` 3 the entry says `repair_required` |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `clan_id` | — | integer | — | no | guessed |
| `building_id` | `BuildType` | integer | — | no | verified |
| `level` | `BuildLevel` | integer | the finished level | no | verified |
| `upgrade_ends_at` | — | timestamptz | when the next level is finished; NULL = nothing is being built | yes | guessed |
| `sped_up_seconds` | `current_speed_up` (a percent) | integer | seconds the speed-ups took off the running construction (section 7) | no | guessed |
| `upgrade_total_seconds` | — | integer | the whole time of the running construction as it started; NULL without one (section 8) | yes | guessed |
| `bonus_uses` | `used_buff_count` | integer | how often the bonus was activated since the last repair | no | verified |
| `bonus_ends_at` | `time (seconds of a bonus)` | timestamptz | when the running bonus ends; NULL = never activated | yes | verified |
| `bonus_available_at` | `couldown (seconds until the next one)` | timestamptz | when it can be activated again; NULL = at once | yes | verified |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `clan_building_pkey` | PRIMARY KEY (clan_id, building_id) |
| `clan_building_clan_id_fkey` | FOREIGN KEY (clan_id) REFERENCES game.clan (clan_id) ON DELETE RESTRICT |
| `clan_building_building_id_fkey` | FOREIGN KEY (building_id) REFERENCES content.clan_building_type (building_id) ON DELETE RESTRICT |
| `clan_building_sped_up_seconds_check` | CHECK (sped_up_seconds >= 0 AND (sped_up_seconds = 0 OR upgrade_ends_at IS NOT NULL)) |
| `clan_building_upgrade_total_seconds_check` | CHECK (upgrade_total_seconds IS NULL OR (upgrade_total_seconds >= 0 AND upgrade_ends_at IS NOT NULL)) |
| `clan_building_bonus_uses_check` | CHECK (bonus_uses >= 0) |
| `clan_building_level_check` | CHECK (level > 0 OR (level = 0 AND upgrade_ends_at IS NOT NULL)) |
| `clan_building_building_id_idx` | index (building_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | No row is level 0; level 0 is stored only while the first level is being built | an upgrade started twice finds the row and is refused |
| 2 | The ends are moments, not remaining times | they are reached while the server is down too |
| 3 | The three columns of the bonus are part of the table from the start | the plan put them off until its length was known; the recorded socket answers it |

## 5. Open questions

- That a repair sets the count back to 0 is guessed; the records show only the state before one.
- What a cancelled construction gives back is question R9.

## 6. Verification

`crates/ro-db/tests/clan_repo.rs`: `an_upgrade_takes_gold_and_materials_together`.

## 7. Speed-ups (approved 2026-12-22, K242 (2); migration game/0512)

The clan shop sells eight speed-ups (PN 17.0.0, picture 72). The client's items are 607020000 (5 minutes), 607030000 (10), 607040000 (30), 607050000 (1 hour), 607060000 (2), 607070000 (4), 607080000 (8) and 607090000 (1 day); each says "Reduces remaining building time by …".

| New name | Type | Meaning | Null | Status |
|---|---|---|---|---|
| `sped_up_seconds` | integer, default 0 | how much the running construction was shortened; 0 without one | no | guessed |

- **Why a column:** the window says "You can decrease the building time {1}% at most. Current {2}%" (`max_speed_up`, `current_speed_up` of `building`). What was shortened cannot be derived from `upgrade_ends_at`, and the limit would begin anew after a restart.
- `clan_building_sped_up_seconds_check`: not below 0, and above 0 only while something is being built. The end of a construction sets it back.
- **The limit is guessed: 50 percent of the whole time**, in one place, `ClanRules::speed_up_percent`. No source names it. A speed-up that would pass it is refused and kept.
- One longer than what is left ends the construction; only what was left counts.
- The pieces lie in `clan_material` and come in the list `get-warehouse {action: "speed"}`. They take no place of the Warehouse (guessed: the two lists are apart in the client).
- The leader and the assistants use them (guessed, as they build); only the leader buys (PN 17.0.0).
- `ClanLogEvent` 26 `SpedUp` names the item and the pieces left.

Tests: `ro-db::clan_repo` `speed_up_steps`, `ro-game::social` `a_speed_up_ends_a_construction_that_has_less_left`, `a_speed_up_has_to_be_there`.

## 8. The whole time of a construction (approved 2026-12-26, K363; migration game/0900)

| New name | Type | Meaning | Null | Status |
|---|---|---|---|---|
| `upgrade_total_seconds` | integer | the whole time of the running construction, from the price list it started under | yes | guessed |

- **Why a column (P9-423):** the speed-up limit is a share of the whole time (section 7). Read from the price list, it would follow a list chosen later by the setting `ClanBuildingCostVersion` (K351), against "touches no building already started". The start writes it with `upgrade_ends_at`; the end of the construction sets it back to NULL.
- `clan_building_upgrade_total_seconds_check`: not below 0, and set only while something is being built.
- A construction started before this column has NULL; its limit is read from the price list, as before.
