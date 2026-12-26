# Moving the server to another client build, and back

Phase 5 Task 1c (P4-C1). Decisions: K248 (after the switch the server serves only the new build; going back is one setting and a new build), K242 (1) (the quest progress is reset once, after a backup), K261 (the development database is marked for 2026-12-17 already, with the content of 2026-12-04), K263 (zones 3000 and 4000 on the renewed castle levels), K266 (drop chances on the 17.0.0 lists). What changed on the maps: [level-data-17.0.0.md](level-data-17.0.0.md). The quests of the new build: [../phase-5/quests-17-diff.md](../phase-5/quests-17-diff.md) section 6.

## 1. What the repository holds for the switch

| Piece | Where | State |
|---|---|---|
| Levels of the nation zones | `migrations/content/0171_zone_levels.sql` (moved from `migrations/build-2026-12-17/content`) | runs on every database; the numbers put content 0110 (Haddar and Hagard as zones) before it. Zone 1000 `L_ProteanKingdomNew`, 2000 `L_LunaskarKingdomNew`, 3000 `L_HaddarLighlandsNew`, 4000 `L_HagardCastleNew` (guessed), all under `/Game/Maps/REMAKE`; the older levels stay candidates, also `/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew`, which 2026-12-17 no longer has (the snapshot of 2026-12-04 and its spawn seed need it). Tests that serve the zones of the 2026-12-04 snapshot bind them to their older levels with `ro_import::test_support::serve_levels_of_2026_12_04` |
| Drop chances measured on the 17.0.0 lists | `migrations/content/9004_measured_list_chances.sql` (moved from `migrations/build-2026-12-17/content` with the build switch, K335) (9002 on Phase 4's branches; 9002 and 9003 are the official values of `migrations/content`) | **moves to `migrations/content` as 9004 with the switch.** It also deletes every slot of the 2026-12-04 lists beyond the new list of its monster, where the copy left it (K308 (2); 524 slots, Narun's group 11001 among them: an existing database would go on dropping them, and roll a moved chance twice). A row there is the older copy's when it still names the 2026-12-04 list's item or group at that slot; any other row beyond a list is an operator's and stays. The switch script refuses without it (or goes on with `-WithoutListChances`) |
| The chance file of the copy | `data/official-values/build-2026-12-17/drop-chances.csv` (the same file as on `phase-4/drop-rates-17`) | `ro-import copy-drops` reads the file of the build its display lists were imported from; lists of two builds or of a build without a file are refused |
| Town NPCs and gathering nodes as spawned actors | facts `udp.npc.placed_is_spawned`, `udp.gathering_node.placed_is_spawned` of the build layers | the code generated for 2026-12-17 opens both as dynamic actors; the code of 2026-12-04 as placed ones |
| Quest scripts | `scripts/lua/quests-2026-12-17` | the switch script sets `quest_scripts_dir` with the build |
| Quest reset | `tools/quest-reset/reset.py`, its trial `tools/quest-reset/trial.ps1` | the trial runs once on a restored copy before the switch |
| Release for a build | `scripts/release-for-build.ps1` | a job of the test queue: generates the protocol code for the build, builds, puts the generated files back |
| The switch | `scripts/switch-build.ps1` | backup, content mark, quest reset, setting, import, start; `-Back` goes back |

The switch script runs the server with a copy of `config/development.toml` that names the new build, and with a release built for it. Moving the repository itself (committed `client_build`, generated code, the golden tests of 2026-12-04 captures) is a step of its own: section 5 (since branch `phase-5/k272-move` the committed configuration names 2026-12-17).

## 2. The trial of the quest reset (once, before the switch)

On a restored copy of a backup in a scratch database, never on the development database, with a release of this tree (it can run only once the tree compiles):

```
powershell -ExecutionPolicy Bypass -File tools\quest-reset\trial.ps1 -Release <release of this tree>\release -Backup C:\rizeonline-private\db-backups\<dump of the development database> -ContentIsOf 2026-12-04
```

Without `-Backup` it makes a new dump of the development database first (a read). It restores into `rizeonline_reset_trial` (dropped and made again; a name without `trial` or `scratch`, or the database of `RO_DB_URL`, is refused); runs `ro-import import` of the build the content is of (`-ContentIsOf` when the mark was moved ahead without an import, K261), so the copy gets the migrations of this tree as the switch does before its reset (`reset.py` needs `game.quest_progress.owed_experience`, game 0220); seeds quest rows for two characters (two quests each, their daily resets, the wheel's wait, and one timing row of another kind that must stay), because the development database holds none; counts every table of `game`; dumps the copy (the backup `reset.py` checks must be of the database it changes); runs `reset.py --build 2026-12-17` with the build typed in; and compares: only `game.quest_progress`, `game.character_quest_reset`, `game.account_quest_reset` and the wheel's rows of `game.player_event_timing` may lose rows, and those lose all of theirs. Exit 0 = so; 1 = refused or a difference; 2 = could not run.

## 3. The switch

Before: the server stopped by the admin shutdown (every player saved), every other tool off the database, the snapshot of the build hard-linked or copied into `data/builds/2026-12-17` (90 files, each checked against the manifest), the trial of section 2 passed.

1. Release: a queue job `scripts\release-for-build.ps1 -Build 2026-12-17 -Out C:\rizeonline\.superpowers\release\build17-<commit>` on a clean worktree of the commit to run.
2. Switch:

```
powershell -ExecutionPolicy Bypass -File scripts\switch-build.ps1 -Build 2026-12-17 -Release C:\rizeonline\.superpowers\release\build17-<commit>\release -ContentIsOf 2026-12-04
```

| # | Step | Stops when |
|---|---|---|
| 1 | checks | a ro-server runs; an exe is missing; a snapshot file is missing or differs from its manifest; a `.sql` is still in `migrations/build-2026-12-17`; the list chances (9004) are missing and `-WithoutListChances` is not given |
| 2 | backup `C:\rizeonline-private\db-backups\<db>-<time>-before-2026-12-17.dump` | it holds no `game.character` data |
| 3 | `ro-import import` of the build the content is of (`-ContentIsOf` when the mark names the target build already, K261): the migrations of the release run before the reset, which needs their schema; the mark is the true one again | the mark names the target build and `-ContentIsOf` is not given; the import fails |
| 4 | `reset.py --build 2026-12-17 --backup <step 2>`: the operator types the build | anything `reset.py` refuses (another connection, owed rewards, a backup that does not match) |
| 5 | `<release>\development-2026-12-17.toml`: `config/development.toml` with `client_build = "2026-12-17"` and `quest_scripts_dir = "scripts/lua/quests-2026-12-17"` | |
| 6 | `ro-import import --build 2026-12-17` (migrations first: 0110, 0171 and the others not applied yet, in number order), `level-spawner --build 2026-12-17` and `copy-drops --overwrite` (their lists in `logs/switch-2026-12-17-*.log`; exit 1 = rows listed and left), 9004 run again on the new lists (as a migration it ran on the older ones), then every slot's chance compared with `data/official-values/build-2026-12-17/drop-chances.csv` (`logs/switch-2026-12-17-chances.log`: an operator's value, or a chance that did not move) | the import fails; the content mark is not 2026-12-17 afterwards |
| 7 | start with the new configuration from the repository root; waits for `boot complete` | the server ends at its start (configuration, catalog and content must name one build) |

`copy-drops --overwrite` makes the copied columns follow the new lists and keeps chances, weights and conditions; a chance that belongs to a slot that moved stays on the old slot number until 9004 moves it (and deletes every older slot beyond the new list that still names the older list's entry, K308 (2)). So the order is import, copy, 9004, comparison.

## 4. Going back (K248)

One setting and a new build: a release of the older build (`scripts\release-for-build.ps1 -Build 2026-12-04 ...`) and its configuration. The database cannot go back by itself: content 0171 changed server-owned rows of `content.zone_map` that no import restores, the drop chances moved with 9004 and the quest progress is gone. So it goes back to the backup the switch made:

```
powershell -ExecutionPolicy Bypass -File scripts\switch-build.ps1 -Back -Build 2026-12-04 -Release <release of 2026-12-04>\release -Restore C:\rizeonline-private\db-backups\<db>-<time>-before-2026-12-17.dump
```

It backs up the present state first (`...-before-back-to-2026-12-04.dump`: everything played since the switch is only there), asks for the database name, drops and makes the database again, restores the dump of the switch, writes the configuration of the older build and starts. The last line of a switch prints this command with its dump.

## 5. Moving the repository to 2026-12-17 (K272 (2), Phase 5, after the Phase 5 base compiles)

Decided: the repository itself serves 2026-12-17; the layer `catalog/builds/2026-12-04` and the snapshot `data/builds/2026-12-04` stay for going back. Tasks, in this order (each its own commit):

1. **Setting.** `client_build = "2026-12-17"` and `quest_scripts_dir = "scripts/lua/quests-2026-12-17"` in `config/development.toml` and `config/production.toml`. `scripts/build.*` and `scripts/ci.*` read `production.toml`, so from this commit on `ro-codegen check`, `validate` and `ro-import check-mappings` run for 2026-12-17.
2. **Generated code.** `ro-codegen generate --catalog catalog --build 2026-12-17`, committed with the setting (`crates/ro-protocol/src/generated`, `docs/protocol/*`); review the difference of the matrix and coverage pages. Going back is the same command with 2026-12-04 (`scripts/release-for-build.ps1` does it without a commit).
3. **sqlx offline files** (`cargo sqlx prepare`) after the migrations of this branch.
4. **Test defaults.** Every `const BUILD: &str = "2026-12-04"` of a test that imports the real snapshot to test the served world moves to 2026-12-17 with its expected values; tests that test the older data by level path keep 2026-12-04 and bind its levels (`ro_import::test_support::serve_levels_of_2026_12_04`). `ro-content::test_support` and `ContentBuilder::new(ClientBuild::new("2026-12-04"))` in in-memory tests: the build of the content must equal the catalog's at boot only (`ro-server::boot`), so in-memory tests keep their build except where they boot.
5. **Goldens.** A golden of a 2026-12-04 recording decodes with the code of that build. Kept as they are (independent of the client build): `ro-bitstream::vectors`, `ro-zlib::vectors`, `ro-net-tcp::cipher_vectors`, `ro-net-tcp::framing_golden`, `ro-net-tcp::compress_golden`, the `ro-pcap` converter tests that build their own streams (`convert`, `gate_text_convert`, `combat_convert`, `combat_sit_convert`, `tcp_walk`, `zone_walk_phase3`). The others are bound to 2026-12-04: they stay with the layer of 2026-12-04, in a CI scope that generates its code first (`-Scope build-2026-12-04`, new: generate, run these binaries, put the generated files back), and get a 2026-12-17 counterpart cut from the recordings of 2026-12-22 (`official-drop-all-20261222_*`, the town NPC recording of the evening) with the same converters and their sanitization (name placeholders, character ids replaced, the privacy word list, `ro-pcap::name_placeholders`):

| Golden binary | Fixture of 2026-12-04 | Why bound to the build | 2026-12-17 counterpart |
|---|---|---|---|
| `ro-protocol::tcp_roundtrip`, `ro-game::login_burst_golden` | `tcp-frames.jsonl` | s2c 0x01 `LoginResult` has one byte more, the own spawn 0x03/0x01 changed (`docs/phase-4/re-build17-tcp-diff.md`) | re-cut `tcp-frames.jsonl` of a 2026-12-22 login |
| `ro-protocol::phase2_tcp_golden`, `ro-game::broadcast_golden`, `remote_tcp_golden`, `buffs_golden`, `gate_text_golden` | `tcp-frames.jsonl`, `tcp-gate-text.jsonl` | layouts unchanged by the matrix (`verified (17.0.0)` where recorded); bound only through the shared fixture | the same tests on the re-cut fixture; a record the recordings lack stays a 2026-12-04 golden |
| `ro-protocol::tcp_phase3_golden`, `ro-game::equipment_golden`, `combat_golden`, `regen_golden`, `item_records_golden`, `ro-pcap::combat_fixtures`, `tcp_inventory` | `phase3/existing/combat-*`, `phase3/official/combat-*`, `tcp-inventory.toml` | TCP records of combat and items: unchanged where the matrix says so, but the kill fixtures are of the older client | `ro-pcap convert-combat` on the drop recordings of 2026-12-22 (307 kills); the sit was not recorded: stays 2026-12-04 |
| `ro-net-ue::nmt_golden`, `packet_golden` | `nmt.jsonl`, `udp-packets.jsonl` | the handshake carries the network version and checksum of the build; `NMT_Welcome` names the new levels | re-cut of a 2026-12-22 join |
| `ro-net-ue::replication_golden`, `bunch_golden`, `teleport_golden`, `ro-pcap::udp_convert`, `ro-game::udp_join_golden`, `level_actors_golden`, `remote_actors_golden`, `actor_list_golden` | `udp-bunches.jsonl`, `udp-teleport.jsonl` | call indexes, net-field handles and class checksums changed (857 call indexes; NPC_C 0xaf01fc75; nodes dynamic) | `udp-bunches.jsonl` of a 2026-12-22 join; `ro-protocol::build17_golden` and `tests/golden/2026-12-17/udp-params.jsonl`, `npc-values.jsonl` already exist |
| `ro-protocol::phase2_udp_golden`, `udp_phase3_golden`, `ro-game::npc_wire_golden`, `death_golden`, `progression_golden`, `loot_golden`, `helper_golden`, `ro-pcap::opens_convert`, `death_convert` | `phase3/official/udp-*.jsonl`, `player-helper.jsonl` | RPC parameters by index, class tapes by handle | `ro-pcap convert-opens`, `convert-death`, `convert-progression` and the loot cut on the 2026-12-22 recordings (monster opens, deaths, level-ups and loot are in them; the helper is not: stays 2026-12-04) |
| `ro-protocol::http_golden` | `http.jsonl` | the login web of the new client is untested (G-K36-11: cannot be made again) | record the login requests of the 17.0.0 client on our server |
| `ro-protocol::phase2_chat_golden`, `ro-pcap::fixture`, `reproduction` | `sio-chat.jsonl`, `fixtures.toml` | Socket.IO, not the client build; the manifests name 2026-12-04 | kept; a chat line of a 2026-12-22 recording checks it |

6. **Matrix.** `catalog/verified-on.toml` `[current]` is 17.0.0 already; each re-cut golden marks its rows `recording`; the user's play test of 2026-12-23 on the 17.0.0 server can mark the login rows `test`.
7. **CI.** `all,full` once on the joined tree, then the K262-style push rules as usual; `-Scope build-2026-12-04` once, to prove going back still builds.

### State (branch `phase-5/k272-move`, 2026-12-25)

| Step | State |
|---|---|
| 1 Setting | done: `config/development.toml` and `config/production.toml` name 2026-12-17 and `scripts/lua/quests-2026-12-17`; `ro-server::config` asserts both. The code default of `quest_scripts_dir` (`crates/ro-server/src/config.rs`, used only when the key is missing) is still `scripts/lua/quests` |
| 2 Generated code | the controller's queue job (`ro-codegen generate --catalog catalog --build 2026-12-17`), committed on its own; the matrix and coverage pages still to review |
| 3 sqlx offline files | left: `scripts/sqlx-prepare.ps1` after the migrations of the joined branch |
| 4 Test defaults | done for `ro-content::load` (start points 190, NPC templates 1099, level actors 503, items 27711, mounts 49, Dorion 50 actors with 48 `NPC_C`), `ro-content::creation_db`, `ro-game::professions_real` (same rows in both builds), `ro-server::quest_scripts_real` (853 quests, `scripts/lua/quests-2026-12-17`) and `ro-server::boot` (catalog build). Kept on 2026-12-04, their numbers need one heavy run of 2026-12-17 to be read and then checked against the table documents: `ro-content::phase3_items_real` (item, chest, upgrade, crafting counts and the drop coverage after `copy-drops`; also needs 9004 in `migrations/content`), `phase3_npc_magic_real` and `ro-game::npc_spawn_real` (spawn seed of the changed level export, magic and AI counts), `ro-content::phase5_quests_real` (quest report, offers, notices; the old levels bound with `serve_levels_of_2026_12_04`), `ro-skill-matrix::matrix` (pages written by `RO_SKILL_MATRIX=write`), the `ro-import` group tests (`tests/common/mod.rs`: the import's parity on the older snapshot). Kept by design: `ro-content::phase2_zones` (older level paths), `ro-game::level_actors_content` (the reference session of 2026-12-04), the tests of hand-written rows (`phase3_drops`, `phase3_items`, `phase3_npc_magic`, `phase5_quests`, `ro-db::content_build`, `ro-game` parity profiles), the committed 2026-12-04 grids (`ro-content` ground and navmesh unit tests) and the fixture readers of step 5 |
| 5 Goldens | moved: every golden of the table above into the nextest category and CI scope `build-2026-12-04` (`docs/tools/ci.md`), with three more that decode 2026-12-04 recordings with the generated code: `ro-pcap::name_placeholders`, `ro-pcap::reproduction` (its converters; the table's "kept" row holds now only `ro-protocol::phase2_chat_golden` and `ro-pcap::fixture`) and `ro-game::level_actors_content`. Left: the 2026-12-17 counterparts cut from the recordings of 2026-12-22 (the column "2026-12-17 counterpart"), and the http golden, which needs a recording of the 17.0.0 client's login requests on our server. No fixture was re-cut |
| 6 Matrix | left (with the re-cut goldens) |
| 7 CI | left: `all,full` and `-Scope build-2026-12-04` once on the joined tree. Not checked by a build yet: quick tests that hold wire values of 2026-12-04 by hand (lengths, call indexes, checksums) would show up there, and `ro-game::parity_acceptance` (category `parity`) decodes the 2026-12-04 samples of `tests/golden/2026-12-04/phase3` with the generated code |
