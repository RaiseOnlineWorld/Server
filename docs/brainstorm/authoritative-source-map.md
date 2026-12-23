# Authoritative Source Map (Node peer answer, 2026-12-06)

Source: the `rizeonlinenodejs` (riseonlinepoc coordinator) session. Paths are relative to the `C:\riseonlinepoc\` root. "Unverified" = the peer does not know the source first-hand; check before using.

## 1. Static game data

| Source | Status | Note |
|---|---|---|
| `data/sqlite-extracted/live_ram_<TABLE>.jsonl` | **SUPERSEDED (2026-12-07)** | Old scanner output; several files are wrong (wrong stride or label, e.g. `live_ram_CHANGE_ITEM`, `live_ram_ITEM_RUNEGEARSCORE`, `live_ram_MAGIC_TYPE18`; 22 ITEMEXT tables missing). Use the permanent tool below instead. |
| `tools/ro-ramtables` output (`tmp/ram-tables/<dump>/<TABLE>.jsonl`, index in `docs/data/live-ram-tables.md`) | **AUTHORITATIVE (row data)** | Task 13b: all 90 client game-DB tables read from memory dumps, every container address proven by its loader, row counts checked against the loader counters; byte-identical across both dumps (e.g. ITEMEXT complete 27,682 items, CHANGE_ITEM 2,681, ITEM_RUNEGEARSCORE 273, SELLINGITEM 615, RATE_INFO_* drop display lists). Page-cache rows (`pages/`) are a lower-status source. |
| `data/sqlite-extracted/signature_scan/sqlite_master_game_db.sql` | **AUTHORITATIVE (schema)** | The full schema of the game DB (88 tables). The old `pakunpack-db/schemas_game_only.sql` is wrong in at least one table (MAGIC_TRIGGER) |
| `data/sqlite-extracted/pcache_*.jsonl` | Partial | Partial rows from the page cache; ITEMEXT_31 exists only here |
| `data/sqlite-extracted/RiseOnline_InZone_*.sqlite` | **STALE — do not use** | 12-03 RAM snapshots taken mid-write, corrupt |
| `data/pakchunk0-game-decrypted.sqlite` | **STALE / EMPTY** | 0 bytes; offline pak DB decryption never succeeded |
| `live_20100_merged.sqlite`, `_manifest.json`, `data/gamedata.sqlite`, `data/csv`, `docs/datatable-findings/` | Unverified | `gamedata.sqlite` = the pakunpack walker's catalog schema (id/name/source uasset; stat columns empty) → not row truth, a catalog |
| Zone list | `server/core/zone-manager.js` | 28 Rise zones + umapPath (from pakunpack/Maps) |
| Character create | `data/character-creation-rules.json`, `data/character-initial-values.json` | Generated (`--check`) |

**Server-side tables not present in RAM at all (NO row data):** `ZONE_BONUS`, `RATE_INFO_*` (drop/upgrade/exchange rates), `GATHERING_*`, `RANK_REWARDS`, `BONUS_*`, `CLASS_REDUCE`, `ItemList`, `SPESIFIC_TITLE_BONUS`. Only the schema exists.

**NPC/monster:** there is no clean table. NPC_C actors placed in the level are known from pcap exports; `InitNpcClinet` (85× in pcap) is not implemented.

## 2. UDP replication (current)

| Source | Content |
|---|---|
| `data/class-net-field-tables.json` | FClassNetCache order per class (property handles + RPC field indices + parameters; enum/array types enriched with `data/rpc-param-types-live.json`; 46 BP parameters still untyped) |
| `data/replayout-cmd-tables.json` + `data/handle-value-matrix.json` (+ `docs/handle-matrix.md`, generated) | Flattened Cmd handles, semantics/category/value source per field. Rules: handles are flattened Cmd indices, ENetRole 3 bits, 1 bit bDoChecksum at the start of the tape, own pawn ch=43 |
| `data/rpc-value-matrix.json` + `docs/rpc-value-matrix.md` (generated) | Every RPC in the pcap + its parameters |
| `docs/pc-rpc-sequence.md` | PC/pawn RPC encoding and possession order |
| `docs/udp-channel-map.md` (generated) | All 443 channels |
| `data/static-actor-classes.json` | Static actors by export checksum |
| `server/components/packet-notify.js` | FNetPacketNotify port (256-packet window, NAK resend, keep-alive). **Mandatory**: without it the client drops packets |
| `server/components/session-netguid-allocator.js` | UE5 CreateFromIndex, session-scoped NetGUID |
| Code | `zone-udp-server.js`, `replayout-tape-writer.js`, `replayout-field-plans.js`, `replayout-open-fields.js`, `actor-rpc.js`, `pc-rpc-plan.js`, `c2s-rpc-registry.js`, `rpc-interaction-handlers.js` |
| `docs/live-kick-investigation.md` | **Current**: kick and possession solved; list of root causes that must not be reverted |
| `docs/opus-audit-2026-12-06.md` | **HISTORICAL**: the ObjectReplicatorReceivedBunchFail kick in it was solved the same day |

## 3. Zone TCP

| Source | Status |
|---|---|
| `data/tcp-field-layouts/*.json` (+ `data/tcp-layout-resolutions/`, `scripts/apply_tcp_layout_resolutions.js`) → `data/tcp-field-matrix.json` + `docs/tcp-field-matrix.md` | **AUTHORITATIVE** field-level layouts: 44 opcodes, ~142 opcode×sub-op×direction layouts, ~1480 fields, 948 pcap frames round-trip |
| `data/tcp-opcode-registry.jsonl` | Generated from the layouts (opcode level only) |
| `docs/tcp-opcode-reference.md`, `docs/opcodes-group-*` | **Invalid** (old pointers) |
| Codec | `server/components/tcp-field-codec.js` |
| Compression | opcode 0x04 zlib, **byte-exact** with the real server using `zlib-deflate-1.3.1.js` (not Node's own zlib) |
| Cipher | key `md5("Getlasterror() = 1042019")`, per-session NONCE8 at 0x78 (sub-cipher fixed key/nonce); top of `zone-tcp-server.js` |

Implemented (at field level): login burst (0x01/0x35/0x08/0x12/0x13/0x03), 0x02 SmoothSync c2s parse, 0x03 self/compact/list responses, 0x04 envelope, 0x05/03 teleport request, 0x31 inventory, 0x18/0x19/0x23/0x14/0x84 combat. Live gap report: `tests/pcap-golden/test_pcap_s2c_coverage.js`. Unresolved fields: 0x33 mountChangeType, 0x82 protected value.

## 4. Enums

`docs/game-enums.txt` is old and partial. **Full source:** `docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (`kind: "enum"`, 2677 enums with their values) + `docs/RiseOnline-Win64-Shipping_SDK-Ingame.h`. Enums are matched **by name** (object addresses change from process to process). Example: `AuthorityTypes` (0 GM, 1 player, 11 muted, 12 attack-disabled, 250 limited GM, 255 banned), `EGmModeType` 0–3.

## 5. Quests

`data/quests/quests_joined.jsonl` = **authoritative** (QUEST_MANAGER rows + quest assets). `pak_quests.jsonl` (727) + `pak_skill_quests.jsonl` (140) = full offline set from the paks. `live_*.jsonl` = those loaded in Dorion. `_pre_reconnect/`, `_lobby_after_reconnect/` = snapshots.

## 6. Event / dungeon / zone transition

TCP 0x05/03 TeleportHash (parse implemented, byte-exact with pcap). On transition between zones the client reconnects to the target ZonePort (TCP = ZonePort + 20000) and sends `?TeleportHash=` in the 0x01 login. Node parses it but **live zone transition through our server has not been verified**. Real captures: `logs/decoded/proxy-zone-*.jsonl` (Lunaskar↔DeathValley). Document: `docs/rpc-interaction-handlers.md`.

## 7. Login / character

`docs/account-character-store.md`, `server/components/account-store.js`, `character-wire.js`, `character-creation.js`, `data/account-store.seed.json`, `login-http-api.js`. Real response shapes: `docs/full-proxy-capture-and-key-extraction.md`. `/pre-login` → ticket JWT; `/login` → HS256 JWT (session_key, world_route); `/characters` → token per character; `/select-character` → minimal `{ZoneIP, ZonePort, …}`. **Mage/Priest creation is rejected** (L1 HP/MP unknown).

## 8. Socket.IO auxiliary services

Authoritative: `docs/auxiliary-sockets.md` §6 "Captured protocol (2026-12-06)". Event names: chat `chatMessage`/`pmBlock`/`ClientRegistration`; clan `message`/`get-server`/`get-members`/`buffs`/`teleport-event`/`lucky`/`shout-iteminfo`; auction `pazarMessage`/`pazarItems`. The `Server_*`/`AuctionHouse_*` names in old documents are **WRONG**. Ports: chat+auction 8443 AND 8444, clan 2096 AND 2097 (0x35 ZoneInfo gives 8444/2097), subevent 8435.

**Minimum for an error-free connection:** accept WSS with TLS on these ports (Socket.IO v4, EIO=4, websocket; `*.riseonlineworld.com` certificate, hosts → 127.0.0.1); on connect send the clan `handshake_login` message; respond to `get-server` / `get-members` / `buffs` and `pazarMessage` MessageType 1. Code: `social-model.js`, `pazar-market.js`, `*-socket-server.js`.

## 9. Other

- `tests/pcap-golden/` — the spec is in the tests: `run.js` (parse/TCP/UDP round-trip + ~85 adversarial gates), `frames.jsonl` (reference pcaps), `lib/` (`rpc_walker.js`, `variant_b_walker.js`, `client_bunch_model.js` = client-side decoder model). Status 82 green / 3 known red.
- `docs/c2s-rpc-registry.md` / `data/c2s-rpc-registry.json` — all client→server RPCs: **359** (31 implemented, 328 stub), with sample payloads.
- `data/ue5ce-class-dumps/` — live UE5CEDumper class/layout reads. `data/raw`, `data/scripts` — unverified.
- `captures/` — 2026-12-06 real server pcaps; `captures/session-keys-20261206.md` **contains live credentials, is not copied**; `captures/social-records-20261206/` (plain-text Socket.IO).
- `docs/gm-features.md`, `docs/sqlite-ram-extraction.md`.

## 9a. NPC / mob / boss / gate positions — AUTHORITATIVE (peer's 3rd answer, corrects the 2nd answer)

- **Source:** WorldMapSystem DataAssets `/WorldMapSystem/Generated/DA_WorldMap_<Map>`. `WorldMapDefinition.BakedPois`, the points drawn on the M map. Each record has: Label, WorldLocation (UE units), Subtype (NPC role), Identifier (NPC/monster id), SourceId, SourceCount.
- **Files:**
  - `data/worldmap/worldmap-pois.jsonl`: **1764 rows**. Columns: map, mapPackage, layer (Npc / Mob / Boss / Gate / Fishing), label, x, y, z, subtype, identifier, sourceId, sourceCount.
  - `data/worldmap/worldmap-maps.json`: bounds, tiles, counts.
  - `docs/worldmap-pois.md`
- **Coverage:** 49 maps. 307 NPCs, 1390 mobs, 25 bosses, 39 gates, 3 fishing spots. 247 distinct mob ids, 103 NPC ids, 22 boss ids (bosses have no label).
- **Generation:** `tools/cue4parse-worldmap` (CUE4Parse, AES + usmap) → `scripts/build_worldmap_pois.py --check`. Duplicates in base and patch paks are deduplicated by path. Re-runnable on client patches (K36).
- **Verification:** `scripts/verify_worldmap_pois_live.py` read all WorldMapDefinitions in the running client's memory. Result: 49/49 maps and 1764/1764 records identical (position, id, subtype, sourceId, sourceCount). Report: `data/worldmap/live-verification.json`.
- **Cross-check with pcap:**
  - The `MerchantProxyLite_C` records in the Dorion pcap are players' market stalls, not NPCs.
  - `NPC_C` opens are static level actors; their positions are not sent on the wire. Their names match the POIs: SylasSupplyMerchant↔7112, GildedStorageKeeper↔8029, AltheaPotionMerchant↔7111, AgathaQuest↔Quest.
  - There are no mobs in the Dorion pcap. The Lunaskar and DeathValley UDP records have not been walked yet.
- **NPC/mob STATS are not in the client.** `NpcTable` (KO `K_NPC` layout), `NpcTablePos` and `SpawnMosterSlotInfo` are defined in the SDK, but `MMOInstance_C.MonsterList` / `MonsterPosList` are empty in the client; the server loads these from its own DB. Per actor the client receives only name, level, hp/maxHp, npcType, sellingGroup, boxDropType, nation and title (via `InitNpcClinet` + replication). So **stats must be collected by observation in official server sessions.**

## 9c. Pak DataTables and MonsterInfoDb — AUTHORITATIVE (peer's 4th answer)

The information from the peer is below. The existence of the files and the counts were verified in this session on 2026-12-06.

- **MonsterInfoDb** (NPC/monster catalog): DataTable `/Game/MMO/Database/MonsterInfoDb`, row struct `/Game/MMO/Struct/MonsterStructe`. **1104 rows**; also 1104 in the live client.
  - **Flattened version:** `data/database/monster-info.jsonl` (+ `docs/monster-info.md`). Generator: `scripts/build_monster_info.py --check`. Raw export: `data/database/pak_mmo_database.jsonl`.
  - **Columns per id:**
    - Identity: name (`"[Role] Name"` for NPCs), nation, BP class
    - Visual: skeletal mesh/material/anim BP, capsule/pawn capsule, decal, mesh offset/rotation/scale
    - Gameplay fields: SITEM, BoxLife, FamilyType, NpcRank, NpcTitle, IsTargetSelectDisabled, melee/range skill delays, AgreeHpTurns, MonsterFx
    - AI: full **AISetting** (behaviour tree; idle/follow/flee/patrol/seek/attack/defend/hit configs, movement speeds and trigger distances). Summary in `aiSummary`.
    - Map: `worldMapPlacements` / `worldMaps` merged from the POI table
  - **IMPORTANT — key:** the id is the DataTable's **row key**. All 372 POI identifiers match this key. **The `SSID` column is not used:** 909/1104 rows have a copied default value (e.g. 5010). Keys like `"8325_0"` are the second row of the same id.
  - **NOT in the client:** HP, MP, level, attack, defence, resistance, exp, money, drop. These are in the server's NpcTable; per K33 they are observed from the official server.
- **All 154 MMO DataTables:** `data/database/pak_mmo_datatables.jsonl` (`{path, exports}` for each asset).
  - **Base and patch duplicates:** the file has 314 rows. **For each `path` the LAST record is taken**; the result is **154 tables, 94,301 rows**.
  - Content: rune values (the largest, ~5,300 rows per table), equipment groups, QuestAssetDB, crafting/exchange lists, dungeon, mount, pet, skill tree, teleport gate, minimap, VFX…
  - **Re-export:** `python scripts/export_pak_databases.py`. General tool: `tools/cue4parse-export` (`list|export <regex>`; full pak index ≈136k uassets). Re-runnable on client patches (K36).
- **`zendecoded/`:** everything in `pakunpack/Content/MMO` and `pakunpack/MMO` converted from Zen format to legacy UE4 `.uasset` + `.uexp`; literal values are greppable.
  - Coverage: 11,419/11,629 assets (98.2%), 22,940 files, 693 MB.
  - The 210 assets retoc could not convert are in `zendecoded/_cue4parse_json_missing.jsonl` as CUE4Parse JSON.
  - Script: `scripts/zendecode_mmo.py`. Document: `docs/zen-to-legacy-decode.md` §6. Report: `zendecoded/_zendecode_mmo_report.json`.
- **`pakunpack/`:** loose files in Zen format left over from the 12-04 unpack (partial): 78 `.umap` under `pakunpack/Maps`, `Plugins/WorldMapSystem` etc.
- **Game SQLite:** row coverage same as §1. Additional info: the schemas of `TB_SHARED_SETTINGS` and `EVENTGIFT_MANAGER` are known, row coverage not verified.

## 9b. NPC / mob positions (peer's 2nd answer — SUPERSEDED by 9a)

- ~~There is NO NPC/mob position data extracted from the minimap in riseonlinepoc.~~ → See 9a.
- `data/csv/row_MiniMapInfoDT.csv` (13 maps): only `MapCenterLocation`, `MapWidth`, `MapTexture` per map. No actor positions; only useful for world ↔ minimap pixel conversion.
- `data/csv/npc_spawns.csv`, `data/csv/monster_spawn_slots.csv`: only a header row, otherwise empty.
- Minimap textures are rendered images; markers are drawn at runtime from live actors. There is no marker DataTable.
- **Where the positions actually live:** the 78 `.umap` files under `pakunpack/Maps`. NPC_C / merchant / spawner slot exports placed in the level (`BP_SpawnerSlot`, `bossSpawner`, `dungeonSpawner`…) are in these files with `RelativeLocation`. Format Zen/IoStore. `scripts/lib/zen_level_exports.js` reads the export maps but **does not yet decode** the property and transform values. Mob spawn tables (monster_id, count, radius) are most likely not in the client but in the server DB.
- **Material for cross-checking with pcap:**
  - Dorion: `data/pcap-spawn-info-coords.jsonl` (61 rows, mostly merchants + pawns), `level-actor-opens.jsonl`, `tcp-world-actors.json` (32 actors; positions in TCP 0x02)
  - Lunaskar and DeathValley: `logs/decoded/proxy-zone-*.jsonl` (TCP 0x03 spawn + 0x02 position; UDP spawn-info not walked yet)
- Because `InitNpcClinet` and the NPC_C opens are not decoded, NPC positions have not been verified against anything to date.
- **Verification method suggested by the peer (not run):**
  1. Convert minimap pixels to world coordinates (`MapCenterLocation` / `MapWidth`).
  2. Collect the actor positions in the pcap.
  3. Do nearest-neighbor matching with a tolerance derived from quantization and pixel size.
  
  Scope is only Dorion, LunaskarKingdom and DeathValleyClassic.

## 10. Things that must not be copied blindly

- The iter-60 TCP "world events" (other actors' 0x02/0x08/0x13/0x29 ticks) are re-encoded from pcap values on the pcap timeline, not simulated → **hidden replay**.
- Wave-2 merchant opens are sent at join time (not tied to relevancy). **There is no actor relevancy/streaming at all** (592 merchant / 50 pawn opens in the pcap, ~170 / 24 in Node).
- The seed values of the test character are from pcap; the stores do not persist gameplay (except quest/loot/gold/market writebacks).
- Not implemented: `InitNpcClinet` (NPCs), NPC_C opens, `AntiCheatMessageToClient`, SocialSystemComponent RPCs, NPC shop + PazarPreviewItem arrays, TextProperty parameters, Mage/Priest creation, clan DB fields (defaults), lucky catalog (sample), single-session auction in the proxy.
- The combat model is a deterministic placeholder (attackPower × skill speed); kill/death packets are matrix-sourced, not verified with pcap.
- Old dead code paths and old documents (`opcodes-group-*`, early sections of `auxiliary-sockets`) were written before the truth was solved → **prefer the generated matrices**.
