# P9-469 — CUE4Parse exports .umap placed actors, transforms and splines offline (2026-12-26)

Question (peer): can CUE4Parse export the per-map `.umap` splines and placed actors offline, the way
bp-dump does for `.uasset`? **Yes — proven.**

## What changed
bp-dump matched only `*.uasset`. One-line widening to also accept `*.umap` (rebuilt) is enough; the rest of
the provider recipe is unchanged (`DefaultFileProvider` GAME_UE5_8 + AES + usmap, `LoadPackage().GetExports()`
with `ReadScriptData`).

## Proof — L_CastleDefenceWar.umap
Dumped `Maps/CastleDefenceWar/L_CastleDefenceWar.umap` → **13,447 objects**, including:
- **4,358 `StaticMeshActor`** + 4,397 `StaticMeshComponent`, **63 `SplineComponent`**, 456
  `SplineMeshComponent`, 303 `NavModifierVolume`, 193 `BlockingVolume`, plus triggers, lights, landscape.
- **14,103** transform/geometry fields present (`RelativeLocation` / `RelativeRotation` / `RelativeScale3D`
  / `SplineCurves` / `BoxExtent`).
- The actual gameplay actors with their transforms: `BP_CastleDefenseWarCrystal_C_1`, four
  `BP_CastleDefenseWarInteractableDoorLever_C_*`, four `BP_CastleDefenseWarInteractableDoor_C_*`,
  `GateActor_Child*`, etc.

So a map's placed actors, their world transforms, and SplineComponent curve points all come out offline,
no live client and no Ghidra needed.

## Caveat — World Partition maps
Non-WP maps (dungeons, the war maps) carry every actor inline in the main `.umap` (as above). World
Partition maps (e.g. `Maps/DeathValley/L_IsleOfConquest_Revize`) keep placed actors in One-File-Per-Actor
`_Generated_/*.umap` cell packages; for those, iterate the `_Generated_` cell packages (they match the same
map-path filter) instead of expecting them in the top `.umap`.

## Unblocks (now offline-doable per map)
- **P9-013** CastleDefenceWar crystal / doors / levers placement (actors enumerated above).
- **P9-015** the 2ndBoss / 2ndBoss2 slots — read the dungeon map's placed spawner actors (they are not in
  `EventRoom_Dungeon`; they are map placements).
- **P9-078 / P9-087** exact fishing / special-skill area bounds — read the placed `FishArea` /
  `BP_SpecialSkillArea` actor's `Spline` points + per-point scale in each map.
- **P9-008** `QuestAreaRegion` spline — same, from the quest map's placed region actor.

Each is now a per-map `.umap` export (plus `_Generated_` cells for WP maps), not a native or recording item.
