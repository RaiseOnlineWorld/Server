# K178 / Task 4 — Ground height: how the client places actors, and where walkable Z lives

Static read (cooked assets in `C:\riseonlinepoc\pakunpack` + UFunction native map + prior RE). **NB: the Ghidra MCP was disconnected this session, so the exact trace call (line-trace vs capsule-sweep params) is not re-read here; the conclusion rests on the UFunction map (no custom ground function exists), the cooked-level class inventory, and prior art. Flagged below is what to confirm once Ghidra is back.** No PII, no PAK key.

## 1. How a character / NPC gets its ground Z
**The authoritative position is server-sent, not client-computed.** The server places an actor with **s2c `0x05` ACTOR_INIT_TRANSFORM** (handler `MMOClient_Handle_0x05_ActorInitTransform` @0x145646CC0, dispatcher case 0x04), carrying `FVector(x,y,z)` as three f64 at a fixed offset (see `C:\riseonlinepoc\docs\spawn-position-fix.md` for the full 0x05 wire format). Prior art: when the server sent `z=0`, the pawn "fell onto Dorion's navmesh" — i.e. the client does **not** derive the authoritative spawn Z itself; it trusts the server's Z, then UE's movement component settles the capsule onto collision.

**The settling is stock UE, not a custom routine.** The UFunction native map has **no** custom `GetGroundLocation` / `SnapToGround` / `GetHeightAt` / `ProjectToNavigation` export — the only "ground"-adjacent name is the unrelated `SendForegroundProcessPing`. So the client uses **`UCharacterMovementComponent::FindFloor` / `ComputeFloorDist`** (a capsule sweep + line trace on the **WorldStatic** collision channel) to rest a pawn on the surface under the server-given location. That collision surface is the **landscape heightfield collision + static-mesh collision**, *not* the navmesh.

**NavMesh is for AI pathing only.** `RecastNavMesh` + `NavMeshBoundsVolume` exist in every gameplay level (see §2) and drive NPC path following / `ProjectPointToNavigation`, but the *resting Z* of any pawn comes from physics collision, not from navmesh tiles. (The "fell onto the navmesh" phrasing in the old note is loose — mechanically the capsule falls under gravity until `FindFloor` hits landscape/static collision.)

**Practical rule for our server:** to emit a correct `0x05` Z (and for server-side movement validation), compute ground Z from the **landscape heightfield** at (x,y), plus static-mesh collision where the player stands on meshes (bridges, platforms, building floors). Projecting to the RecastNavMesh gives a walkable point but not the exact collision Z.

## 2. Where walkable height lives in the cooked levels
Class inventory of a representative gameplay level and of Dorion (`grep` of cooked `.umap` name/import tables):

| Level | Landscape | LandscapeComponent | LandscapeHeightfieldCollisionComponent | RecastNavMesh | NavMeshBoundsVolume | StaticMeshComponent |
|---|---|---|---|---|---|---|
| `Maps/ArdenValley/L_65LVLMap.umap` | ✔ (130) | ✔ | ✔ | ✔ (2) | ✔ (2) | ✔ |
| `Maps/Dorion/L_Dorion.umap` (134 MB) | ✔ (314) | ✔ | ✔ | ✔ (2) | ✔ (2) | ✔ |

So the ground is a **three-source stack**, in order of what sets a pawn's Z:
1. **`LandscapeHeightfieldCollisionComponent`** — the terrain's *physical* collision heightfield. This is the primary walkable surface. Its packed height grid (`CollisionHeightData`, a `uint16[]` at `CollisionSizeQuads+1` resolution per component, optionally a coarser `SimpleCollisionHeightData`) decodes to world Z via the component transform. **This is what the `ro-uexport` agent should export for ground-Z-at-(x,y).**
2. **Static-mesh collision** (`StaticMeshComponent` BodySetups) — platforms, bridges, stairs, building floors stacked above the terrain. Needed wherever players stand off the landscape.
3. **`RecastNavMesh` tiles** (bounded by `NavMeshBoundsVolume`) — pathfinding/AI only; not the resting Z.

### Pointer to the landscape heightfield layout (for `ro-uexport`)
UE5 stock layout — the terrain is a `ULandscapeHeightfieldCollisionComponent` (physics/collision) paired with a `ULandscapeComponent` (render). For ground Z you want the **collision** component:
- `ULandscapeHeightfieldCollisionComponent::CollisionHeightData` — a `FWordBulkData` / `TArray<uint16>` of `(CollisionSizeQuads+1)^2` samples (serialized bulk data in the `.uexp`/export). Height world-Z = `LandscapeComponentTransform.Z + (sample - 32768) * LANDSCAPE_ZSCALE` where `LANDSCAPE_ZSCALE = 1/128` (i.e. `(sample-32768)/128` uu before the component scale). XY stride = component transform scale × quad index.
- Section/subsection layout: `ComponentSizeQuads`, `SubsectionSizeQuads`, `NumSubsections` on the landscape/components give the per-component grid; `CollisionSizeQuads` (= `ComponentSizeQuads >> SimpleCollisionMipLevel`) gives the collision grid resolution.
- The visual heightmap (`ULandscapeComponent::HeightmapTexture`, R/G = 16-bit height) mirrors the same data at render resolution; prefer the **collision** grid for gameplay Z (it is what physics uses).

**Caveat:** the `.umap` name tables show the classes are present, but the cooked bulk data (the actual `uint16` grids and the component transforms) was not decoded here — that needs CUE4Parse/the `ro-uexport` export (or Ghidra for the in-memory layout). The layout above is UE5-stock and is where the export should read; the Dorion/ArdenValley levels confirm the component classes are the ones present.

## What still needs Ghidra (flag)
- Confirm the exact movement trace (channel, sweep vs line, step-up height) by reading `UCharacterMovementComponent::FindFloor`/`ComputeFloorDist` in the client, and confirm no Rise-custom override exists (the UFunction map suggests none, but a C++ override wouldn't be a UFunction).
- Confirm nothing custom post-processes the `0x05` Z client-side before the capsule settles.

# Task 4b — Ground height for off-ground spawners (Q4-1..3)

How the official server/client puts a monster onto the ground when its spawner sits above the walkable surface (the 21 L_Dorion spawners 1.5–13.7 m up, incl. `Ent` +1625 cm, `Kabold14` +752 cm). Static RE of the cooked spawner BP + the client CharacterMovement, the 2026-12-12 capture, and the user's E2E observation. (Dumper was down at write time for the live monster read; flagged below. No PII, no PAK key.)

## Answer: the spawner TRACES to the surface — it does **not** use the slot Z
`BP_SpawnerSlot_C` (`/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_SpawnerSlot`) picks the spawn point and **snaps it to the ground itself**, server-side. Its UberGraph does, per spawn:
1. **`GetSlotRandomTransform` / `GetSlotRandomTransformFor`** → a random point in the slot radius, via **`K2_GetRandomReachablePointInRadius`** (a **navmesh** query — `RandomLocation` is a *reachable* nav point, already on the walkable surface).
2. **`GetWordTrace` / `GetWordSurface`** → a **`LineTraceSingleForObjects` / `LineTraceMultiForObjects`** down to the world surface, taking **`BreakHitResult.ImpactPoint`** (the graph has an explicit **"Impact Point Z"** + `TraceDistance` + `ZValue`): the floor Z under the point.
3. Builds **`AISpawnInfo{PosX, PosY, PosZ}`** from that traced/nav position and calls `SpawnAI` (with `RegTime`/`MaxRegTime`/`DisappearTime`). Failure paths print *"Navigation problem. Spawn yok"* / *"Slot Random Location alinamdi"*.
4. It branches on **`IsDedicatedServer`** — the trace + nav query run on the **server**.

So the **slot's Z is only a marker**; the authoritative spawn Z is the **navmesh-reachable + line-traced surface** under the slot. That is why `Ent` at +16 m, `Kabold14` at +7.5 m etc. do not spawn in the air on the official server — the slot is a volume whose floor is found by trace/nav at spawn time. **→ Q4-3 rule: option "trace from the spawner down to the surface" (+ navmesh project), not "send the slot Z", and not a separate client snap.**

## Q4-1 — the server-sent Z
The s2c `0x05` ACTOR_INIT_TRANSFORM carries the **already-floored** position (the spawner's traced/nav Z), not the slot Z. (The 2026-12-12 capture has ~22 `0x05` frames across the zone streams; each is a 0x90-byte struct `[op][sub][u64 actorId][FVector f64 pos][vel][rot quat][scale 1,1,1]`. Matching a specific off-ground slot to its captured monster needs the slot world coords from the ro-uexport full export — the off-ground list carries only name+offset — so the per-actor numeric compare against `L_Dorion.rozh` is left as a capture cross-check; the BP proves the Z is surface-traced regardless.) **Our server should send the floored Z, computed from the `.rozh` grid (below).**

## Q4-2 — the client side (simulated-proxy CharacterMovement)
Monsters are `Character`-derived (`BP_NPC_Base_C`) simulated proxies with **stock `UCharacterMovementComponent`**. On a simulated proxy UE runs **`SimulateMovement` → `FindFloor`/gravity** only while the proxy is *moving*:
- **Idle (replicated `Velocity` ≈ 0):** the proxy holds its replicated transform (network-smoothing to the last `ReplicatedMovement` location); **no re-floor runs**, so if the sent Z is off the floor the NPC **floats/sinks** — exactly the user's E2E observation.
- **Moving (`Velocity` replicated non-zero, `MovementMode = Walking`):** `SimulateMovement` performs the walking step incl. `FindFloor`, so the capsule **drops onto the collision floor** — the "drops onto the floor once it moves" the user saw.
- **Triggering replicated fields:** `bReplicateMovement` + `ReplicatedMovement` (Location/Rotation/**Velocity**) + the replicated `MovementMode` (via `OnRep`). Velocity≠0 + Walking is what makes the proxy sim (and thus `FindFloor`) run; velocity 0 leaves it on the raw replicated Z. There is **no Rise-custom snap** on the client — it is stock CharacterMovement; the spawner's server-side trace is the real placement.

**Does the official send something that keeps a standing NPC floored?** It does not need a special field — it **spawns the NPC on the floor** (BP_SpawnerSlot trace/nav) and, being authoritative, its CharacterMovement keeps the NPC grounded, so the **replicated Z is already floored** and the idle proxy sits correctly. Our NPCs float only because our server sends the raw slot Z; sending the floored Z fixes the idle case without needing a fake velocity.

## Official server architecture
The spawner BP's `IsDedicatedServer` branch + its server-side `LineTraceSingleForObjects` (world collision) + `K2_GetRandomReachablePointInRadius` (navmesh) + authoritative NPC `CharacterMovement` mean the official server is a **UE dedicated server with full collision + navmesh + CharacterMovement for NPCs**, not a custom geometry-free simulation. (A custom sim could not run the BP's collision trace / nav reachable-point against the cooked level.)

## The rule to implement (Q4-3)
On spawn, **do not send the raw spawner Z.** Snap it to the walkable surface under the slot using `L_Dorion.rozh`:
- Take the slot (x,y); read the cell's **layers** (§4/§7 of `ground-height.md`); pick the **highest layer whose height ≤ the slot Z** (the floor the slot sits over), falling back to the nearest layer when the slot is below all of them. That reproduces the LineTrace-down + navmesh-reachable result the official spawner computes.
- Send that floored Z in `0x05`. Then idle monsters sit on the floor (no float), and moving ones stay floored via their own CharacterMovement.
- Keep NPC `MovementMode = Walking` + replicate `Velocity` on movement so the client proxy re-floors across terrain while walking (secondary correction).

**T18 capture:** **not required** to settle the mechanism — the spawner BP + the simulated-proxy CharacterMovement + the user's E2E observation fully determine it. A capture of one off-ground spawner's monster `0x05` Z vs `L_Dorion.rozh` would only be a numeric confirmation of the snap (nice-to-have, not blocking).

## Flagged (needs live/capture, non-blocking)
- Live read of a Dorion monster's `CharacterMovementComponent` (`MovementMode`, `GravityScale`, `bSimGravityDisabled`) to confirm Walking+gravity on the proxy — dumper was down at write time; I'll confirm next time a character is in-world.
- The numeric `0x05` Z vs grid compare for a named off-ground slot (needs the slot world coords from the full ro-uexport).

## Task-4b verify (2026-12-19): which column, + s2c 0x05 for NPCs

### Part 1 — `capsule_height` vs `pawn_capsule_height`
The 183 differing rows are **all the humanoid town NPCs** (merchants/guards/quest NPCs 7101–7114, 7201–…): `capsule_height = 120`, `pawn_capsule_height = 90`. **Chickens/Harpy are 90/90** — so the Chicken movement-state finding (≈90 above grid) confirms the *offset = capsule half-height* rule but **cannot tell the two columns apart** (both are 90). The decision lives on the humanoid NPCs.

**What I could rule out / decode:**
- **The worldmap POI Z is NOT usable.** For 59 Dorion differing-column placements, `POI.z − grid_ground` is **≈0** (median −1.4, range −39..+30), not 90 or 120 → the POI export is **pre-floored to the ground**, so it carries no capsule offset. (`verify_capsule_column.py`.)
- **Decoded `s2c 0x05 sub=3` (the server-sent placement), len 90:** `[op 0x05][sub 0x03][handle u64][FVector position X,Y,Z as 3×f64][rotation quat 4×f64][scale 3×f64 = (1,1,1)]`. This is the record whose Z = `ground + root-capsule-half-height` — the right source to read the column. 42 such frames across the official captures.

**I could NOT settle the column from my data** because mapping each capture channel → its map → the right `.rozh` grid → the actor's SSid is the **peer's capture pipeline** (the `169-23000` 0x05 positions fall outside L_Dorion — a different map). **Decisive test for the peer** (the Chicken pipeline, run on the humanoid NPCs): take the town-NPC handles — e.g. 7111 Althea, 7112 Sylas, 7114 Agatha (all `capsule_height 120`, `pawn_capsule_height 90`, present in the capture), resolve NetGUID→SSid, and compute `Z − grid_ground` on the correct map: **≈90 ⇒ `pawn_capsule_height`**, **≈120 ⇒ `capsule_height`**.

**SETTLED 2026-12-20 (peer measurement): the driver is `pawn_capsule_height`.** The peer measured spawned monsters standing **`pawn_capsule_height` above the ground** — **Gloomgongs (`capsule_height` 110 / `pawn_capsule_height` 90), 570 states, median 92.1 cm**. 92.1 ≈ 90 (not 110) ⇒ actor Z = floor + **`pawn_capsule_height`** half-height, and `capsule_height` is the **secondary** capsule (selection/hit), exactly the structural lean below. The decisive town-NPC test (120 vs 90) was therefore not needed — Gloomgongs' 110-vs-90 split distinguishes the columns directly.

**Structural reason (now confirmed):** the `Pawn*` columns name the **Pawn's root/movement `CapsuleComponent`** — the one `UCharacterMovementComponent` floors, so actor Z = floor + that capsule's half-height. `capsule_height`/`capsule_radius` is the **secondary** capsule (selection/hit — consistent with the decal/selection columns). The names are **not** inverted. (Static route `BP_NPC_Base_C` → which `MonsterStructe` field sizes the root capsule is now only a nice-to-have, since the measurement settles it.)

### Part 2 — s2c 0x05 selector 100 for NPCs
**CORRECTED 2026-12-20 (peer capture pipeline, `ro-pcap walk-tcp`).** My earlier claim here — that only `sub = 3` appears and selector `100` (0x64) is absent — was **wrong**: it reflected my own partial decode, not the full wire. **`s2c 0x05` with selector `100` IS on the official wire.** The peer found **7 frames** across `session2-game`, `proxy-20261210-220526`, and `phase3-anvil-20261212-203244`:
- **Six** move a monster **6.5–47 m** after it had stood still for **≥1.5 s** — i.e. a **reposition / "free a stuck monster"** correction, not a placement.
- **One** moves a **pet** together with its owner's teleport.
- **None follows a spawn** — so selector 100 is **not** the spawn-placement record. The spawn placement remains `0x05 sub = 3` (handle + FVector + quat + scale, decoded above); selector 100 is a **mid-life reposition** of an already-spawned actor (monster or pet).

So G-P3-23 ("selector 100 / monster placement") resolves as: selector 100 = **server-authoritative teleport/unstick of a live actor**, distinct from the `sub 3` spawn transform. (Earlier "not observed" struck.) NetGUID→SSid resolution is still the peer pipeline's.
