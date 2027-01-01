# RE-TA-6 (FiveClansTownArena_C net cache) + RE-TA-5 (teleport-block popup source)

Build 3794. Resolved **offline** from the `FiveClansTownArena_C` export (CUE4Parse — including
`FunctionFlags` and property `PropertyFlags`) and its Kismet bytecode, plus the committed net cache
(for Actor's invariant 0–9 block).

## RE-TA-6 — FiveClansTownArena_C class path, net cache, checksum, spawn

### Class path
`BlueprintGeneratedClass'/Game/MMO/AdvancedSocialSystem/Blueprints/FiveClansTownArena.FiveClansTownArena_C'`
(package `/Game/MMO/AdvancedSocialSystem/Blueprints/FiveClansTownArena`). Super = `Actor` (direct).

### Full class net cache — determined offline, no dump needed

Property `PropertyFlags` from the export decide replication:
- `CurrentGateState` → **`Net | RepNotify`** (CPF_Net) ✓
- `InTownPlayersCount` → `Edit | BlueprintVisible | DisableEditOnInstance` — **no Net** (not replicated)
- `RegisteredPlayers` → `Edit | BlueprintVisible | DisableEditOnTemplate | DisableEditOnInstance` — **no Net**

And **all 13 functions are non-net** (every one is `FUNC_BlueprintCallable`/`FUNC_BlueprintEvent`/
`FUNC_Event`; none carries `FUNC_Net`/`FUNC_NetServer`/`FUNC_NetClient`/`FUNC_NetMulticast`). So the
arena has **no own net RPCs**.

Since the super is `Actor` directly, and `Actor` contributes exactly its 10 CPF_Net properties as
handles 0–9 with no Actor-level net RPCs (verified from the `BP_NPC_Base_C` cache, whose indices 0–9
are these and index 10 is already `Pawn.RemoteViewPitch16`), the complete net cache is **11 entries**:

| handle | owner | member |
|---|---|---|
| 0 | Actor | bReplicateMovement |
| 1 | Actor | bHidden |
| 2 | Actor | bTearOff |
| 3 | Actor | bCanBeDamaged |
| 4 | Actor | RemoteRole |
| 5 | Actor | AttachmentReplication |
| 6 | Actor | ReplicatedMovement |
| 7 | Actor | Owner |
| 8 | Actor | Role |
| 9 | Actor | Instigator |
| **10** | **FiveClansTownArena_C** | **CurrentGateState** (bool, Net\|RepNotify) |

**So yes — `CurrentGateState` is at handle 10**, immediately after Actor's 0–9, and it is the only own
replicated member (no own RPCs, `InTownPlayersCount`/`RegisteredPlayers` are not replicated).

### NetworkChecksum
Not stored in the cooked asset, but the net-member set above is now **complete** (Actor 0–9 +
`CurrentGateState`, zero RPCs). The checksum is therefore computable with the existing
`FClassNetCache` checksum code (the UE5.8 algorithm wired into `tests/pcap-golden`) fed this member
list, or read directly from a live client (`read_class` → NetworkChecksum). This single numeric value
is the one item I can't emit offline — flagged for the checksum tool or an in-world dump.

### Spawn location
The spawn is in the **native** `FiveClanGameMode` (the BP `BP_FiveClansGameMode_C` only holds
`TownAreaClass = FiveClansTownArena_C`; it has no spawn code). The arena's `BoxComponent`/`SphereComponent`
are relative to its root, so it sits wherever the native mode places it. Whether that is exactly the
`PlayerTown_C` location or an offset is **not determinable offline** — it is in the native game-mode
spawn call (Ghidra on `FiveClanGameMode`, or observe live). Flagged as native.

## RE-TA-5 — which record shows the "teleport block area" popup

**`Client_TeleportBlockStatusRep(bStatus)` does NOT show the popup.** The arena BP never calls it
(grep of all 13 `FiveClansTownArena_C` functions: no `Client_TeleportBlockStatusRep` reference).

The **"You have entered / left a teleport block area" popup is the arena's own**: `PlayerEnterArea` /
`PlayerLeaveArea` build the text and call the BP function **`Show Popup Message`**, which calls
**`LocalRegionWidgetShowPopupWidget`** (a client-local widget; the function has no `IsDedicatedServer`
/ `HasAuthority` gate). These run from the client's local `ReceiveActorBeginOverlap` /
`ReceiveActorEndOverlap` on the arena's `BoxComponent` — i.e. the popup is driven **client-side by the
overlap with the replicated FiveClansTownArena_C actor**, not by any wire record.

`Client_TeleportBlockStatusRep(bStatus)` (the MMO_Native_Player client RPC at cache handle 100) carries
the **functional** teleport-block status to the client (the gating state, e.g. `m_bBlockTeleportSkillsUsage`),
but the visible popup text comes from the arena-area overlap, separately. So: the popup's "record" is
the arena actor's client-local overlap (`PlayerEnterArea`/`PlayerLeaveArea` → `Show Popup Message` →
`LocalRegionWidgetShowPopupWidget`), while `Client_TeleportBlockStatusRep` only toggles the block flag.

## Status
- RE-TA-6: class path given; **net cache fully determined offline** — Actor 0–9 + `CurrentGateState`
  at **handle 10**, no own net RPCs (`InTownPlayersCount`/`RegisteredPlayers` not replicated);
  NetworkChecksum computable from this member list via the checksum tool (or live read); spawn
  transform is native — **done** (checksum value + spawn offset are the only native/tool residuals).
- RE-TA-5: the popup is the arena's own `Show Popup Message` → `LocalRegionWidgetShowPopupWidget` off
  the client-local overlap, **not** `Client_TeleportBlockStatusRep` (which carries the block flag) — **done**.


---

## Correction (2026-12-28) — RE-TA-6 spawn

G5's v11 export shows `FiveClansTownArena_C` is **map-placed in `L_ClanBoss_5v5` (5 instances, one per base)**, not runtime-spawned (ro-uexport had filtered the class from my earlier read). The net-cache finding is unchanged (Actor 0–9 + `CurrentGateState` @ handle 10, no own RPCs; checksum computable from that list). Only the “spawn location” answer changes: the arenas are **placed**, so the native `FiveClanGameMode` does not spawn them — any relink/validate of the placed instances at match start is native (needs Ghidra on `FiveClanGameMode`).
