# The heavy tests of Phases 5 and 6, one by one

Answers Phase 9 row P9-279 ("The heavy tests of Phases 5 and 6 against the renewed 2026-12-04 snapshot were not
looked at one by one"). Each heavy test that Phase 5 (Quest: quests, maps, zones, gathering, professions, skill
quests) or Phase 6 (Social: clan, market, party, social) wrote is listed with what it checks, its vacuum guard
(R-TEST-3) and its result in the most recent green heavy run.

## 1. Sources and the run

- The heavy category is the nextest profile `heavy` of `.config/nextest.toml` (its `default-filter` names the
  binaries) and the `heavy` rows of `docs/tools/ci.md`: DB tests that import the real build snapshot (K109), most
  of them on a template clone (K130). `RO_TEST_DB_URL` is mandatory; none of them skips.
- The run: queue job `p6-batch3`, log `.superpowers/test-queue/logs/20261224140221697-p6-batch3.log`, tree
  `681e5e3a9` (phase-6-ahead, an ancestor of this document's base `5a5e9f693`). Scope `heavy`: the template run
  (13 `the_snapshot_template_is_built` tests, 13 passed), then the main run (240 tests across 29 binaries,
  240 passed, 1 skipped). "PASS" below means the test's name stands on a `PASS` line of that run; nextest cuts long
  names at the column width, so a name was matched by its start.
- The phase of a test: the commit that added its file (`git log --diff-filter=A`) or, for a test added to an older
  file, the commit that added its function (`git log -S "fn <name>("`), read with the subject's task name and the
  test's doc comment. A commit of Phase 5 names "Phase 5", "P5", "phase-5/", a Task 5b/5c package or a `p5` batch;
  one of Phase 6 names "Phase 6" or "P6".
- The snapshot: most of these tests import build 2026-12-04; `ro-content::phase5_zones`, `ro-server::all_quests_17`
  and `ro-game::zone_setup_db` import build 2026-12-17 (client 17.0.0), the build the server serves since K248.
  The build is named per binary below.

## 2. Which heavy binaries are Phase 5 and 6

| Binary | Added by | Phase | Here |
|---|---|---|---|
| `ro-content::phase5_zones` | `fa2ca98db` (P5 T5, K219) | 5 | section 3.1 |
| `ro-content::phase5_quests_real` | `d0473b584` (Phase 5 Task 2) | 5 | section 3.2 |
| `ro-server::quest_scripts_real` | `815590751` (P5 T12b) | 5 | section 3.3 |
| `ro-server::all_quests` | `33af010cf` (P5 T19) | 5 | section 3.4 |
| `ro-server::all_quests_17` | `0ed9ad35c` (Phase 5 Task 19, client 17.0.0) | 5 | section 3.5 |
| `ro-import::group_clan` | `9a01e3309` (Phase 6 Task 12b) | 6 | section 3.6 |
| `ro-content::load`, `::phase2_zones`, `::phase3_items_real`; `ro-game::zone_setup_db`, `::npc_spawn_real`; `ro-import::drop_copy` | Phases 0 to 3 | 0 to 3, with Phase 5/6 tests added | section 4 |
| `ro-game::professions_real` | `3ca943c62` (T20) | 4 (Phase 4 Task 20 I-1, as its doc comment says): not listed | - |
| `ro-skill-matrix::matrix` | `ee11d37bd` (Task 38a, K224) | 4: not listed; it joined the heavy filter of phase-6-ahead after `681e5e3a9`, so `p6-batch3` did not run it | - |
| `ro-content::creation_db`, `::phase3_npc_magic_real`; `ro-game::level_actors_content`; `ro-import::level_spawner`, `group_14a` to `group_14j`, `group_upgrade`, `group_cash_shop` | Phases 0 to 4 | no test of Phase 5 or 6 (Phase 5 edits of their tests: section 5) | - |

## 3. The binaries of Phases 5 and 6

### 3.1 `ro-content::phase5_zones` (37 tests; build 2026-12-17 with the spawn seed)

Haddar 3000 and Hagard 4000 as ordinary zones (Task 5, content 0110, 0171), the monsters of the served zones
(Task 6, content 0111), Narun Tower (Task 5c, content 0280), the Task 5b packages 0 to 2 (content 0300 to 0304) and
the closed dungeons, arenas and provisional zones (Task 5b, content 0310 to 0319). Modules `maps`,
`closed_zones`, `monsters` and `narun_tower` are files of the same binary.

| Test | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|
| `the_snapshot_template_is_built` | The import and spawn seed build the template; its `build_info` says 2026-12-17 (K130; the CI runs it first, alone). | the build equality | PASS (template run and main run) |
| `haddar_is_zone_3000_with_its_level` | Zone 3000's default level is `L_HaddarLighlandsNew` (verified), the older level stays a candidate, its names and the rules the official server sent for Haddar (levels 59 to 85, no nation fight, blink, same-nation trade). | none named; `expect` on the default level and exact set equality | PASS |
| `hagard_is_zone_4000_with_its_level` | Zone 4000's default level is `L_HagardCastleNew` (guessed, K263 (2)), the older level verified and a candidate; the names and Haddar's rules. | none named; exact set equality | PASS |
| `both_zones_have_ground_spawns_npcs_and_a_gate` | Each castle level has ground, 131 spawnable field slots with 426 bodies, 8 placed `NPC_C` and one gate to its kingdom, Dorion and Death Valley. | exact counts (131, 426, 8, 1) | PASS |
| `every_arrival_spot_has_ground_under_it` | Every spot of the RandomRadius disk of the castles' town points and of the `HaddarGates`/`HagardGates` exits lands a player on a surface (K306 `player_landing`). | explicit: 6 points and more than 6 x 1900 spots | PASS |
| `every_served_town_point_has_ground_in_its_disk` | Every town point of Dorion, both kingdoms, both castles and Death Valley has ground within its disk. | exact count 14 | PASS |
| `the_lunaskar_gate_leads_to_haddar` | The Lunaskar and Dorion gates lead Karus to Haddar: levels 59 to 85, 12,000 gold, a landing. | exact list equality | PASS |
| `the_protean_gate_leads_to_hagard` | The same for El Morad to Hagard. | exact list equality | PASS |
| `the_dorion_gates_arrive_in_the_renewed_kingdoms` | The two kingdom gates of Dorion land Karus at `LunaskarTown` and El Morad at `HumanTown` in the renewed levels (content 0171). | exact landing list per gate | PASS |
| `the_other_nation_is_refused` | Every gate of every level to Haddar is Karus, to Hagard El Morad (three each). | exact list of three nations | PASS |
| `the_hagard_binding_moves_with_its_spawn_groups` | Content 0110 on a database imported before it moves the Hagard levels and their spawn groups from 3000 to 4000, nothing left behind (migrations only, no snapshot). | exact row equality | PASS |
| `maps::every_package_zone_has_its_level_as_default` | Narungard 5000, Arden Valley 3500, Exile Island 5500 and Sevenfold 7500 each have one level, the default, with the landing number of content 0300. | the four fixed rows | PASS |
| `maps::narungard_is_zone_5000_with_the_levels_of_the_gate_table` | Narungard: name, levels 1 to 85, nation fight and player kill on, verified. | none needed (single row) | PASS |
| `maps::arden_valley_is_zone_3500_with_the_levels_of_the_gate_table` | Arden Valley: name, levels 50 to 65, nation fight on. | none needed (single row) | PASS |
| `maps::narungard_and_arden_valley_are_open` | All four zones are served (K271 (2)); Exile Island and Sevenfold have their entry closed; each level has one town point and a start point per nation. | one town point per nation and level | PASS |
| `maps::the_landing_takes_the_points_of_the_landing_number_only` | The landing rule takes the points of the landing number: Arden Valley, Exile Island and Sevenfold land on number 21; Sevenfold's Death Valley copies (6000) stay out. | explicit: Sevenfold has 6 start points | PASS |
| `maps::every_package_level_boots_with_ground_and_its_spawns` | Each package level has ground, its spawnable field slots and bodies (Arden Valley 7/33, Sevenfold 47/47), its placed NPCs; the towers, monument and seasonal boss are loaded and stay off; Santa Claus 62005 has no row. | exact counts per level | PASS |
| `maps::every_landing_spot_has_ground_and_one_disk_is_lifted` | Every spot of every landing disk of the four levels has ground; only Narungard's `PlayerTown_2` has terrain above its point (lifted). | explicit: 8 points, 8 x 1961 spots | PASS |
| `maps::the_dorion_gates_lead_to_narungard` | Dorion's gates lead both nations to Narungard: levels 1 to 85, 10,000 gold, a landing. | exact list equality | PASS |
| `maps::the_narungard_gates_lead_out` | Narungard's 5 gates lead to Dorion (4), Narun Tower (3) and the kingdom of their nation; every way out lands. | gate count 5 | PASS |
| `maps::only_a_gm_reaches_arden_valley_exile_island_and_sevenfold` | No gate of any level leads to the three zones; Arden Valley's and Sevenfold's two gates lead out to Dorion and their nation's kingdom; Exile Island has none. | explicit: more than 10 gate levels | PASS |
| `maps::the_sevenfold_monsters_follow_the_fill_rule` | Sevenfold's 8 monsters 84001 to 84008 recomputed at level 88 (rule r1z, K161, K244 (3), K242 (5)): HP, MP, attack, defence, resistances, money, experience, no drop limit; no kill task names them; every value guessed. | 8 x 31 status rows, all guessed | PASS |
| `closed_zones::every_level_boots_with_ground_and_its_spawns` | The 17 prepared dungeon, arena and provisional levels: default level, ground, placed actors, spawn points, a landing per nation (but the Karus-only 2500 arena); only field slots and boss points spawn; Balrog 21005 is combat ready. | explicit: 320 points, 1 spawning | PASS |
| `closed_zones::the_closed_zones_are_the_planned_ones` | Content 0310 closes exactly the planned 20 zones, each naming the task that opens it; no open development zone is closed. | 20 closed zones | PASS |
| `closed_zones::a_provisional_zone_is_prepared_and_never_served` | Zones -5, -4, -2, -1 have a level but no development row serves them. | explicit: 13 closed zones served in development | PASS |
| `monsters::every_kill_target_of_a_served_zone_has_stats` | Every monster of a field slot or boss point of the 24 served levels has a combat-ready row with an attack delay and an AI row; only the seasonal 62005 is missing on purpose. | explicit: 1210 slots and more than 100 kill targets, five named | PASS |
| `monsters::death_valley_spawns_are_enabled` | Death Valley spawns 92 field slots and 15 boss points and nothing else. | exact counts | PASS |
| `monsters::the_new_rows_follow_the_fill_rule` | The 54 rows of content 0111 recomputed from the quests and the fill rule (`npc_stat.md` section 7), the observed and fitted values and the generated official values (`monster-values.csv`); the castle monsters have no drop limit. | 100+ official values, 20 observed, 53 generated, 54 x 31 status rows | PASS |
| `narun_tower::narun_tower_is_zone_19000_with_its_level` | Zone 19000's default level, name and levels 1 to 85. | none needed (single row) | PASS |
| `narun_tower::the_gate_leads_to_the_tower` | One Dorion gate per nation leads to the tower (1 to 85, 10,000 gold, a landing); the kingdoms' gates do not. | two nations | PASS |
| `narun_tower::the_floor_gates_chain_the_twenty_floors` | Twenty floor gates lead up and down through twenty distinct floors, free; floor 1 leads out to Dorion. | 20 floor gates, 20 floor names | PASS |
| `narun_tower::every_floor_asks_for_its_level` | The way up from floors 1 to 19 asks for the `LvlMin` of the next floor, up to 85. | the 19-row list | PASS |
| `narun_tower::every_gate_stands_on_its_floor` | Every gate stands in click reach of its own floor's landing, for all nations, with an official-form GUID; floors are more than 3 km apart. | 20 gates | PASS |
| `narun_tower::every_floor_has_ground` | Every floor start and the two town points have ground under them and at least 5 m of grounded radius. | explicit: 11 points whose ground ends inside the radius | PASS |
| `narun_tower::narun_tower_spawns_on_every_monster_floor` | 61 slots with 251 bodies spawn, one monster per floor, none below its floor's level; floors 7 and 14 have none; Frost Fist on 11, Fire Fist on 12. | 61 slots, 251 bodies | PASS |
| `narun_tower::the_tower_streams_twenty_sublevels_and_allows_no_teleport_skill` | The tower streams its 20 `L_NarunTowerKat<n>_P` sublevels and refuses teleport skills; Dorion and the kingdoms stream none and allow them. | 20 sublevels | PASS |
| `narun_tower::the_wheel_gives_the_fist_quests_while_narun_tower_is_served` | The quest wheel offers 10 quests per nation and kind, two of them for the Fists, while the tower is served, and 8 without them otherwise. | 10 and 8 quests | PASS |

### 3.2 `ro-content::phase5_quests_real` (11 tests; build 2026-12-04)

The quest tables of the snapshot as the loader reads them (Phase 5 Task 2, with the quest areas of Task 10 and the skill quests).

| Test | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|
| `the_snapshot_template_is_built` | The template's content says build 2026-12-04 (K130). | the build equality | PASS (template run and main run) |
| `every_quest_of_the_build_is_loaded` | The counts of the table documents: 727 quests, 671 registrations, 516 offered, 140 skill quests, 20 + 20 wheel quests, task, reward and slot sums; every quest found by key, path and hash; the sample row of `quest.md`. | the exact counts | PASS |
| `a_delivery_has_one_item_and_ends_at_the_other_npc` | The 33 deliveries each take one item to another NPC, 18 are offered; NPC 7102 ends ChampionsAscent. | 33 and 18 | PASS |
| `only_the_known_mistakes_are_in_the_data` | The notices are exactly the two known mistakes (G-P5-07: item 120110001, monster 900554) and one registration without a quest; Buy_a_weapon is off, the Medusa quest stays offered with three targets. | the exact notice list | PASS |
| `the_quests_of_dorions_two_event_npcs_are_named` | Of Dorion's 97 startable quests, 18 wait for event NPC 8100 and 3 for 8325 and nothing else is missing (K219 (4)); 98 unregistered, 40 wheel quests. | the counts [18, 3] | PASS |
| `the_sponsor_quests_stay_off_with_npc_8100_on` | With both event NPCs switched on, Ramazan offers the three cooking quests and Darcia none; nothing offered waits for an NPC (K219 (4), K236 (2)). | explicit: with the NPCs off, the three cooking quests wait | PASS |
| `the_decided_rows_switch_the_sponsor_quests_off` | `seed_quest_decisions` writes 52 switches and 2 overrides; the 33 sponsor quests are off, 483 offered; every row has its effect. | the seeded counts (52, 2) | PASS |
| `the_two_elite_quests_repeat_weekly` | The two DefeatingEliteMonsters quests repeat after 168 hours instead of the data's 1 (K228 (3)). | explicit: 1 hour before the decided rows | PASS |
| `an_import_keeps_the_switch_and_the_override` | The operator's rows in `quest_offer_switch` and `quest_rule_override` survive a new import and a new seed; changes to the imported tables do not (K219 (3)). | explicit: the changed state before the import | PASS |
| `the_quest_areas_are_loaded_with_their_shapes` | Five quest areas, 20 quests that need one; the Death Valley and Narungard areas contain their inside point and end where measured; Dorion has none (Task 10). | 5 areas, 20 quests | PASS |
| `every_skill_quest_has_its_counterpart_in_the_other_nation` | Each of the 140 skill quests has its other-nation counterpart with the same classes, page and points (K232 (1)). | explicit: 140 pairs | PASS |

### 3.3 `ro-server::quest_scripts_real` (1 test; build 2026-12-04)

| Test | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|
| `every_catalog_quest_is_registered_once` | The committed scripts of `scripts/lua/quests` load against the imported catalog and register each of the 727 quests exactly once (Task 12b). | explicit: 727 quests in the content | PASS |

### 3.4 `ro-server::all_quests` (5 tests; build 2026-12-04, scripts `scripts/lua/quests`)

| Test | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|
| `the_snapshot_template_is_built` | The template holds the 727 quests (K130). | 727 quests | PASS (template run and main run) |
| `every_quest_pays_once_from_the_accept_to_a_relog` | Each quest, offered or not (test switch rows offer all), is accepted by a fitting player, done, turned in, paid exactly what the data says, kept over a relog and not paid twice unless it repeats; Buy_a_weapon (K228 (4)) cannot be finished. | "every quest ran": 726 finished, 1 refused | PASS |
| `startable_quests_can_be_finished_in_a_served_zone` | Every offered quest (483) has its NPCs, monsters and items in entered zones, or is one of the 12 named waiting quests (dungeons, event NPC, Christmas); a waiting entry that no longer waits fails. | 727 verdicts, 483 offered | PASS |
| `every_bring_item_of_a_startable_quest_has_a_source` | Every item an offered quest asks for has a source, but Liverwort and Snail Shell (Phase 7 Task 11) (Task 15a). | explicit: at least 128 bring tasks | PASS |
| `the_table_of_all_quests_is_current` | `docs/phase-5/quest-coverage.md` is the table the server's data renders today. | explicit: 727 rows | PASS |

### 3.5 `ro-server::all_quests_17` (7 tests; build 2026-12-17 with `migrations/build-2026-12-17/content`, scripts `scripts/lua/quests-2026-12-17`)

| Test | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|
| `the_snapshot_template_is_built` | The template holds the 853 quests of the build (K130). | 853 quests | PASS (template run and main run) |
| `every_quest_pays_once_from_the_accept_to_a_relog` | As in `all_quests`, for the 853 quests of client 17.0.0. | "every quest ran": 852 finished, 1 refused | PASS |
| `startable_quests_can_be_finished_in_a_served_zone` | 439 offered quests (QUEST_MANAGER of 2026-12-17 and our decisions, K271); all 34 Narun Tower quests offered and playable; nothing offered is impossible but the 12 named. | 853 verdicts, 439 offered, 34 tower quests | PASS |
| `every_bring_item_of_a_startable_quest_has_a_source` | As in `all_quests`, with this build's drop lists. | explicit: at least 124 bring tasks | PASS |
| `the_new_monster_of_the_build_fights_and_spawns` | Hexcaller 70037 has the row of content 0175 (level 74, 43,700 HP, attack 1,911, defence 542) and spawns in zones 3000 and 4000. | the exact values | PASS |
| `a_cell_with_a_comma_or_a_quote_is_read_whole` | The CSV cell reader of the test keeps quoted commas and doubled quotes (a plain unit test, no database). | none needed (fixed input) | PASS |
| `the_coverage_table_is_what_the_server_says` | Every row of `docs/phase-5/quest-coverage-17.csv` (written by `coverage.py`) has the zone and state the server's content gives and its script holds the quest's line; the state counts add up. | explicit: 853 rows, each quest once | PASS |

### 3.6 `ro-import::group_clan` (2 tests; build 2026-12-04, one shared import)

| Test | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|
| `checks_of_the_buildings_and_the_capes` | One import, eight checks (Phase 6 Tasks 12b and 13): the import is complete and leaves content 0260's rows; the 346 level rows are the official table; every building level has a cost and materials (maximum levels); each of the 39 material names is one item; Galantis costs 20 times Aarvad's gold (one exception: Tavern level 1's time); the 210 requirements are the client's `DT_ClanBuildingInfo`; the Main Hall's member places and grade; the 84 capes are the client's. | explicit: 346 level rows, 2528 material rows, 210 requirement rows | PASS |
| `every_table_and_column_is_as_its_mapping_says` | The columns of `clan_cape` and the five clan building tables are those their mappings design, none nullable. | explicit: 32 columns | PASS |

## 4. Phase 5 and 6 tests in older heavy binaries

| Binary (build) | Test | Added by | What it checks | Vacuum guard | p6-batch3 |
|---|---|---|---|---|---|
| `ro-content::load` (2026-12-04) | `both_price_lists_of_the_clan_buildings_are_loaded` | `5267e4f16` (P6 T12b) | The loader reads content 0260's 15 buildings and 346 levels: the Main Hall's member places (54 with the 30) and grades, its prerequisites, the first price; Galantis is 20 times the gold, twice the battle points, 4 times the blueprints of Aarvad, the time twice but Tavern level 1. | (15, 346) | PASS |
| `ro-content::phase2_zones` (migrations only) | `the_migrations_bind_the_nation_zones_to_the_renewed_levels` | `bf0c7b9f4` (Phase 5 Task 1c) | A new database (content 0110, then 0171) binds 1000 to 4000 to the renewed levels of 2026-12-17 with their statuses (observed, verified, verified, guessed). | exact row equality | PASS |
| `ro-content::phase2_zones` (migrations only) | `the_switch_keeps_what_an_imported_database_refers_to` | `bf0c7b9f4` (Phase 5 Task 1c) | Content 0171 on a database imported before it gives the same bindings, and the seeded spawn groups keep their zones (K261). | exact row equality | PASS |
| `ro-content::phase3_items_real` (2026-12-04) | `the_real_rune_stones_have_their_bonuses` | `bf949c21d` (phase-5/t3) | The 2,554 rune bonus rows: the weight sums per table and stone, the four removed kinds, the shoulder pools, the timed epic rows (Task 3; module `phase3_items_real/runes.rs`). | 2,554 rows | PASS |
| `ro-game::zone_setup_db` (2026-12-17) | `level_actors_load_for_each_served_zone` | `fa2ca98db` (P5 T5) | Every zone and channel of the development rows builds its `ZoneSetup` and `ZoneNet` from the content: its default level, WorldSettings, placed actors and wire zone number (K119 (1)). | explicit: 24 zones, Dorion's 49 actors | PASS |
| `ro-game::zone_setup_db` (2026-12-17) | `the_closed_zones_build_their_world` | `5ca58d61b` (T5b packages 1 and 2) | Exile Island 5500 and Sevenfold 7500, closed but served (K271 (2)), build their world as an open zone does. | built 2 | PASS |
| `ro-game::npc_spawn_real` (2026-12-04) | `served_zones_schedule_their_monsters` | `fa2ca98db` (P5 T5) | Dorion, both kingdoms, Death Valley, Haddar, Hagard and Narun Tower schedule every timed field slot and boss point of their level group, and each monster of those entries is combat ready with an attack delay of at least 1 ms (K161, K162, K219). | explicit: the spawner and body counts per level | PASS |
| `ro-import::drop_copy` (2026-12-04, then 2026-12-17) | `a_switched_database_holds_each_moved_chance_on_one_slot` | `b5f5cdbbc` (red C of p5-batch1) | The switch of a database with the 2026-12-04 lists to 2026-12-17: import, copy with overwrite and content 9004 leave each moved chance on one slot (K266 (3)), delete the older slots beyond the new lists (K308 (2)), keep the operator's own slots, and a second run of 9004 changes nothing. | explicit: 4 slots before, at least 400 slots beyond the lists | PASS |

## 5. Phase 5 edits of older heavy tests

Phase 5 commits also changed tests of earlier phases, mostly counts and levels after the switch to client 17.0.0
(Task 1c), the new zones (Tasks 5, 5b, 5c) and the monster rows (Task 6). These tests belong to their phases and are
not described here; all passed in `p6-batch3`. A name in brackets is a check function that the named test runs on its shared import.

| Binary | Tests changed by Phase 5 commits |
|---|---|
| `ro-content::load` | `every_loaded_table_holds_the_rows_of_the_snapshot`, `dorion_npc_init_seeds_hold_the_capture_values` (and its mapping list for the clan tables, Phase 6) |
| `ro-content::phase2_zones` | `default_level_is_set_for_the_four_phase_two_zones`, `gate_destination_carries_level_range_and_cost`, `the_haddar_binding_moves_with_its_spawn_groups` |
| `ro-content::phase3_items_real` | `the_real_content_has_no_useless_row_and_is_counted`, `drop_coverage_counts_monsters_without_chances` |
| `ro-content::phase3_npc_magic_real` | `dorion_and_lunaskar_spawn_points_load_with_entries`, `served_levels_report_their_boss_points` |
| `ro-game::zone_setup_db` | `every_placed_npc_of_every_level_has_an_init_seed` |
| `ro-game::npc_spawn_real` | `dorion_schedules_its_points_bodies_and_templates` |
| `ro-import::drop_copy` | `the_chances_hold_over_the_real_chain_onto_the_lists_of_build_2026_12_17` (added by the Phase 4 play audit); `the_copy_fills_the_operator_tables_once_and_never_clobbers_operator_edits` (itself and its checks `a_monster_linked_to_another_table_is_the_operators`, `the_copy_takes_the_chances_of_its_lists_build`, `the_report_reads_after_a_running_import`) |
| `ro-import::level_spawner` | `the_seed_fills_the_spawn_and_event_tables_once_and_keeps_operator_edits` (with its checks `second_run_writes_nothing` and `a_seed_run_keeps_the_event_npcs`, Task 15a's event NPCs), `the_seed_refuses_a_database_without_the_imported_npc_list` |
| `ro-import::group_14d` | its table lists only (`quest_offer_switch`, `quest_rule_override`, Task 2) |
| `ro-import::group_14f` | `read_only_checks_of_the_imported_group` (its checks `the_seed_rows_are_the_documented_ones` and `checked_references_reproduce_the_documented_counts`) |
| `ro-import::group_14h` | `read_only_checks_of_the_migrated_group` (its check `the_mappings_are_not_imported_and_promise_no_checked_reference`) |
| `ro-import::group_14j` | `read_only_checks_of_the_dorion_seed` (its check `every_seeded_value_has_its_source`) |

## 6. Summary

- Listed: 71 tests. Phase 5: `phase5_zones` 37, `phase5_quests_real` 11, `quest_scripts_real` 1, `all_quests` 5,
  `all_quests_17` 7, and 7 tests in older binaries (`phase2_zones` 2, `phase3_items_real` 1, `zone_setup_db` 2,
  `npc_spawn_real` 1, `drop_copy` 1). Phase 6: `group_clan` 2 and `load` 1.
- Every one of them passed in `p6-batch3`; every test with a variable input has a vacuum guard, named or by an exact
  count (the single-row zone tests and the CSV cell unit test need none).
- No test's purpose stayed unclear.
- Two small findings beside the row: `docs/tools/ci.md` still says 133 slots for the castles in its
  `ro-content::phase5_zones` row, while the test asserts 131 (the renewed levels of 2026-12-17); and
  `ro-skill-matrix::matrix` (Phase 4) is in the heavy filter of this tree but was not in that of `681e5e3a9`, so its
  first heavy run on phase-6-ahead is still to come.
