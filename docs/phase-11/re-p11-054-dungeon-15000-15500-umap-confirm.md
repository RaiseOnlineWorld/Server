# P11-054 — Dungeon 15000 Land of Despair + 15500 Dragon's Lair: no cooked `.umap` (confirm)

**Row (was P9-340):** The level of dungeons 15000 Land of Despair and 15500 Dragon's Lair: the
17.0.0 client paks reportedly hold **no cooked `.umap`** for either (only the shared landscape
assets `Bdv_MapV001_sharedassets` and `4MiniDungeon_Final_sharedassets`); the server names the
level at entry, so only an official entry settles the path. Confirm via the filelist, mark
**partly**.

**Build:** build-17 (17.0.x). **Method:** static — `exports/build17-filelist.txt` grep +
`DT_DungeonInfoDB` (editor names) + prior RE (`re-p9-dungeon-window-zone-level.md`,
`re-t29-z1-z2-zones.md`). Game data only.

## Filelist confirmation (the 17.0.0/17 client PAK)

`DT_DungeonInfoDB` gives the two editor names: 15000 Land of Despair =
`DungeonMapEditorName Bdv_MapV001`; 15500 Dragon's Lair = `Dungeon_Final`.

Grepping the authoritative build-17 filelist:
- **No `.umap` named `Bdv_MapV001`** anywhere. The only `Bdv_MapV001` content is the landscape
  layer folder `Content/Maps/LandscapeLayerSharedAssets/Bdv_MapV001_sharedassets/` (LayerInfo
  `.uasset` only). (`Bdv` geometry also sits inside Dorion as a World-Partition cell —
  `Content/Maps/Dorion/L_Dorion/_Generated_/…BDVLK…umap` — i.e. Bdv was authored as a Dorion
  valley, not cooked standalone.)
- **No `.umap` named `Dungeon_Final`** anywhere. The only match is the landscape folder
  `Content/Maps/4MiniDungeon_Final_sharedassets/` (LayerInfo `.uasset` only).
- The only generic host `.umap` that ship are **`Content/Maps/L_SoloDungeon.umap`** and
  **`Content/Maps/ClanDungeon/L_ClanDungeon.umap`** (plus the 7 dungeons that *do* cook their
  own level: Svaland, Darkness Cavern, Arachne's Den, Abandoners Cave, Kaleb, Clan Boss,
  Titan's Arena).

So the premise is confirmed: **neither Land of Despair (`Bdv_MapV001`) nor Dragon's Lair
(`Dungeon_Final`) has a cooked `.umap` in the client PAK — only shared landscape assets.**

## Why, and what loads

There is no client/DB zone-port→map table (`ZONE_BONUS` has only rate columns, no map; no
other table binds a port to a level); the port→level binding is **server-hardcoded**, and the
server can only send a map the client ships. Art reuse is already proven (Arachne's Den reuses
`land_of_despair_*` icons while loading its own `L_LavaDungeon`). So the two load an existing
shipped host map:
- **15000 Land of Despair (Solo)** → strongest candidate `L_SoloDungeon` (the only Solo
  dungeon with no dedicated map; generic solo-instance level, `DA_WorldMap_SoloDungeon`, no
  DungeonInfoDB title of its own). Our server runs it on `L_SoloDungeon` (K316, content 0550).
- **15500 Dragon's Lair (Group)** → a shared group/"mini-dungeon" host (`Dungeon_Final`'s
  landscape = `4MiniDungeon_Final_sharedassets`); no dedicated cooked map, so it reuses a
  shipped level — candidate `L_ClanDungeon`/`L_SoloDungeon`-class host (lower confidence).
  Our server runs it on `L_ClanDungeon`.

## Verdict

**partly.** The absence of a cooked `.umap` for both 15000 (`Bdv_MapV001`) and 15500
(`Dungeon_Final`) is **confirmed from the filelist** (only `*_sharedassets` landscape). The
exact `/Game/Maps/...` package the server actually serves at entry **names the level only at
enter time (server `ServerTravel`/enter packet)** — our guessed hosts (15000→`L_SoloDungeon`
high confidence, 15500→`L_ClanDungeon` lower) can be settled only by an official entry packet.
**needs recording:** the entry `ServerTravel` URL for each.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
