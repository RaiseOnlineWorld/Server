# P9-013 — CastleDefenceWar placed actors + door/lever pairing (asset export, 2026-12-26)

Supplements the cited P9-013 answer (2026-12-24) with the offline `.umap` export (P9-469 tooling) of
`Maps/CastleDefenceWar/L_CastleDefenceWar.umap`. The map is non-WP, so all actors are inline (13,447 objects
exported).

## The gameplay actors (placed, confirmed)
- **1× `BP_CastleDefenseWarCrystal_C_1`** — the crystal.
- **4× `BP_CastleDefenseWarInteractableDoor_C_1..4`** — each with `MeshDoorLeft` / `MeshDoorRight`, an `Open`
  state, and a **`Lever`** object reference to the lever that opens it.
- **4× `BP_CastleDefenseWarInteractableDoorLever_C_1..4`** — the levers.
- plus `GateActor_Child*` gate pieces.

## What opens each door (the Lever reference on each door instance)
- `Door_1` ← `Lever_3`
- `Door_2` ← `Lever_1`
- `Door_3` ← `Lever_2`
- `Door_4` ← `Lever_4`

So each interactable door is opened by its paired lever (the pairing above is the map's wiring, not 1:1 by
index). The door's `Open` bool is the state the lever flips.

## What the export does NOT give (stays with the BP classes / the cited answer)
Crystal/door health, the lever interaction call, the two time windows, every way in, and the skill-area
check are logic in the BP *classes* (`BP_CastleDefenseWarCrystal_C`, `...InteractableDoorLever_C`), not in
the map instance — the `.umap` only carries placement + per-instance overrides + the `Lever` wiring above.
Those remain as answered in the 2026-12-24 P9-013 pass; this doc only adds the export-confirmed actor set and
the door→lever pairing.
