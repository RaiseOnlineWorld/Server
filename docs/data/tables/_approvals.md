# Table design approvals

One section per table group (14a..14i); one line per table. Each table is approved on its own (K46); the user's answers are recorded as given. Decisions: `docs/brainstorm/2026-12-06-decision-log.md`.

## Group 14a: character, level, account (2026-12-07, K68)

All eight tables approved by the user on 2026-12-07 (decision K68).

| Table | Approved | User's choices |
|---|---|---|
| `content.level_exp` | 2026-12-07 | all 100 rows imported exactly as Rise has them ("100 tanesini de gir"), including the drop from level 85 to 86; table name `level_exp` kept |
| `content.class_coefficient` | 2026-12-07 | table name `class_coefficient` kept |
| `content.class_start` | 2026-12-07 | four classes open, Kurian waits (K45); guessed start values used until observed |
| `game.account` | 2026-12-07; 2026-12-10 (K123); 2026-12-20 (K193 (2), K194); 2026-12-24 (K309 (2)); 2026-12-29 (K412 (2)) | as designed; K193 (2) adds `seal_password_hash` (game 0047); K123 adds `email` (reverses the earlier no-e-mail choice) and `sub` (a random UUID per account) for the session token claims; K309 (2) makes `email` unique without regard to case (`account_email_key`, game 0459); K412 (2) adds `totp_secret_encrypted` and `totp_enabled_at` (two-factor authentication for the item lock, set up in the account web panel; `account_totp_check`; game 1003) |
| `game.character` | 2026-12-07; 2026-12-10 (K123, K127); 2026-12-22 (K242) | K242 adds `resurrection_gate_name`, the chosen resurrection point (NULL = the town). K123 adds `world_route` and `world_route_zone_id` (the character ticket's `world_route` claim, stored per instance); K127 adds `channel` (the channel last saved on; the main zone stays in `zone_id`). Event-room data (old zone, room, event, room type, team, PvP gold) goes into a separate record designed by group 14h; `game.character` keeps only the place the player entered from. The name of a deleted character is freed at once; restoring a character whose name was taken requires a rename |
| `game.character_punishment` | 2026-12-07 | as designed |
| `game.character_skillbar` | 2026-12-07 | as designed |
| `game.character_saved_skill` | 2026-12-07 | as designed (added by K53) |

## Group 14b: items (2026-12-07, K57, K58 and K59)

The user approved all 8 tables and allowed every approved table to be imported ("onay verdiğim tüm tablolar aktarılabilir").

| Table | Decision | Choices |
|---|---|---|
| `content.item` (ITEMEXT_0..41) | approved, may be imported | descriptive name (Rise: ITEMEXT) |
| `content.item_base` (ITEMBASE) | approved, may be imported | descriptive name |
| `content.item_set` (SET_ITEM) | approved, may be imported | descriptive name (Rise: SET_ITEM) |
| `content.item_set_extra` (SET_ITEMEXTRA) | approved, may be imported | descriptive name (Rise: SET_ITEMEXTRA) |
| `content.item_change` (CHANGE_ITEM) | approved, may be imported | descriptive name (Rise: CHANGE_ITEM) |
| `content.item_rune_gear_score` (ITEM_RUNEGEARSCORE) | approved, may be imported | descriptive name |
| `game.item_instance` (SDK InventorySlotInfo) | approved | descriptive name; serials are random 64-bit numbers from a CSPRNG (K58: "rastgele 64bit, düpe önlemek için böylesi daha iyi"); a stored flag 18 (WAITINGPROCESS) is cleared at character load and logged, the player enters at once (K59); column `is_test_shop_item` for items of the open test shop, rule owned by 14e (K59) |
| `game.inventory_slot` (player item arrays) | approved | descriptive name; the bank belongs to the account (shared by all characters), to be confirmed by observation on the official server; the database CHECKs container and slot ranges (K58; the recorded exception to "no CHECK on enum columns") |

## Group 14c: skills and magic (2026-12-07, K53, K52, K69)

All 12 imported tables approved by the user on 2026-12-07 (K53) with Rise table names, fully written English column names and HDKO-inspired additions; the additions are kept in five companion tables (K52), approved by K69. Kurian: four classes open, Kurian waits (K45).

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.magic` | imported | 2026-12-07 (K53) | Rise table name; primary key `magic_id` |
| `content.magic_type_1` | imported | 2026-12-07 (K53) | Rise table name (weapon attack skills) |
| `content.magic_type_2` | imported | 2026-12-07 (K53) | Rise table name (arrow and thrown weapon skills) |
| `content.magic_type_3` | imported | 2026-12-07 (K53) | Rise table name (damage, healing, mana, repair) |
| `content.magic_type_4` | imported | 2026-12-07 (K53) | Rise table name (buffs and debuffs) |
| `content.magic_type_5` | imported | 2026-12-07 (K53) | Rise table name (remove bad states, resurrection) |
| `content.magic_type_6` | imported | 2026-12-07 (K53) | Rise table name (transformation) |
| `content.magic_type_7` | imported | 2026-12-07 (K53) | Rise table name (taunt and sleep on monsters) |
| `content.magic_type_8` | imported | 2026-12-07 (K53) | Rise table name (teleport, recall, swap, blink) |
| `content.magic_type_9` | imported | 2026-12-07 (K53) | Rise table name (invisibility and detection) |
| `content.magic_type_18` | imported | 2026-12-07 (K53) | Rise table name (actors, mounts, pets, emotes, dashes) |
| `content.magic_trigger` | imported | 2026-12-07 (K53) | Rise table name (charge counters) |
| `content.magic_server_setting` | server_owned | 2026-12-07 (K69) | HDKO-inspired operator settings (K53), separate table (K52) |
| `content.magic_type_1_server_setting` | server_owned | 2026-12-07 (K69) | same |
| `content.magic_type_2_server_setting` | server_owned | 2026-12-07 (K69) | same |
| `content.magic_type_3_server_setting` | server_owned | 2026-12-07 (K69) | same |
| `content.magic_type_4_server_setting` | server_owned | 2026-12-07 (K69) | same |

For the combat phase the KO handling of each magic type is the behavior reference; Rise data stays the base (user, 2026-12-07; `magic.md` 4.6).

## Group 14d: quests (2026-12-07, K50, K59, K61)

Group decisions:
- **Quest identity (K50, 2026-12-07):** "Db de quest mapping tablosu yapılsın gerekirse hangi görev id'sinin hangi görev yoluna ve görev id'sine denk geldiğini; böylece id olarak saklayabiliriz." → integer `quest_id` through `content.quest_map`.
- **Names (K59, 2026-12-07):** the proposed descriptive names are used (not the Rise names).
- **Quest lists (K59):** separate tables, not one generic `quest_list`.
- **Skill quests (K59):** designed now in this group.
- **Tables (K61):** all 21 approved.

All 21 tables approved by the user on 2026-12-07 (K61), in approval order:

| Table | Approved | User's choices |
|---|---|---|
| `content.quest_map` | approved 2026-12-07 (K61) | as designed |
| `content.quest_map_former_path` | approved 2026-12-07 (K61) | as designed |
| `content.quest` | approved 2026-12-07 (K61) | as designed |
| `content.quest_registration` | approved 2026-12-07 (K61) | as designed |
| `content.quest_kill_task` | approved 2026-12-07 (K61) | as designed |
| `content.quest_kill_task_slot` | approved 2026-12-07 (K61) | as designed |
| `content.quest_bring_task` | approved 2026-12-07 (K61) | as designed |
| `content.quest_bring_task_slot` | approved 2026-12-07 (K61) | as designed |
| `content.quest_reward_item` | approved 2026-12-07 (K61) | as designed |
| `content.quest_required_equipment` | approved 2026-12-07 (K61) | as designed |
| `content.quest_required_premium` | approved 2026-12-07 (K61) | as designed |
| `content.quest_required_zone` | approved 2026-12-07 (K61) | as designed |
| `content.skill_quest` | approved 2026-12-07 (K61) | as designed |
| `content.skill_quest_cost_item` | approved 2026-12-07 (K61) | as designed |
| `game.quest_progress` | approved 2026-12-07 (K61); 2026-12-22 (K230 (3)) | as designed; K230 (3) adds `owed_experience` and `owed_battle_points` (game 0220) |
| `game.character_skill_quest` | approved 2026-12-07 (K61); 2026-12-22 (K230 (3)) | as designed; K230 (3) adds `unlocked_at` and `unlock_source` (game 0221) |
| `game.player_event_timing` | approved 2026-12-07 (K61); 2026-12-22 (K230 (3)) | as designed; K230 (3) adds a unique index on character and kind (game 0220) |
| `game.character_quest_reset` | approved 2026-12-07 (K61) | as designed |
| `game.account_quest_reset` | approved 2026-12-07 (K61) | as designed |
| `content.quest_reset_hash` | approved 2026-12-07 (K61) | as designed |
| `content.quest_disabled_hash` | approved 2026-12-07 (K61) | as designed |

## Group 14e: economy (2026-12-07)

Decisions K55, K56, K59, K61 and K69; ruling P59. Table names: the proposed descriptive names ("your proposed names"). Fifteen tables approved with data, four as empty designs. The nine operator tables were approved on the same day (K61): **group 14e is fully approved**.

| Table | Approved | User's choices |
|---|---|---|
| `content.npc_shop_item` | 2026-12-07, with data | shop list 1000 (developer test shop) imported **and open** ("aktar açık olsun bizde test edeceğiz"); closing it is the server setting `test_shop_open` (default open); every request is still checked against the list and the item prices; while the setting is `false`, every test-shop request is refused and recorded. items given by the test shop cannot be sold to an NPC or traded (trade, market, mail, auction), normal receive rules apply (K59, option A); carried by the server marker `game.item_instance.is_test_shop_item` |
| `content.premium_type` | 2026-12-07, with data | as designed; changed values go into an override table (K52) |
| `content.premium_exp` | 2026-12-07, with data | as designed |
| `content.monster_drop_info` | 2026-12-07, with data | stays exactly as Rise has it; source of which items belong where (K51) |
| `content.monster_drop_pool_item` | 2026-12-07, with data | as designed |
| `content.exchange_reward_info` | 2026-12-07, with data | stays exactly as Rise has it (K51) |
| `content.exchange_pool_item` | 2026-12-07, with data | as designed |
| `content.gathering_tool` | 2026-12-07, with data | as designed |
| `content.gathering_class_bonus` | 2026-12-07, with data | as designed |
| `content.class_reduce` | 2026-12-07, with data | as designed |
| `content.bonus_clamp_limit` | 2026-12-07, with data | as designed |
| `content.bonus_max_limit` | 2026-12-07, with data | as designed |
| `content.rank_reward` | 2026-12-07, with data | as designed |
| `content.specific_title_bonus` | 2026-12-07, with data | as designed |
| `content.specific_title_bonus_effect` | 2026-12-07, with data | as designed |
| `content.zone_bonus` | 2026-12-07, empty design | as designed |
| `content.gathering_tool_bonus` | 2026-12-07, empty design; 2026-12-23, rows of the client's game database file (K265 (1)) | imported from build 2026-12-17 on (`first_build`); its bonuses apply until a recording decides |
| `content.event_gift` | 2026-12-07, empty design; **not created** | superseded by K69, see 14h `event_completion_reward`; Rise source `EVENTGIFT_MANAGER` (SDK `EVENTGIFT_MANAGER`, `EVENTGIFTS_STATUS`) is covered there |
| `content.item_list` | 2026-12-07, empty design | only `item_id` and `name`; columns of unresolved meaning are not coded (R-PROTO-1) |
| `content.upgrade_rate` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed |
| `content.monster_drop_table` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; the copy tool fills it once (drop table = monster number until `m_iItem` is known) |
| `content.monster_drop_slot` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; the copy tool fills slots once, chances stay empty |
| `content.monster_drop_group` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; filled once by the copy tool |
| `content.monster_drop_group_item` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; filled once by the copy tool, weights 1 |
| `content.exchange_reward` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; the copy tool fills lots once, chances and weights stay empty |
| `content.exchange_reward_group` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; filled once by the copy tool |
| `content.exchange_reward_group_item` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; filled once by the copy tool, weights 1 |
| `content.item_drop_limit` | 2026-12-07, operator table, kind `server_owned` (P59) | as designed; empty |

## Group 14f: maps, zones, NPCs and monsters, points of interest

### Group decisions (2026-12-07, K62)

| # | Decision |
|---|---|
| D1 | The 6 suffixed MonsterInfoDb rows go to a separate table `content.npc_template_variant`; `npc_id` alone stays the key of `content.npc_template` |
| D2 | The level export is done now: one tool shared with group 14i, specification `docs/data/level-export.md` (owned by 14f; 14i may extend it for gathering and fishing actors). The 7 map tables are filled from it: map_level_setting, map_start_point, map_gate, map_gate_destination, map_region, map_region_point, map_region_skill_rule |
| D3 | Descriptive table names; DMCharacterData becomes `content.deathmatch_character_data` |
| D4 | `content.zone_map.level_selection` (only / event / rotation / candidate) and `is_default` decide which level a zone loads |
| D5 | Provisional negative zone ids only for the 5 colliding zone numbers (Blood Valley, Mage Tournament, Dark Valley War, Castle Defence War, Dragon's Lair); every other zone keeps its Rise number |

**User rule (K62): the same NPC used in different zones, maps or events never duplicates its drops or properties.** Spawns, events, zones, POIs, quests and drops reference the one NPC definition by `npc_id`: `content.npc_template`, or `content.npc_server_template` for server-only actors. Drops hang on the NPC or its drop table. No 14f table holds a per-zone copy of NPC stats, AI or drops. The 6 variant rows are Rise DataTable rows, not zone copies; they carry no stats and no drops.

### Tables: all approved (2026-12-07, K63)

The user approved all 24 tables of group 14f. Notes of the approval:
- **Overrides only.** NPC drops and properties stay the same everywhere unless an override exists (K52, K62).
- **HP thresholds.** `health_threshold`, `minimum_health_threshold` and `agree_maximum_health_threshold` use the unit 0-1 fraction (0.5 = 50 %), status guessed. The 70.0 / 40.0 rows (templates 21011, 70027) and the 99 values are kept raw and listed by the import report as outliers; an override can correct them.
- **Gate destinations.** "The table about which gate teleports where must be imported": `content.map_gate_destination` (140 rows) is imported. It links each gate to `content.teleport_gate` (DT_TeleportGateInfoDB, imported by group 14g) and to the arrival points in `content.map_start_point`.

| Table | Kind | Status |
|---|---|---|
| content.map | imported | approved 2026-12-07 |
| content.map_poi | imported | approved 2026-12-07 |
| content.npc_template | imported | approved 2026-12-07 |
| content.npc_template_variant | imported | approved 2026-12-07 |
| content.npc_ai_setting | imported | approved 2026-12-07 |
| content.npc_ai_behavior | imported | approved 2026-12-07 |
| content.npc_ai_trigger | imported | approved 2026-12-07 |
| content.npc_agree_mode | imported | approved 2026-12-07 |
| content.npc_agree_spawn | imported | approved 2026-12-07 |
| content.npc_stat | server_owned | approved 2026-12-07 |
| content.npc_stat_value_status | server_owned | approved 2026-12-07 |
| content.npc_server_template | server_owned | approved 2026-12-07 |
| content.deathmatch_character_data | imported | approved 2026-12-07 |
| content.zone_definition | server_owned | approved 2026-12-07 |
| content.zone_map | server_owned | approved 2026-12-07 |
| content.zone_channel_rule | server_owned | approved 2026-12-07 |
| content.zone_requirement | server_owned | approved 2026-12-07 |
| content.map_level_setting | imported (level export) | approved 2026-12-07 |
| content.map_start_point | imported (level export) | approved 2026-12-07 |
| content.map_gate | imported (level export) | approved 2026-12-07 |
| content.map_gate_destination | imported (level export) | approved 2026-12-07 |
| content.map_region | imported (level export) | approved 2026-12-07 |
| content.map_region_point | imported (level export) | approved 2026-12-07 |
| content.map_region_skill_rule | imported (level export) | approved 2026-12-07 |

## Group 14g: pak DataTables

### Group decisions (2026-12-07, K65)

| # | Decision |
|---|---|
| G1 | The classification of the 154 pak DataTables is accepted (`docs/data/pak-datatable-classification.md`) |
| G2 | Descriptive table names (not the Rise DataTable names) |
| 25-A | Slider limits: accept any slider value in Phase 1, store and return it; decide the check after observing the official server |
| 26 | Superseded by K60: group 14i exported and owns the crafting, dismantle and career assets and `gathering_object` |
| 27-A | Import all five crafting recipe lists with the list name; a server setting chooses the active list (now carried out by 14i) |
| 28-B | Expiring rune tables: import one copy plus an alias list of the other slot names; the import checks on every run that the copies are still identical and stops if not |
| 29-A | The five doubtful tables stay client-only for now; they are looked at again in their phase |

**User addition (K65):** the client-only and doubtful tables are analysed one by one (server need with evidence) and kept as a durable list with a revisit column; result in the classification document (NEEDED 0, LATER 7, NOT NEEDED 74). Approved 2026-12-07 (K67).

**User addition (K66):** event rewards and collection race need game-side state (received rewards, collection race progress). Designed in the same round (paper items 31-37); approved 2026-12-07 (K67).

### Tables approved (2026-12-07): 31

| Table | Kind | Approved |
|---|---|---|
| content.race_appearance_option | imported | 2026-12-07 (K65) |
| content.race_tattoo_option | imported | 2026-12-07 (K65) |
| content.morph_slider_limit | imported | 2026-12-07 (K65) |
| content.mount | imported | 2026-12-07 (K65) |
| content.teleport_gate | imported | 2026-12-07 (K65) |
| content.skill_tree_page | imported | 2026-12-07 (K65) |
| content.skill_tree_page_skill | imported | 2026-12-07 (K65) |
| content.skill_actor | imported | 2026-12-07 (K65) |
| content.trigger_skill_pool | imported | 2026-12-07 (K65) |
| content.trigger_skill_pool_skill | imported | 2026-12-07 (K65) |
| content.magic_flying_effect | imported | 2026-12-07 (K65) |
| content.awake_level | imported | 2026-12-07 (K65) |
| content.awake_level_required_item | imported | 2026-12-07 (K66) |
| content.awake_level_bonus | imported | 2026-12-07 (K66) |
| content.dungeon | imported | 2026-12-07 (K66) |
| content.dungeon_difficulty | imported | 2026-12-07 (K66) |
| content.dungeon_feature | imported | 2026-12-07 (K66) |
| content.dungeon_displayed_drop | imported | 2026-12-07 (K66) |
| content.dungeon_quest | imported | 2026-12-07 (K66) |
| content.event_calendar | imported | 2026-12-07 (K66) |
| content.event_calendar_reward | imported | 2026-12-07 (K66) |
| content.event_default_skill | imported | 2026-12-07 (K66) |
| content.collection_race | imported | 2026-12-07 (K66) |
| game.character_event_reward | dynamic | 2026-12-07 (K67) |
| content.collection_race_scenario | server_owned | 2026-12-07 (K67) |
| game.collection_race_run | dynamic | 2026-12-07 (K67) |
| game.character_collection_race | dynamic | 2026-12-07 (K67) |
| game.character_collection_race_kill_counter | dynamic | 2026-12-07 (K67) |
| game.character_collection_race_gather_counter | dynamic | 2026-12-07 (K67) |
| game.character_collection_race_fish_counter | dynamic | 2026-12-07 (K67) |
| content.event_calendar_reward_server_setting | server_owned | 2026-12-07 (K67: requested by the user, rank shape from 14h event_completion_reward, chance from 14e exchange_reward) |

**User addition (K67):** event rewards keep a ranking and a chance although Rise has no claim step: operator rank range (`minimum_rank` / `maximum_rank`, NULL = every participant) and chance (`chance_basis_points`, 1..10000, NULL = no draw; ruling P58) in the companion `content.event_calendar_reward_server_setting`; the achieved place is `game.character_event_reward.placement`. Imported Rise columns unchanged (K52).

**K69 (2026-12-07):** calendar-event rewards stay with 14g (`content.event_calendar_reward` and `content.event_calendar_reward_server_setting`, the companion confirmed); every other event and room reward is 14h's `event_completion_reward`. `game.collection_race_run` gets `event_run_id` -> `game.event_run` (14h) and keeps only the race-specific state.

**Pre-merge naming (cross-group consistency check):** fully written names (`minimum_`/`maximum_`, `duration_seconds`, `need_maximum_experience`), `zone_port` -> `zone_id`, `ssid` -> `npc_id`, level names -> `level_name`, item references -> `content.item(item_id)`; zone references from imported tables are checked references, not database keys.

**Group 14g is fully approved (31 tables).**

## Group 14h: events, schedules, spawns

### Group decisions (2026-12-07, K64)

| # | Decision |
|---|---|
| D1 | One generic event model; event-specific settings in `event_definition.configuration` (jsonb), checked against the module schema on load and on every write |
| D2 | Spawn data is server-owned, seeded once from the level export (seed command `level_spawner`); after a client patch a report lists new, changed and removed spawners |
| D3 | Time bosses become daily events (event + schedule + event_spawn); their hours and delays are level values the official server may replace, so they are `guessed` |
| D4 | Restart like Rise: no stored boss timer; `game.spawn_state` and a `persist_timer` column are **not created** |
| D5 | All schedule times in fixed UTC+3 (`game.server_settings.event_time_zone` = `Etc/GMT-3`) |
| D6 | The 21 times of DT_EventCalender are seeded **disabled** |
| D7 | Events whose Rise number is unknown get negative provisional event numbers (−1, −2 …), replaced when observed |

**User addition (K64): completion rewards support ranking.** `content.event_completion_reward` has `minimum_rank` / `maximum_rank` (NULL = every participant, random pool); placement rows have `drop_rate` NULL. Tie and team rules are guessed (event_completion_reward.md 2c).

**K69 (2026-12-07):** every event and room reward except calendar-event rewards (14g) lives in `content.event_completion_reward`; Rise EVENTGIFT_MANAGER (14e event_gift) is folded in and not created (columns `result`, `gift_group`, `difficulty`, gear-score range). Every collection race run is a `game.event_run` (14g `game.collection_race_run` references it). 14h references 14g's event_calendar, collection_race(_scenario), dungeon and event_default_skill by key and copies no values.

**K62 (one NPC definition):** spawn entries and events reference NPCs only by `npc_id`; no 14h table copies NPC stats, AI, drops or names.

### Tables: all approved (2026-12-07, K64)

| Table | Kind | Data seeded |
|---|---|---|
| content.spawn_group | server_owned | 29 level groups, 5 time-boss groups, 3 hour-window groups |
| content.spawn_point | server_owned | 2494 rows (29 levels with spawners) |
| content.spawn_point_entry | server_owned | 3461 rows |
| content.spawn_point_location | server_owned | 2368 rows |
| content.zone_spawn_group | server_owned | 29 rows |
| content.event_definition | server_owned | 4 rows (−1 … −4), guessed |
| content.event_schedule | server_owned | 6 rows + 21 calendar rows (disabled) |
| content.event_stage | server_owned | none |
| content.event_spawn | server_owned | 8 rows |
| content.event_completion_reward | server_owned | 121 rows (66 result + 30 placement + 25 pool), once the events exist |
| game.event_run | dynamic | none |
| game.character_event_room | dynamic | none |
| game.event_state | dynamic | none |
| game.character_event_ban | dynamic | none |
| game.character_dungeon_entry | dynamic | none |

Not created: `game.spawn_state` (D4).

## Group 14i: professions (crafting, gathering, fishing, dismantling) (2026-12-07, K70)

Decision paper: `.superpowers/sdd/2026-12-06-phase-0-foundation/task-14i-approval.md`; sources and extractors: `docs/data/profession-sources.md`.

### Group decisions (2026-12-07, K70)

| # | Decision |
|---|---|
| N1-A | Descriptive table names; the Rise name in the mapping and the column comments. Placed things follow the `map_` rule of 14f (definitions keep their names, like `npc_template` / `gathering_object`): `map_gathering_node`, `map_gathering_node_tool`, `map_gathering_node_drop`, `map_gathering_point`, `map_gathering_spawner`, `map_fishing_area`, `map_fishing_area_fish`, `map_fishing_area_rod`, `map_fishing_area_spline_point` |
| D1-A | **Changes K60 point 3:** fish (41), rods (29) and dismantle rules (9) are imported from the client assets; riserehberi only as a cross-check |
| D2-A | Character level of a recipe, fishing bait and "repetition = weight" of the node drop lists are imported as `guessed`; observed before Phase 4 code |
| D5-A | The unused 40-level curve of the `Others` career is not imported |
| D6-A | One row per placed node, tool and drop entry, as Rise stores them |
| D7-A | Node drop lists imported as candidate lists, plus the Rise-shaped server tables `gathering_item` and `gathering_item_group`, created empty; the operator enters chances, counts and runes (like the 14e drop groups, K51) |
| D8-A | Gathering tool assets imported with all members; the import checks that their bonuses equal 14e `gathering_tool` |
| D3, D4 | For information only: native class defaults read from the memory dump; node object ids read directly after the export fix |

### Tables approved (2026-12-07): 25

| Table | Kind | Approved |
|---|---|---|
| content.profession | imported | 2026-12-07 (K70) |
| content.profession_level | imported | 2026-12-07 (K70) |
| game.character_profession | dynamic | 2026-12-07 (K70) |
| content.crafting_recipe | imported | 2026-12-07 (K70) |
| content.crafting_recipe_input | imported | 2026-12-07 (K70) |
| content.crafting_recipe_profession | imported | 2026-12-07 (K70) |
| content.crafting_recipe_reward | imported | 2026-12-07 (K70) |
| content.crafting_recipe_list | imported | 2026-12-07 (K70) |
| content.dismantle_rule | imported | 2026-12-07 (K70) |
| content.dismantle_rule_reward | imported | 2026-12-07 (K70) |
| content.gathering_object | imported | 2026-12-07 (K70) |
| content.map_gathering_node | imported | 2026-12-07 (K70) |
| content.map_gathering_node_tool | imported | 2026-12-07 (K70) |
| content.map_gathering_node_drop | imported | 2026-12-07 (K70) |
| content.gathering_equipment | imported | 2026-12-07 (K70) |
| content.gathering_item | server_owned | 2026-12-07 (K70) |
| content.gathering_item_group | server_owned | 2026-12-07 (K70) |
| content.map_gathering_point | imported | 2026-12-07 (K70) |
| content.map_gathering_spawner | imported | 2026-12-07 (K70) |
| content.fish | imported | 2026-12-07 (K70) |
| content.fishing_rod | imported | 2026-12-07 (K70) |
| content.map_fishing_area | imported | 2026-12-07 (K70) |
| content.map_fishing_area_fish | imported | 2026-12-07 (K70) |
| content.map_fishing_area_rod | imported | 2026-12-07 (K70) |
| content.map_fishing_area_spline_point | imported | 2026-12-07 (K70) |

**Group 14i is fully approved (25 tables).**

## Phase 1 Task 20: start template of a new character (2026-12-08, K101)

The user approved the three server-owned start-template tables of K98 (O-2) on 2026-12-08 (decision K101).

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.character_new_value` | server_owned | 2026-12-08 (K101) | named like the existing character tables (proposal was `new_character_value`); bank money and premium go only to the account's first character ever (deleted characters count); gold, loyalty, action points go to every new character; premium and clan columns stay, a non-zero premium or a non-NULL clan is refused at boot until those systems exist |
| `content.character_new_item` | server_owned | 2026-12-08 (K101) | same naming; items go to every new character; equipment rows are accepted unchecked until the equipment rules exist (the peer reverse engineers the slot, item and inventory rules; HDKO is inspiration) |
| `content.character_new_skillbar` | server_owned | 2026-12-08 (K101) | same naming; the table stays |

## Group 14j: Dorion seed (Phase 1 Task 22) (2026-12-09, K106)

Designs: `map_replicated_actor.md`, `npc_init_seed.md`. The user's answers (K106; amended the same day: do not wait for the level re-export, seed the placements from the capture and the world map POIs, see the table line below): placements from the client data, `tools/ro-uexport` extended with `NPC_C` and `WorldSettings`, build 2026-12-04 re-exported; `npc_id` and position verified from the level (the placed actor's `SSid`); the world map POIs are the cross-check; all levels. The `InitNpcClinet` values go into the existing `content.npc_stat` (no `npc_init_seed` table, K62); HP / MaxHp of the 27 NPC ids whose open was not captured = 10000, guessed; all 47 Dorion NPCs are opened; `BoxDropType` becomes the new nullable column `npc_stat.box_drop_type` (observed 0).

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.map_replicated_actor` | imported | 2026-12-09 (K106) | name approved; every level; placements from the level export (`tools/ro-uexport` with `NPC_C` and `WorldSettings`, re-exported 2026-12-09): `npc_id` = placed `SSid`, position and rotation from the level, the capture and the world map POIs as cross-checks. The amendment of the same day (seed from the capture and the POIs, 21 positions guessed, rotation NULL) bridged the time until the re-export and was replaced by it |
| `content.npc_stat` (seed rows, new column `box_drop_type`) | server_owned | 2026-12-09 (K106) | 31 seed rows from the capture; 27 HP values 10000 guessed |

## Phase 2 zones (Phase 2 Task 9) (2026-12-10, K122)

Evidence and the user's answers: `.superpowers/sdd/2026-12-10-phase-2-world/task-9-approval.md` (K122 G1–G8). Default levels of the Phase 2 zones (K113 Q6): 2000 L_LunaskarKingdom and 6000 L_IsleOfConquest_Revize observed (the GateGUID of each captured c2s 0x05/0x03 request belongs to a gate only that level holds), 1000 L_ProteanKingdom verified (client data), 7000 L_Dorion unchanged. Gates are looked up by (level, GUID); a destination of another zone lands on that zone's town points, one inside the zone on the level's points named like the destination; several qualifying points: one drawn at random, then a spot within its RandomRadius (G1/G2).

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.zone_map` (seed rows, content migration 0016; no schema change) | server_owned | 2026-12-10 (K122 G8) | `is_default = true` on L_LunaskarKingdom (observed), L_IsleOfConquest_Revize (observed), L_ProteanKingdom (verified) with the evidence in `row_basis`; the other candidates stay `candidate` without a default; zone_map.md decision 5 rewritten (a candidate zone gets a default only where a capture or the client data proves the live level) |

## Phase 2 Task 38: random-button morph values (2026-12-10, G-P2-21)

The user's answer to G-P2-21 (relayed by the controller, 2026-12-10): widen the K105 accepted morph
union so it covers the creator's random-button tables, `DT_MaleMorf` included if it is a creation
input (it is: imported by `UMG_MorphMain`), registered as guessed. Design: `morph_random_limit.md`.

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.morph_random_limit` | imported | 2026-12-10 (K46; user, 2026-12-10, via AskUserQuestion) | a separate table for the row struct `MorpshSliderValueBaseDT`: the four creator tables (`DT_Male_RandomMorphSliderBaseDB`, `DT_Female_RandomMorphSliderBaseDB`, `DT_StrongFemale_RandomMorphSliderBaseDB`, `DT_MaleMorf`), 424 rows; the creation check accepts the union of the slider bounds and these tables' bounds and preset defaults, marked guessed |

## Phase 3 (Task 9)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.mechanic_setting` | server-owned | 2026-12-11 (K46, K133; user, via AskUserQuestion) | named server constants with value, unit, status and source; never written by the import; seeded with the known keys only, the values approved in Task 37. Design: `mechanic_setting.md`. |
| `game.economy_log` | dynamic (log) | 2026-12-11 (K46, K133; user, via AskUserQuestion) | append-only, one row per committed item or gold exchange; counterpart as `counterpart_kind` + `counterpart_id`; server reasons a catalog server enum from 1000; player-to-player trade and the player merchant are logged here too (Phase 4). Design: `economy_log.md`. |

## Phase 3 (Task 13b, K143/K144)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.monster_drop_group_item` amendment | imported + server columns | 2026-12-12 (K144; user, via AskUserQuestion) | 10 server-owned condition columns of the client generator (zone, nation, lowest/highest level, minimum party size, minimum gear score, minimum action points, item flag, rune layout code, active), default "no condition", status guessed; amount 1..9999, weight 1..10000 (cells of 10,000); rune layout code CHECK (N-19 exception) |
| `content.monster_drop_slot` / `monster_drop_group` / `monster_drop_table` amendment | imported | 2026-12-12 (K144) | checks only: slots 1..12, direct item > 1,000,000, group 1..1,000,000, chance 1..10000 (NULL = off), rune code list; `drop_rate` keeps its name (N-15 exception); `drop_table_id` kept, refused at boot when it differs from the monster number (K143); comments corrected (`m_iItem` is the box mode) |
| `content.mechanic_setting` seed values, first batch (Task 37a) | server-owned rows | 2026-12-12 (K146; user, via AskUserQuestion) | spawn/boss keys verified (15000 ms, from channel 3, roll 0..100 passes at ≤ 10); AI and NPC-move keys guessed (200 ms, 300 ms, 50/80/95, leash fallback 8000 cm, activity margin 4800 cm); NPC interaction 1100 cm guessed; regen 5000 ms and box life 30000 ms observed; loot ownership 30000 ms guessed; death loss 4 % observed (K142); level cap 85 (K139) |

## Phase 3 (Task 14, K139)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.mechanic_setting` seed row `LevelCap` | server-owned row | 2026-12-12 (K139; user) | the character level cap is 85, a server setting (migration content 0023, status verified as the user's decision; the client's setting `0x14BEEB660` holds the same 85); `content.level_exp` keeps levels 1..100. Not a claim about the official server's value |
| `content.mechanic_setting` follow-up (Task 37a, Task 22) | server-owned row | 2026-12-13 (K150; user, via AskUserQuestion) | `ExternalTitleBonusesOn` = 1, guessed, source client compiled tunable 0x14BEEB692 |
| `content.mechanic_setting` compiled tunables (Task 37a follow-up, Tasks 24–30) | server-owned rows | 2026-12-13 (K151; user, via AskUserQuestion) | every tunable of the guessed-values "Compiled tunables" section at its compiled value, guessed, source its client address |
| `content.mechanic_setting` `FreezeMinMs`, `FreezeMaxMs` (Task 28) | server-owned rows | 2026-12-15 (**K171 (3)**, the user's approval at the final review; it replaces the controller ruling of the Task 28 review of 2026-12-14, which had read the clamp as falling under K151: the clamp was not on K151's list, so it needed its own question) | 1000 and 5000 ms, the bounds of the client's compiled clamp of `SetFrezePlayer` (native `0x1456B5F90`), guessed, source the native address; migration `content/0032` |
| `content.mechanic_setting` Task 24 keys outside K151 | server-owned rows | 2026-12-13 (K152; user, via AskUserQuestion) | SwingIntervalToleranceMs 100, PassiveReductionsOff 0, six MonsterHit* HDKO F7 constants (200, 240, 0.85, 0.3, 150 %, 1); all guessed |
| `content.mechanic_setting` Task 25 keys outside K151 | server-owned rows | 2026-12-14 (K153; user, via AskUserQuestion) | 21 keys of content/0030 as proposed, all guessed |
| `content.mechanic_setting` seed row `LootRangeCm` (Task 30) | server-owned row | 2026-12-14 (K159; user, via AskUserQuestion) | the loot range is a key of its own: 1100 cm, guessed, the same as `NpcInteractionRangeCm`; it bounds loot box and chest requests (migration content/0033) and replaces the `DropBox_C` view radius as the loot range |
| `content.mechanic_setting` regeneration keys (Task 29) | server-owned rows | 2026-12-12 / 2026-12-13 (K146: `RegenIntervalMs` 5000 ms observed; K151: the compiled tunables) | `RegenIntervalMs` 5000 (observed); `HpRegenProcOn` 1 (`0x14BEEB69D`), `MpRegenProcOn` 1 (`0x14BEEB69E`), `LowHp10TriggerOn` 1 (`0x14BEEB6A3`), `LowHp20TriggerOn` 1 (`0x14BEEB6A5`), `LowHp20TriggerChance` 5000 (`0x14BEEB6A8`), `LowHp10TriggerChance` 10000 (`0x14BEEB6AC`), each guessed at its compiled value with its address as source (migration content/0034). The monster keys of the same migration are approved by the user separately (next line, K160) |
| `content.mechanic_setting` monster regeneration keys (Task 29) | server-owned rows | 2026-12-14 (K160; user, via AskUserQuestion) | `MonsterRegenPercent` 5, observed (33 of 33 gains of the 2026-12-12 session are trunc(5 % x max HP), also in combat); `MonsterRegenIntervalMs` 9000, guessed inside the observed bound 8.35-9.55 s (HDKO's 3 % and 15 s are contradicted); migration content/0034 |

## Phase 3 (Task 35, K161)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.npc_stat` + `content.npc_stat_value_status`: the rows of the Phase 3 monsters | server-owned rows | 2026-12-15 (K161; user, via AskUserQuestion) | the approval table of Task 35 as listed: 102 monsters (Dorion 28, Lunaskar and Protean 72, the Haddar parity monsters Mountain Harpie 70002 and Cunning Harpie 70003), 30 values each (3060 values; the approval table's count "29 columns, 2958 values", which K161 repeats, was off by one column); **stored counts** (final review, 2026-12-15): content 0035 stores 102 × 30 = 3060 values (74 observed), content 0036 adds the `attack_delay` of the same rows (K162: 3 observed, 99 guessed), so 102 × 31 = 3162 values with 77 observed, and content 0037 adds Death Valley's 38 rows × 31 = 1178 values, all guessed: 140 rows and 4340 values, 77 observed and 4263 guessed; observed values `observed` (Mountain Harpie's fitted defence 343, poison resistance 233 and money 1613, its experience 4692, Cunning Harpie's money 1779 and experience 11956 included), the 11 fits of observed hits under a guessed form or input (7 `damage`, 4 `defense`) `guessed`, every other value `guessed` by the fill rule of `npc_stat.md` section 7; Death Valley's 38 monsters added disabled if the content model allows it, else left out and registered (it allows it: content 0037 stores their rows and writes their level group with `spawn_group.is_enabled = false`, which the seed keeps; the first version left them out on the wrong premise that no migration could set the switch, review I-1; G-P3-140); the damage fit reads two parameters (the middle defence first, then the middle resistance at it; Task 34's P-DMG counts two, 10 degrees of freedom); training dummies level 1, 40 HP, no experience, gold or drops, guessed. Migrations content/0035 and 0037. |
| `content.npc_stat.attack_delay` of the Phase 3 monsters (+ status rows) | server-owned rows | 2026-12-15 (K162; user, via AskUserQuestion) | the median gap between two hits of one monster on the observation priest in the session of 2026-12-12, observed: Mountain Harpie 1240 ms, Stalker 1170 ms, Bandit Mage 1520 ms; every other of the 102 Phase 3 monsters 1240 ms, guessed (99 rows); read as milliseconds by the AI. Migration content/0036; closes G-P3-141. Death Valley's 38 rows (content 0037, K161) store 1240 ms, guessed, as well, so 137 guessed attack delays are stored (final review, Task 35 review m-6). |

## Phase 3 (K172, placeholder drop chances)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.monster_drop_slot`, `content.monster_drop_group_item`, `content.exchange_reward`: the start values `ro-import copy-drops` writes into the rows it inserts | server-owned rows | 2026-12-15 (K172; user) | every copied chance a 50 % placeholder, guessed, committed until Task 36 replaces them in one pass: slot `drop_rate` 5,000 of 10,000; chest candidate `chance_basis_points` 5,000 with no weight; a value a table already holds is never changed. Approved by the user in K173 (3) (it matches HDKO's uniform member pick): the monster group member weights split the group's 10,000 cells evenly, so that a slot that fires always gives a member (gap G-P3-143) |

## Phase 3 (Task 41, K179)
| `docs/phase-3/gap-list.md` (Phase 3 gap list) and the 47 Phase 3 residuals inherited by Phase 4 | controller docs | 2026-12-18 (K179; user, via AskUserQuestion) | the gap list as listed: 90 open rows, 21 closed rows, 28 pending-evidence matrix rows; the Phase 3 residuals are inherited by Phase 4; the evidence-waiting ones move to Phase 8 only if Phase 4 cannot close them |

## Phase 3 (Task 37 (K180), final values)
| `content.mechanic_setting` final values of the Phase 3 keys (101 keys) | server-owned rows | 2026-12-18 (K180; user, via AskUserQuestion) | values and statuses as they stand: 6 verified, 4 observed, 91 guessed; no key raised to observed before the parity samples and the drop sample; DamageSpreadFactor 0.2 and LootGoldMode 3 stay guessed until then |

## Phase 4 (Task 24, K187)
| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.npc_stat` + `content.npc_stat_value_status`: the init seeds of the town NPCs outside Dorion (content 0039) | server-owned rows | 2026-12-20 (K187; user, via AskUserQuestion) | the 61 rows of Lunaskar, Death Valley and Protean and the 5 corrected Dorion rows as proposed (`npc_init_seed.md` section 7), guessed values included; completed for every level by the same rules (11 more rows: 5 of Haddar Lighlands, 6 of other levels); the other 22 Dorion NPCs without a captured open keep 10000 HP (K106) |

## Phase 4 (Task 14)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.account_premium` | dynamic | 2026-12-20 (K189; user, via AskUserQuestion) | as proposed (`docs/data/tables/account_premium.md`; migration `game/0045`) |
| `game.character_animal` | dynamic | 2026-12-21 (K202; user) | as proposed (`docs/data/tables/character_animal.md`; migration `game/0049`); the active animal in memory only, `Level`/`Type`/`Flag` sent 0 |
| `game.character_helper` | dynamic | 2026-12-22 (K211; user, via AskUserQuestion) | owned by the character (`docs/data/tables/character_helper.md`; migration `game/0080`). The two balances are split into bought and used seconds (confirmed by the controller the same day): the meaning stays, and a save can neither lose nor double bought time |
| `game.character_profession.cooldown_ends_at` | dynamic (column) | 2026-12-22 (K207 (5); user) | as proposed (`docs/data/tables/character_profession.md`; migration `game/0070`); written by the character save with the experience |
| `content.crafting_recipe_reward.item_flag` | imported (column) | 2026-12-22 (K209 (1); user) | as proposed (`docs/data/tables/crafting_recipe_reward.md`; migration `content/0080`); the meaning is inferred, `guessed` |
| `content.premium_type_override`, `content.premium_exp_override` | server-owned | form: 2026-12-07 (K52; `premium_type.md` 2c); rows: 2026-12-20 (K189) | the two values that follow the official shop text: the Elite experience bands and 20 auction listing slots for Craft; migration `content/0050`. Differences from the approved form: a `source` column, no foreign key to the imported table (its rows do not exist yet when the migration runs on a new database) |

## Phase 4 (Task 11a, K188)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.upgrade_cost` | server-owned | 2026-12-20 (K188; user, via AskUserQuestion) | 303 fees, verified; no foreign key to `content.item` (P70), as the next three. Migration content/0041. |
| `content.upgrade_enchant_scroll` | server-owned | 2026-12-20 (K188; user, via AskUserQuestion) | 54 rows, verified. Migration content/0041. |
| `content.upgrade_material` | server-owned | 2026-12-20 (K188; user, via AskUserQuestion) | 40 rows, verified. Migration content/0041. |
| `content.jewelry_upgrade` | server-owned | 2026-12-20 (K188; user, via AskUserQuestion) | 41 rows, verified. Migration content/0041. |
| `content.rewindable_upgrade` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 65 recipes; **the 24 relic recipes the data marks inactive are accepted by the server**; the flag stays in the data. Migration content/0042. |
| `content.rewindable_upgrade_material` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 147 rows. Migration content/0042. |
| `content.upgrade_external_booster` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 28 rows. Migration content/0043. |
| `content.item_cross_exchange` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 13 groups. Migration content/0043. |
| `content.item_cross_exchange_item` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 418 rows. Migration content/0043. |
| `content.item_recovery` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 1 row. Migration content/0043. |
| `content.rune_stone` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 21,581 rows; created and imported by Task 11a, read by nothing until Phase 5 T3 (K210 (2)). Migration content/0044. |
| `content.rune_stone_type` | imported | 2026-12-20 (K188; user, via AskUserQuestion) | 2,695 rows; as `rune_stone`. Migration content/0044. |
| `content.upgrade_rate` start values | server-owned rows | 2026-12-20 (K188; user, via AskUserQuestion) | start with HDKO's values, all `guessed`, until the official test (`docs/phase-4/upgrade-parity.md`). **K188's 904 rows became 888:** 16 rows gave a chance to the refinement of gathering tools, which have no refined class and so no possible result (review of Task 11a, I-1). Migration content/0045, which adds `row_status` and `row_basis` to carry that mark and replaces the foreign key to `content.item` by a checked reference (P70). |
| `content.mechanic_setting` `RewindableUpgradeRateBonusOn`, `RewindablePassCouponOn` | server-owned rows | 2026-12-20 (K188; user, via AskUserQuestion) | 1 and 1, guessed (compiled values of the client). Migration content/0046. |
| `content.mechanic_setting` `HelperFreeDailyMinutes` | server-owned row | 2026-12-22 (K219 (6); user, via AskUserQuestion) | 0, as the official game; migration `content/0091`. It replaces the 120 of K211 (`content/0090`) |
| `content.zone_channel_rule` 21 rows | server-owned rows | 2026-12-22 (K211; user, via AskUserQuestion) | the observed channels of the ROW Assistant and Lunaskar 2 (`docs/data/tables/zone_channel_rule.md` section 7); migration `content/0090`; `[items] helper_every_channel` opens every served channel |
| `content.mechanic_setting` `JobChangeCooldownMs`, `JobChangeMinimumLevel` | server-owned rows | 2026-12-22 (K208 (1); user) | 60000 ms as a setting; the minimum level 1 is ours (guessed). Migration content/0095. |
| `content.mechanic_setting` `BattlePoints100Price`, `BattlePoints250Price`, `BattlePoints500Price` | server-owned rows | 2026-12-22 (K220 (1); user, via AskUserQuestion) | 100,000, 400,000 and 1,000,000 gold, the official mobile prices, guessed for the PC edition. Migration content/0096. |

## Phase 4 (Task 25, K196, K199)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.cash_shop_product` | server-owned | 2026-12-20 (K196; user, via AskUserQuestion) | 373 products of the official shop of 2026-12-20, 349 on sale: a product whose items are not certain is entered but not on sale. Migration content/0054, also for the next four. Server enums `CashShopCurrency` and `CashShopCategory` in the catalog. |
| `content.cash_shop_product_category` | server-owned | 2026-12-20 (K196; user, via AskUserQuestion) | 460 rows; with the place of a product in its page. |
| `content.cash_shop_product_image` | server-owned | 2026-12-20 (K196; user, via AskUserQuestion) | 774 rows, file names only; the pictures stay out of the repository. |
| `content.cash_shop_product_item` | server-owned | 2026-12-20 (K196; `use_count`: K199; user, via AskUserQuestion) | 540 rows, each with status and basis; no foreign key to `content.item` (P70). `use_count` is nullable: empty means the item's own number of uses. |
| `content.cash_shop_product`, `content.cash_shop_product_item`: the 21 open products | server-owned rows | 2026-12-20 (K200; user, via AskUserQuestion) | on sale as `guessed`, an exception to K196 (2): the uses of 17 scrolls (10, 50, 30, 20, 10, 1), Craft Premium gives Tekir for 30 days, Kitty (Siamese) is the item with the name, Rhino Armor (Male) (Defense) gives Defense and gets the text of its Defense siblings. 370 products on sale. Migration content/0055. |
| `content.cash_shop_product_premium` | server-owned | 2026-12-20 (K199; user, via AskUserQuestion) | 15 rows: a premium product gives the premium itself, 720 hours each; Complete gives Farm, XP and Battle. No foreign key to `content.premium_type` (P70). |

## Phase 4 (Task 26, K197)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.map_anvil` | imported | 2026-12-21 (K197 (1); user) | the proposal of Task 11b as written: an upgrade of any of the three windows needs an anvil of the level within the client's 1500 cm; a level without an anvil offers no upgrade. The export v6 read all 65 levels: one anvil (L_Dorion). **K201 (2026-12-21):** upgrades only at Dorion's anvil; every other level refuses. Migration content/0056 |
| `content.map_anvil` `cell` | imported (additive column) | 2026-12-24 (K297; user, via AskUserQuestion) | nullable text: the cell name under `<level_path>/_Generated_/` when the anvil is in a World Partition cell (client 17.0.0: L_Dorion), NULL in the level's own package (all of build 2026-12-04). Source: `package` of ro-uexport export v7 and a re-export of client 17.0.0. The server names the anvil by its cell path in `ShowAnvilFx` and accepts only that cell; the wire form stays guessed until an official 17.0.0 anvil upgrade is recorded. Migration content/0184 |

## Phase 4 (Task 28, K203, K204)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.account.cash` | dynamic column | 2026-12-21 (K204 (1); user, via AskUserQuestion) | named `cash`, not `rise_cash`; bigint, default 0, `>= 0`; not kept in memory; spent by a conditional update in the purchase's own transaction, changed by the admin command `cash_give`; every change an economy log row ([`account.md`](account.md)). Migration game/0051 |
| `game.cash_shop_order` | dynamic | 2026-12-21 (K204 (2), (4); user, via AskUserQuestion) | account, character, product, price, currency, time; one product per order (its "no cart, no gifts" is replaced by K212, Task 36); the stock lowered in the purchase. **K204 (4):** the order waits in the site's orders box and carries its delivery state (`delivered_at`, `delivered_character_id`): the player sends it into the game from there ([`cash_shop_order.md`](cash_shop_order.md)). Migration game/0051 |
| `game.economy_log`: kinds 3 and 4, column `currency_delta` | dynamic | 2026-12-21 (K204 (3); user, via AskUserQuestion) | Cash (3) and Action Point (4) rows; server reason `CashShopPurchase` 1006 ([`economy_log.md`](economy_log.md) §7). Migration game/0051 |

## Phase 4 (Task 36, K212)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.cash_shop_order`: `recipient_account_id`, `recipient_character_id`, `gift_message` | dynamic columns | 2026-12-22 (K212; user) | the recipient named by character name; the other nation allowed except for products bound to a nation; a message of at most 200 characters; the order lands in the orders box of the recipient's account ([`cash_shop_order.md`](cash_shop_order.md)). Migration game/0052 |
| `content.cash_shop_product.is_giftable` | server-owned column | 2026-12-22 (K212; user) | default true; false for 315 and 486; only products sold for Cash can be given ([`cash_shop_product.md`](cash_shop_product.md)). Migration content/0057 |

## Phase 4 (Task 35, K210)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.character_auto_loot` | server table | 2026-12-22 (K210 (1); user) | as proposed; no row = the captured default. Migration game/0090 |
| `content.costume_rune` | imported | 2026-12-22 (K210 (4); user) | the costume rune is built in Phase 4 with a small table of its 5 coupons. Migration content/0100 |

## Phase 4 (Tasks 9 and 14b, entered by Task 20)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.zone_map`, `content.zone_spawn_group`: L_HaddarLighlands | server-owned rows | 2026-12-20 (K190; user) | the level belongs to zone 3000, not 4000. Data only. Migration content/0051 |
| `game.economy_log`: the tightened payload check | dynamic (check) | 2026-12-19 (K183; user, with the residual triage) | no table or column changes; the check refuses four malformed rows the writer cannot build. Migration game/0048 |

## Phase 4 (Task 20, final review)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| ~~`content.mechanic_setting` `CraftingRecipeListServer`~~ | server-owned row | the setting: 2026-12-07 (K65 27-A); the value: K213 (2), **the user is told**; **removed: K374 (4), 2026-12-26** | was 1, the number of our game server (migration content/0102); removed by content/0554: the list follows the server's own number, overridden per server by `game.game_server.crafting_recipe_list` (game 0561) ([`crafting_recipe_list.md`](crafting_recipe_list.md) 1c) |
| `content.mechanic_setting` `PremiumSwitchCooldownMs` | server-owned row | K213 (2), **the user is told** | 60000 ms, guessed; until now a constant of the server. Migration content/0102 |

## Phase 5 (Quest)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.quest_offer_switch` | server_owned | 2026-12-22 (K230 (3)) | which quest is on or off; the 33 sponsor quests are off (K230 (2), K236 (2)). Migration content/0200 |
| `content.rune_excluded_bonus` | server_owned | 2026-12-22 (K234 (1)) | the rune bonuses the official patch 10.0.4 removed. Migration content/0230 |
| `content.quest_rule_override` | server_owned | 2026-12-22 (K230 (3)) | the two elite quests repeat once a week (K228 (3)). Migration content/0201 |

## Phase 7 (Event)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.event_room_run` | dynamic | 2026-12-22 (K226 (4)) | the record of an event and the records of its rooms are separate. Migration game/0300 |
| `game.character_event_room`: `event_room_run_id` for `event_run_id`, new `arrived_at` | dynamic columns | 2026-12-22 (K226 (4)) | the moment a player really entered; entry and key come back only without it. Migration game/0300 |
| `game.character_event_reward`: key by room or by event | dynamic (key) | 2026-12-22 (K229 (4)) | one reward per character and room or event. Migration game/0300 |
| `game.account_dungeon_entry` | dynamic | 2026-12-22 (K240 (1)) | dungeon entries count per account (K229 (1)). Migration game/0375 |
| `game.pending_reward` with `held_until` | dynamic | 2026-12-22 (K240 (1)) | rewards that wait; held for a minute for a player that lost its connection. Migration game/0360 |
| `game.character_event_ban`: `banned_after_run_id` | dynamic column | 2026-12-22 (K240 (1)) | the ban counts events. Migration game/0540 |
| `content.king_title`, `content.king_title_bonus`, `game.king_title_holder` | server_owned, dynamic | 2026-12-22 (K240 (1)) | the titles a king gives. Migrations content/0361, game/0380. The user adds for all of K240 (1): look by static analysis whether the official server has ready tables of this kind |
| `game.ranking_period`, `game.ranking_result`, `game.character.loyalty_period_id` | dynamic | 2026-12-22 (K244 (4)) | the season of the battle points. Migration game/0541 |
| `content.lucky_draw`, `…_cost`, `…_reward`, `game.lucky_draw_round`, `…_ticket` | server_owned, dynamic | 2026-12-22 (K244 (4)) | prices and prizes: K247, migration content/0543. Migrations content/0336, game/0351 |
| `content.sign_in_event`, `content.sign_in_reward`, `game.account_sign_in` | server_owned, dynamic | 2026-12-22 (K244 (4)), per account 2026-12-23 (K250) | the daily gifts. The place is the account's (K250). Migrations content/0320, game/0330 |
| `content.bingo_event`, `content.bingo_reward`, `content.bingo_number_source`, `game.account_bingo_ticket`, `game.account_bingo_number`, `game.account_bingo_row` | server_owned, dynamic | 2026-12-24 (K309 (1); QUESTIONS-NOON item 18), `bingo_event.chip_item_id` 2026-12-24 (K311) | the New Year bingo, one card per account and season (B5); the card's own chip is data, so a new year changes a row only. Migrations content/0549, game/0543 |
| `content.spin_board_group`, `content.spin_board_item`, `game.character_spin_count` | server_owned, dynamic | 2026-12-22 (K244 (4)) | prices and prizes: K247, migration content/0543. Migrations content/0335, game/0350 |
| `game.hunting_race_score` | dynamic | 2026-12-22 (K244 (4)) | Migration game/0352 |
| `game.king_election`, `game.king_candidate`, `game.king_vote` | dynamic | 2026-12-22 (K244 (4)) | Migration game/0353 |
| `game.king_candidate.note` | dynamic column | 2026-12-23 (K258 (1)) | a candidate's note, limited length, none while muted. Migration game/0354 |
| `game.event_state.zone_id` nullable | dynamic column | 2026-12-23 (K289) | NULL = the whole server instead of a zone 0 that no table holds; the primary key becomes a unique key with NULLS NOT DISTINCT. Migration game/0542 |
| `game.character_event_room`: `entry_charge` and the three `charge_` columns | dynamic columns | 2026-12-22 (K244 (4)) | what an entry had cost. Migration game/0320 |
| `content.spawn_group.maximum_channel_number` | server_owned column | 2026-12-22 (K244 (4)) | the highest channel a group appears on. Migration content/0340 |

## Phase 6 (Task 3, approved)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.clan`, `game.clan_member`, `game.clan_application`, `game.clan_log`, `game.clan_building`, `game.clan_material` | dynamic | 2026-12-22 (K231 (2)) | migrations game/0230, 0231 |
| `game.character_friend` | dynamic | 2026-12-22 (K231 (2)) | migration game/0232 |
| `game.market_stall`, `game.market_listing`, `game.market_claim` | dynamic | 2026-12-22 (K231 (2)) | migration game/0233 |
| `game.market_claim`: `sold_item_id`, `sold_amount`, `partner_name` | dynamic columns | 2026-12-22 (K240 (1)) | what an entry of gold was paid for, for the box window; migration game/0520 (Phase 6 Task 16b) |
| `game.market_order_place` | dynamic | 2026-12-22 (K246) | where the figure of a character's marketplace orders stands; migration game/0521 (Phase 6 Task 17) |
| `game.inventory_slot`: the slot check also allows the places 100 and 101 | changed rule | 2026-12-22 (K231 (3)) | migration game/0234 |
| `game.inventory_slot.clan_id` and the slots 0 to 255 of place 103 | dynamic column, changed rule | 2026-12-22 (K240 (1)) | an item can belong to a clan: the Clan Bank (K227 (2)); migration game/0510 (Phase 6 Task 12c) |
| `game.clan.bank_gold` | dynamic column | 2026-12-22 (K240 (1)) | the coins of the Clan Bank; migration game/0511 (`clan.md` section 7) |
| `game.clan_building.sped_up_seconds` | dynamic column | 2026-12-22 (K242 (2)) | how much a construction was shortened; migration game/0512 (`clan_building.md` section 7) |
| `game.character.action_points_reset_day` | dynamic column | 2026-12-22 (K231 (2)) | migration game/0235 |
| `game.chat_report` | dynamic | 2026-12-22 (K231 (2)) | migration game/0236 |
| `content.clan_cape` | imported | 2026-12-22 (K231 (2)) | migration content/0210 |
| `content.clan_building_type`, `content.clan_building_requirement`, `content.clan_building_level`, `content.clan_building_material`, `content.clan_building_effect` | server_owned | 2026-12-22 (K231 (2)) | migrations content/0211 and 0260; the first is called `content.clan_building` in the decision (rule N-3); no foreign key from the materials to `content.item` ([`clan_building_type.md`](clan_building_type.md)) |

## Phase 5 (gathering chances, K239)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.gathering_item_group.verified_on` | server-owned column | 2026-12-22 (K239 (1), (4); user) | the day of the recording a chance was measured in; NULL for every other row. Migration content/0290 |

## Phase 4 (Task 31, K249)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.cash_shop_product_item.bound_hours` | server-owned column | 2026-12-23 (K249; user) | how long a delivered piece stays bound, in hours, instead of a flag: 0 = not bound, 168 for the pieces recorded as bound; free afterwards, never deleted. integer, not null, default 0, `>= 0`. Migration content/0103 |
| `content.cash_shop_product_item.is_tradable`; the bound times of 46 products | server-owned column and rows | 2026-12-23 (K252 (1); user) | 40 products 48 hours, 265 and 509 168 hours; 325, 326, 480, 481 168 hours and never traded between players. boolean, not null, default true. Migration content/0104 |
| `content.cash_shop_product_item.is_sellable`, `is_bankable`; nine products | server-owned columns and rows | 2026-12-23 (K255 (1); user) | never traded: 173, 503, 309, 310, 489, 490, 312, 487, 287; never sold: all of them but 173 and 503; not in the bank: 287. boolean, not null, default true. Migration content/0105 |

## Phase 4 (Task 28, K256)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.cash_shop_order.premium_order_id`, `reward_item_id`; a price of 0 for them | server-owned columns | 2026-12-23 (K256 (3); user) | every free piece of a premium waits as an entry of its own. Migrations game/0093, 0094 |
| `game.cash_shop_order.gifted_at`; `game.economy_log` kind 5 | server-owned column and rows | 2026-12-23 (with K256; user) | the date of a gift; a log row when a waiting order changes its owner. Migration game/0093 |
| `game.account_cash_shop_favourite` | server-owned table | 2026-12-23 (K256 (4); user) | favourites per account. Migration game/0093 |
| `content.cash_shop_product_item`: product 287 | server-owned row | 2026-12-23 (K257 (1); user) | the Quiver of Eternity lasts 720 hours from its delivery; its flags stay. Migration content/0106 |
## Phase 4 (official values, K238, K239)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.monster_drop_slot.verified_on`, `content.exchange_reward.verified_on` | server-owned columns | 2026-12-22 (K239 (1); user) | the day of the recording a chance was measured in; NULL for every other row. Migration content/0160 |
| `content.monster_drop_slot.drop_rate`: 0 allowed | server-owned (check) | 2026-12-22 (K238 (2); user) | every slot without a source drops nothing; the slots of quest items keep 50 % until measured (K239 (2)). Migrations content/0160 and content/9001 |

## Phase 4 (Task 38c, slows, stuns and debuffs)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.magic_effect_row_copy` | server_owned (new table) | 2026-12-22 (K244 (2); user) | 17 missing effect rows of 16 skills are copied from their twins, `guessed`: the dragon stuns (K241 (4)), Hatred and Thunder Shock (K242 (3)), Thunderbolt of the second job ([`magic_effect_row_copy.md`](magic_effect_row_copy.md)). Migration content/0134 |
| `content.magic_server_setting` `success_rate_percent` | server_owned (additive column, 2 rows) | 2026-12-22 (K244 (1); user) | Thunder Shock 30162008 and 30319608 stun with 5 %, `guessed`. Migration content/0134 |

## Phase 4 (Task 38c, the monsters' skills)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.npc_swing_skill` | server_owned (new table) | 2026-12-22 (K243 (1); user, via AskUserQuestion) | 46 rows: 3 on (the harpies of the official session, and Lizardman's `Seer`, approved by K241 (3)), 43 proposals stay off until there is evidence ([`npc_swing_skill.md`](npc_swing_skill.md) section 4). Migration content/0131 |
| `content.npc_turn_wait` | server_owned (new table) | 2026-12-29 (K407 (4); user) | the Snowman 62002's two turns wait their measured medians (3548 and 4216 ms) instead of their 10 to 20 s columns, `guessed` until a boss recording; `MonsterTurnWaitPercent` stays 100 ([`npc_turn_wait.md`](npc_turn_wait.md)). Migration content/0925 |
| `content.mechanic_setting` five rows | server-owned rows | 2026-12-22 (K243 (1); user, via AskUserQuestion) | `MonsterAreaHitDelayMs` 1000 and `MonsterThrowDelayMs` 450 (observed), `MonsterAreaWarningMs` 3000, `MonsterRandomAreaIntervalMs` 2500 and `MonsterTurnWaitPercent` 100 (guessed). Migration content/0130 |
| `content.npc_agree_mode` three columns | imported (additive) | 2026-12-22 (K243 (1); user, via AskUserQuestion) | `trigger_animation_path`, `trigger_effect_path`, `trigger_niagara_path`: client assets that were dropped so far; the content must be imported once more. Migration content/0132 |

## Client build 2026-12-17 (K238 (3), K248)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.map_npc_presentation` | imported | 2026-12-23 (K253 (1); user) | what a placed NPC shows beside its state; only client 17.0.0 needs it ([`map_npc_presentation.md`](map_npc_presentation.md)). Migration content/0170 |

## Phase 8 (Tasks 12, 19 and 22c, K234 (2))

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.account_event` | dynamic, append-only | 2026-12-22 (K234 (2), P1; user); kind 22 2026-12-27 (K387 (5)); kinds 23 to 25 2026-12-30 (K414 (2)) | as proposed; Task 12 adds the kinds 12 to 17 ([`account_event.md`](account_event.md)); K387 (5) kind 22 KicksCleared; K414 (2) the kinds 23 to 25 of the 2FA of the item lock (setup started, switched on, switched off; a GM's switch-off is kind 25 with source 2 Gm, the GM as actor and the reason as detail, K414 (3)). Migration game/0440; a new kind needs no migration |
| `game.account_hardware` | dynamic | 2026-12-22 (K234 (2), P2; user) | keyed hashes only ([`account_hardware.md`](account_hardware.md)). Migration game/0444 |
| `game.cash_shop_order_item` | dynamic, append-only | 2026-12-22 (K234 (2), P6; user) | as proposed, without the foreign key to `content.item` ([`cash_shop_order_item.md`](cash_shop_order_item.md)). Migration game/0441; `bound_hours`, `is_tradable`, `is_sellable`, `is_bankable` 2026-12-26 (K374 (2)), migration game/0560 |
| `game.cash_shop_order.refused_at` | dynamic column | 2026-12-22 (K240 (2); user) | proposed for K223 (2). Migration game/0442 |
| `game.game_server_listener`: `service` may be `account_panel` | check replaced by a wider one | 2026-12-22 (K240 (2), P4; user) | the panel's own listener. Migration game/0443 |
| `content.imported_value_override` | server-owned | 2026-12-22 (K234 (2); user) | as proposed (P3). Migration content/0400 |
| `game.content_edit` | dynamic, append-only | 2026-12-22 (K234 (2); user) | as proposed (P5). Migration game/0451 |
| `game.content_edit.reason` | one more column | 2026-12-22 (K240 (2); user) | the table approved first did not hold why a value was changed. Migration game/0452 |
| `game.character_export` | dynamic | 2026-12-22 (K245 (1); user) | the transfer of a character to another account ([`character_export.md`](character_export.md)). Migration game/0453 |
| `game.character.hides_equipment_info` | one more column | 2026-12-23 (K258 (3); user) | additive; the "Hide My Equipment Information" of client 17.0.0. Migration game/0454 |
| `game.support_ticket`, `game.support_ticket_message` | dynamic; the messages append-only | 2026-12-24 (K308 (6); user) | the support tickets of K301 (3) ([`support_ticket.md`](support_ticket.md)). Migration game/0458 |
| `game.recoverable_item` | dynamic | 2026-12-25 (K319; user: "Evet, oyuncu tarafı yazılsın"); 2026-12-29 (K412 (1); user: "1m") | the items a character sold to an NPC or lost in a failed upgrade, kept for the item-recovery and Gift of Reclamation windows; prices and time limits guessed ([`recoverable_item.md`](recoverable_item.md)). Migration game/0460. K412 (1): thrown-away items join the list as `source` 3 (the source check widened to 1..3), bought back for a flat 1,000,000 gold. Migration game/1001 |

## Phase 5 Task 5b, maps stage 2 (K271)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.zone_entry_closed` | server_owned (new table) | 2026-12-23 (K271; user, via AskUserQuestion) | 20 rows: the dungeons, arenas, Sevenfold, Exile Island and the provisional zones only a GM enters until the named task opens them ([`zone_entry_closed.md`](zone_entry_closed.md)); the 13 served ones get endpoints in production too. Migration content/0310 |

## Phase 5 Task 5c, Narun Tower (K326)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.map_floor_gate` | server_owned (new table, seed from the client's level file) | 2026-12-25 (K326; user, via AskUserQuestion, "Onayla") | approved as documented: the 20 `AbysActor_C` floor gates of Narun Tower ([`map_floor_gate.md`](map_floor_gate.md)). Migration content/0280 |
| `content.map_floor_gate_destination` | server_owned (new table, seed from the client's level file) | 2026-12-25 (K326; user, via AskUserQuestion, "Onayla") | approved as documented: where each floor gate leads, its `AbsList` ([`map_floor_gate_destination.md`](map_floor_gate_destination.md)). Migration content/0280 |
| `content.map_sublevel` | server_owned (new table, seed from the client's level file) | 2026-12-25 (K326; user, via AskUserQuestion, "Onayla") | approved as documented: the streaming sublevels a level's client loads with the level ([`map_sublevel.md`](map_sublevel.md)). Migration content/0280 |

## Phase 5 (gathering in the recordings, K285)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.gathering_point_seen` | server_owned (new table) | 2026-12-23 (K288; user, via AskUserQuestion) | the random points a recording showed in use, how often, first and last day ([`gathering_point_seen.md`](gathering_point_seen.md)). Migration content 0182 |
| `content.gathering_respawn_measured` | server_owned (new table) | 2026-12-23 (K288; user, via AskUserQuestion) | the respawn of a node class as the recordings measured it; the server takes the median where a sample exists, else the level's SpawnTime ([`gathering_respawn_measured.md`](gathering_respawn_measured.md)). Migration content 0182 |

## Phase 5 Task 5c, Narun Tower (K326)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.map_floor_gate` | server-owned seed from the level file (new table) | 2026-12-25 (K326; user, via AskUserQuestion) | approved as documented ([`map_floor_gate.md`](map_floor_gate.md)) |
| `content.map_floor_gate_destination` | server-owned seed from the level file (new table) | 2026-12-25 (K326; user, via AskUserQuestion) | approved as documented ([`map_floor_gate_destination.md`](map_floor_gate_destination.md)) |
| `content.map_sublevel` | server-owned seed from the level file (new table) | 2026-12-25 (K326; user, via AskUserQuestion) | approved as documented ([`map_sublevel.md`](map_sublevel.md)) |

## Phase 9, Collection Race Plus scenario rules (K391)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.collection_race_scenario_profession` | server_owned (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |
| `content.collection_race_scenario_kill_target` | server_owned (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |
| `content.collection_race_scenario_consume_target` | server_owned (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |
| `content.collection_race_scenario_gather_target` | server_owned (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |
| `content.collection_race_scenario_fish_rule` | server_owned (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |
| `content.collection_race_scenario_reward` | server_owned (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |
| `game.character_collection_race_consume_counter` | dynamic (new table) | 2026-12-27 (K391 (1); user, via AskUserQuestion) | approved as proposed ([`collection_race_scenario_rules.md`](collection_race_scenario_rules.md)): the profession is the craft type, chances out of 10 000, rental times in hours, the consume counter keyed like the other three, a guessed first scenario seeded. Migrations content 0910, game 0910 |

## Phase 9 (the clan waits, K392)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.account` | dynamic (new column) | 2026-12-27 (K392; user) | `login_paused_until`: the 10-minute stop of the logins of a clan nation change survives a restart ([`account.md`](account.md)). Migration game 0920 |
| `game.clan` | dynamic (new columns) | 2026-12-27 (K392; user) | `pending_name`, `pending_name_at`: the 15 to 20 minute wait of a bought clan name survives a restart ([`clan.md`](clan.md) section 8). Migration game 0920 |

## Phase 9, the floor gates of client 17.0.1 (K397 (7), P9-539)

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `content.map_floor_gate` | server-owned seed from the level file (new column, new rows) | 2026-12-28 (K397 (7); user) | the four 17.0.1 floor gates are added, the floored-level rules (fall catch, landing clip) stay on Narun Tower alone by the new column `is_floor_level` ([`map_floor_gate.md`](map_floor_gate.md) sections 2 and 6); Blood Valley's two come with the Five Clan event. Migration content/0914 |
| `content.map_floor_gate_destination` | server-owned seed from the level file (new rows) | 2026-12-28 (K397 (7); user) | the menus of the added gates ([`map_floor_gate_destination.md`](map_floor_gate_destination.md)). Migration content/0914 |

## Phase 11, the New Year pool of broken items (K412 (3))

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.event_broken_item` | dynamic (new table) | 2026-12-29 (K412 (3); user) | the server-wide pool of items a failed upgrade to +7 or higher broke during the New Year event, kept as their +1 form until a Christmas present box draws one once ([`event_broken_item.md`](event_broken_item.md)); what is not published (drawn once, no runes, the Stocking for an empty pool, the oldest first) is guessed. Migration game/1004 |

## Phase 11, the skill bar profiles (K414 (5))

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.character_skillbar_profile` | dynamic (new table) | 2026-12-30 (K414 (5); user) | the four profiles 1# to 4# of the H menu's Save/Load window: character, profile 1 to 4, bar 0 to 7, slot 0 to 9, skill, saved time ([`character_skillbar_profile.md`](character_skillbar_profile.md)). Migration game/1010 |

## Phase 11, the stat presets (K415 (3))

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.character_stat_preset` | dynamic (new table) | 2026-12-30 (K415 (3); user) | the four stat presets 1# to 4# of the H menu's Save/Load window: character, profile 1 to 4, str, sta, dex, cha, int, saved time ([`character_stat_preset.md`](character_stat_preset.md)). Migration game/1011 |

## Phase 11, the castle tax history (K418 (1))

| Table | Kind | Approved | User's choices |
|---|---|---|---|
| `game.castle_tax_history` | dynamic (new table) | 2026-12-31 (K418 (1); user) | the castle tax window's history (P11-116, RE 67fa7689b): castle, clan, character, kind, amount, time; the owner leader's withdrawals and the tax collections, the row `type` a server-defined category ([`castle_tax_history.md`](castle_tax_history.md)). Migration game/1029 |
