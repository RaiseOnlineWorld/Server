# Ground height of the maps: research (Phase 4 Task 4a, K178, K182)

Status: research done before the exporter was written; section 6 holds the measurements of the first export;
section 7 is the fixed format.
The format and the command are specified in `docs/tools/ro-uexport.md` section 10.

## 1. Problem

The server takes an NPC's Z from its spawn point or its target, so monsters float above or sink into the
ground when they spawn inside a radius, wander, chase or walk home (E2E-A re-run, K178). The server needs the
ground height under any (X, Y) of a level. Full navigation (pathing, walls, line of sight) stays in Phase 8
(K178); this task exports heights only.

## 2. Where the ground lives in the cooked levels

All findings are from the client build 2026-12-04, read with CUE4Parse 1.2.2 through `ro-uexport`'s pinned
provider (research probes, not committed).

### 2a. Level layout

- The 65 `.umap` packages under `RiseOnline/Content/Maps/` are self-contained persistent levels. `UWorld.StreamingLevels`
  is empty (checked on L_Dorion); there is no World Partition (no `_Generated_` cell packages, no external actors).
  The landscape, the navmesh and the static meshes of a level are exports of its own package.
- Every level of `content.zone_map` (34 levels) and every level the spawns use (29, all in zone_map) is one of them.

### 2b. Landscape (heightfield)

- 30 of the 34 zone levels have one or two `Landscape` actors (`ALandscape`), with 4 to 1040 `LandscapeComponent`s each.
  There are no `LandscapeStreamingProxy` actors.
- Each `LandscapeComponent` stores `SectionBaseX/Y` (its offset in landscape quads), `ComponentSizeQuads`
  (15, 63, 126, 127, 254 or 255), `SubsectionSizeQuads`, `NumSubsections` (1 or 2), `HeightmapScaleBias`
  and `HeightmapTexture`, a `Texture2D` export of the same level package.
- The heightmap textures are `PF_B8G8R8A8`, but their mips carry no bulk data: the cooked heights are stored by
  a `LandscapeTextureStorageProviderFactory` (UE 5.4+ compressed landscape texture storage, delta-compressed mips,
  inline payload). CUE4Parse decodes it: `ULandscapeComponent.GetHeightmap()` returns the texture with mip 0
  filled (64 x 64 x 4 = 16384 bytes for a 63-quad component).
- A texel's height is `h = R << 8 | G` (16 bit); the landscape-local height is `(h - 32768) / 128`
  (UE `LANDSCAPE_ZSCALE`), and the world height `Z = loc.Z + local * scale.Z` with the landscape actor's root
  transform. A component vertex (x, y), 0..ComponentSizeQuads, is at world
  `loc.XY + scale.XY * (SectionBase + (x, y))`. With two subsections the texture holds 2 x 2 blocks of
  `SubsectionSizeQuads + 1` vertices (the shared edge duplicated).
- Landscape actor transforms: scale X/Y is 100 cm per quad on most levels, 96.68 (L_ArdenValley), 100.48
  (L_65LVLMap, L_DeathValleyClassic) and 73.02 (one landscape of L_SevenFold); scale Z is 100 everywhere
  except L_BloodValley and L_HagardCastle (99.999 / 100.009). One landscape is rotated: L_ArdenValley's (pitch -1.03,
  yaw 0.003, roll -0.15 degrees); the export applies the full rotation.
- The collision the client stands on (`LandscapeHeightfieldCollisionComponent`) is built from the same
  heights: `CollisionSizeQuads` equals `ComponentSizeQuads` and `CollisionScale` is 1, so collision mip 0 = render
  mip 0. CUE4Parse does not decode the cooked Chaos heightfield itself; the heightmap texture is the readable
  copy of the same data.
- Not used: landscape holes (visibility layer). A hole (a cave mouth) would read as ground.

### 2c. Navmesh

- 33 of the 34 zone levels have one `RecastNavMesh` actor with cooked tiles (L_JailIsland has none); four
  zone levels have a navmesh and no landscape at all: L_AbondenersCaveDungeon, L_InfernoTemple,
  L_LavaDungeon and L_NarunTower.
- CUE4Parse decodes every Detour tile (`DetourMeshTile`: header, vertices, polygons, detail meshes, detail
  vertices, detail triangles). The navmesh version is `NAVMESHVER_TILEVERT_ENCODING`: vertices and detail
  vertices are stored relative to the tile's `BMin` (checked: tile (155, 3) of L_Dorion has
  `BMin.X = 155 * 988` and vertices in 0..988).
- Recast space is Y-up: UE `(X, Y, Z) = (-r.x, -r.z, r.y)`.
- Agent parameters (`DetourNavMeshParams`): tile 988 cm, `WalkableHeight` 144 cm, `WalkableRadius` 35 cm,
  `WalkableClimb` 35 cm; the BV quantisation factors 1/38 and 1/19 give the cell sizes of the low and default
  resolutions (38 and 19 cm). Vertex heights are multiples of 10 cm (the cell height).
- Polygon areas come from the actor's `SupportedAreas` (`NavArea_Null` = 0, `NavArea_Default` = 63, game
  areas `PlayerArea_C`, `SpawnArea_C` ...). The navmesh covers walkable static meshes (town floors, bridges,
  castle walls, dungeon floors) as well as walkable landscape.

### 2d. Static meshes

- Town floors, stairs, bridges and dungeons are `StaticMeshActor`s (2969 in L_Dorion) with `BodySetup`
  collision. Their cooked collision (Chaos convex and triangle meshes) is not decoded by CUE4Parse 1.2.2, and
  rasterising every mesh would re-implement the client's physics. The navmesh already is the walkable
  surface of those meshes, built by the engine from the same collision, so the meshes are not read directly.

### 2e. What the client uses

- RE peer note `docs/phase-4/re-ground-height.md` (static read): the client computes no ground Z of its own;
  the server's s2c 0x05 position is trusted and stock `UCharacterMovementComponent::FindFloor` settles the
  capsule on WorldStatic collision (landscape heightfield collision plus static mesh collision); the navmesh is
  for pathing only. The note points at `LandscapeHeightfieldCollisionComponent.CollisionHeightData`. In the
  cooked levels that array is not serialized (editor data); the cooked component carries the Chaos heightfield,
  which CUE4Parse does not decode, and its export shows `CollisionSizeQuads` = `ComponentSizeQuads` and
  `CollisionScale` 1, so the collision heights are the render heightmap's mip 0, the source read here.
- Characters and NPCs are `ACharacter`s with a `CharacterMovementComponent` (`NPC_C` uses
  `NativeCharacterMovementComponent`); UE's `FindFloor` sweeps the capsule against the collision world
  (landscape heightfield plus static mesh collision). The SDK dump lists `FindFloorResult CurrentFloor` and
  `WalkableFloorZ`; the function bodies are not part of the dump. The server's NPC Z is replicated as sent
  (the floating monsters show the client does not snap them), so the server must send ground heights.
- HDKO (inspiration only, K40) bakes `.mapgrid` files in the UE editor: one navmesh projection per cell,
  a single layer, ground in decimetres, the landscape as absolute floor and a step gate for stacked geometry
  (HDKO `docs/mapgrid-format.md`). The editor route is not open to us (only cooked paks), but the
  same two sources are readable from the cooked levels.

## 3. Choice of source

Both sources are used, per grid cell:

| Source | Strength | Weakness |
|---|---|---|
| Landscape heights | exact copy of the terrain collision (16-bit, 1/128 quad-height units) | knows no town floor, bridge, castle or dungeon mesh; missing on 4 zone levels |
| Navmesh detail triangles | the walkable surface of meshes and terrain; the only source on 4 dungeon levels | approximate (10 cm cell height plus detail-mesh error); missing where the agent cannot walk |

Known gap: where the client stands on static mesh collision (town floors, bridges, building interiors), the
export has the navmesh surface over that mesh, not the mesh collision itself. The navmesh is generated from
that collision, so it lies within the navmesh's vertical error of it (section 6), but it is a stand-in.

A cell keeps every distinct walkable surface as a **layer** (section 4); the landscape gives the exact height
where the navmesh lies on it, the navmesh gives the floors above it. One single height per cell (HDKO v1)
would either sink monsters into town and castle floors (landscape only) or lose the exact terrain (navmesh
only), and it cannot represent bridges.

## 4. Layer rule

For each cell the samples at the cell centre are collected: one height per landscape actor covering the
centre (UE's quad triangulation, section 10 of the tool doc) and one per navmesh detail triangle covering it
(ground polygons; off-mesh connections and `NavArea_Null` polygons are skipped). Sorted ascending, samples
whose gap is at most the navmesh's `WalkableClimb` (35 cm, the agent's step height) form one layer: Recast itself
treats a height change within one step as one walkable surface and a larger one as a ledge onto another
surface (a platform, a floor, a bridge). The merge chains (each sample against the one below it), so one layer can
span more than one step where a slope or a stair under the cell climbs step by step; only a gap no step bridges
separates two layers. The layer's height is its landscape sample when it has one (the exact
terrain collision; the navmesh lies 0 to 30 cm above it, section 6), else its highest navmesh sample.

A first export merged within `WalkableHeight` (144 cm): on L_Dorion it folded about 8,000 platform cells 1.0 to
1.4 m above the terrain into the terrain layer (the 100-140 buckets of `navMinusLandscapeCm`), which would pull an
NPC standing on such a platform into it. The step height keeps those platforms as their own layers.

## 5. Size

See section 6.

## 6. Measurements of the first export

Build 2026-12-04, CUE4Parse 1.2.2, the 65 level packages under `RiseOnline/Content/Maps/`.

### 6a. Coverage

- 37 levels have ground data: all 34 `content.zone_map` levels and three NarunTower sublevels (Kat7, Kat13, Kat14,
  which have their own landscape). 28 levels have neither a landscape nor a navmesh (the character-select
  levels, `Start`, `L_BaseSahne`, `L_PortalMap`, `L_TeleportWait`, the four `PLA_CrystalMine_*` and the other 17 NarunTower
  sublevels); the manifest lists them with `"file": null`.
- `landscapeEdgeMismatches` is 0 on every level: neighbouring components agree on every shared border vertex, a
  check that the texel layout, the subsections and the texel offsets are decoded right.
- Span headroom: L_CrystalFortress spans 62,260 of the 65,535 cm a file holds (3,275 cm left), the most of all
  levels. Its `base_z` (-38,121 cm) comes from 337 layers at -381 to -374 m in X -17,400 .. -9,000, Y 9,200 .. 13,800:
  22 navmesh tiles of one flat `NavArea_Default` polygon each (tiles (9..17, -10..-14), height range 10 to 190 cm
  per tile), a flat walkable plane about 340 m under the fortress, outside the landscape. No placed actor of the
  level export (spawners, start points, gates, regions) lies below -200 m, and no root scene component of the
  package does. It is walkable navmesh, so it is kept (the exporter does not judge reachability); whether it is a
  kill plane or an unused floor is open. If a client patch pushes a level past 65,535 cm, the export stops on that
  level (section 7b) and the format needs a decision.
- L_JailIsland has no navmesh (landscape only, `mergeDistance` 0); L_AbondenersCaveDungeon, L_InfernoTemple,
  L_LavaDungeon and L_NarunTower have no landscape (navmesh only).

### 6b. Navmesh against landscape

L_Dorion, 100 cm cells (the 200 cm grid samples the same surfaces): in the 936,257 layers that hold a landscape and a navmesh sample, the navmesh lies
-40 to +40 cm from the landscape, 70 % of it in 0 to +20 cm and 87 % in 0 to +30 cm (10 cm buckets, key = lower bound: -40: 2,155, -30: 8,512, -20: 19,449,
-10: 49,090, 0: 329,344, +10: 329,742, +20: 157,130, +30: 40,824, +40: 11). Recast rounds the walkable surface up
to its 10 cm cell height, so the navmesh sits on or just above the terrain; the landscape is the exact collision
and is taken where both meet. Before the step-height rule (section 4) the same level showed about 8,000 cells
1.0 to 1.4 m above the terrain (platforms, stairs, floors), now kept as their own layers.

### 6c. Dorion spawn points

The 337 spawn actors of L_Dorion in the snapshot's level export (323 `BP_SpawnerSlot_C`, 2 `bossSpawner_C`,
12 `bossPoint_C`; the root component locations `content.spawn_point` and `spawn_point_location` are imported
from) against the committed 200 cm grid (K185):

- every point lies inside the grid and over a cell with ground;
- the ground is picked with the rule of section 7c (step = `mergeDistance`, 35 cm). Z minus that ground: median
  +0.2 cm, quartiles -2.0 / +6.6 cm, 5th / 95th percentile -24 / +176 cm, extremes -135 and +1625 cm (the boss
  spawner `Ent`). With the nearest layer instead of the rule, the numbers barely change (median +0.2, quartiles
  -1.9 / +6.8 cm), and the 100 cm grid gave nearly the same (median +0.1, quartiles -1.2 / +2.7 cm).

The tolerance a cell-centre sample allows is derived from the cell size: a point is at most half a cell diagonal
(`cellSize / sqrt 2`, 141 cm at 200 cm) from the centre where the layer was sampled, so the ground under it can
differ from the sample by that distance times the local gradient (the largest step to the layer the same rule picks
in the 8 neighbouring cells, over the centre distance), plus 0.5 cm rounding, plus the navmesh cell height
(`navmeshCellHeight`, 10 cm, read from the tiles) when the picked layer has no landscape sample. 262 of the 337
points lie within it. The other 75 are pinned by name, offset and layer source in
`tools/ro-uexport/tests/RoUexport.FullTests/dorion-off-ground-spawns.txt` (any change of the grid or of the level fails
the full test). 74 of the 75 stand on a landscape layer, so the navmesh's own error does not explain them:

- 22 points 1.5 to 16 m above the ground (21 over landscape, 1 over a navmesh floor): `Ent` 1625, `Wraith` 1292,
  `Kabold14` 752, `bossPoint10_29` 423, `Ragabound11` 363, `bossPoint4_11` 278, `Manki21` 235, `Manki18` 233,
  `Kabold13` 232, `bossPoint_2` 232, `bossPoint9_26` 226, `GnollShaman9` 226, `bossPoint6_17` 201, `Manki22` 193,
  `bossPoint5_14` 190, `bossPoint2_5` 182, `bossPoint3_8` 180, `Ragabound10` 175, `Slythertooth9` 158, `bossPoint11_32` 157,
  `Kabold15` 156, `Manki24` 154 (cm);
- 30 points 10 cm to 1.5 m above the ground: slots set a little into the air;
- 17 points more than 10 cm under the ground (the lowest `Turtle111`, 135 cm under), and 6 within 10 cm of it
  (`Glimmerwing11`, `Kabold3`, `Lepicorn17`, `Lepicorn18`, `Manki16`, `Rabbitus110`): slots set slightly into or
  above flat terrain, where the derived tolerance is little more than the 0.5 cm rounding.
**Settled by the RE peer (`docs/phase-4/re-ground-height.md`, Q4-1..3):** the offsets above the ground are expected. The slot Z is
only a marker. `BP_SpawnerSlot_C` picks a navmesh-reachable point in the slot radius and line-traces it to the
surface, so the official spawn Z is the floored Z, and s2c 0x05 carries that Z. For the slots under the ground,
the rule's fallback (the nearest layer) lifts the monster onto the terrain; what the official trace does from below the
surface is not read. The rule for Task 4b: snap the spawn
Z with the rule of section 7c (the highest layer at or below the slot Z plus one step), and send the floored Z.

### 6d. Size and cell size (K185)

| Cell | Files | Total | Largest (L_HagardCastleNew) |
|---|---|---|---|
| 100 cm | 37 + manifest | 79.2 MB | 21.9 MB |
| **200 cm (committed)** | 37 + manifest | 23.6 MB | 6.3 MB |

The `.rozh` payload is already DEFLATE-compressed, so git does not shrink it further. 100 cm was over the 50 MB the
task allows without a decision (Task 4 step 3); the user chose **200 cm cells in plain git** (K185). The default
cell size of the exporter is 200 cm. The landscape's own resolution is about 100 cm, so a 200 cm cell halves the
detail on rough ground; the Dorion spawn comparison above barely changes.

Per level (100 cm / 200 cm, MB): L_HagardCastleNew 21.86 / 6.30, L_HagardCastle 5.53 / 1.58,
L_LunaskarKingdomNew 5.33 / 1.59, L_Dorion 5.29 / 1.58, L_HaddarLighlands 4.81 / 1.38, L_ProteanKingdomNew 4.70 / 1.37,
L_LunaskarKingdom 3.80 / 1.15, L_ProteanKingdom 3.47 / 1.06, L_ArdenValley 3.12 / 0.91, L_IsleOfConquest_Revize
2.80 / 0.89, L_65LVLMap 2.70 / 0.84, L_JailIsland 2.19 / 0.75, L_DeathValleyClassic 2.02 / 0.66, L_BloodValley
1.61 / 0.45, the other 23 levels under 1 MB each at 100 cm.
### 6e. Run cost

One export takes about 5 minutes after the 1-minute pinning. L_NarunTower's navmesh spans 1,602 x 1,511 m (tower
floors placed far apart), so its 200 cm grid has 61 million cells (two arrays of 4 bytes per cell while it is
built, about 0.5 GB; 242 million and 2 GB at 100 cm); the file is 0.1 MB because almost every cell is empty.

## 7. Format (fixed; Task 4b reads it)

Output folder: `data/zones/<build>/` (K182), with one `.rozh` file per level that has ground data and one
`manifest.json`. The file of a level is its package path below `RiseOnline/Content/Maps/` with `.rozh` instead of
`.umap`: `/Game/Maps/Dorion/L_Dorion` -> `data/zones/2026-12-04/Dorion/L_Dorion.rozh`.

### 7a. Coordinates

UE world space of the level, centimetres, Z up (the space of `content.spawn_point.position_*`). Cell
`(gx, gy)`, `0 <= gx < width`, `0 <= gy < height`, covers
`[origin_x + gx * cell_size, origin_x + (gx + 1) * cell_size) x [origin_y + gy * cell_size, ...)`; its ground is
sampled at the cell centre. The cell of a point is `gx = floor((x - origin_x) / cell_size)`,
`gy = floor((y - origin_y) / cell_size)`; outside `0..width` / `0..height` there is no ground data.
`origin_x` and `origin_y` are whole multiples of `cell_size`. Cells are stored row-major: `index = gy * width + gx`.

### 7b. `.rozh` file (version 1), little-endian

| Offset | Size | Field | Type | Meaning |
|---|---|---|---|---|
| 0 | 4 | `magic` | bytes | `ROZH` |
| 4 | 2 | `version` | u16 | 1 |
| 6 | 2 | `flags` | u16 | bit 0 = payload is raw DEFLATE (RFC 1951); always 1 in version 1; other bits 0 |
| 8 | 8 | `origin_x` | f64 | world X of the corner of cell (0, 0), cm |
| 16 | 8 | `origin_y` | f64 | world Y of the corner of cell (0, 0), cm |
| 24 | 4 | `cell_size` | f32 | cell edge, cm |
| 28 | 4 | `width` | u32 | cells along X |
| 32 | 4 | `height` | u32 | cells along Y |
| 36 | 4 | `base_z` | i32 | lowest layer height of the file, whole cm |
| 40 | 4 | `layer_total` | u32 | number of layer heights in the payload |
| 44 | 4 | `payload_length` | u32 | uncompressed payload bytes = `width * height + 2 * layer_total` |
| 48 | 4 | `compressed_length` | u32 | bytes after the header; the file is exactly `52 + compressed_length` bytes |
| 52 | n | payload | | raw DEFLATE of the payload below |

Payload (after inflating):

1. `counts`: `width * height` bytes, the number of ground layers of each cell (0 = no ground known), row-major.
2. `heights`: `layer_total` u16 values. The layers of cell 0 come first, then those of cell 1 and so on, each
   cell's layers in ascending order. Value `i` is stored as the **difference to value `i - 1`** modulo 2^16
   (value `-1` counts as 0): decode with a wrapping u16 running sum `v_i = v_(i-1) + d_i`. The layer height is
   `base_z + v_i` whole centimetres (so one file spans at most 65535 cm; the exporter refuses more).

A reader checks, before it allocates anything (R-PROTO-7):

- the magic, the version and the flags;
- `origin_x`, `origin_y` finite; `cell_size` finite and > 0;
- `width >= 1` and `height >= 1`;
- `width * height` and `width * height + 2 * layer_total`, computed in checked u64 arithmetic, the second equal to
  `payload_length`;
- the file is exactly `52 + compressed_length` bytes;
- `payload_length` at most 1032 times `compressed_length` (the largest DEFLATE expansion, RFC 1951) and at most the
  reader's largest buffer;
- `base_z + 65535` fits in i32;

then that the payload inflates to exactly `payload_length` bytes and that the counts add up to `layer_total`. A
lookup with a non-finite X or Y finds no cell. Any failure means "no ground data for this level", never a panic.
`ZoneHeightFile.Decode`, `LayeredGrid.CellOf` and `LayeredGrid.TryPick` are the C# reference of these checks and of
the rule in section 7c.

**Span.** One file holds at most 65,535 cm between its lowest and highest layer. The exporter refuses a level
that spans more: the export stops with an error, and no file is written with clipped heights. The span of every
level of build 2026-12-04 is in the manifest (`maxZ - baseZ`, key `spanCm`). The tightest one is L_CrystalFortress
(section 6a).
### 7c. Layers and how to read them

A layer is one walkable surface over the cell centre (section 4): the terrain, a town floor, a bridge, a
dungeon floor. Two layers of one cell are more than the navmesh's `WalkableClimb` apart (35 cm for build
2026-12-04, `mergeDistance` in the manifest). The ground under a position with a known Z is picked with **two rules**.

**Placement** (the own point of a spawn slot, a GM's spawn, a skill's placement):

1. the highest layer at or below `Z + mergeDistance` (a surface the position stands on, or can step up onto
   within one step height);
2. when no layer is that low, the layer nearest to `Z`; on a tie, the lower layer.

**Movement** (every step of a wander, walk, chase, flee or walk home; Task 4b fix round 1): the layer nearest to the
Z of the walking body's feet; on a tie, the lower layer. The placement rule is wrong for a step. Where the terrain rises more than
`mergeDistance` between two cells and a deeper layer lies below, the highest layer within one step is the deeper one, and
the body falls to it. Simulated on the Dorion grid, 82 of 12,920 walks fell more than 1 m that way; one fell 179 m on a rise of
44 cm. With the nearest layer no walk left its surface while a nearer one existed.

**A spawn and a respawn use both** (Task 4b fix round 2). A spot drawn in a slot's radius keeps the slot's Z, which says nothing about
the surface at the spot: on a slope over a deeper layer the placement rule at the spot falls to that layer, as it did for
a step. So the ground of the slot's own point (for a boss point with locations, of the drawn location) is picked with the
placement rule from the slot's Z, and the spot takes the layer nearest to **that ground**. If the slot's own point has no
ground data, the slot's Z is that height. A spot without ground data stands at that height.

A cell with no layer has no ground data (keep the current Z). With `mergeDistance` 0 (a level without navmesh)
rule 1 is "at or below Z". The RE peer's spawner finding (section 6c) is rule 1: the official spawner floors its
point on the surface under the slot. Heights are rounded to whole cm (midpoint away from zero).

### 7d. `manifest.json`

One JSON document (UTF-8 without BOM, LF, indent 1, keys in ordinal order at every depth):

| Key | Meaning |
|---|---|
| `format` | `"rozh"` |
| `version` | the `.rozh` version, 1 |
| `tool` | `"ro-uexport"` |
| `build` | client build, `2026-12-04` |
| `cue4parse` | CUE4Parse package version used |
| `cellSize` | cell size of the export, cm |
| `totalBytes` | sum of the `.rozh` file sizes |
| `levels` | one object per level package under `RiseOnline/Content/Maps/`, in ordinal package order |

Per level:

| Key | Meaning |
|---|---|
| `level` | the level path as `content.zone_map.level_path` (`/Game/Maps/Dorion/L_Dorion`) |
| `file` | the `.rozh` path relative to the manifest, or `null` when the level has no ground data |
| `reason` | only when `file` is null: why (`"no landscape and no navmesh"`) |
| `cellSize`, `originX`, `originY`, `width`, `height` | the header values |
| `bounds` | `{minX, minY, maxX, maxY}`: the grid's world rectangle, `origin` to `origin + size * cellSize` |
| `baseZ`, `layers` | header `base_z` and `layer_total` |
| `cellsWithGround`, `maxLayersPerCell` | cells with at least one layer; the largest layer count of a cell |
| `mergeDistance` | the layer merge distance, cm (the navmesh `WalkableClimb`; 0 without a navmesh); also the step of the rule in section 7c |
| `navmeshCellHeight` | the navmesh cell height, cm, read from the tiles (greatest common divisor of the polygon vertex height offsets); `null` without a navmesh |
| `spanCm` | highest minus lowest layer height of the file, cm (at most 65,535) |
| `landscapeActors`, `landscapeComponents`, `landscapeSamples`, `landscapeEdgeMismatches` | landscape inputs; the last counts component border vertices that differ (decode check, 0 expected) |
| `navmeshTiles`, `navmeshTriangles`, `navmeshSamples` | navmesh inputs |
| `layersWithLandscapeAndNavmesh`, `layersLandscapeOnly`, `layersNavmeshOnly` | layers by source |
| `navMinusLandscapeCm` | histogram (10 cm buckets, key = bucket floor) of the navmesh height minus the landscape height in layers holding both |
| `bytes`, `sha256` | size and SHA-256 of the `.rozh` file |
| `payloadSha256` | SHA-256 of the uncompressed payload (unchanged if only the compressor changes) |
| `sourceSha256` | SHA-256 of the level package bytes the file was built from |

## 8. The server side (Task 4b)

- **Reader.** `ro_content::ground` reads the folder through `manifest.json` (format `rozh`, version 1, the server's
  build) with every check of section 7b (`rozh::decode`; the raw DEFLATE through stock zlib, `ro_zlib::inflate_raw_with_limit`;
  the reader's largest payload is 256 MiB). A refused file leaves its level without ground data and is logged at boot
  (`ground grid refused`). The counts are kept in tiles of 8 x 8 cells, only the tiles with a layer (L_NarunTower's 61
  million cells are 99.85 % empty). The server reads `<zones_dir>/<client_build>/` (config `zones_dir`, default
  `data/zones`).
- **Boot check (K306, P9-311).** After the load the boot names every level a zone loads that holds start points (town,
  revive or gate arrival points) but has no loaded grid (`GroundGrids::player_levels_without_ground`): players would land
  there at their points' height. **Production refuses to boot** (`BootError::GroundMissing`, naming the levels: a missing or
  refused grid, a wrong `zones_dir` or a manifest of another build); **development** logs each level at `error` and goes
  on, as with an incomplete import, since a development machine may run a build whose grids were not exported yet. All
  190 `PlayerTown_C` points of build 2026-12-17 lie in levels with a grid (section 9a), so that build passes. A content
  given to the boot (the tests) keeps its own grids and is not checked.
- **Rules.** `nav::GroundHeight::ground_at` applies the placement rule of section 7c (a slot's own point, a GM's spawn, a
  skill's placement), `step_at` the movement rule (wander, chase, flee, the walk home, and the way from a slot's own point to
  the spot drawn for a spawn or a respawn); `ro_game::instance::ground` calls them. Both take the height of the **feet**: the slot's Z, the body's own feet, or, when a warp puts a monster in another
  unit's place, the surface that unit stands on. A player's own moves are never corrected; the positions the server
  chooses for a player follow section 9 (K306).
- **Location above the layer.** A unit's location is its capsule's centre: the surface plus its half height. A spawned
  NPC's is its template's **`pawn_capsule_height`**, measured on the official capture of 2026-12-12 (walking 0x02/0x02
  states, location minus the highest layer at or below it):

  | Monsters | `capsule_height` / `pawn_capsule_height` | States (bodies) | Median above the grid |
  |---|---|---|---|
  | Gloomgong 70009, L_HaddarLighlands | **110 / 90** | 570 (10) | **92.1 cm** |
  | Cunning Harpie, Ogre, Tyrant, same level | 90 / 90 | 12,100 (30) | 92.1 cm each |
  | 12 kinds of L_LunaskarKingdom | 90 / 90 | 7,382 (120) | 90.9 to 93.1 cm |

  Mountain Harpie (90 / 90, 21,352 states) is not in the table: half of its states are on one flat floor whose layer reads 52 cm
  while the bodies stand at a constant 165 cm, 113.5 cm above it. No other kind was captured there. The floor probably lies about 21 cm above
  the terrain, less than `mergeDistance`, so the export merged the two and kept the terrain's height (section 4); our
  monsters stand about 21 cm too low on such floors.

  All three Gloomgong slots of that level spawn 70009. `capsule_height` would put them near 112 cm. The 2 cm left over
  are about the height UE's walking movement keeps a capsule above its floor; the server does not add them. Two limits:
  no captured monster has a `pawn_capsule_height` other than 90, so a constant 90 would fit as well; and **town NPCs placed in the level
  are different**: their cooked root capsule is `capsule_height` (389 of the 391 placed `NPC_C` whose columns differ, Althea
  7111 with 120). The server never moves those, so only a humanoid spawned as a monster (a GM's spawn) is open.
- **A player** stands 95 cm above its surface: the median of 375 walking states of the 2026-12-04 capture over the Dorion
  grid is 94.9 cm. It is used when a monster and a player change places, for a GM's spawn at the GM's own spot and, since
  K306, for every position the server chooses for a player (section 9; `ro_content::ground::PLAYER_HALF_HEIGHT_CM`).
- **Without ground data** a placed body's feet are at the slot's Z, so its location is the half height above it, as on a grid.
- **Wire.** The open's spawn location and the 0x02/0x02 states carry the location. A moving NPC's state carries `MOVE_Walking` and
  its velocity, so the client's proxy runs `FindFloor` while it moves (Q4-2).
- **s2c 0x05 selector 100** is not sent. It is on the wire of the official server, but not at a spawn
  (`docs/phase-4/residual-triage.md`, G-P3-23).

## 9. Where the server puts a player (K306)

K306 (1), the user, 2026-12-24: "zemin yüksekliklerini maplerden çekelim, özellikle town atınca havada kalma falan olmasın"
(take the ground heights from the maps, so that a town return never leaves a character floating). Before it every
server-chosen player position kept the height of its point (a town point's marker 38 to 799 cm above the ground, a GM's
number, a dash at the caster's height), and the client fell from there or stood in the air.

### 9a. Measurements on the 2026-12-17 grids (client 17.0.0)

Read independently of the server (a Python reader of the `.rozh` files and of the `PlayerTown_C` actors of
`data/builds/2026-12-17/data/levels/level-actors.jsonl`, the root `CapsuleComponent`'s `RelativeLocation` and the actor's
`RandomRadius`):

- The server loads `<zones_dir>/<client_build>/`, and the manifest must name the build (section 8): a server on build
  2026-12-17 reads `data/zones/2026-12-17`, the renewed maps (Dorion, Lunaskar, Protean and the others) included; the
  2026-12-04 folder is refused for it. The Karus castle town point of L_Dorion (`LunaskarCastleTown1`, -103610.45,
  -2891.39, -56.87, radius 1880.25) is unchanged; its terrain reads -289 cm (two layers there: the deep floor at -19,632 and
  the terrain).
- **190 `PlayerTown_C` points**, every one in a level with a grid. 185 have ground under their own centre; by the placement
  rule from the point's own Z they lie **-4 to 799 cm above** that ground (median 224 cm; the marker is a capsule of half height
  92 x 1.456 = 134 cm, placed by hand). A feet height (Z less 95 cm) would miss the floor of the lowest ones
  (`L_Narungard PlayerTown_2` 38 cm, `L_IsleOfConquest_Revize TarronCamp_3` -4 cm), so the point's own Z is the reference
  of the placement rule.
- **5 points have no ground**: `TarronCamp_0` and `TarronCamp_1` of L_IsleOfConquest_Revize (Z 487,300 cm, outside the
  grid) and `CzHumanGate2_3`, `CzKarusTown2_2`, `CzKarusTown_0` of L_SevenFold (the Isle of Conquest coordinates copied into
  another level). They are no destination.
- **Spots in the radius.** A 100 cm lattice over every point's disc (the layer nearest to the point's ground at each
  spot): no spot of any point lies farther than 548 cm from its point's ground, except the **deep floor under the Dorion
  castle towns**: two cells inside each of the four castle town points (`LunaskarCastleTown1`, `_0`, `ProteanCastleTown1`,
  `_1`; e.g. the cells at -104,300, -3,700 and -104,300, -3,100) hold only the layer at -19,632 cm, 193 m below the town.
  8 of the 1,109 lattice spots of the Karus disc fall there. Cells without any layer lie only in L_NarunTower discs (up to
  12 of 317 spots).
- The Lunaskar landings of official session 2 (2036.5 and 2088.4 cm against the point's 2141.7 cm) lie 0.5 to 1 m below
  the point: consistent with a landing 95 cm above terrain at about 1,940 and 1,990 cm (the 2026-12-17 terrain under the
  point reads 1,926 cm; the landing spots' own X/Y were not compared).

### 9b. The rules (`ro_content::ground`, `GroundGrids::player_*`)

A player's location is its capsule's centre, 95 cm above its surface (section 8). Every position the server chooses for a
player goes through one of three rules:

| Rule | Used by | How |
|---|---|---|
| `player_placed(level, at)` | a GM's place (panel, admin API), a GM's zone transfer to a position, a GM's channel move, the check that a town or arrival point has ground | the placement rule of section 7c at `at`'s own height |
| `player_landing(level, center, radius, spot)` | town return, town revive, the skill warp to the resurrection point, a same-zone gate, a zone arrival (gate, GM transfer without a position), a new character's start spot | the point's own ground by the placement rule; at the spot (K122's random spot, its draw unchanged) the layer nearest to that ground, if it lies within `radius` of it; else the point's own ground at the point's centre |
| `player_stepped(level, at, feet, reach)` | a player's forward (`warp_type` 20) and backward (30) skill warp, a dash (type 18 action 5: `Slide`, `Fast as Lightning`), the exit of `Teleporting Portal` (from the caster's feet) | the layer nearest to the feet (the movement rule) within `reach` (the warp's distance, the dash's length, the portal's `Range`) of them |

The radius bound reads the point's area as its `Sphere` component (radius `RandomRadius`, the level export): a layer
farther above or below the point's ground than the radius is not in the town. It drops exactly the deep-floor cells of 9a.

**No ground.** In a level with a grid every rule answers "none" outside the grid or over a cell without a layer, and
nothing is put in the air:

- a town or arrival point without ground is dropped from the points (`TownPoint::on_ground`); a town return left without
  points answers s2c 0x38 reason 12, a gate reason 11 (K126), a revive revives where the player lies, the skill warp is
  refused as without a destination;
- a GM's place, zone transfer to a position or channel move is refused with "no ground at the position";
- a forward or backward warp, a dash and a portal whose exit has no ground are refused before anything is charged (the
  cast's gate 14b);
- a new character's start point without ground makes the class not creatable (a content gap).

In a level without ground data at all (none that holds a town point in build 2026-12-17) every position stays as given.

**Not changed:** the player's own moves and the server's correction to its last accepted position (both the client's
positions), a channel change by the player (it keeps its position), the warp to a friend and the swap (they take a unit's
own location), the login position (the saved one: the client's last position or an arrival grounded when it was chosen),
and the development command `dev_send_position`.

