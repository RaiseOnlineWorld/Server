# Phase-8 T29 Z1/Z2 — zone numbers for Land of Despair + Haddar (2026-12-25)

Static, from the client's authoritative DataTables in the decrypted content (`pak_mmo_datatables.jsonl`,
build-17): `DT_DungeonInfoDB` (dungeon entries) and `DT_TeleportGateInfoDB` (teleport-gate / zone list). No
player data.

## Z1 — "Land of Despair": 15000 or 16000? which level and zone?
`DT_DungeonInfoDB` (struct `DungeonsInfoDT`) row for Land of Despair:
- **`ZoneMainPort = 15000`, `DungeonMapEditorName = Bdv_MapV001`, `DungeonTitle = "Land of Despair"`**
  (images `land_of_despair_*`). So in 17.0.0 the client assigns **zone 15000 the level `Bdv_MapV001`**.
- The full dungeon list (for context): 15000 Bdv_MapV001 "Land of Despair", 15500 Dungeon_Final "Dragon's
  Lair", 17000 Swamp_Dungeon "Darkness Cavern", 16500 L_LavaDungeon "Arachne's Den", 17500
  L_AbondenersCaveDungeon "Abandoners Cave", 8000 clan_boss, 9000 Kaleb_Dungeon, 8500 Svaland, 2500
  L_ClanBoss_5v5 "Titan's Arena", 15500/etc.
- **`16000` does NOT exist** anywhere in `DT_DungeonInfoDB`, `DT_TeleportGateInfoDB`, `pak_mmo_datatables` or
  `pak_mmo_database` — there is no ZoneMainPort/LevelNumber 16000 in the client's authoritative tables.
⇒ **The right number is `15000`**, and it **does** have a level (`Bdv_MapV001`). Our zone list calling 15000
"Land of Despair" with **no level** is the bug — the level is `Bdv_MapV001`. If the world-map UI data titles
"16000" as "Land of Despair", that 16000 is a world-map-label artifact with no backing dungeon/zone entry;
nothing in the gameplay tables uses 16000. (16000 belongs to no level in 17.0.0.)

## Z2 — Haddar landing points: zone 3000 or 4000?
`DT_TeleportGateInfoDB` (teleport-gate / zone list) — the relevant rows:
- **`Haddar`**: `LevelNumber = 3000`, MinLevel 59, MaxLevel 85, TeleportCost 12000 (PvE Lv59+).
- **`Hagard`**: `LevelNumber = 4000` — a **different** region.
- **`HaddarGates`**: `LevelNumber = 0` (the gate/entry sub-point, Lv1+, cost 5000).
Full LevelNumber map: Dorion 7000, ProteanKingdom 1000, LunaskarKingdom 2000, **Haddar 3000**, **Hagard 4000**,
Narungard 5000, DeathValley 6000, ArdenValley 3500, DarkValleyWAR 17000, NarunDungeons 19000; the sub-points
(Greenmore, SienaVillage, TarronCamp, MoonwindVillage, HaddarGates, DarkValley, DorionSwamp, Elenia/Vurton/
Edin, HagardGates, DorionCastle, HumanCamp, OrcCamp) all `LevelNumber = 0`.
⇒ **Haddar is zone `3000`, not 4000.** The value `4000` is **Hagard**, a separate map — our content put the
two Haddar landing points at 4000 because Haddar (3000) was confused with Hagard (4000). The two Haddar points
should be **Haddar = zone 3000** (the main land) and its gate **HaddarGates = 0** (the entry). ⇒ fix: set the
Haddar landing points to zone **3000** (leave 4000 for Hagard); the gate sub-point `HaddarGates` is level 0.
(The exact landing-point coordinates live in the world-map/level actor data; the zone NUMBER they belong to is
3000 per the gate table.)

---
Rows settled: Z1 — "Land of Despair" = zone **15000**, level **Bdv_MapV001** (DT_DungeonInfoDB); 16000 is not a
real zone in 17.0.0 (world-map label only). Z2 — Haddar = zone **3000** (Hagard = 4000 is a different map);
Haddar landing points should be 3000, gate HaddarGates = 0; "both 4000" is a Haddar/Hagard mixup. Evidence:
`DT_DungeonInfoDB` + `DT_TeleportGateInfoDB` (build-17 decrypted content). Game data (zone names/numbers) only;
no player data, no network addresses, no keys.
