# Dungeon window + zone→level table (live, 2026-12-25)

Live read of the open dungeon UI + decrypted DBs +
DA_WorldMap assets + build17 filelist + Ghidra. Answers the umap→map mapping, the dungeon window (categories,
difficulties, RPCs), and the missing Land of Despair level. No player data.

## 1. How a zone number becomes a level (mechanism)
There is **no World Partition** here (confirmed by the user) and **no client TMap<zone,level>**. The link is:
the **server sends the level at enter time** (our 2026-12-22 recording: official server loads
`L_ProteanKingdomNew` for zones 1000/1002, `L_Dorion` for 7000). The client's own list is
**`DT_DungeonInfoDB.DungeonMapEditorName`** (the map's editor name) + the per-map **`DA_WorldMap_*`**
assets whose `MapPackageName` is the cooked `/Game/Maps/...` package. The client opens the level the server
names; the DataTables are for the UI + the name it expects. (Catalog: the enter RPC below carries the port, not
a path — the server resolves port→level.)

## 2. The dungeon window — DT_DungeonInfoDB (9 rows, `DungeonsInfoDT`)
Source: a single DataTable `DT_DungeonInfoDB`. **Category is not a separate table** — it
is which `Dungeon{Solo,Group,Clan,Raid}MaxPlayers` field is non-zero. Difficulty is the enum
`EDungeonDifficulty` (Easy/Hard/Hell/Death), **not** a different port. The window the user had open showed the
**7 solo+group** dungeons (wire log queried ports 15000,17000,8500,16500,17500,15500,9000); the 2 **clan**
dungeons sit in the clan tab.

| Port | Title | Category (MaxPlayers) | EditorName | Cooked .umap | Difficulty → character level range | Diff features |
|---|---|---|---|---|---|---|
| 15000 | Land of Despair | **Solo** (1) | `Bdv_MapV001` | ⚠ **none cooked** (only `Bdv_MapV001_sharedassets`) | Easy 55‑85 / Hard 60‑85 / Hell 65‑85 / Death 70‑85 | XP 100/120/160/200% + 100% Gold each |
| 15500 | Dragon's Lair | **Group** (8) | `Dungeon_Final` | ⚠ **none cooked** (only `4MiniDungeon_Final_sharedassets`) | 63‑85 / 65‑85 / 68‑85 / 70‑85 | 4 tiers (XP/Gold) |
| 17000 | Darkness Cavern | **Solo** (1) | `Swamp_Dungeon` | `L_SwampDungeon` | 74‑85 / 75‑85 / 80‑85 / 85‑85 | 4 tiers |
| 8500 | Svaland | **Solo** (1) | `Svaland` | `L_Svaland` | 80‑85 / 85‑85 / **NOT ACTIVE** / **NOT ACTIVE** | 2 active tiers |
| 16500 | Arachne's Den | **Solo** (1) | `L_LavaDungeon` | `L_LavaDungeon` | 80‑85 ×4 (all same) | 4 tiers |
| 17500 | Abandoners Cave | **Solo** (1) | `L_AbondenersCaveDungeon` | `L_AbondenersCaveDungeon` | 80‑85 ×4 (all same) | 4 tiers |
| 9000 | Kaleb's Dungeon | **Group** (8) | `Kaleb_Dungeon` | `L_KalebDungeon` | (no `*Features` — single difficulty) | — |
| 8000 | Clan Boss | **Clan** (50) | `clan_boss` | `L_ClanBoss` | (no tiers) | — |
| 2500 | Titan's Arena | **Clan** (5) | `L_ClanBoss_5v5` | `L_ClanBoss_5v5` | (no tiers) | — |

`LevelDungeon` (StrProperty[4]) = the **character-level range string per difficulty** (NOT a map path — the
field name misleads). `EasyDungeonFeatures/HardDungeonFeatures/HellDungeonFeatures/DeathDungeonFeatures`
(StrProperty[]) = the UI bonus lines ("100% XP Bonus","100% Gold Bonus",…; scales 100→120→160→200% XP across
tiers for Land of Despair). Other fields: `DungeonQuest` (unlock quests), `DungeonDropItems_Grade1..6` (int
item-id arrays), `DungeonImage*` (icons), `MaterialColor1/2`, `DungeonInfoText`.

### ⚠ The two missing levels
Land of Despair (`Bdv_MapV001`) and Dragon's Lair (`Dungeon_Final`) have **landscape sharedassets but no cooked
`.umap`** in build-17's client PAK — the level package itself is not shipped under that name (the other 7 all
resolve: editorName → `L_<name>`). `Bdv` content even sits inside Dorion (`Maps/Dorion/Texture/Bdv_Zone3*`, a
Dorion WP cell `…BDV…`), so Bdv was authored as a Dorion valley but is **not cooked standalone** here. Since our
server does not serve the enter yet (Phase 7, `ServerGetDungoenRemainingEntrance` logged "not served"), the real
`/Game/Maps/...` path these two load can only be captured from an **official enter packet**.

**They reuse an existing shipped map (art/level reuse), not a missing one** — the user's read, and the evidence
backs it:
- There is **no client/DB zone-port→map table** (ZONE_BONUS has only rate columns `nZoneNo/nExpPercent/…`, no
  map; no other table binds a port to a level). The port→level binding is **server-hardcoded**, and a server
  can only send a map the client actually ships — so these two load one of the shipped `.umap` below.
- Texture reuse is already proven in this very table: **Arachne's Den (16500) reuses the `land_of_despair_*`
  icons** for its `DungeonImage` while loading its own `L_LavaDungeon`. So the art↔level link is many-to-one.
- **Land of Despair (15000, Solo)** → strongest candidate **`/Game/Maps/L_SoloDungeon`**: it is the only Solo
  dungeon with no dedicated map (Svaland/Darkness/Arachne/Abandoners each have their own), and `L_SoloDungeon`
  is a generic solo-instance level with a `DA_WorldMap_SoloDungeon` but **no DungeonInfoDB title of its own** —
  i.e. a shared host map. `Bdv_MapV001` (the editor source) was authored under Dorion (`Bdv_Zone3`) but **not
  cooked standalone**, so at runtime the solo instance is served from `L_SoloDungeon`.
- **Dragon's Lair (15500, Group)** → a shared group/"mini-dungeon" host (`Dungeon_Final`'s landscape is
  `4MiniDungeon_Final_sharedassets` = a 4-mini-dungeon shared map); no dedicated cooked map and no generic
  `L_GroupDungeon`, so it reuses a shipped level — candidate `L_SoloDungeon`/`L_ClanDungeon`-class host. Lower
  confidence than 15000.
⇒ Confirm the exact reused package from the **official `ServerTravel`/enter packet** (it carries the
`/Game/Maps/...` URL). Flag: 15000 ≈ `L_SoloDungeon` (high); 15500 = shared group host (needs capture).

### Port clash
**17000** is **Darkness Cavern** (dungeon, `Swamp_Dungeon`) in DT_DungeonInfoDB, but the teleport-gate table
`DT_TeleportGateInfoDB` also lists **DarkValleyWAR = 17000**. Two different UIs reuse the port number; the
dungeon context = Darkness Cavern. Flag for the server to disambiguate by DungeonType.

## 3. Dungeon RPCs (live function props)
- **`Server_RegisterIntoDungeonMap`** (c2s enter, BP on the player/socket class; native sibling
  `ServerRegisterIntoDungeonMap` on the MMO socket class) — params: **`DungeonPort`** (int),
  **`DungeonDifficulty`** (`EDungeonDifficulty` enum), **`DungeonType`** (`EDungeonType` enum = Solo/Group/Clan/
  Raid), **`PlayersCounter`** (int). This is the button that actually enters. ⇒ difficulty + category travel as
  enums alongside the port; **the port does not change per difficulty**.
- **`ServerGetDungoenRemainingEntrance`** (c2s query, fired on selecting a dungeon) — param: **`DungeonPort`**
  (int). Matches the wire log (5‑byte RPC, one int). [sic: "Dungoen" is the game's own spelling.]
- **`ClientGetDungoenRemainingEntrance`** (s2c reply) — params: **`CanOpen?`** (bool), **`Remaining`** (int) =
  the remaining-entrance counter the UI shows + whether the enter button is enabled.
Group/clan likely add a pool/queue (`ServerGroupDungeonPoolReg`) + the clan socket guild-boss events; those were
not in this window's traffic and are Phase 7 to confirm.

## 4. Main-world zone → cooked .umap (DA_WorldMap `MapPackageName`, authoritative)
| Zone | Name | Cooked .umap (build-17 live) | Note |
|---|---|---|---|
| 1000/1002 | Protean Kingdom | `L_ProteanKingdomNew` | recording; `L_ProteanKingdom` = legacy |
| 2000 | Lunaskar Kingdom | `L_LunaskarKingdomNew` | live dev loaded `L_LunaskarKingdom` (legacy) |
| 3000 | Haddar Highlands | `L_HaddarLighlandsNew` | `L_HaddarLighlands` = legacy |
| 3500 | Arden Valley | `L_ArdenValley` (+ `L_65LVLMap`) | |
| 4000 | Hagard Castle | `L_HagardCastleNew` | `L_HagardCastle` = legacy |
| 5000 | Narungard | `L_Narungard` | |
| 6000 | Death Valley | `L_IsleOfConquest_Revize` | |
| 7000 | Dorion | `L_Dorion` | recording; `L_DorionNewYear` = event skin |
| 19000 | Narun Tower | `L_NarunTower` (+ `L_NarunTowerKat1..20_P` floors) | |

Event/arena levels with a `DA_WorldMap` but server-driven zones (no fixed gate port here): `L_CrystalFortress`,
`L_InfernoTemple`, `L_BloodValley`, `L_CastleDefenceWar`, `L_8v8Arena`, `L_MountRace`, `L_DeathMatch`,
`L_MageTournement`, `L_SnowBall`, `L_SevenFold`, `L_DeathValleyClassic`, `L_SoloDungeon`, `L_ClanDungeon`.

### .umap with no zone matched (flagged candidates)
`L_BaseSahne` (boot/base scene), `L_CharacterSelect` + `_Lunaskar`/`_Protean` (char select), `L_PortalMap`,
`L_JailIsland` (exile), `L_TeleportWait` (loading room), `L_DorionNewYear` / `L_LunaskarKingdomNew_NewYear` /
`L_ProteanKingdomNew_NewYear` (event skins). None is a plausible Land-of-Despair alias (all have clear other
roles), which reinforces: **Despair's level is not in this client PAK under any .umap name.**

---
Rows (G-P4 zone/level + Phase-7 dungeon flow): DT_DungeonInfoDB fully tabled (9 dungeons × category ×
difficulty × level-range × cooked .umap); enter/remaining RPC shapes exact; difficulty is an enum, not a port;
Land of Despair + Dragon's Lair levels unresolved (no cooked .umap → official enter-packet capture). Evidence:
live DT_DungeonInfoDB + EDungeonDifficulty/Type + Server_RegisterIntoDungeonMap/Get...RemainingEntrance props
 + DA_WorldMap MapPackageName + build17-filelist + 2026-12-22 recording. Game data only; no player
data, no network addresses, no keys.
