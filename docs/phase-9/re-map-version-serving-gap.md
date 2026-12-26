# Finding — our server serves the OLD base maps; the client ships REMAKE "New" maps + data-layer event content (2026-12-25)

Surfaced from C-5 (Ayaz Ata) + G-P5-23 (WorldDataLayers): the emulator is routing clients to
the **old** base maps, while the 17.0.0 client ships **REMAKE "New"** versions of every
kingdom/town plus **data-layer-gated event** content the server never activates. No player data.

## The two map generations in the client (filelist)

| old base map | REMAKE "New" map (+ event variant) |
|---|---|
| `Dorion/L_Dorion` | `Dorion/L_DorionNewYear` (event sublevel, data layer `DL_DorionNewYear`) |
| `LunaskarKingdom/L_LunaskarKingdom` | `REMAKE/LunaskarKingdom/L_LunaskarKingdomNew` (+ `L_LunaskarKingdomNew_NewYear`) |
| `ProteanKingdom/L_ProteanKingdom` | `REMAKE/ProteanKingdom/L_ProteanKingdomNew` (+ `L_ProteanKingdomNew_NewYear`) |
| `HaddarLighlands/L_HaddarLighlands` | `REMAKE/HaddarHagard/L_HaddarLighlandsNew` |
| `HagardCastle/L_HagardCastle` | `REMAKE/HaddarHagard/L_HagardCastleNew` |

The live client this session loaded **`L_LunaskarKingdom`** (the OLD base map) — i.e. the
emulator sent the client to the old generation, not `L_LunaskarKingdomNew`.

## Why it matters (ties C-5 + G-P5-23)

- Seasonal/event content lives in **data-layer sublevels** (e.g. `L_DorionNewYear`, gated by
  **`DL_DorionNewYear`**). The official server activates those via the **`AWorldDataLayers`**
  actor (replicating `RepEffectiveActiveDataLayerNames` — see
  `re-gp523-worlddatalayers-replication.md`). Our server opens no `WorldDataLayers` actor and
  activates no data layer, so **none** of the event content streams.
- NPC 62019 **Ayaz Ata** (C-5) sits in exactly that `DL_DorionNewYear` layer, which is why it
  is absent live and has no client-static placement (`re-c5-p9-272-npc62019-rotation.md`).

## What the server should do

1. **Serve the REMAKE "New" maps** (`L_*New`) as the official server does, not the old base
   `L_*` maps — the client ships and expects the New generation.
2. **Spawn a replicated `AWorldDataLayers`** on the WP persistent level and **activate the
   right data layers** per map/season (e.g. `DL_DorionNewYear` during the New Year event), by
   seeding `RepEffectiveActiveDataLayerNames` / `RepEffectiveLoadedDataLayerNames`. That both
   matches the official client content and makes event NPCs/decorations (Ayaz Ata, New Year
   decor) appear.

Until both are done, players load old-generation towns with no event content, and
event-gated actors (Ayaz Ata, etc.) never spawn.

**Method:** `exports/build17-filelist.txt` map inventory + live world read (`L_LunaskarKingdom`)
+ C-5 / G-P5-23 findings. No player data, no addresses, no keys.
