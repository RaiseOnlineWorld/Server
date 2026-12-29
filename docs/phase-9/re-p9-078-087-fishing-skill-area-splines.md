# P9-078 / P9-087 — the fishing area and the special-skill area are spline-swept volumes (asset, 2026-12-26)

Source: offline CUE4Parse dump of `MMO/MMOObje/FishSystem/FishArea`, `.../FishAreaSplineBox`, and
`MMO/Blueprints/LevelActor/Area/BP_SpecialSkillArea` (build 17.0.1 paks). Resolves two long-standing
"shape/size is open" gaps.

## P9-087 / G-P4-110 — fishing area size
- `FishArea` (the placeable actor) is a `SplineComponent` named **`Spline`** plus spline-mesh geometry that
  references **`FishAreaSplineBox`**.
- `FishAreaSplineBox` is a **unit StaticMesh**: `ExtendedBounds.BoxExtent = (50, 50, 50)`, SphereRadius 83.57
  — i.e. a 100×100×100 UU cube (material `M_FishArea`).
- So the fishing area is NOT a fixed-size asset. It is that unit cube **swept/scaled along the actor's
  `Spline`** at placement. The actual size of any given fishing spot is the spline points + segment scale of
  the **placed `FishArea` actor in that map's `.umap`**, not a constant in the asset. The official server's
  "is the rod inside the area" test is the engine overlap against this spline-swept box; to replicate it our
  server needs the per-map spline/scale, read from the level export of each fishing map (a per-map asset
  export), not a single number.

## P9-078 / G-P3-34 — special skill area shape
- `BP_SpecialSkillArea_C` is built on a `SplineComponent` named **`Spline`** (its SCS root is a
  SceneComponent; the Spline is the shape component), with material `M_SpecialSkillArea`.
- So the special-skill area is likewise a **spline-swept volume**, not a sphere/box of fixed radius. "Inside
  the area" = inside the spline-swept region of the placed actor. The shape is defined by the spline points
  set on the placed `BP_SpecialSkillArea` in the map, so the area-skill rule (K140 U-3) must test against
  that swept polygon/box per placement; the bounds come from the map's actor, not the BP default.

## What remains (per map, asset export)
For a specific fishing spot or skill area, export the placed actor's `Spline` points + per-point scale from
that map's `.umap` (read-only level export). The asset layer is now settled: both are spline-swept unit
meshes, so neither has a single global size/shape — it is placement data. No native code or recording is
needed for the mechanism; only the per-map spline values for exact bounds.
