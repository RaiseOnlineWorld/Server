# P9-078 / P9-087 — fishing / special-skill area shape + size (2026-12-25)

G-P3-34 / G-P4-110. The row asked for the shape of the "special skill area" and the size of a fishing area,
settled by the bounds of `FishAreaSplineBox`. Resolved statically from the cooked asset
(`MMO/MMOObje/FishSystem/FishAreaSplineBox`, cue4parse export). No player data.

## The area is a spline-swept box, not a radius
`FishAreaSplineBox` is a Blueprint with a **SplineComponent + a box collision + a StaticMesh** swept along the
spline. Export of the asset defaults:
- **Box half-extent = (X 50, Y 50, Z 50) uu** (the only non-zero `BoxExtent`; the rest are 0). In UE units
  (1 uu = 1 cm) that is a **100×100×100 cm (1 m³) probe box** per spline segment.
- **No default spline points** (`Position` count = 0, no `bClosedLoop`): the spline is **drawn per placement in
  each level**, so the overall area shape/length is **level-instance data**, not a constant in the asset.
- Component: a `StaticMesh` (the visual `M_FishArea` strip) swept along the spline.

⇒ **Shape (P9-078):** the fishing / special-skill area is a **box swept along a designer-placed spline** — a
ribbon/corridor following the spline, **not a circle/radius**. "Inside the area" is therefore a **point-in-
swept-box** (or point-vs-spline-mesh overlap) test, exactly as the row's K140 note expects the server to do
("engine's overlap with the spline mesh").
⇒ **Size (P9-087):** the cross-section is the **50 uu (0.5 m) half-extent** box (1 m wide/tall); the **length is
per-spot** = the spline the designer drew in that level (not a single global number). So there is **no single
"fishing area radius"**; the measurable constant is the **50 uu half-extent** probe, and each spot's extent is
its level spline. A byte-exact per-spot area would need that level's spline points (level export), but the
server-side overlap only needs the 50 uu box + the spline — both of which this asset + the level provide.

---
Rows: P9-078 (skill/fish area shape = spline-swept box, point-in-swept-box test, not radial) + P9-087 (size =
50 uu / 0.5 m half-extent box cross-section; length is the per-instance level spline, no global radius).
Evidence: `FishAreaSplineBox` cooked-asset export (BoxExtent (50,50,50), no default spline points, StaticMesh
component; build-17 cue4parse). Game data only; no player data, no network addresses, no keys.
