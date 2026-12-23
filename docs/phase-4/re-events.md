
## 7-01 (K219-2) — zone numbers PROVEN from client DataTables (2026-12-22)

Source: decoded `pak_mmo_datatables.jsonl` (CUE4Parse). Two client tables carry authoritative zone numbers; the event/PvP arenas do not appear in any client table (their numbers live in the cooked `L_*.umap` ZoneInfo actor / server tables).

### DT_TeleportGateInfoDB (`.../DataTables/Zone/`) — `LevelNumber` = zone number (the "gate table")
| Gate `Name` | LevelNumber | Lv | notes |
|---|---|---|---|
| ProteanKingdom | **1000** | 25+ | human capital (Lazar) |
| LunaskarKingdom | **2000** | 25+ | orc capital (Luna) |
| Haddar | **3000** | 59+ | Matta elemental lands |
| Hagard | **4000** | 59+ | Matta elemental lands |
| ArdenValley | **3500** | 50-65 | PvP&PvE |
| Narungard | **5000** | 1+ | desert, gateway to Narun Tower |
| DeathValley | **6000** | 50+ | faction PvP&PvE |
| Dorion | **7000** | 1+ | neutral start/trade |
| DarkValleyWAR | **17000** | 50+ | faction-war event |
| NarunDungeons | **19000** | 1+ | Narun Tower (matches 7-27) |
| Greenmore / SienaVillage / TarronCamp / MoonwindVillage / Haddar/HagardGates / DarkValley / DarkValley2 / DorionSwamp / Elenia/Vurton/EdinVillage / DorionCastle / Human/OrcCamp | **0** | — | sub-areas of a parent zone: no own zone number (share the parent's) |

**Resolves the peer's L_HagardCastle conflict:** the gate table says **Hagard = 4000** and **Haddar = 3000** — two adjacent, similarly-named regions. So "3000 by its own ZoneInfo" for L_HagardCastle is the Haddar number bleeding in; the authoritative teleport/quest-giver number for Hagard is **4000**. (The level's own ZoneInfo actor value still wants a cooked-umap read to say which of 3000/4000 it stamps — see below.)

### DT_DungeonInfoDB (`.../DataTables/Dungeon/`) — `ZoneMainPort` = zone number
| Row | ZoneMainPort | Map (editor) | Title |
|---|---|---|---|
| 1 | **15000** | Bdv_MapV001 | Land of Despair |
| 2 | **15500** | Dungeon_Final | Dragon's Lair (7-01 confirmed) |
| 3 | **17000** | Swamp_Dungeon | Darkness Cavern |
| 4 | **8000** | clan_boss | Clan Boss |
| 5 | **9000** | Kaleb_Dungeon | Kaleb's Dungeon |
| 6 | **8500** | Svaland | Svaland |
| 4_0 | **2500** | L_ClanBoss_5v5 | Titan's Arena |
| 1_0 | **16500** | L_LavaDungeon | Arachne's Den (dungeon key, 7-06) |
| 1_1 | **17500** | L_AbondenersCaveDungeon | Abandoners Cave (dungeon key, 7-06) |

### Collisions (from client data)
- **17000 is shared**: Darkness Cavern (dungeon, Swamp_Dungeon, DT_DungeonInfoDB row 3) AND DarkValleyWAR (gate). Two distinct levels carry 17000 → the live one depends on which is instanced (a dungeon vs an event room); one zone number maps to many rooms/channels (RoomID+EEVTRoomType), confirmed earlier. Needs a capture to say which is live in a given session.
- **3000**: Haddar (gate) — and L_HagardCastle's own ZoneInfo is reported (peer) to also stamp 3000; the gate/quest-givers use 4000 for Hagard. Needs the cooked-umap ZoneInfo read to confirm the stamp.
- **6000**: DeathValley (gate). No other client-table claimant found.
- **18000**: not present in any client DataTable → a cooked-level/server value only.

### Still needs the cooked L_*.umap ZoneInfo actor (not in client DataTables)
L_BloodValley, L_MageTournement, L_CastleDefenceWar, L_ClanDungeon, L_CrystalFortress (8v8 "Crystal Fortress War" per DT_EventCalender), L_InfernoTemple, L_MountRace, L_8v8Arena, L_SoloDungeon — these event/PvP arenas have no zone number in any client table; DT_EventCalender gives only their schedule/level-range/points (e.g. Blood Valley 1500 pts / 10k BP entry; Crystal Fortress War 8v8 50 pts; Inferno Temple 79-85; Mount Race). Their zone numbers must be read from each level's placed ZoneInfo actor (cooked `.umap`) or captured.

### 7-01 remainder — the one-shot resolver for the event-arena zones
The event/PvP arena zone numbers are NOT in any client DataTable and NOT a readable literal in the EventRoom BPs (checked `EventRoom_*`); they are stamped by each level's placed **ZoneInfo** actor inside the cooked `L_*.umap` (e.g. `L_BloodValley.umap` is 57 MB binary — needs a CUE4Parse actor-property pass, not a grep). SDK confirms `struct ZoneInfo : TableRowBase { ... int32 m_nZoneNumber @0x14 }` and a runtime **`AllZoneInfoArray` (TArray<ZoneInfo>) @0xC90** plus `CurrentZoneNumber @0x5770`. **Definitive path: one live read of `AllZoneInfoArray` while in-world lists every zone's `m_nZoneNumber` in one shot** — resolving BloodValley/MageTournement/CastleDefenceWar/ClanDungeon/CrystalFortress/InfernoTemple/MountRace/8v8Arena/SoloDungeon and the 3000/6000/17000/18000 collisions definitively. Added as a live-list item. (Alternative: CUE4Parse each `L_*.umap` for the ZoneInfo actor's `m_nZoneNumber`.)
