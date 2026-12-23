# DB Design Sources (K40): Base Source Rise, Inspiration Source HDKO

The **base source of the database is Rise itself**: original structs, DataTables, SQLite, pcaps and enums (A). **The HDKO database is not a base source, only an inspiration source** (B). Each table document (`docs/data/tables/<table>.md`) first lists the Rise sources and then, if one exists, the HDKO counterpart under an "inspiration" heading.

## Who decides what

| Topic | Decided by | Note |
|---|---|---|
| Table and column structure, a column's **meaning, unit, range** | **Rise (A)**: structs, client DB schema, DataTables, enums | Mechanics one-to-one with official Rise (K33) |
| Row data (item, skill, quest, NPC template…) | **Rise (A)**: RAM rows, DataTables | Authoritativeness: `docs/brainstorm/authoritative-source-map.md` |
| Values and behavior on the wire | **Rise (A)**: pcaps | Observation (K33) |
| Discrete values (class, nation, authority, item type…) | **Rise (A)**: enums (2677 enums in the dump + SDK) | Enum values in the tables come from this source |
| Server-side structures that have **no** counterpart in Rise (drop groups, upgrade recipes, event tables, respawn, warehouse, mail, admin…) | **Inspiration: HDKO (B)** | Only ideas and structure suggestions. Its values are not accepted as correct; every value that comes from HDKO is marked `guessed` and verified by observation (K27, K33) |
| If Rise and HDKO conflict | **Rise**; HDKO is disregarded | K40 |
| Naming | `docs/data/naming-standard.md` (K17) | — |

---

## A) Base sources — Rise

In addition to this table:
- **pcaps:** `C:\riseonlinepoc\tests\pcap-golden\frames.jsonl`, `C:\riseonlinepoc\captures\` (excluding the session-keys files), `logs/decoded/proxy-zone-*.jsonl`
- **Enums:** `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (`kind: "enum"`, 2677 enums) + SDK header. Enums are matched by name.

| Source | Content | Use |
|---|---|---|
| `data/sqlite-extracted/signature_scan/sqlite_master_game_db.sql` | Full schema of the client game DB (88 tables) | Table/column structure and types |
| `data/sqlite-extracted/live_ram_<TABLE>.jsonl` (+ `pcache_*.jsonl`) | Row data from client RAM: ITEMBASE, ITEMEXT_* (even-numbered; ITEMEXT_31 only in pcache), MAGIC + MAGIC_TYPE1/2/4/5/6/7/8/9/18, MAGIC_TRIGGER, LEVEL_UP, SELLINGITEM, SET_ITEM, SET_ITEMEXTRA, QUEST_MANAGER, COEFFICIENT, CHANGE_ITEM, PREMIUM_ITEM, DMCharacterData, ITEM_RUNEGEARSCORE | Row data (inventory: `docs/data/live-ram-tables.md`) |
| SDK `TableRowBase` structs (123 of them), `RiseOnline-Win64-Shipping_SDK-Ingame.h` | `PlayerInfoDb`, `NpcTable`, `NpcTablePos`, `QuestDb`, `ITEMTABLE`… | Shape of the dynamic tables (character etc.) (K26) |
| **MonsterInfoDb**: `data/database/monster-info.jsonl` | Below | NPC/monster template |
| **154 pak DataTables**: `data/database/pak_mmo_datatables.jsonl` | Below | The DataTables the server needs |
| `data/worldmap/worldmap-pois.jsonl` | 49 maps, 1764 points (NPC/Mob/Boss/Gate/Fishing), verified against the live client | Spawn and POI locations (K28) |
| `data/quests/quests_joined.jsonl` | QUEST_MANAGER + quest assets | Quest definitions |
| `data/character-creation-rules.json`, `data/character-initial-values.json` | Character creation rules and initial values | Class starting state (K37) |

### MonsterInfoDb and the pak DataTables (2026-12-06, from the Node peer; counts verified on disk)

**What came in:**
- **MonsterInfoDb:** 1104 NPC/monster records. Each record has a name, nation, BP class, rank/title, visual information and AI settings (movement speeds, trigger distances).
  - The key that links the records together is the table's row key. The `SSID` column is not used for this: in 909 of the 1104 rows a default value was copied into it. Keys like `"8325_0"` are the second row of the same id.
  - Combat values such as HP, attack, defense, exp and drops are not in the client. These are observed from the official server (K33).
- **154 pak DataTables:** 154 tables and 94,301 rows. The `uexport` file of the build snapshot holds one record per pak path (task 14S-2, rulings P66 and P68; a repeated path is an error). The prototype export had 314 records because it repeated tables across the base and patch paks, where the last record counted.
  - The largest are the rune value tables (~5,300 rows each).
  - Alongside them are crafting/exchange, equipment group, QuestAssetDB, dungeon, mount, pet, skill tree and teleport gate tables.
- **Raw files:** `zendecoded/` (98% of the assets are in a grep-able legacy format) and `pakunpack/`. These were recorded as sources.

**Their counterparts in the plan:**
- **Snapshot:** the two new files (MonsterInfoDb and the DataTables) were added to the snapshot list.
- **Task 14f:** `content.npc_template` and an AI settings table were added. The combat stat columns start empty and are written to the observation list; they are not filled with estimated values.
- **Task 14g:** the 154 DataTables are first split into "needed by the server" and "used only by the client (VFX, material, camera, UI)". Only those the server needs are imported. This split is submitted for user approval together with the table design (approval group 7).

Details and regeneration commands: `docs/brainstorm/authoritative-source-map.md` §9c.

---

## B) Inspiration source — the HDKO database (not a base source)

Consulted only for server-side structures that have no counterpart in Rise. Every value that comes from here is treated as `guessed` (R-DATA-6).


- **File:** `C:\ko\hdko\Server\DatabaseBackup\05.10.2026-clean.sql`
- **Format:** **PostgreSQL custom dump** (`pg_dump -Fc`, format v1.16, 31.9 MB). Although its extension is `.sql`, it is not plain SQL; it is read with `pg_restore`.
- **Scope:** **237 tables.** Names are English snake_case and **plural** (`items`, `monsters`, `npc_positions`). The dump also contains data (COPY blocks).
- **Opening it as a reference DB** (done in Phase 0 Task 11):
  1. `createdb -U postgres -h 127.0.0.1 hdko_ref`
  2. `pg_restore -U postgres -h 127.0.0.1 -d hdko_ref --no-owner --no-privileges "C:\ko\hdko\Server\DatabaseBackup\05.10.2026-clean.sql"`
  3. Schema only: `pg_restore --schema-only -f tmp/hdko-schema.sql <dump>`
- **Code-side reference:** `C:\ko\hdko\Server\core\db\` (`I*Repository.h`, postgres implementation)

### Mapping of HDKO tables to our table groups (shows where to look for inspiration; finalized table by table in Task 14)

| Group (Phase 0 Task 14) | HDKO tables |
|---|---|
| 14a Character / level / account | `accounts`, `account_characters`, `users`, `user_data`, `character_classes`, `character_class_stats`, `create_new_character_sets`, `create_new_character_values`, `level_ups`, `level_rewards`, `coefficients`, `coefficient_damages`, `user_skill_shortcuts`, `deleted_characters`, `user_perks`, `perks` |
| 14b Item | `items`, `item_options`, `item_randoms`, `item_upgrade_recipes`, `item_upgrade_settings`, `item_exchanges`, `item_give_exchanges`, `item_exchange_experience`, `item_smashes`, `item_special_sewings`, `item_deposits`, `user_items`, `warehouses`, `vip_warehouses`, `sealed_items`, `rental_items`, `rental_item_lists`, `special_stones`, `set_item_rewards`, `trash_items`, `make_*` (crafting) |
| 14c Skill / magic | `magics`, `magic_type1` … `magic_type9`, `user_saved_magics`, `quest_skills_open_set_ups`, `quest_closed_skills` |
| 14d Quest | `user_quests`, `daily_quests`, `quest_helpers`, `quest_monsters` |
| 14e Economy | `npc_shop_items`, `premium_items`, `premium_item_experience`, `premium_gift_items`, `day_prices`, `item_mall_purchases`, `power_up_store_*`, `auction_listings`, `auction_claims`, `user_offline_stalls`, `user_offline_stall_items`, `rank_rewards`, `zone_kill_rewards`, `zone_online_rewards` |
| 14f World / NPC | `monsters`, `npcs`, `npc_positions`, `object_positions`, **`monster_drop_items`, `npc_drop_items`, `item_box_drops`** (drop group logic, K27), `monster_respawnloops`, `monster_summons`, `monster_boss_random_*`, `monster_resources`, `zones`, `zone_start_positions`, `zone_start_position_randoms`, `warps` |
| 14g Pak DataTables | No direct counterpart; for mount/pet `pet_stats`, `user_pets`; for crafting `make_*`, `mining_exchanges` |
| Phase 6 — Social | `knights` (clan), `knight_alliances`, `knight_*`, `friends`, `mails`, `letter_gifts`, `clan_board_*` |
| Phase 7 — Event | `events`, `event_*`, `castle_sieges`, `castle_siege_settings`, `draki_*`, `forgotten_temple_*`, `chaos_stone_*`, `king_*`, `cindwar_*`, `dungeon_defence_*`, `zindan_war_*`, `collection_race_*`, `lottery_event_settings`, `wheel_*`, `world_boss_calendar` |
| System / admin | **`server_configs`** (key-value; the same model as our `game.server_settings`, K21), `game_servers`, `admin_users`, `admin_sessions`, `admin_audits`, `game_master_*`, `hacktool_check_lists`, `versions`, `online_users`, `server_populations` |

Phase 6 and 7 tables are not designed in Phase 0. When those phases begin, they are designed with the same sources (Rise as the base, HDKO only as inspiration).

---

## C) Third-party observation source — the riserehberi.com scrape (not a base source)

`docs/research/riserehberi/riserehberi.sql` (+ `README.md` there; a local folder, never in the repository, K220 (4)) is a scrape of a community fan guide for Rise Online World (2026-12-07): drop lists without chances, boss lists, chests, profession pages (gathering, crafting, fishing), event schedules, set bonuses. Its content is observation-based and community-maintained.

- Ruling P55: every value taken from it is `guessed` (source `riserehberi`) and never `verified`. **K220 (4) goes further:** none of its rows enters the repository; it serves for comparison only.
- It may seed operator or empty tables only with the user's approval per table (K60: the 39 fish of group 14i; group 14i later found the real fish, rod and dismantle assets in the client paks, which take precedence).
- Typical use: cross-checking client data (recipe meanings, fish experience, drop list membership) and filling gaps the client does not contain.
