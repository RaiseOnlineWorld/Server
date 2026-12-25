# Phase-9 P9-102 + P9-078/087 — fishing, live capture (2026-12-25)

Live read of a real fishing spot (FishArea_2 / FishArea_C) and the fishing enums on the running client
(pid 14232, build 3794, our dev server) while the user was fishing. Supersedes the earlier "needs-capture"
settle for both rows. Fish/rod names are game data. No player data.

## P9-102 — the stance and the fish at the bite  ✅ SOLVED
- **Stance** = enum **`PlayerFishingState { WaitPosses=0, WaitFishing=1, FishingWatch=2 }`** (the player's
  fishing pose: wait-to-possess the spot → wait-for-a-bite → watch/reel). The fish's own state is
  **`MMOFishingState { FishWatch=0, FishEscape=1, FishPull=2 }`** (the fish watches the bait, then either
  escapes or is pulled out).
- **The fish at the bite** = an **`MMOFishInfo`** object drawn from the FishArea's per-rod-level drop table.
  Live from FishArea_2:
  - **Level1Drop** (BasicRod): Fishbone, Strombus, HorseMackerel, Mullet, BlueCrab, KingCrab.
  - **Level2Drop**: Seabass, Salmon, Perch, Bonito, Pigfish, Pinfish, RedSnapper.
  - **Level3Drop**: MessageinaBottle, Shrimp, ClownFish, Flounder.
  - Each entry is a `FishDropSetting { FishInfo: MMOFishInfo, DropCount: int }`; `LevelNShuffle = 1` (the list
    is shuffled). Levels 4–6 exist in the struct but are empty at this spot.
  - Rods: `EquipItem` holds 38 `MMOFishEquip` (BasicRodLevel1, MiddleRodLevel2, BigRodLevel3,
    Unique_RodLevel4, Enhanced_*, Legendary_Fishing_RodLevel5_0..8) — the rod level selects which LevelNDrop
    list the bite is drawn from. Bait consumable `UseItem = 650007010`. `MaxPlayerPosses = 100`.
⇒ P9-102: stance = PlayerFishingState (0/1/2); at the bite the client shows an MMOFishInfo fish picked
(shuffled) from the FishArea LevelNDrop list for the equipped rod's level, and the fish's MMOFishingState goes
FishWatch→FishPull (caught) or →FishEscape (lost).

## P9-078 / P9-087 — the FishAreaSplineBox bounds  ✅ SOLVED (mechanism + live config)
The fishing area's water volume is a **spline-swept box**, not an axis-aligned BoxExtent:
- `FishArea_C` has a **`SplineComponent` ("Spline")** plus **3 `SplineMeshComponent`s** that extrude the
  StaticMesh named **`FishAreaSplineBox`** along the spline (`SegmentLength = 1000`, `Scale {X=1,Y=1}`,
  `ForwardAxis = X`). So the "FishAreaSplineBox mesh" is the per-segment box extruded along the spline; the
  area's **size = the spline length × the FishAreaSplineBox cross-section** (1000-uu segments).
- The spline has its control points in `SplineComponent.SplineCurves` (captured as a struct; this spot's
  spline has 2 points — the exact world positions are the two SplineCurves Position points). `FishRegion` =
  the label **"Fish Area (Press F)"**; entry is the `OnAreaBeginOverlap`/`OnAreaEndOverlap` capsule; players in
  the area tracked in `FishAreaOverlepPlayer` / `PossesPlayerArrary` (cap `MaxPlayerPosses = 100`).
- The **special skill area** is the sibling `ESpecialAreaType::SkillArea = 4` (with `SpecialAreaInfo::Special
  SkillCooldown = 5`) — the same spline-area pattern for a skill zone.
⇒ P9-078/087: the fishing area is a spline-extruded `FishAreaSplineBox` (SegmentLength 1000); its exact bounds
are the SplineComponent's control-point positions (per-spot, read live from `SplineCurves`), not a single box
extent. The special skill area is `SpecialAreaType::SkillArea(4)`.

---
Rows ticked: P9-102 (PlayerFishingState stance + MMOFishingState + MMOFishInfo LevelNDrop catalog + rods),
P9-078/087 (FishAreaSplineBox = spline-swept box, SegmentLength 1000, bounds = SplineCurves points;
SkillArea=4). Evidence: live FishArea_2 / FishArea_C read + fishing enums (pid 14232, our dev server). Game
data (fish/rod/mesh names) only; no player data, no network addresses, no keys.
