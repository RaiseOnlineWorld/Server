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
| `door_interval_minutes` | doors open every so many minutes: door n of a `temple` at the latest n intervals into the fight, on the fight's own clock (which clock is guessed) |
| `temple` | Inferno Temple's rooms (`crates/ro-content/src/event/temple.rs`): `rooms` (room 1 first, `{team_a, team_b}` the spawn point of each team's monsters), `room_monsters` (a room is clear when so many died), `boss_point`, `boss_points` (added to the last hitter's team, which wins), `respawn_points` (list of `{room, team, center_cm}`: where a team revives once its rooms up to `room` are clear). Run by `ro_game::event::temple` |
| `locks_market` | a registrant may not use the market (stalls, the market desk) until it enters the room; trade is refused to every registrant anyway. Only Inferno Temple (F 18698; K410 (8), content 0968) |
| `forms_room_parties` | the server forms one party of each team in the room: the first member in waits, the second makes the party with the first as leader, the next join up to 8; a member leaves its own party for it and leaves the room party when it comes back from the room; nations may mix. Only Crystal Fortress War (F 12820, PN 2.0.9, PN 9.2.0; RE E3; content 1031). Leader, no return of the old party and a rejoin at the next entry are guessed (`docs/phase-11/guessed-values-batch17-events.md`); so are the wait of the one member left when a room party falls below two and the end of a wait when the waiting member leaves the game (`docs/phase-11/guessed-values-b26.md`) |
| `parties_by_level` | the server makes the parties by level: the party rule refuses no registration, nobody plays as a whole party, the highest levels play first, mixed teams are evened out by level instead of gear score |
| `is_surrender_allowed` | the team may vote to give up |
| `leave_ban` | `{leaves, window_days, barred_events}` |
| `expelled_after_logouts` | whoever leaves the game that many times during the fight is put out of it and paid nothing (PN 5.0.0: 3, "more than twice") |
| `refuses_attack_restricted` | a player whose punishment forbids attacks may not register (PN 2.0.9) |
| `admits_by_ranking` | the places go by the season battle-point ranking (`loyalty_monthly`) at the start, not by the order of registration (PN 3.3.1) |
| `parties_apart` | parties are matched with parties and players alone with players alone, each in rooms of their own (Blood Valley, F 13020) |
| `share_by_battle_points` | `reward_minimum_share_percent` measures the battle points gained in the room, not the event points (Blood Valley, F 13020) |

| Module | Keys |
|---|---|
| `mount_race` | `completion_reward_count`, `leave_ban`, `finish` (`{center_cm, half_extent_cm}`, the finish box), `maximum_players` (riders of one race), `gate_wait_s` (the wait at the gate, the run's preparation), `gift_boxes` (list of `{center_cm, radius_cm}`, the check points), `gift_items` (the items a check point gives one of) |
| `deathmatch` | `level_path` (**required**: zone 18000 has two levels and no default), `completion_reward_count`, `maximum_players`, `character_level`, `schedule_levels` (list of `{schedule_number, character_level}`: the round of that schedule offers that level's set), `snow_war` (the Snowball War: the snowball set 3 and the zone's snow war mode in s2c 0x35, content 0923), `expelled_after_leaves`, `pool_minimum_kills` (the kills a player needs for the draw of the pool), `one_class` (every room of prepared characters draws one class family and takes only characters of it, PN 11.0.0; content 0970), `open_zone` (the death match as the mode of the open zone the event is attached to: Death Valley's Deathmatch mode, F 20151, K410 (16); content 0971) |
| `sevenfold` | all required: `monument_minutes`, `owner_clan_minutes`, `owner_nation_minutes`, `nation_excess_percent` |
| `dungeon` | all required: `entry` = `{"daily": n}` or `{"key": {"item_id", "price_gold"}}` (`price_gold` left out when no merchant sells the key), `minimum_players`. A key without `item_id` keeps players out |
| `castle_war` | all required: `hold_minutes`, `maximum_clans`, `clan_seats`, `maximum_players`, `tax_share_percent` (the owner's share of the Dorion tax, assigned weekly: K409 (7), PN 10.0.6); optional `maximum_tax_balance` (gold, no limit without it; balance and the share not yet assigned together), `level_path`, `tax_percent` (the Dorion tax the castle window shows, 0 to 100; 5 by content 0982, observed; the share without it), `refused_skills` (magic ids nobody uses on the war's map while it runs: the Stealth Potion, content 0981, PN 10.0.6), `refused_on_war_objects` (magic ids nobody casts at the castle's gates and monument: Bloodlust, Curse, Great Cause, content 0981) |
| `bonus` | both required: `bonus_type` (`GMBonusEventTypes`: 1 experience, 2 gold, 3 battle points, 4 gathering experience, 5 crafting experience), `bonus_rate` (percent on top, 1 to 1000; 100 = double, guessed). The event needs `duration_minutes`. Its zone is the event's or the schedule's; none = the whole server |
| `hunting_race` | all required: `minimum_level` (the lowest level that takes part), `levels_below` (how many levels a monster may be below the player), `minimum_kills` (for a place). Our own event, all guessed. The event needs `duration_minutes`. Its prizes are the placement rows of `content.event_completion_reward`; the number of places is their highest place |
| `collection_race` | required: `scenario_id` (a row of `content.collection_race_scenario`). The scenario carries the gates, the rules and the rewards (K391 (1), `data/tables/collection_race_scenario_rules.md`). The event needs `duration_minutes`; the first one is -104 `dorion_collection_race` (content 0910), all guessed |
| `five_clan` | all required but `death_rights` and `refused_skills`: `maximum_clans` (the bases, one clan each), `nation_places` (the places of its own nation's clan ranking a clan needs, PN 12.0.1: 1), `clan_seats`, `crystal_losses` (the losses that put a clan out), `out_hours` (how long a clan or character stays out), `crystal_npc_id` (the crystals' NPC), `death_rights` (optional: deaths before a character is out; left out = no limit, the official rule since forum thread 20957), `boss_npc_id` (the arena's boss), `closed_below_percent` and `last_clan_below_percent` (the two shares of the boss's health, the second not above the first), `dead_out_seconds` (a dead player put out after it), `boss_delay_seconds` (the shortest and the longest wait of the boss after the map opens, the first not above the second), `boss_respawn_hours` (how long a slain boss stays away), `boss_spawn_group` (the group the fight brings the boss with, no zone's), `bases` (the bases in order, base 1 first: `arena` the placed `FiveClansTownArena_C`, `town` its `PlayerTown_C`, `center_cm`, `half_extent_cm` and `yaw_deg` of its `Volume` box; at most `maximum_clans`, every half extent positive), `refused_skills` (optional: skills nobody uses on the arena while the fight runs, by magic id; F20957: Bloodlust, PN 10.0.6: the Stealth Potion). The first one is -105 `five_clan_crystal`, Titan's Arena (contents 0912, 0913, 0920, 0985 and 1045), its schedule off (officially closed since PN 13.0.0) |
| `seasonal` | `basic_attack_only`: list of monsters that only a basic attack hurts while the event runs; `basic_attack_damage` (optional): what every basic hit takes from them, whoever strikes; `gathering_nodes` (optional): classes of gathering nodes that stand only while the event runs (the class must be one of `ro_game::gathering::node::SEASONAL`) |
| `boss_time`, `boss_hour_window`, `lucky_draw` | none; only `{}` |

## 2. Values and sources

| Event | Value | Source |
|---|---|---|
| Crystal Fortress War | groups 1, 2, 3 = levels 60-69, 70-79, 80-85 | the experience of the nine lists of the room equals PN 5.0.1 |
| | a draw and the loser are paid from 25 points | PN 2.0.9; the official guide F 12820 (2026 text) and the GM list F 31238 (24 Dec 2026), newer than PN 3.0.0's half of the winner's points (content 0950) |
| Blood Valley | 750 points win (the room's own value), 10,000 battle points to register | the placed room's `WinningScore`, and the official guide F 13020 as edited after PN 14.0.0 (16 Jul 2026), which also gives 20 minutes. The client's calendar text and PN 2.0.9 (2022) name 1500: older, so not taken (2026-12-23) |
| | nation against nation | client calendar text ("the faction that reaches 1500 points") |
| | draw and loser paid from 375; 5 % of the best member's points | F 13020 (PN 2.0.9 named 750 beside the old 1500); PN 5.0.0 |
| Inferno Temple | gear score 3000; Farm, XP, Battle or Craft; 2 of each class, 1 priest and 1 mage at least; doors every 10 minutes | F 18698 |
| | two nations (nation war), parties made by level; rooms 1-3 of four monsters per nation (`LunaskarRoom1-3`, `ProteanRoom1-3`), the shared boss (`BossRoom`) worth 100 to the last hitter's nation, which wins; a team revives past its last open door (the level's `LocationPoint_C`, `Juraid_DoorNum` 1-3; RE E1: the door's `ModifyTown` moves the town as it opens) | F 18698 (edited 26 May 2026), PN 10.0.0, PN 11.0.3; level `L_InfernoTemple` (content 0967) |
| Crystal Fortress War | admission by the season ranking, no player under an attack restriction, out after more than two logouts | PN 3.3.1, F 12820; PN 2.0.9; PN 5.0.0 (content 0960) |
| Blood Valley | sides of 160, parties apart from players alone, admission by the season ranking, the share by the battle points gained, no player under an attack restriction, out after more than two logouts | F 13020 (GM answer in its thread), PN 4.0.0, PN 2.0.9, PN 5.0.0 (content 0960) |
| Crystal Fortress, Inferno | surrender allowed | `bIsSurrenderableRoom` of both rooms, PN 14.0.0 |
| Crystal Fortress, Blood Valley, Inferno | leaving twice in 7 days bars from 3 events | PN 4.2.0; Mount Race not since PN 4.3.1 (content 0950) |
| Mount Race | the finish box: `MountRace_EndPoint`, half extent 32 cm on each axis | the level export (content 0911, RE g1-mr) |
| | 20 riders, 30 s at the gate | the GM guide F 16917 (2023; content 0917) |
| Deathmatch | 50 players, 1 minute of preparation | PN 9.3.0 |
| | the random reward (the pool) only from 10 kills | PN 12.0.0 (25 Dec 2025) |
| | room characters of level 85, at 17:00 of level 65 | PN 15.0.0, PN 9.3.1; `deathmatch_character_data` holds 31 rows of level 85 and 17 of level 65 |
| | out after three leaves, no ban | PN 10.0.3 |
| | one class for everyone in a room (`one_class`) | PN 10.0.6, PN 11.0.0, F 20151 (content 0970) |
| | a second round of level 85 at 18:00 (schedule 4) beside the level 65 round of 17:00 | K409 (5) (content 0970) |
| Death Valley Deathmatch (-110) | attached to Death Valley, no schedule (an operator starts it), the level 85 set (**guessed**), no monsters, everybody sent out at the start and the end (**guessed**) | F 20151, K410 (16) (content 0971) |
| Mount Race, Deathmatch | the registration opens 4 minutes before the start (`event_schedule.registration_lead_minutes`) | K409 (10), the guide's window, **guessed** (content 0970) |
| Sevenfold | 120 minutes; 5 for the clan, 5 for its nation; 20 % more players | PN 11.0.0, PN 15.0.0, PN 12.0.0 |
| | the monument may stand 30 minutes | **guessed** |
| Abandoners Cave, Arachne's Den | no daily limit, a key for 10,000,000 or 15,000,000 gold | PN 11.0.0 |
| Darkness Cavern | 1 entry a day | PN 4.3.0 |
| Dragon's Lair (level `L_ClanDungeon`) | 1 entry a day, 8 players | PN 2.0.0, PN 4.0.0 |
| Kaleb's Dungeon | an entry uses the Kaleb Dungeon Pass (Group) 509110002 from the quest Kaleb's Trial, no merchant, 8 players (the dungeon stays closed) | official guides F 18270 (2023-07-26), F 3398; PN 4.0.0; content 1020 |
| Clan Boss | 1 entry a day, 8 players | F 17977 |
| Svaland | 1 entry a day | official guide F 18262 (2023-07-25); content 1020 |
| Land of Despair, level `L_SoloDungeon` | 2 entries a day | official guides F 16724, F 16764 (2023); K411 (19); content 1020 |
| every dungeon | the players go to town 30 s after the boss (`EventDungeonLingerMs`); the room waits 60 s for who lost its connection | official guide F 16764 (2023-02-03); K226 (3); content 1020 |
| Castle Defence War | held 30 minutes, 15 clans, 500 players, share 3 % | PN 12.0.1, PN 10.0.0, K34, K229 (3) |
| | 30 seats per clan | **guessed** |
| Titan's Arena (Five Clan) | 5 bases, 3 crystal losses put a clan out for 5 hours, nobody enters below 50 % of the boss, below 20 % one clan stays, dead over 2 minutes put out, the boss's drops as the reward | official patch notes 10.0.0 item 32 and 10.0.4 (fetched 2026-12-28) |
| | the first clan of each nation's ranking | PN 12.0.1 (2 Jan 2026; content 0985) |
| | no death limit (PN 10.0.0's 5 deaths were removed) | official forum thread 20957, edited 27 Mar 2025 (content 0985) |
| | the boss appears, and the doors open, 5 to 7 minutes after the map opens; it returns 72 h after its death | thread 20957; PN 10.0.4, K409 (8) (content 0985); the even draw within the 5 to 7 minutes is **guessed** |
| | its three drop lists (jewellery, two of +1 weapons) 50 % each without Farm Premium, 100 % with it | thread 20957, K410 (14) (content 9015, 9016); **guessed** until a recording |
| | 5 seats per clan; the boss Balrog 21005; the crystals NPC 4317 | `DungeonsInfoDT` row of Titan's Arena (clan players 5); the level's one boss point (content 0311); the five placed `ATeam_Kristal_C` (level export v10) |
| | every two weeks, Saturday 21:30 (schedule off: officially closed since PN 13.0.0) | observed (the official events page, read 2026-12-22 and 2026-12-29); the Saturdays between the Castle Defence War's, from 16 Jan 2027 (K410 (15)) |
| | 60 minutes, the tie at the last stage | **guessed** |

Entries count per account (K229 (1)) and renew at 12:00 (K226 (1)); both hold for every dungeon and are not settings of one.

## 3. What each event has and lacks

| Event | Hours | Levels | Rewards | Waves, monsters | Lacks |
|---|---|---|---|---|---|
| Thunderbreath (3) | 23 h, at any minute of the hour (K411 (21), F 16931; the level's 9 and 17 h rows off, content 1021), on | – | normal loot | 5 groups | – |
| hour-window bosses | none, off | – | normal loot | 3 groups | the hours and the wait between two spawns (server data): enter them in the schedule and switch it on; built |
| Crystal Fortress War | 02, 14, 20 h, off | 60-85 | 24 result rows, pool of 5 | crystals 5 and 15 points, as PN 2.0.4 | points of a kill |
| Blood Valley | Wed, Fri, Sun 22 h, off | 70-85 | 6 rows, no pool | towers 50, crystal 100 points | wire number of the zone |
| Lucky Draw | 01, 14, 19, 21 h, on (K247 (1); 14:00, not the client's 14:30, K302 (4)) | 1-85 | its own tables: 10, 10, 30 and 70 Nyra Containers for 10,000, 10,000, 100,000 gold, and 500,000 gold with 50 Kill Coins | – | – |
| Mount Race | 06, 10, 15, 18 h, on (K409 (4), content 0970; the last at 06:00, PN 9.3.0, K302 (4)) | 60-85 | places 1-10, pool of 5 | one start, one finish, no checkpoint | size of the start and finish line |
| Inferno Temple | 08, 20:30 h, on (K409 (4), content 0966) | 84-85 (PN 11.0.3, F 18698, F 31238; content 0950) | 18 by difficulty, 9 by gear score, pool of 5 | 7 spawners, crystals 1 point | – (nobody chooses a difficulty: the lists are the level groups 79-81, 82-83, 84-85, F 31140; K253 (2)) |
| Deathmatch | 03, 11, 17 h and 18 h of level 85 (K409 (5)), on (K409 (4), content 0970) | 84-85 (PN 9.5.0, F 20151, F 31238; content 0950) | places 1-10, pool of 5 (a place prize needs no kill, K303 (4); the pool needs 10 kills, PN 12.0.0) | – | – |
| Sevenfold | Tue 22 h, Sun 00 h (F 21627; content 0950), off | 84-85 | calendar list, no row in the reward table | 47 field slots, 37 towers | – |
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
| ~~Saturday or Sunday 00:00 for the second Sevenfold~~ settled: Sunday 00:00 (official forum F 21627, edited 15 Dec 2026; content 0950); the last Mount Race is 06:00 (K302 (4), PN 9.3.0) | done |
| The number of the two dungeon keys | official recording |
| Which dungeon `L_SoloDungeon` is; the room type of Dragon's Lair (102 group or 105 clan) | RE session |

## 5. Bonus events (Phase 7 Task 24)

- **A game master** starts one of the five with a rate (1 to 1000 percent) and a length (1 to 1440 minutes) of their own, for the current channel or the whole server; "Close All Bonus Events" closes them. The rate of a run is kept in `game.event_state` (`data.percent`), so it goes on after a restart; without such a row the event's `bonus_rate` counts.
- **An operator** who wants a bonus every weekend adds an event of their own with module `bonus`, its settings and a schedule. It uses `bonus_rate`.
- **Two of one kind at once:** the higher rate counts, never the sum (guessed). The same event cannot run twice in one place: the second start is refused until the first is closed.
- **How it adds up** with premium, gear, boost items and titles: `crates/ro-game/src/gain.rs`, the one place for all rates.
