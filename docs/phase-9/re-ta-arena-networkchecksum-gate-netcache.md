# RE-TA (Titan's Arena) — FiveClansTownArena_C NetworkChecksum + gate net cache

Resolved live in zone 2500 (L_ClanBoss_5v5), read-only via ue5cedumper, cross-checked with
`tools/build-layer/class_checksum.py` (UE 5.8.2 `FClassNetCacheMgr` fold; self-check reproduces
the captured AActor/UActorComponent checksums). All five FiveClansTownArena_C instances (one per
clan base) share the class, so one checksum/cache covers them.

## FiveClansTownArena_C — NetworkChecksum = `0x7ee03db2`

- Super: **AActor** directly (base net checksum `0x295e1466`).
- Replicated (CPF_Net, 0x20) own properties — exactly **one**:
  - `CurrentGateState` : **bool** (offset +0x2EC / 748), RepNotify → `OnRep_CurrentGateState`
    (handler present; its body is `IsDedicatedServer`-gated, i.e. client applies the gate
    visual on replication).
  - (The other own props — ClanID, InTownPlayersCount, GateActor, PlayerTown, RegisteredPlayers,
    Sphere/Billboard/Volume components — are **not** CPF_Net; RegisteredPlayers is a server-only
    working array.)
- Replicated functions (FUNC_Net): **none** (OpenGate/CloseGate/CheckGate/PlayerEnterArea/
  PlayerLeaveArea/OnBossDeath/OnBossRespawn/Show Popup Message are all local BP functions, net
  bit clear).
- Therefore the class net cache own block is a single field (CurrentGateState) and:
  - `NetworkChecksum = fold(0x295e1466, [("currentgatestate","bool",1)]) = 0x7ee03db2`
  - Reproduce: `python tools/build-layer/class_checksum.py 0x295e1466 CurrentGateState:bool`

## GateActor_Child_C — empty net-cache own block; checksum = `0x295e1466`

- Chain: `GateActor_Child_C : GateActor_C : AActor`.
- `GateActor_Child_C` own properties: four component refs (ParticleSystem/1/2, StaticMesh) —
  none CPF_Net. Own functions: **none** (0 UFunctions).
- `GateActor_C` (parent) properties (GateList, Nation, IsShow, IsSlected, RebuilGate, GateGUID,
  GateTimeCheck, GateTypeWidget, …): **none are CPF_Net**. Its functions (GetGateInfo,
  isWidgetText, IsGatehowPlayer, IsGateOpen, FNpcShowMenu, GetTeleportZoneIndex, GateInit,
  CloseGate, ToggleGate, …): **none are FUNC_Net** — all local BP logic that READS the local
  player (MMO_Native_Player) + a GateTeleportInfoDT data table.
- So the gate replicates **nothing of its own**: its class net cache own block is **empty** and
  its NetworkChecksum stays the AActor base `0x295e1466` through both GateActor_C and
  GateActor_Child_C. The portal/firewall gate is a client-side, level-placed actor whose
  open/closed behaviour is computed locally from replicated **player + arena** state (the
  arena's `CurrentGateState`, player nation/level), not from gate replication.

## Server implication
- The server must include `FiveClansTownArena_C` in its class-net-cache table with checksum
  `0x7ee03db2` and the single replicated handle `CurrentGateState` (bool) so the arena's gate
  state replicates to clients (the client's `OnRep_CurrentGateState` drives the visual).
- The server needs **no** net handling for `GateActor_Child_C` / `GateActor_C` — they are not
  replicated actors; do not add them to the net-cache table (an empty own block, base checksum
  only). This matches the RE-TA fix-forward note that the arena + gate are map-placed.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
