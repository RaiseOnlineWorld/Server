# G5E-Q2 — Castle-War door replication (CW-DOOR) + holder respawn selection (CW-RESPAWN)

Build 3794 (== 2026-12-23 Ghidra binary == usmap `Ingame_1701`). Both rows resolved
**offline** from: the level-actors export (`L_CastleDefenceWar.umap`), the BP Kismet
bytecode (CUE4Parse `kismet` mode, `provider.ReadScriptData=true`), and the committed
net cache `tools/build-layer/cache-2026-12-23.json`. The live client was not needed; the
one piece that still needs a fresh in-world object dump is called out explicitly below.

---

## CW-DOOR — `BP_CastleDefenseWarInteractableDoor_C`

### DoorStatus type and values — RESOLVED

**`DoorStatus` is a `bool` (BoolProperty), not an enum.** BP default = `false`.
- Source: the actor's serialized value in `L_CastleDefenceWar` is `DoorStatus = False` with
  origin `type-default:.../BP_CastleDefenseWarInteractableDoor_C` (a plain bool class default).

**It is replicated with RepNotify** — the class defines `OnRep_DoorStatus`.
`OnRep_DoorStatus` branches on the bool and drives the gate meshes/lever:
- `DoorStatus == true`  → plays the **`Open`** timeline + Lever **"Ac"** (Aç = *open*)  → **gate OPEN**
- `DoorStatus == false` → plays the **`Close`** timeline + Lever **"Kapa"** (*close*) → **gate CLOSED**

So: **`DoorStatus` — bool; `true` = open, `false` = closed; default `false` (starts closed).**
It is written server-side in `ExecuteUbergraph` (LetBool) and replicated down; clients react in
`OnRep_DoorStatus`. This is the value to give the holder for "gate open/closed".

Sibling bools on the same class:
- `DoorControl` (bool, default false) — has **no** `OnRep_DoorControl` (not a RepNotify). Referenced
  (read/write) only in `ExecuteUbergraph`. Treat as server/local control, not a client-notified field.
- `DeadEventSucces` (bool, default false) — no OnRep.
- HP is inherited and replicated via the base `MMO_Native_Player.hp` (`OnRep_HP` / `CustomOnRepHp`).

### Class net cache (replicated properties in order, with handles)

Class chain: `BP_CastleDefenseWarInteractableDoor_C → AICharacter_C → MMOCharacter_C →
MyCharacter_C → /Script/RiseOnline.MMO_Native_Player → Character → Pawn → Actor`.

The inherited block is **build-identical** to the already-dumped sibling `BP_NPC_Base_C`
(same build, same base chain through `AICharacter_C`). From `cache-2026-12-23.json`,
`BP_NPC_Base_C` indices 0–188 are exactly the shared prefix:

| handles | owner | contents |
|---|---|---|
| 0–9   | Actor | bReplicateMovement, bHidden, bTearOff, bCanBeDamaged, RemoteRole, AttachmentReplication, ReplicatedMovement, Owner, Role, Instigator |
| 10–13 | Pawn | RemoteViewPitch16, RemoteViewPitch, PlayerState, Controller |
| 14–42 | Character | 12 replicated props (14–25) + 17 move RPCs (26–42) |
| 43–177 | MMO_Native_Player | 18 props (43–60: incl. `hp`=54, `MaxHp`=55, `mana`=56, `TeamID`=48, `FiveClanCrystalVisability`=60) + 117 RPCs (61–177) |
| 178–181 | MyCharacter_C | RPCs: Multi_PlayMontage, Multi_PlaySound, PlayerMultiSetRotation, PlayerServerSetRotation |
| 182–187 | MMOCharacter_C | RPCs: ChangeAbilty, ChangePlayerClass, DeathNotify, DebugDrawCinet, SendMyInfo, SendSkillPoint |
| 188 | AICharacter_C | RPC: AIFlyAtack |

**Therefore the door's OWN replicated block begins at handle 189.** Its own members follow the
UE 5.8.2 rule (CPF_Net properties in declaration order first, then FUNC_Net RPCs sorted by name,
each overriding no base function). `DoorStatus` is the door's primary own replicated property,
so **`DoorStatus`'s handle is 189 if it is the first/only CPF_Net own-property** (expected).

**One piece needs a fresh in-world object dump** (the dump that produced the cache was a local,
uncommitted file that has since been cleaned): the exact own-block — i.e. which of the door's own
bools (`DoorStatus`, and whether `DoorControl`/`DeadEventSucces`) carry `CPF_Net 0x20`, their
declaration order, and the door's own `FUNC_Net` RPC set. Recipe when a client is next in-world:

1. Add `"BP_CastleDefenseWarInteractableDoor_C"` to `CLASSES` in `tools/build-layer/make_cache.py`.
2. Take an object dump (`.jsonl`) with the client in-world.
3. `python tools/build-layer/make_cache.py <dump>.jsonl tools/build-layer/cache-2026-12-23.json`.
   The door entry's indices 0–188 must match the table above; 189+ is the door's own block.

---

## CW-RESPAWN — holder respawn after a capture

### Finding — the client marks interior spawns with a native bool; the pick is server-side

`L_CastleDefenceWar` has **11 `PlayerTown_C`** actors (base `MMOPlayerStart`), 4 doors, 1 crystal.
All 11 are `Nation = ALL` and have empty `GateName`, `LevelNumber = 5000`, `LvlMin/Max = 1/100`
— none of those distinguishes them. **The one field that does is the native
`MMOPlayerStart.IsZoneOwnerArea` (bool):**

| IsZoneOwnerArea | count | distance to crystal | role |
|---|---|---|---|
| **true**  | **2** (`PlayerTown2_2`, `PlayerTown_0`) | ~4.7k–4.9k (interior, by the crystal) | holder / zone-owner spawns |
| false | 9 | ~98k–111k (far field) | attacker / outer spawns |

The crystal sits at (2781, 18509, 1131); the 2 owner-area points are at Y≈22.7k (inside); the 9
field points are at Y≈116k–130k. The 4 doors form the gate rectangle between them (Y=29k/39k).

So the server selects the holder's respawn among `MMOPlayerStart` actors with
**`IsZoneOwnerArea == true`** (attackers among `== false`), with `RandomRadius` jitter
(~1.7k) around the chosen point. `IsZoneOwnerArea` is native (`/Script/RiseOnline.Default__MMOPlayerStart`)
and is in the client — this is the discriminator to use.

### `GetRespawnServerTransform` is NOT the player-point selector

Both the crystal and the door implement `GetRespawnServerTransform`, but on these
`MMO_Native_Player` actors it trivially **returns the actor's own `SpawnLocation`** (3-token body:
`return SpawnLocation`). It is the respawn transform of the crystal/door *itself*, not a chooser
over `PlayerTown_C`. **The logic that picks which interior point the holder respawns at is
server-side and is not present in the client** (no client BP enumerates the `PlayerTown_C` set).

### Count caveat (2, not 4)

The client data shows **2** interior (`IsZoneOwnerArea=true`) spawns, not 4. Recommendation:
use the **2 `IsZoneOwnerArea=true` points** for the holder. Do **not** use "4 nearest the crystal":
the 3rd/4th nearest jump from ~4.9k to ~98k (they are field spawns), so a nearest-4 heuristic would
wrongly pull in attacker points. If the live server genuinely spawns at 4 interior points, the extra
2 are server-derived (e.g. `RandomRadius` sub-points or a server-only list) and are not in the client.

---

## Status

- CW-DOOR: `DoorStatus` = replicated bool (RepNotify `OnRep_DoorStatus`), true=open/false=closed,
  default closed — **done**. Net-cache inherited block (handles 0–188) reconstructed; door's own
  block starts at **189** — **done offline**; exact own-block (DoorStatus's precise handle + which
  siblings are CPF_Net + own RPCs) needs one `make_cache.py` run on a fresh in-world dump.
- CW-RESPAWN: discriminator is native `MMOPlayerStart.IsZoneOwnerArea` (2 interior / 9 field);
  point selection is server-side; `GetRespawnServerTransform` returns the actor's own SpawnLocation
  — **done** (server-side selection flagged as not-in-client).
