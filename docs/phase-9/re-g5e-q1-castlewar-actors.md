# G5E-Q1 — how hits/interacts on castle-war level actors reach the server (2026-12-27)

Peer question: how does a hit on `BP_SevenfoldMonument`, the castle-war crystal, or the doors/levers reach
the server — is there an RPC on them (Server_* on the actor, or a player RPC naming the actor), and what is
their health/state source? From bp-dumps of the three actor BPs (`/Game/MMO/AI/`). No player data.

## Crystal (`BP_CastleDefenseWarCrystal`) + Monument (`BP_SevenfoldMonument`) = AI pawns
Both are **Character/Pawn** actors, not static props: `mesh` (SkeletalMeshComponentBudgeted),
`NativeCharacterMovementComponent`, `CapsuleComponent`, `AIControllerClass = BP_AIC_C`,
`PawnReplicationComponet = MMORelplicationComponet`, and **`Tags = ["PawnAtack"]`** (the attackable-pawn
tag). `SpawnSSid = 200002`.
- Functions: `OnRep_HP` + `CustomOnRepHp` (**replicated HP** with an OnRep), `OnDeathServer` (server-side
  death handler), `OnPawnRecvSocketInfo` (receives the pawn's network/socket identity), `GetRespawnServerTransform`
  (crystal only — respawn), `UpdateCallback`/`ReceiveTick`.
- **There is NO inbound `Server_*` RPC on either actor.** A hit reaches the server the **same way as a hit
  on any monster/pawn**: the player's attack/skill goes to the server naming the target by its pawn
  network/socket id (`OnPawnRecvSocketInfo` + `MMORelplicationComponet`), the **server applies damage to the
  pawn's HP** (server-authoritative), replicates HP back (`OnRep_HP → CustomOnRepHp` updates the client
  bar), and on zero fires `OnDeathServer`. **Health/state source = the replicated HP on the pawn**
  (server-owned, via MMORelplicationComponet). So the node server should model the crystal/monument as
  HP-bearing AI pawns in the normal combat/damage system — no special per-actor RPC.

## Door/Lever (`BP_CastleDefenseWarInteractableDoorLever`) = local F-interaction
Not a pawn and **no replicated health / no `Server_*` RPC** in this BP. It is an **interactable trigger**:
- `DoorLever_Box` with `ComponentBeginOverlap`/`EndOverlap` (the player-in-range gate) + an **Input-Key
  event `InpActEvt_F` (the F key)** — i.e. stand in the box, press **F**.
- `TargetTags = "Levers"`. On activation it drives two **MovieScene level sequences**, `Ac` (open) and
  `Kapa` (close, Turkish "kapa"=close), that animate the door transform, and it references the paired
  **`BP_CastleDefenseWarInteractableDoor`** actor.
- The lever's visible action is a **local door open/close animation** — its F-handler calls the door's
  **`ObjectTringerLocal`** (the local trigger). The lever itself has no replicated state / no `FUNC_Net`.

## The door (`BP_CastleDefenseWarInteractableDoor`) — server-authoritative, dumped
The door actor is server-authoritative and is also an **attackable pawn**:
- It is an AI pawn like the crystal (AIControllerClass `BP_AIC_C`, `MMORelplicationComponet`,
  `Tags=["PawnAtack"]`, mesh/CharacterMovement) with **replicated HP** (`OnRep_HP`/`CustomOnRepHp`) +
  `OnDeathServer` — so the door can be **attacked and destroyed** via the normal combat damage path.
- **Open/closed state = the replicated bool `DoorStatus` with `OnRep_DoorStatus`** (RepNotify) — the server
  owns `DoorStatus`; clients get `OnRep_DoorStatus` and play the open/close anim (`DoorStateChange`,
  `DoorOpenAnim`, `KopruOpenAnimPlay`). Also `DoorControl` (bool). `SpawnNation = Nation::KARUS`
  (nation-owned), `SpawnSSid = 200000`, `ActorRespawnTime = 3600.0` s.
- Trigger events `ObjecTringerServer` / `ObjectTringerLocal` / `DoorStateChange` are **plain BP events
  (`FUNC_BlueprintCallable|FUNC_BlueprintEvent`), NOT `FUNC_Net` RPCs** — "Server"/"Local" here name the
  server-instance vs client-instance code path (guarded by `IsDedicatedServer` branches), not a replicated
  call. So **neither the door nor the lever carries a client→server RPC**: the real door open/close is
  **driven server-side** (war logic calls `ObjecTringerServer` → sets the replicated `DoorStatus`), and the
  lever's F-press is the **local** cosmetic trigger. If a player's F-press is meant to drive the real door,
  it must go through a **player RPC naming the door** (on the PC / MMO_Native_Player) — not resolvable from
  these two actor BPs (no `FUNC_Net` on either). **State source = replicated `DoorStatus` (open) +
  replicated HP (destruction), both server-owned.**

## Summary for the server
- **Crystal + Monument:** HP-bearing AI pawns; damage via the normal combat path; state = replicated HP;
  death = `OnDeathServer`; crystal respawns (`GetRespawnServerTransform`). No actor RPC to implement.
- **Door:** also an attackable pawn (replicated HP + `OnDeathServer`, nation-owned, 3600 s respawn) **and**
  carries the replicated open-state `DoorStatus` (`OnRep_DoorStatus`). State = replicated `DoorStatus` +
  HP, server-owned; open/close is server-driven (`ObjecTringerServer`, not a net RPC).
- **Lever:** client-local F-key + overlap that calls the door's `ObjectTringerLocal` (cosmetic). No
  `FUNC_Net` on lever or door → a player-driven open would need a player RPC naming the door (not on these
  two BPs).
