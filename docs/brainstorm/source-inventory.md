# Source Inventory

All sources that feed the Rust server. In Phase 0 each one was scanned and turned into a grouped catalog or a snapshot file.

Status: **final for Phase 0** (Task 21, 2026-12-08). Which file is authoritative for which area: `authoritative-source-map.md` (Node peer answers) and `docs/data/live-ram-tables.md` (client RAM tables; supersedes the map's section 1 for them). Every file that went into the content snapshot `data/builds/2026-12-04` is listed with its authority in section 8. Open items about sources: `docs/phase-0/gap-list.md` (section 13).

## 1. RiseOnline RE archive — `C:\riseonlinepoc\docs`

| Group | Files | What it becomes in Rust |
|---|---|---|
| General protocol | `PROTOCOL-SPEC.md`, `network-architecture.md`, `network-protokol.md`, `paket-yapisi.md` | Service map, framing |
| Login / HTTP | `client-login-response-shape.md`, `pre-login-secret-algo.md`, `local-token-formula.md`, `jwt-secret-hunt.md`, `server-list-gate.md`, `successful-flow/*` | `login` module (Phase 1) |
| Zone TCP | `zone-tcp-protocol-v1.md`, `tcp-opcode-reference.md`, `tcp-field-matrix.md`, `opcode-*.md`, `opcodes-group-a..d-*.md`, `cipher-SOLVED.md`, `network-packet-encryption.md` | Opcode/sub-opcode catalog, TCP codec + cipher |
| Zone UDP / replication | `udp-*.md`, `pcap-udp-*.md`, `zone-udp-handshake.md`, `zone-nmt-handshake.md`, `nmt-wire-formats.md`, `replication-inventory.md`, `bp-replication-inventory.md`, `rpc-value-matrix.md`, `c2s-rpc-registry.md`, `session-netguid-allocation.md`, `fnetguidcache-determinism.md`, `replayout-width-field-encoding.md`, `spawn-info-wire-shapes.md` | `net-udp` (IpNetDriver), RepLayout, NetGUID, RPC layer |
| Auxiliary sockets | `auxiliary-sockets.md`, `pazar-*.md` | Socket.IO services (chat, auction, clan, luckydraw) |
| Enums | `game-enums.txt` | Enum catalog |
| DataTables | `datatable-findings/*.md` (~130 tables) | Static content schema |
| Test | `test-*.md`, `golden-test-fix-loop.md`, pcap-golden | Rust golden tests (byte-exact) |

## 2. Client dumps — `C:\riseonlinepoc\docs`

- `RiseOnline-Win64-Shipping_SDK-Ingame.h` (7 MB) — UClass/UStruct/enum layouts. **123 `TableRowBase`-derived structs** (DataTable row shapes: `PlayerInfoDb`, `NpcTable`, `NpcTablePos`, `QuestDb`, `ITEMTABLE`, `ZoneInfo`, `MountInfoServerDT`…) → the main input to DB design (K26). `PlayerInfoDb` @ line 88443.
- `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (44 MB) — in-game object dump
- `RiseOnline-Win64-Shipping.usmap` — property mapping

## 3. Data — `C:\riseonlinepoc\data`

- `pakchunk0-game-decrypted.sqlite`, `gamedata.sqlite` — client content DB
- `csv/`, `character-creation-rules.json`, `character-initial-values.json`
- Replication evidence: `live-replication-layouts.json`, `class-net-field-tables.json`, `content-block-handles*.jsonl`, `pcap-*.jsonl`, `nmt-corpus.jsonl`, `opcode-inventory/`

Additional data sources:
- `data/sqlite-extracted/` (~12k files) — tables extracted from live RAM (**superseded** by `tools/ro-ramtables`, sections 7–8; 7 of its `live_ram_*` files are still read, value-equal): `live_ram_*.jsonl` (e.g. `live_ram_ITEMBASE.jsonl`, `live_ram_ITEMEXT_*.jsonl`), `live_20100_merged.sqlite`, InZone/shipping sqlite snapshots, `_manifest.json`
- `data/quests/` (snapshot: `quests_joined.jsonl`, copied but not read; the quest tables read `pak_quest_assets.jsonl` from `ro-uexport`) — `live_quests.jsonl`, `pak_quests.jsonl`, `pak_skill_quests.jsonl`, `quests_joined.jsonl`, NPC-quest records
- `data/schema.sql`, `data/sdk-structs-catalog.md`, `data/tcp-opcode-registry.jsonl`, `data/tcp-field-layouts/`, `data/udp-channel-map.json`, `data/replication-inventory.jsonl`, `data/rpc-value-*.json`, `data/ue5ce-class-dumps/`, `data/raw/`

- **`data/sqlite-extracted/signature_scan/`** (snapshot: `signature_scan/sqlite_master_game_db.sql`, **authoritative schema**) — the **schema of the client game DB** extracted by signature scanning from live process memory (PID 1304, ~11.6 GB scanned):
  - `sqlite_master_game_db.sql` — **`CREATE TABLE` definitions of 88 tables**: `ITEMBASE`, `ITEMEXT_0..44`, `ItemList`, `SET_ITEM`/`SET_ITEMEXTRA`, `CHANGE_ITEM`, `ITEM_RUNEGEARSCORE`, `MAGIC` + `MAGIC_TYPE1..9/18` + `MAGIC_TRIGGER`, `LEVEL_UP`, `COEFFICIENT`, `CLASS_REDUCE`, `BONUS_CLAMPLIMIT`/`BONUS_MAXLIMIT`, `RATE_INFO_MONSTER(_POOL)` (drop), `RATE_INFO_UPGRADE`, `RATE_INFO_EXCHANGE(_POOL)`, `SELLINGITEM`, `PREMIUM_ITEM(_EXP)`, `QUEST_MANAGER`, `RANK_REWARDS`, `GATHERING_*`, `ZONE_BONUS`, `SPESIFIC_TITLE_BONUS`, `DMCharacterData`, `EVENTGIFT_MANAGER`, `TB_SHARED_SETTINGS` (key-value). Table and column names are very close to the KO schema (`MAGIC_TYPEn`, `nZoneNo`, `nExpPercent`…) → **the main input to the Phase 0 table redesign**; can be compared one-to-one with HDKO `DatabaseBackup/*.sql`.
  - `report_1304.json` — scan report (DB headers found, leaf pages); `rawpage_AMBIG_*` / `rawpage_UNMAPPED_*` — raw pages that could not be mapped to a table with certainty (mapping to be resolved in Phase 0).
  - Note: `TB_SHARED_SETTINGS (Key, Value)` — the client also has a key-value settings table → the same model as K21 `server_settings`.

The Node peer session (`rizeonlinenodejs`) was asked which files are current/authoritative; its four answers (2026-12-06) are recorded in `authoritative-source-map.md` sections 1–10.

- `data/character-creation-rules.json`, `data/character-initial-values.json` (prototype generators, `--check`) — **authoritative** for character creation; snapshot files read by `class_start`.
- `data/worldmap/`, `data/database/` (world map POIs, MonsterInfoDb, 154 pak DataTables) — authoritative per source map §9a/§9c; the snapshot takes the same values from `tools/ro-uexport` (sections 7–8).

## 4. Node.js emulator — `C:\riseonlinepoc\server` (to be abandoned, reference only)

- `components/zone-udp-server.js` (364 KB) — working UDP replication
- `components/zone-tcp-server.js` (141 KB) — working zone TCP
- `components/login-http-api.js`, `character-*.js`, `rpc-interaction-handlers.js`, `tcp-field-codec.js`, `replayout-*.js`, `session-netguid-allocator.js`
- `core/zone-manager.js` — zone list

## 5. HDKO C++ reference server — `C:\ko\hdko\Server`

| Area | Path | Use |
|---|---|---|
| Layer separation | `core/`, `game/`, `login/`, `apps/` | Rust workspace crate structure |
| DB | `core/db/I*Repository.h`, `core/db/postgres/`, `DatabaseBackup/*.sql` | Repository pattern, async DB executor |
| Combat / magic | `game/magic/`, `game/unit/` | Attack / skill pipeline behavior |
| Event / instance | `game/world/*State.*`, `EventScheduler`, `EventRoomTable`, `game/events/GameEventBus` | Event map + instance model |
| Map / nav | `game/map/`, `core/nav/`, `maps/*.mapgrid`, `tools/Map/export_mapgrid.py` | NavMesh-based mapping |
| Script | `game/scripting/`, `quests/*.lua` | Lua layer |
| Admin | `game/admin/` (HTTP/WS 9130) | Admin API |

## 6. Database

- PostgreSQL 19: binaries in `C:\Program Files\PostgreSQL\19\bin`, **cluster `C:\pgdata19`**, Windows service `postgresql-x64-19` (automatic start). Details: `docs/data/postgres-setup.md`.

## 7. Repository tools that produce snapshot sources

| Tool | Origin name | Output | Authority |
|---|---|---|---|
| `tools/ro-ramtables` (Task 13b) | `ramtables` | `tmp/ram-tables/<dump>/<TABLE>.jsonl` (90 client game-DB tables from the memory dumps; index `docs/data/live-ram-tables.md`, procedure `docs/data/ram-tables.md`) | **authoritative** row data of the client game DB; replaces the prototype's `live_ram_*` / `pcache_*` |
| `tools/ro-uexport` (Task 14E, K71) | `uexport` | `tmp/uexport/<build>/` (pak DataTables, data assets, quests, MonsterInfoDb, world map, level actors; `docs/tools/ro-uexport.md`) | **authoritative**; values equal to the prototype exports (P66, P68), plus the K73 texts and FName numbers (14E-3) |
| `ro-import snapshot` (Tasks 13, 14S) | — | `data/builds/<build>/` + `manifest.toml` (fixed file list in `tools/ro-import/src/snapshot/list.rs`) | copies only the listed files from the three origins and records SHA-256 and row counts |

## 8. Snapshot 2026-12-04: authoritative source per file

The manifest `data/builds/2026-12-04/manifest.toml` lists **148 files**: 8 from `uexport` (export `2026-12-04-v3`), 74
from `ramtables` (dump `RiseOnline_InZone_20261203_173509`), 66 from `prototype`. Origin roots: `uexport` =
`tmp/uexport/2026-12-04-v3/`, `ramtables` = `tmp/ram-tables/RiseOnline_InZone_20261203_173509/`, `prototype` =
`C:\riseonlinepoc\`.

| Authority | Files | Read by a mapping |
|---|---|---|
| **AUTHORITATIVE** (`uexport` 8, `ramtables` 74, prototype character files 2, prototype schema file 1) | 85 | 84 (the schema file is cited in mapping `basis` lines only) |
| **IN USE** from the superseded prototype scanner, value-equal to `ro-ramtables` (`LEVEL_UP`, `COEFFICIENT`, `DMCharacterData`, `PREMIUM_ITEM`, `PREMIUM_ITEM_EXP`, `QUEST_MANAGER`, `SELLINGITEM`) | 7 | 7 (origin switch open: gap G-K36-04) |
| Superseded, lower status or not a table (`live_ram_*`, `pcache_*`), and `quests_joined.jsonl` | 56 | 0 |
| **Total** | **148** | **91** |

Authority words: **AUTHORITATIVE** = the source the import trusts for this build; **IN USE** = read by an approved
mapping although a newer authoritative copy exists (values equal); SUPERSEDED = a newer authoritative file holds the
same table, this one is not read; lower status = page-cache rows; NOT A TABLE = raw slots of the old scanner. The
snapshot list still copies the prototype `live_ram_*` and `pcache_*` globs whole; dropping the unread files is part of
gap G-K36-04.

| # | Snapshot file | Origin | Source below the origin root | Rows | Authority | Read by mapping (`docs/data/mapping/`) |
|---|---|---|---|---|---|---|
| 1 | `data/assets/pak_data_assets.jsonl` | uexport | `data/assets/pak_data_assets.jsonl` | 1953 | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | crafting_recipe, crafting_recipe_input, crafting_recipe_profession, crafting_recipe_reward, dismantle_rule, dismantle_rule_reward, fish, fishing_rod, gathering_equipment, profession |
| 2 | `data/database/monster-info.jsonl` | uexport | `data/database/monster-info.jsonl` | 1104 | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | npc_agree_mode, npc_agree_spawn, npc_ai_behavior, npc_ai_setting, npc_ai_trigger, npc_template, npc_template_variant |
| 3 | `data/database/pak_mmo_datatables.jsonl` | uexport | `data/database/pak_mmo_datatables.jsonl` | 154 | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | awake_level, awake_level_bonus, awake_level_required_item, collection_race, crafting_recipe_list, dungeon, dungeon_difficulty, dungeon_displayed_drop, dungeon_feature, dungeon_quest, event_calendar, event_calendar_reward, event_default_skill, gathering_object, magic_flying_effect, morph_slider_limit, mount, race_appearance_option, race_tattoo_option, skill_actor, skill_tree_page, skill_tree_page_skill, teleport_gate, trigger_skill_pool, trigger_skill_pool_skill |
| 4 | `data/levels/DefaultGame.ini` | uexport | `data/levels/DefaultGame.ini` | — | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | map_level_setting |
| 5 | `data/levels/level-actors.jsonl` | uexport | `data/levels/level-actors.jsonl` | 178 | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | map_fishing_area, map_fishing_area_fish, map_fishing_area_rod, map_fishing_area_spline_point, map_gate, map_gate_destination, map_gathering_node, map_gathering_node_drop, map_gathering_node_tool, map_gathering_point, map_gathering_spawner, map_region, map_region_point, map_region_skill_rule, map_start_point |
| 6 | `data/quests/pak_quest_assets.jsonl` | uexport | `data/quests/pak_quest_assets.jsonl` | 895 | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | quest, quest_bring_task, quest_bring_task_slot, quest_kill_task, quest_kill_task_slot, quest_required_equipment, quest_required_premium, quest_required_zone, quest_reward_item, skill_quest, skill_quest_cost_item |
| 7 | `data/worldmap/worldmap-maps.json` | uexport | `data/worldmap/worldmap-maps.json` | — | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | map |
| 8 | `data/worldmap/worldmap-pois.jsonl` | uexport | `data/worldmap/worldmap-pois.jsonl` | 1764 | **AUTHORITATIVE** (`ro-uexport` export v3; values equal to the prototype export, P66/P68; K73 texts) | map_poi |
| 9 | `dump_ram_BONUS_CLAMPLIMIT.jsonl` | ramtables | `BONUS_CLAMPLIMIT.jsonl` | 51 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | bonus_clamp_limit |
| 10 | `dump_ram_BONUS_MAXLIMIT.jsonl` | ramtables | `BONUS_MAXLIMIT.jsonl` | 60 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | bonus_max_limit |
| 11 | `dump_ram_CHANGE_ITEM.jsonl` | ramtables | `CHANGE_ITEM.jsonl` | 2681 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item_change |
| 12 | `dump_ram_CLASS_REDUCE.jsonl` | ramtables | `CLASS_REDUCE.jsonl` | 4 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | class_reduce |
| 13 | `dump_ram_GATHERING_BONUS.jsonl` | ramtables | `GATHERING_BONUS.jsonl` | 18 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | gathering_class_bonus |
| 14 | `dump_ram_GATHERING_TOOLS.jsonl` | ramtables | `GATHERING_TOOLS.jsonl` | 979 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | gathering_tool |
| 15 | `dump_ram_ITEMBASE.jsonl` | ramtables | `ITEMBASE.jsonl` | 2832 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item_base |
| 16 | `dump_ram_ITEMEXT_0.jsonl` | ramtables | `ITEMEXT_0.jsonl` | 248 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 17 | `dump_ram_ITEMEXT_1.jsonl` | ramtables | `ITEMEXT_1.jsonl` | 1152 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 18 | `dump_ram_ITEMEXT_10.jsonl` | ramtables | `ITEMEXT_10.jsonl` | 402 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 19 | `dump_ram_ITEMEXT_11.jsonl` | ramtables | `ITEMEXT_11.jsonl` | 144 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 20 | `dump_ram_ITEMEXT_12.jsonl` | ramtables | `ITEMEXT_12.jsonl` | 141 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 21 | `dump_ram_ITEMEXT_13.jsonl` | ramtables | `ITEMEXT_13.jsonl` | 1236 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 22 | `dump_ram_ITEMEXT_14.jsonl` | ramtables | `ITEMEXT_14.jsonl` | 1236 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 23 | `dump_ram_ITEMEXT_15.jsonl` | ramtables | `ITEMEXT_15.jsonl` | 1236 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 24 | `dump_ram_ITEMEXT_16.jsonl` | ramtables | `ITEMEXT_16.jsonl` | 1260 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 25 | `dump_ram_ITEMEXT_17.jsonl` | ramtables | `ITEMEXT_17.jsonl` | 1256 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 26 | `dump_ram_ITEMEXT_18.jsonl` | ramtables | `ITEMEXT_18.jsonl` | 227 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 27 | `dump_ram_ITEMEXT_19.jsonl` | ramtables | `ITEMEXT_19.jsonl` | 233 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 28 | `dump_ram_ITEMEXT_2.jsonl` | ramtables | `ITEMEXT_2.jsonl` | 232 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 29 | `dump_ram_ITEMEXT_20.jsonl` | ramtables | `ITEMEXT_20.jsonl` | 227 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 30 | `dump_ram_ITEMEXT_21.jsonl` | ramtables | `ITEMEXT_21.jsonl` | 278 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 31 | `dump_ram_ITEMEXT_22.jsonl` | ramtables | `ITEMEXT_22.jsonl` | 2769 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 32 | `dump_ram_ITEMEXT_23.jsonl` | ramtables | `ITEMEXT_23.jsonl` | 1370 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 33 | `dump_ram_ITEMEXT_24.jsonl` | ramtables | `ITEMEXT_24.jsonl` | 420 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 34 | `dump_ram_ITEMEXT_25.jsonl` | ramtables | `ITEMEXT_25.jsonl` | 252 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 35 | `dump_ram_ITEMEXT_26.jsonl` | ramtables | `ITEMEXT_26.jsonl` | 315 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 36 | `dump_ram_ITEMEXT_27.jsonl` | ramtables | `ITEMEXT_27.jsonl` | 231 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 37 | `dump_ram_ITEMEXT_28.jsonl` | ramtables | `ITEMEXT_28.jsonl` | 273 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 38 | `dump_ram_ITEMEXT_29.jsonl` | ramtables | `ITEMEXT_29.jsonl` | 63 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 39 | `dump_ram_ITEMEXT_3.jsonl` | ramtables | `ITEMEXT_3.jsonl` | 203 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 40 | `dump_ram_ITEMEXT_30.jsonl` | ramtables | `ITEMEXT_30.jsonl` | 147 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 41 | `dump_ram_ITEMEXT_31.jsonl` | ramtables | `ITEMEXT_31.jsonl` | 231 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 42 | `dump_ram_ITEMEXT_32.jsonl` | ramtables | `ITEMEXT_32.jsonl` | 357 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 43 | `dump_ram_ITEMEXT_33.jsonl` | ramtables | `ITEMEXT_33.jsonl` | 336 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 44 | `dump_ram_ITEMEXT_34.jsonl` | ramtables | `ITEMEXT_34.jsonl` | 525 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 45 | `dump_ram_ITEMEXT_35.jsonl` | ramtables | `ITEMEXT_35.jsonl` | 294 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 46 | `dump_ram_ITEMEXT_36.jsonl` | ramtables | `ITEMEXT_36.jsonl` | 399 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 47 | `dump_ram_ITEMEXT_37.jsonl` | ramtables | `ITEMEXT_37.jsonl` | 1218 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 48 | `dump_ram_ITEMEXT_38.jsonl` | ramtables | `ITEMEXT_38.jsonl` | 1218 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 49 | `dump_ram_ITEMEXT_39.jsonl` | ramtables | `ITEMEXT_39.jsonl` | 1218 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 50 | `dump_ram_ITEMEXT_4.jsonl` | ramtables | `ITEMEXT_4.jsonl` | 131 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 51 | `dump_ram_ITEMEXT_40.jsonl` | ramtables | `ITEMEXT_40.jsonl` | 1218 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 52 | `dump_ram_ITEMEXT_41.jsonl` | ramtables | `ITEMEXT_41.jsonl` | 1260 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 53 | `dump_ram_ITEMEXT_42.jsonl` | ramtables | `ITEMEXT_42.jsonl` | 0 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 54 | `dump_ram_ITEMEXT_43.jsonl` | ramtables | `ITEMEXT_43.jsonl` | 0 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 55 | `dump_ram_ITEMEXT_44.jsonl` | ramtables | `ITEMEXT_44.jsonl` | 0 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 56 | `dump_ram_ITEMEXT_5.jsonl` | ramtables | `ITEMEXT_5.jsonl` | 60 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 57 | `dump_ram_ITEMEXT_6.jsonl` | ramtables | `ITEMEXT_6.jsonl` | 3197 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 58 | `dump_ram_ITEMEXT_7.jsonl` | ramtables | `ITEMEXT_7.jsonl` | 130 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 59 | `dump_ram_ITEMEXT_8.jsonl` | ramtables | `ITEMEXT_8.jsonl` | 154 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 60 | `dump_ram_ITEMEXT_9.jsonl` | ramtables | `ITEMEXT_9.jsonl` | 185 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item |
| 61 | `dump_ram_ITEM_RUNEGEARSCORE.jsonl` | ramtables | `ITEM_RUNEGEARSCORE.jsonl` | 273 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item_rune_gear_score |
| 62 | `dump_ram_MAGIC.jsonl` | ramtables | `MAGIC.jsonl` | 1891 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic |
| 63 | `dump_ram_MAGIC_TRIGGER.jsonl` | ramtables | `MAGIC_TRIGGER.jsonl` | 24 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_trigger |
| 64 | `dump_ram_MAGIC_TYPE1.jsonl` | ramtables | `MAGIC_TYPE1.jsonl` | 276 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_1 |
| 65 | `dump_ram_MAGIC_TYPE18.jsonl` | ramtables | `MAGIC_TYPE18.jsonl` | 223 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_18 |
| 66 | `dump_ram_MAGIC_TYPE2.jsonl` | ramtables | `MAGIC_TYPE2.jsonl` | 86 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_2 |
| 67 | `dump_ram_MAGIC_TYPE3.jsonl` | ramtables | `MAGIC_TYPE3.jsonl` | 665 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_3 |
| 68 | `dump_ram_MAGIC_TYPE4.jsonl` | ramtables | `MAGIC_TYPE4.jsonl` | 740 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_4 |
| 69 | `dump_ram_MAGIC_TYPE5.jsonl` | ramtables | `MAGIC_TYPE5.jsonl` | 26 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_5 |
| 70 | `dump_ram_MAGIC_TYPE6.jsonl` | ramtables | `MAGIC_TYPE6.jsonl` | 1 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_6 |
| 71 | `dump_ram_MAGIC_TYPE7.jsonl` | ramtables | `MAGIC_TYPE7.jsonl` | 18 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_7 |
| 72 | `dump_ram_MAGIC_TYPE8.jsonl` | ramtables | `MAGIC_TYPE8.jsonl` | 33 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_8 |
| 73 | `dump_ram_MAGIC_TYPE9.jsonl` | ramtables | `MAGIC_TYPE9.jsonl` | 17 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | magic_type_9 |
| 74 | `dump_ram_MMOCraftInfoLevel_ExpLevel.jsonl` | ramtables | `MMOCraftInfoLevel_ExpLevel.jsonl` | 900 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | profession_level |
| 75 | `dump_ram_RANK_REWARDS.jsonl` | ramtables | `RANK_REWARDS.jsonl` | 10 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | rank_reward |
| 76 | `dump_ram_RATE_INFO_EXCHANGE.jsonl` | ramtables | `RATE_INFO_EXCHANGE.jsonl` | 1695 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | exchange_reward_info |
| 77 | `dump_ram_RATE_INFO_EXCHANGE_POOL.jsonl` | ramtables | `RATE_INFO_EXCHANGE_POOL.jsonl` | 936 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | exchange_pool_item |
| 78 | `dump_ram_RATE_INFO_MONSTER.jsonl` | ramtables | `RATE_INFO_MONSTER.jsonl` | 3706 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | monster_drop_info |
| 79 | `dump_ram_RATE_INFO_MONSTER_POOL.jsonl` | ramtables | `RATE_INFO_MONSTER_POOL.jsonl` | 2949 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | monster_drop_pool_item |
| 80 | `dump_ram_SET_ITEM.jsonl` | ramtables | `SET_ITEM.jsonl` | 5995 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item_set |
| 81 | `dump_ram_SET_ITEMEXTRA.jsonl` | ramtables | `SET_ITEMEXTRA.jsonl` | 1976 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | item_set_extra |
| 82 | `dump_ram_SPESIFIC_TITLE_BONUS.jsonl` | ramtables | `SPESIFIC_TITLE_BONUS.jsonl` | 21 | **AUTHORITATIVE** (row data, `ro-ramtables`, Task 13b) | specific_title_bonus, specific_title_bonus_effect |
| 83 | `data/character-creation-rules.json` | prototype | `data/character-creation-rules.json` | — | **AUTHORITATIVE** (prototype generator, `--check`); no repo tool regenerates it (gap G-K36-05) | class_start |
| 84 | `data/character-initial-values.json` | prototype | `data/character-initial-values.json` | — | **AUTHORITATIVE** (prototype generator, `--check`); no repo tool regenerates it (gap G-K36-05) | class_start |
| 85 | `data/quests/quests_joined.jsonl` | prototype | `data/quests/quests_joined.jsonl` | 671 | authoritative per source map §5 (QUEST_MANAGER rows joined with assets), but **not read**: 14d reads `pak_quest_assets.jsonl` + `live_ram_QUEST_MANAGER.jsonl` | — |
| 86 | `live_ram_CHANGE_ITEM.jsonl` | prototype | `data/sqlite-extracted/live_ram_CHANGE_ITEM.jsonl` | 51 | SUPERSEDED (wrong: 51 raw slots of another structure, wrong stride) by `dump_ram_CHANGE_ITEM.jsonl` (2,681) | — |
| 87 | `live_ram_COEFFICIENT.jsonl` | prototype | `data/sqlite-extracted/live_ram_COEFFICIENT.jsonl` | 30 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `COEFFICIENT` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | class_coefficient, class_start |
| 88 | `live_ram_DMCharacterData.jsonl` | prototype | `data/sqlite-extracted/live_ram_DMCharacterData.jsonl` | 48 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `DMCharacterData` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | deathmatch_character_data |
| 89 | `live_ram_EVENTGIFT_MANAGER.jsonl` | prototype | `data/sqlite-extracted/live_ram_EVENTGIFT_MANAGER.jsonl` | 0 | empty in the client (`WHERE Status = 1`); table folded into 14h by K69; not read | — |
| 90 | `live_ram_ITEMBASE.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMBASE.jsonl` | 2825 | SUPERSEDED (2,825 rows) by `dump_ram_ITEMBASE.jsonl` (2,832) | — |
| 91 | `live_ram_ITEMBASE_FULL.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMBASE_FULL.jsonl` | 0 | NOT A TABLE (empty file of the old scanner) | — |
| 92 | `live_ram_ITEMEXT_0.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_0.jsonl` | 248 | SUPERSEDED by `dump_ram_ITEMEXT_0.jsonl`; not read | — |
| 93 | `live_ram_ITEMEXT_10.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_10.jsonl` | 402 | SUPERSEDED by `dump_ram_ITEMEXT_10.jsonl`; not read | — |
| 94 | `live_ram_ITEMEXT_12.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_12.jsonl` | 141 | SUPERSEDED by `dump_ram_ITEMEXT_12.jsonl`; not read | — |
| 95 | `live_ram_ITEMEXT_14.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_14.jsonl` | 1236 | SUPERSEDED by `dump_ram_ITEMEXT_14.jsonl`; not read | — |
| 96 | `live_ram_ITEMEXT_16.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_16.jsonl` | 1260 | SUPERSEDED by `dump_ram_ITEMEXT_16.jsonl`; not read | — |
| 97 | `live_ram_ITEMEXT_18.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_18.jsonl` | 227 | SUPERSEDED by `dump_ram_ITEMEXT_18.jsonl`; not read | — |
| 98 | `live_ram_ITEMEXT_2.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_2.jsonl` | 232 | SUPERSEDED by `dump_ram_ITEMEXT_2.jsonl`; not read | — |
| 99 | `live_ram_ITEMEXT_20.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_20.jsonl` | 227 | SUPERSEDED by `dump_ram_ITEMEXT_20.jsonl`; not read | — |
| 100 | `live_ram_ITEMEXT_24.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_24.jsonl` | 420 | SUPERSEDED by `dump_ram_ITEMEXT_24.jsonl`; not read | — |
| 101 | `live_ram_ITEMEXT_26.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_26.jsonl` | 315 | SUPERSEDED by `dump_ram_ITEMEXT_26.jsonl`; not read | — |
| 102 | `live_ram_ITEMEXT_28.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_28.jsonl` | 273 | SUPERSEDED by `dump_ram_ITEMEXT_28.jsonl`; not read | — |
| 103 | `live_ram_ITEMEXT_30.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_30.jsonl` | 147 | SUPERSEDED by `dump_ram_ITEMEXT_30.jsonl`; not read | — |
| 104 | `live_ram_ITEMEXT_32.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_32.jsonl` | 357 | SUPERSEDED by `dump_ram_ITEMEXT_32.jsonl`; not read | — |
| 105 | `live_ram_ITEMEXT_34.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_34.jsonl` | 525 | SUPERSEDED by `dump_ram_ITEMEXT_34.jsonl`; not read | — |
| 106 | `live_ram_ITEMEXT_36.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_36.jsonl` | 399 | SUPERSEDED by `dump_ram_ITEMEXT_36.jsonl`; not read | — |
| 107 | `live_ram_ITEMEXT_38.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_38.jsonl` | 1218 | SUPERSEDED by `dump_ram_ITEMEXT_38.jsonl`; not read | — |
| 108 | `live_ram_ITEMEXT_4.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_4.jsonl` | 131 | SUPERSEDED by `dump_ram_ITEMEXT_4.jsonl`; not read | — |
| 109 | `live_ram_ITEMEXT_40.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_40.jsonl` | 1218 | SUPERSEDED by `dump_ram_ITEMEXT_40.jsonl`; not read | — |
| 110 | `live_ram_ITEMEXT_6.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_6.jsonl` | 3197 | SUPERSEDED by `dump_ram_ITEMEXT_6.jsonl`; not read | — |
| 111 | `live_ram_ITEMEXT_8.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEMEXT_8.jsonl` | 154 | SUPERSEDED by `dump_ram_ITEMEXT_8.jsonl`; not read | — |
| 112 | `live_ram_ITEM_RUNEGEARSCORE.jsonl` | prototype | `data/sqlite-extracted/live_ram_ITEM_RUNEGEARSCORE.jsonl` | 10 | SUPERSEDED (wrong label/stride, 10 rows) by `dump_ram_ITEM_RUNEGEARSCORE.jsonl` (273) | — |
| 113 | `live_ram_LEVEL_UP.jsonl` | prototype | `data/sqlite-extracted/live_ram_LEVEL_UP.jsonl` | 100 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `LEVEL_UP` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | level_exp |
| 114 | `live_ram_MAGIC_TABLE.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TABLE.jsonl` | 1891 | SUPERSEDED by `dump_ram_MAGIC.jsonl` (same 1,891 rows) | — |
| 115 | `live_ram_MAGIC_TRIGGER.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TRIGGER.jsonl` | 24 | SUPERSEDED by `dump_ram_MAGIC_TRIGGER.jsonl`; not read | — |
| 116 | `live_ram_MAGIC_TYPE1.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE1.jsonl` | 276 | SUPERSEDED by `dump_ram_MAGIC_TYPE1.jsonl`; not read | — |
| 117 | `live_ram_MAGIC_TYPE18.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE18.jsonl` | 209 | SUPERSEDED (incomplete, 209 rows) by `dump_ram_MAGIC_TYPE18.jsonl` (223) | — |
| 118 | `live_ram_MAGIC_TYPE2.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE2.jsonl` | 86 | SUPERSEDED by `dump_ram_MAGIC_TYPE2.jsonl`; not read | — |
| 119 | `live_ram_MAGIC_TYPE3.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE3.jsonl` | 665 | SUPERSEDED by `dump_ram_MAGIC_TYPE3.jsonl`; not read | — |
| 120 | `live_ram_MAGIC_TYPE4.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE4.jsonl` | 740 | SUPERSEDED by `dump_ram_MAGIC_TYPE4.jsonl`; not read | — |
| 121 | `live_ram_MAGIC_TYPE5.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE5.jsonl` | 26 | SUPERSEDED by `dump_ram_MAGIC_TYPE5.jsonl`; not read | — |
| 122 | `live_ram_MAGIC_TYPE6.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE6.jsonl` | 1 | SUPERSEDED by `dump_ram_MAGIC_TYPE6.jsonl`; not read | — |
| 123 | `live_ram_MAGIC_TYPE7.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE7.jsonl` | 18 | SUPERSEDED by `dump_ram_MAGIC_TYPE7.jsonl`; not read | — |
| 124 | `live_ram_MAGIC_TYPE8.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE8.jsonl` | 33 | SUPERSEDED by `dump_ram_MAGIC_TYPE8.jsonl`; not read | — |
| 125 | `live_ram_MAGIC_TYPE9.jsonl` | prototype | `data/sqlite-extracted/live_ram_MAGIC_TYPE9.jsonl` | 17 | SUPERSEDED by `dump_ram_MAGIC_TYPE9.jsonl`; not read | — |
| 126 | `live_ram_PREMIUM_ITEM.jsonl` | prototype | `data/sqlite-extracted/live_ram_PREMIUM_ITEM.jsonl` | 9 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `PREMIUM_ITEM` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | premium_type |
| 127 | `live_ram_PREMIUM_ITEM_EXP.jsonl` | prototype | `data/sqlite-extracted/live_ram_PREMIUM_ITEM_EXP.jsonl` | 31 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `PREMIUM_ITEM_EXP` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | premium_exp |
| 128 | `live_ram_QUEST_MANAGER.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER.jsonl` | 671 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `QUEST_MANAGER` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | quest_registration |
| 129 | `live_ram_QUEST_MANAGER_COLLECTION_RACE.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_COLLECTION_RACE.jsonl` | 0 | SUPERSEDED: per-container subset of `QUEST_MANAGER` (0 rows); not read | — |
| 130 | `live_ram_QUEST_MANAGER_DISABLED_LUNASKAR.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_DISABLED_LUNASKAR.jsonl` | 105 | SUPERSEDED: per-container subset of `QUEST_MANAGER`; not read | — |
| 131 | `live_ram_QUEST_MANAGER_DISABLED_PROTEAN.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_DISABLED_PROTEAN.jsonl` | 94 | SUPERSEDED: per-container subset of `QUEST_MANAGER`; not read | — |
| 132 | `live_ram_QUEST_MANAGER_END.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_END.jsonl` | 18 | SUPERSEDED: per-container subset of `QUEST_MANAGER`; not read | — |
| 133 | `live_ram_QUEST_MANAGER_START.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_START.jsonl` | 485 | SUPERSEDED: per-container subset of `QUEST_MANAGER`; not read | — |
| 134 | `live_ram_QUEST_MANAGER_WHEEL_PARTY.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_WHEEL_PARTY.jsonl` | 20 | SUPERSEDED: per-container subset of `QUEST_MANAGER`; not read | — |
| 135 | `live_ram_QUEST_MANAGER_WHEEL_SOLO.jsonl` | prototype | `data/sqlite-extracted/live_ram_QUEST_MANAGER_WHEEL_SOLO.jsonl` | 20 | SUPERSEDED: per-container subset of `QUEST_MANAGER`; not read | — |
| 136 | `live_ram_SELLINGITEM.jsonl` | prototype | `data/sqlite-extracted/live_ram_SELLINGITEM.jsonl` | 615 | **IN USE**: value-equal to the authoritative `ro-ramtables` table `SELLINGITEM` (`docs/data/live-ram-tables.md`), still taken from the old scanner; origin switch open (gap G-K36-04) | npc_shop_item |
| 137 | `live_ram_SET_ITEM.jsonl` | prototype | `data/sqlite-extracted/live_ram_SET_ITEM.jsonl` | 5995 | SUPERSEDED by `dump_ram_SET_ITEM.jsonl`; not read | — |
| 138 | `live_ram_SET_ITEMEXTRA.jsonl` | prototype | `data/sqlite-extracted/live_ram_SET_ITEMEXTRA.jsonl` | 1976 | SUPERSEDED by `dump_ram_SET_ITEMEXTRA.jsonl`; not read | — |
| 139 | `live_ram_TARRAY_14c485cc8.jsonl` | prototype | `data/sqlite-extracted/live_ram_TARRAY_14c485cc8.jsonl` | 22 | NOT A TABLE: raw array, undecoded (gap G-K36-08) | — |
| 140 | `live_ram_UNK_14bee45a0.jsonl` | prototype | `data/sqlite-extracted/live_ram_UNK_14bee45a0.jsonl` | 316 | NOT A TABLE: 316 int-keyed raw slots next to LEVEL_UP, no game-DB loader writes it; undecoded (gap G-K36-08) | — |
| 141 | `live_ram_UNK_14beebf80.jsonl` | prototype | `data/sqlite-extracted/live_ram_UNK_14beebf80.jsonl` | 60 | SUPERSEDED: mislabelled `BONUS_MAXLIMIT` (wrong stride) → `dump_ram_BONUS_MAXLIMIT.jsonl` | — |
| 142 | `live_ram_UNK_14bef9d20.jsonl` | prototype | `data/sqlite-extracted/live_ram_UNK_14bef9d20.jsonl` | 24 | NOT A TABLE: raw slots, undecoded (gap G-K36-08) | — |
| 143 | `pcache_AMBIG_SET_ITEM__SET_ITEMEXTRA.jsonl` | prototype | `data/sqlite-extracted/pcache_AMBIG_SET_ITEM__SET_ITEMEXTRA.jsonl` | 187 | lower status (page cache): 187 `SET_ITEM` rows, all equal to `dump_ram_SET_ITEM.jsonl`; not read | — |
| 144 | `pcache_ITEMEXT_16.jsonl` | prototype | `data/sqlite-extracted/pcache_ITEMEXT_16.jsonl` | 6 | lower status (page cache): rows equal to `dump_ram_ITEMEXT_16.jsonl`; not read | — |
| 145 | `pcache_ITEMEXT_2.jsonl` | prototype | `data/sqlite-extracted/pcache_ITEMEXT_2.jsonl` | 5 | lower status (page cache): rows equal to `dump_ram_ITEMEXT_2.jsonl`; not read | — |
| 146 | `pcache_ITEMEXT_31.jsonl` | prototype | `data/sqlite-extracted/pcache_ITEMEXT_31.jsonl` | 24 | lower status (page cache): rows equal to `dump_ram_ITEMEXT_31.jsonl`; not read | — |
| 147 | `pcache_ITEMEXT_36.jsonl` | prototype | `data/sqlite-extracted/pcache_ITEMEXT_36.jsonl` | 6 | lower status (page cache): rows equal to `dump_ram_ITEMEXT_36.jsonl`; not read | — |
| 148 | `signature_scan/sqlite_master_game_db.sql` | prototype | `data/sqlite-extracted/signature_scan/sqlite_master_game_db.sql` | — | **AUTHORITATIVE (schema)** of the 88 client game-DB tables; cited in mapping `basis` lines, not parsed by `ro-import` (`ro-ramtables` reads its own copy) | — |
