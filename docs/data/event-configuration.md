# Settings of the events (`event_definition.configuration`)

What each module reads from the JSON column `configuration` of [`event_definition`](tables/event_definition.md), where the values come from, and what an event still lacks. Types: `crates/ro-content/src/event/config.rs`. Values: `tools/ro-import/src/level_spawner/settings.rs` for a new database, migration content/0321 for one that was seeded before.

An unknown key, a wrong type or a missing required key stops the boot. `configuration_version` is 1. PN = official patch note, F = official forum guide (`docs/research/web/tables/sources.csv`; PN 3.0.0 and PN 10.0.3: `docs/research/web/2026-12-22-open-rules.md` section 7 and the notes of `06-event-rules.csv`).

## 1. Keys

`team_war` (all optional)

| Key | Meaning |
|---|---|
| `completion_reward_count` | draws of the pool at the end of a room; read from the room by the seed |
| `gift_groups` | list of `{group, minimum_level, maximum_level}`: which reward group a level belongs to |
| `match_groups` | list of `{minimum_level, maximum_level}`, from the lowest to the highest: the levels that are matched with each other; free places are filled from the next lower group (Crystal Fortress War, Blood Valley: PN 3.1.2) |
| `draw_minimum_score`, `loser_minimum_score` | points needed for the reward of a draw or a defeat |
| `loser_minimum_winner_percent` | the same as a share of the winner's points |
| `reward_minimum_share_percent` | share of the best member's points a player needs for any reward |
| `minimum_gear_score` | gear score needed to register |
| `premium_types` | one of these premiums is needed (`EPremiumType`); empty = none |
| `team_size`, `minimum_team_size` | players of a team; without them `EventTeamSize` 8 and `EventMinimumTeamSize` 2 (`content.mechanic_setting`, guessed; the user keeps 2, K303 (3)) |
| `is_nation_war` | nation against nation: team A Karus, team B El Morad |
| `party` | `{maximum_per_class, minimum_priests, minimum_mages}` |
| `door_interval_minutes` | doors open every so many minutes |
| `is_surrender_allowed` | the team may vote to give up |
| `leave_ban` | `{leaves, window_days, barred_events}` |

| Module | Keys |
|---|---|
| `mount_race` | `completion_reward_count`, `leave_ban`, `finish` (`{center_cm, half_extent_cm}`, the finish box), `maximum_players` (riders of one race), `gate_wait_s` (the wait at the gate, the run's preparation), `gift_boxes` (list of `{center_cm, radius_cm}`, the check points), `gift_items` (the items a check point gives one of) |
| `deathmatch` | `level_path` (**required**: zone 18000 has two levels and no default), `completion_reward_count`, `maximum_players`, `character_level`, `schedule_levels` (list of `{schedule_number, character_level}`: the round of that schedule offers that level's set), `snow_war` (the Snowball War: the snowball set 3 and the zone's snow war mode in s2c 0x35, content 0923), `expelled_after_leaves`, `pool_minimum_kills` (the kills a player needs for the draw of the pool) |
| `sevenfold` | all required: `monument_minutes`, `owner_clan_minutes`, `owner_nation_minutes`, `nation_excess_percent` |
| `dungeon` | all required: `entry` = `{"daily": n}` or `{"key": {"item_id", "price_gold"}}`, `minimum_players`. A key without `item_id` keeps players out |
| `castle_war` | all required: `hold_minutes`, `maximum_clans`, `clan_seats`, `maximum_players`, `tax_share_percent`; optional `maximum_tax_balance` (gold, no limit without it) |
| `bonus` | both required: `bonus_type` (`GMBonusEventTypes`: 1 experience, 2 gold, 3 battle points, 4 gathering experience, 5 crafting experience), `bonus_rate` (percent on top, 1 to 1000; 100 = double, guessed). The event needs `duration_minutes`. Its zone is the event's or the schedule's; none = the whole server |
| `hunting_race` | all required: `minimum_level` (the lowest level that takes part), `levels_below` (how many levels a monster may be below the player), `minimum_kills` (for a place). Our own event, all guessed. The event needs `duration_minutes`. Its prizes are the placement rows of `content.event_completion_reward`; the number of places is their highest place |
| `collection_race` | required: `scenario_id` (a row of `content.collection_race_scenario`). The scenario carries the gates, the rules and the rewards (K391 (1), `data/tables/collection_race_scenario_rules.md`). The event needs `duration_minutes`; the first one is -104 `dorion_collection_race` (content 0910), all guessed |
| `five_clan` | all required: `maximum_clans` (the first clans of the ranking, one base each), `clan_seats`, `crystal_losses` (the losses that put a clan out), `out_hours` (how long a clan or character stays out), `crystal_npc_id` (the crystals' NPC), `death_rights` (deaths before a character is out), `boss_npc_id` (the arena's boss), `closed_below_percent` and `last_clan_below_percent` (the two shares of the boss's health, the second not above the first), `dead_out_seconds` (a dead player put out after it), `bases` (the bases in order, base 1 first: `arena` the placed `FiveClansTownArena_C`, `town` its `PlayerTown_C`, `center_cm`, `half_extent_cm` and `yaw_deg` of its `Volume` box; at most `maximum_clans`, every half extent positive). The first one is -105 `five_clan_crystal`, Titan's Arena (contents 0912, 0913 and 0920), its schedule off |
| `seasonal` | `basic_attack_only`: list of monsters that only a basic attack hurts while the event runs; `basic_attack_damage` (optional): what every basic hit takes from them, whoever strikes; `gathering_nodes` (optional): classes of gathering nodes that stand only while the event runs (the class must be one of `ro_game::gathering::node::SEASONAL`) |
| `boss_time`, `boss_hour_window`, `lucky_draw` | none; only `{}` |

## 2. Values and sources

| Event | Value | Source |
|---|---|---|
| Crystal Fortress War | groups 1, 2, 3 = levels 60-69, 70-79, 80-85 | the experience of the nine lists of the room equals PN 5.0.1 |
| | a draw pays from 25 points; the loser from half of the winner's points | PN 2.0.9; PN 3.0.0 (newer than the 25 points for the loser) |
| Blood Valley | 750 points win (the room's own value), 10,000 battle points to register | the placed room's `WinningScore`, and the official guide F 13020 as edited after PN 14.0.0 (16 Jul 2026), which also gives 20 minutes. The client's calendar text and PN 2.0.9 (2022) name 1500: older, so not taken (2026-12-23) |
| | nation against nation | client calendar text ("the faction that reaches 1500 points") |
| | draw and loser paid from 375; 5 % of the best member's points | F 13020 (PN 2.0.9 named 750 beside the old 1500); PN 5.0.0 |
| Inferno Temple | gear score 3000; Farm, XP, Battle or Craft; 2 of each class, 1 priest and 1 mage at least; doors every 10 minutes | F 18698 |
| Crystal Fortress, Inferno | surrender allowed | `bIsSurrenderableRoom` of both rooms, PN 14.0.0 |
| Crystal Fortress, Blood Valley, Inferno, Mount Race | leaving twice in 7 days bars from 3 events | PN 4.2.0 |
| Mount Race | the finish box: `MountRace_EndPoint`, half extent 32 cm on each axis | the level export (content 0911, RE g1-mr) |
| | 20 riders, 30 s at the gate | the GM guide F 16917 (2023; content 0917) |
| Deathmatch | 50 players, 1 minute of preparation | PN 9.3.0 |
| | the random reward (the pool) only from 10 kills | PN 12.0.0 (25 Dec 2025) |
| | room characters of level 85, at 17:00 of level 65 | PN 15.0.0, PN 9.3.1; `deathmatch_character_data` holds 31 rows of level 85 and 17 of level 65 |
| | out after three leaves, no ban | PN 10.0.3 |
| Sevenfold | 120 minutes; 5 for the clan, 5 for its nation; 20 % more players | PN 11.0.0, PN 15.0.0, PN 12.0.0 |
| | the monument may stand 30 minutes | **guessed** |
| Abandoners Cave, Arachne's Den | no daily limit, a key for 10,000,000 or 15,000,000 gold | PN 11.0.0 |
| Darkness Cavern | 1 entry a day | PN 4.3.0 |
| Dragon's Lair (level `L_ClanDungeon`) | 1 entry a day, 8 players | PN 2.0.0, PN 4.0.0 |
| Kaleb's Dungeon | 1 entry a day, 8 players | PN 7.0.0, PN 4.0.0 |
| Clan Boss | 1 entry a day, 8 players | F 17977 |
| Svaland, level `L_SoloDungeon` | 1 entry a day | **guessed**, our own default |
| Castle Defence War | held 30 minutes, 15 clans, 500 players, share 3 % | PN 12.0.1, PN 10.0.0, K34, K229 (3) |
| | 30 seats per clan | **guessed** |
| Titan's Arena (Five Clan) | 5 clans, 3 crystal losses or 5 deaths put out for 5 hours, nobody enters below 50 % of the boss, below 20 % one clan stays, dead over 2 minutes put out, the boss's drops as the reward | official patch notes 10.0.0 item 32 and 10.0.4 (fetched 2026-12-28) |
| | 5 seats per clan; the boss Balrog 21005; the crystals NPC 4317 | `DungeonsInfoDT` row of Titan's Arena (clan players 5); the level's one boss point (content 0311); the five placed `ATeam_Kristal_C` (level export v10) |
| | every two weeks, Saturday 21:30 (schedule off) | observed (the official events page, read 2026-12-22); the same Saturdays as the Castle Defence War are guessed |
| | 60 minutes and 10 of preparation, the tie at the last stage | **guessed** |

Entries count per account (K229 (1)) and renew at 12:00 (K226 (1)); both hold for every dungeon and are not settings of one.

## 3. What each event has and lacks

| Event | Hours | Levels | Rewards | Waves, monsters | Lacks |
|---|---|---|---|---|---|
| Thunderbreath (3) | 9, 17, 23 h, on | – | normal loot | 5 groups | – |
| hour-window bosses | none, off | – | normal loot | 3 groups | the hours and the wait between two spawns (server data): enter them in the schedule and switch it on; built |
| Crystal Fortress War | 02, 14, 20 h, off | 60-85 | 24 result rows, pool of 5 | crystals 5 and 15 points, as PN 2.0.4 | points of a kill |
| Blood Valley | Wed, Fri, Sun 22 h, off | 70-85 | 6 rows, no pool | towers 50, crystal 100 points | wire number of the zone |
| Lucky Draw | 01, 14, 19, 21 h, on (K247 (1); 14:00, not the client's 14:30, K302 (4)) | 1-85 | its own tables: 10, 10, 30 and 70 Nyra Containers for 10,000, 10,000, 100,000 gold, and 500,000 gold with 50 Kill Coins | – | – |
| Mount Race | 06, 10, 15, 18 h, off (the last at 06:00, PN 9.3.0, K302 (4)) | 60-85 | places 1-10, pool of 5 | one start, one finish, no checkpoint | size of the start and finish line |
| Inferno Temple | 08, 20:30 h, off | 79-85 (official 84) | 18 by difficulty, 9 by gear score, pool of 5 | 7 spawners, crystals 1 point | – (nobody chooses a difficulty: the lists are the level groups 79-81, 82-83, 84-85, F 31140; K253 (2)) |
| Deathmatch | 03, 11, 17 h, off | 70-85 (official 84) | places 1-10, pool of 5 (a place prize needs no kill, K303 (4); the pool needs 10 kills, PN 12.0.0) | – | – |
| Sevenfold | Tue 22 h, Sat 00 h, off | 84-85 | calendar list, no row in the reward table | 47 field slots, 37 towers | – |
| Snowball War | none; 19 h during the [New Year event](new-year-event.md), off | none | places 1-10, pool of 5 | – | levels |
| Abandoners Cave, Arachne's Den | – | 80-85 | 3 class-default runes each | 4 spawners, final boss | number of the key |
| Darkness Cavern | – | 74/75/80/85-85 | 3 class-default runes | 83 spawners, final boss | – |
| Clan Boss | – | 1-85 | none of the client | 1 boss, 6 strengths | – |
| Dragon's Lair (`clan_dungeon`) | – | 63/65/68/70-85 | none | 29 spawners, 10 bosses | wire number: now −5, proven 15500 |
| Kaleb's Dungeon | – | 80-85, 85 | none of the client | 36 spawners, wave spawner | – |
| Svaland | – | 80-85, 85 | none of the client | 39 spawners | official entry rule |
| `solo_dungeon` (level `L_SoloDungeon`) | – | 55 and up, guessed | none | 33 spawners, final boss | which dungeon it is: probably Land of Despair (15000), which has no level |
| New Year (−24 to −30, migration content/0542) | none, or off: the operator starts them | – | – | – | see its [page](new-year-event.md) |
| the five bonus events (−31 to −35, migration content/0360) | none: a game master starts them | – | – | – | – |
| Weekly Hunting Race (−36, migration content/0544) | Monday 00:00 to Sunday 23:50, on | 60 and up | places 1 to 3: 3, 2, 1 Royal Chests (K247 (3)), not tradeable (K304 (4)); the ROW Assistant's kills count (K304 (4)) | the monsters of the levels | – |
| 8v8 Arena, Mage Tournament | none | none | none of the client | 1 and 8 spawners | hours, levels, rewards, rules |
| Castle Defence War | once, off | none | the share of the tax | – | the two-week rhythm, levels, wire number of the zone |

The level range of a dungeon comes from `dungeon_difficulty`, not from the event.

## 4. Traps in the data

- **Deathmatch in the calendar list:** its ten rows count 1 to 10. That is the place, not a number of chests. Deathmatch is paid from the room's list (K69).
- **Inferno Temple** pays two rows: the one of the difficulty and the one of the gear score.
- **Pseudo items:** 900001000 (experience) and 900004000 (action points) stand in the room lists with amounts up to 50,000,000. They are amounts, not items for a bag.
- **`Dorion_Kill_Basic`**, the client's only Collection Race, is an example: enemies 100 and 200 with 0 or 10 kills, no reward. It cannot be used as a first race.
- **The three spin groups** of the client hold 11 items each, all with the same weight; see [client assets](../phase-7/client-event-assets.md).

## 5. Values of your own

Values that may not enter the repository (the player guide, K220 (4)) can stand in `event-values.toml` in a folder outside it. `.env`: `RO_LOCAL_VALUES_DIR=<folder>`; then `ro-import local-values`, after `level-spawner`. The rows become `guessed`. Without the variable nothing changes. Form of the file: `tools/ro-import/src/local_values.rs`.

## 6. Open points

| Point | Who |
|---|---|
| The 25 researched reward rows (8v8, Clan Boss, Kaleb, Svaland; K83) come from the player guide, which K220 (4) keeps out of the repository, and pay a whole drop list to every winner | user |
| Saturday or Sunday 00:00 for the second Sevenfold | user (U1); the last Mount Race is 06:00 (K302 (4)) |
| The number of the two dungeon keys | official recording |
| Which dungeon `L_SoloDungeon` is; the room type of Dragon's Lair (102 group or 105 clan) | RE session |

## 5. Bonus events (Phase 7 Task 24)

- **A game master** starts one of the five with a rate (1 to 1000 percent) and a length (1 to 1440 minutes) of their own, for the current channel or the whole server; "Close All Bonus Events" closes them. The rate of a run is kept in `game.event_state` (`data.percent`), so it goes on after a restart; without such a row the event's `bonus_rate` counts.
- **An operator** who wants a bonus every weekend adds an event of their own with module `bonus`, its settings and a schedule. It uses `bonus_rate`.
- **Two of one kind at once:** the higher rate counts, never the sum (guessed). The same event cannot run twice in one place: the second start is refused until the first is closed.
- **How it adds up** with premium, gear, boost items and titles: `crates/ro-game/src/gain.rs`, the one place for all rates.
