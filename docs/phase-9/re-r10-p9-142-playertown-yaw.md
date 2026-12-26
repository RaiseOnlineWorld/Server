# R10 / P9-142 — root yaw of each PlayerTown_C in L_IsleOfConquest_Revize (DeathValley) — DONE (2026-12-25)

**Question:** the root yaw of each `PlayerTown_C` in `L_IsleOfConquest_Revize` (DeathValley).
**Answer (12 actors, root `CollisionCapsule` `RelativeRotation.Yaw`):**

| PlayerTown_C | Nation | root Yaw (deg) |
|---|---|---|
| `CzHumanGate`  | ELMORAD | **-101.197** |
| `CzHumanGate2` | ELMORAD | **-105.012** |
| `CzKarusTown`  | KARUS | **90.236** |
| `CzKarusTown2` | KARUS | **129.948** |
| `EdinVillageTown_0` | — | **0** (no RelativeRotation → default) |
| `EdinVillageTown_1` | — | **0** (default) |
| `EdinVillageTown_2` | — | **0** (default) |
| `EdinVillageTown_3` | — | **0** (default) |
| `TarronCamp_0` | — | **0** (default) |
| `TarronCamp_1` | — | **0** (default) |
| `TarronCamp_2` | — | **0** (default) |
| `TarronCamp_3` | — | **0** (default) |

Only the four nation gate/town points carry a non-zero placement yaw (they face the
battlefield lanes); the four Edin villages and four Tarron camps have no `RelativeRotation`
on their root component, i.e. default **Yaw 0**. Each PlayerTown_C also carries `Nation`
(ELMORAD / KARUS for the Cz gates/towns), `TownNation`, `LevelNumber 6000` and a
`RandomRadius` (~2454 uu for CzHumanGate) spawn-scatter radius.

**Method:** cue4parse export of `L_IsleOfConquest_Revize.umap`; each `PlayerTown_C`'s root
`CollisionCapsule.RelativeRotation.Yaw` (default 0 when absent). No player data, no
addresses, no keys.

---
(Original partial note retained below for context.)

## (superseded) Status note

## The 12 PlayerTown_C actors (from the cooked L_IsleOfConquest_Revize export)

`cue4parse export` of `Maps/DeathValley/L_IsleOfConquest_Revize.umap` (228 exports) contains
exactly **12 `PlayerTown_C`** actors — the nation-war battlefield's spawn/town points:

- `CzHumanGate`, `CzHumanGate2` — the Human-side gates.
- `CzKarusTown`, `CzKarusTown2` — the Karus-side towns.
- `EdinVillageTown_0`, `_1`, `_2`, `_3` — the four Edin village towns.
- `TarronCamp_0`, `_1`, `_2`, `_3` — the four Tarron camps.

(So the layout is 2 Human gates + 2 Karus towns + 4 Edin villages + 4 Tarron camps = 12
capture/spawn points for the Isle-of-Conquest / DeathValley war.)

## Why the yaws are not in this doc yet

- The level is World-Partition and the cooked export is ~172 MB; each parse attempt rewrites
  that file. The shared temp volume dropped from ~27 GB to ~12 GB during the session (the
  build queue consuming it), so further 172 MB exports risk truncation and the peer's build
  jobs — I stopped to protect the shared disk.
- Each `PlayerTown_C` actor's transform lives on its `RootComponent` (a SceneComponent export)
  as `RelativeRotation`; my by-index / by-name resolver returned none (the RootComponent ref
  form in this export differs), so the yaw values didn't come out. A correct parse needs the
  level re-exported with disk headroom, resolving each actor's RootComponent export and
  reading `RelativeRotation.Yaw` (default 0 when the property is omitted).

## How to finish it

Either: (a) re-export `L_IsleOfConquest_Revize` when the temp volume is back above ~25 GB and
resolve each `PlayerTown_C.RootComponent` → `RelativeRotation.Yaw`; or (b) read the yaws live
from the 12 `PlayerTown_C` instances while a character is in DeathValley during an active
Isle-of-Conquest war (the actors are level-placed with static transforms). The actor set and
roles above are firm; only the 12 numeric yaws remain.

**Method:** cue4parse export of `L_IsleOfConquest_Revize` (actor enumeration); yaw extraction
deferred under the disk constraint. No player data, no addresses, no keys.
