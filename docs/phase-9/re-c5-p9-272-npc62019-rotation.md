# C-5 / P9-272 — rotation of NPC 62019 (Ayaz Ata) in L_Dorion (2026-12-25)

**Question:** rotation of NPC 62019's placement in L_Dorion. **Answer: NPC 62019 is "Ayaz
Ata", a seasonal (New Year) event NPC that is NOT statically level-placed in the client — it
is server-spawned behind the `DL_DorionNewYear` data layer (inactive now). The only static
client rotation for it is the MonsterInfoDb mesh orientation `Yaw 270` (Pitch 0 / Roll 0);
its world-facing is server-spawn config, not client data.** No player data.

## What 62019 is

MonsterInfoDb row `id 62019`: `name "Ayaz Ata"` (the Turkic "Father Frost"/Santa Christmas
NPC), `class /Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C`,
`meshRotation {Pitch 0, Roll 0, Yaw 270}`, `meshLocation {0,0,-97}`, `nation Other`.

The `meshRotation Yaw 270` is the **mesh's base orientation offset** (how the skeletal mesh
sits on the actor), not where the actor faces in the world.

## Why there is no static placement rotation in the client

- The seasonal content for Dorion lives in the **`L_DorionNewYear.umap`** sublevel, gated by
  the **`DL_DorionNewYear` data layer**. Exporting that sublevel's 1094 objects shows only
  New Year **decorations** (500 StaticMeshActors) and ambient critters (`NewYear_Puppy_C` ×11,
  `BP_NewYear_Geyik_C` reindeer ×8, `BP_NewYear_Kertenkele_C` ×6), snow Niagara and an
  ambient sound — **no `BP_NPC_Base_C` / Ayaz Ata actor** (all 25 skeletal actors are the
  critters). So Ayaz Ata is not placed in the event sublevel.
- L_Dorion has no `__ExternalActors__` NPC-placement files for it either.
- Confirmed by the live game: with the event off, the server sends no Ayaz Ata actor (the
  `DL_DorionNewYear` data layer is not activated — see `re-gp523-worlddatalayers-replication.md`;
  `RepEffectiveActiveDataLayerNames` does not include it), so no live instance exists to read.

⇒ Ayaz Ata is **spawned by the server** when the New Year event / its data layer is active,
and the server supplies its spawn transform then. The client holds the NPC's *type* data
(MonsterInfoDb 62019, mesh Yaw 270) but **not** a world-placement rotation.

## Answer for the server

If the server must place Ayaz Ata on activating the DL_DorionNewYear data layer, the client
has no baked rotation to match — the server owns the spawn yaw. The only client-side
orientation constant is the mesh's `Yaw 270` base offset, which applies on top of whatever
actor yaw the server sets. There is no client-static "placement rotation in L_Dorion" to
recover for C-5; it is server-spawn configuration.

**Method:** MonsterInfoDb (`monster-info.jsonl`, id 62019) + cue4parse export of
`L_DorionNewYear.umap` (no NPC actor) + filelist (no Dorion external actors) + live world
read (no Ayaz Ata instance, event data layer inactive). No player data, no addresses, no keys.
