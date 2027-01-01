# RE: G5E-Q1 / PN 10.0.0 item 19 — the holder's F door-toggle RPC

Static (offline cue4parse kismet of BP_CastleDefenseWarInteractableDoor + ...Lever) +
live reflection (build 3794, in the castle-war room). Answers "what does the client send
when the holder presses F at a castle lever?". No PII; image-relative only.

## Chain

1. **Lever** `BP_CastleDefenseWarInteractableDoorLever_C` has the F input handler
   `InpActEvt_F_K2Node_InputKeyEvent_0` (+ `DoorLever_Box` begin/end overlap to gate who is in
   range). Its ubergraph branches on `IsDedicatedServer` / `GetPlayerController` / `IsValid`.
2. The lever's F handler calls the **door's** `ObjectTringerLocal` (client-local; per G5E-Q1).
3. `ObjectTringerLocal` and its server twin **`ObjecTringerServer`** are **not** castle-specific:
   they are inherited from the base **`EventActionInterface_C`**
   (`/Game/Blueprints/PuzzleActors/EventActionInterface`), the generic puzzle/event-actor trigger.
   BP_CastleDefenseWarInteractableDoor_C derives from it (so do other interactables).
4. `ObjectTringerLocal` calls **`ObjecTringerServer`** — the server RPC.

## The RPC on the wire

**`ObjecTringerServer`** — a Blueprint "Run on Server" RPC (FUNC_Net/FUNC_NetServer; inferred
from the Local/Server pair, the TringerPlayer param, and the IsDedicatedServer gating — raw
FunctionFlags not dumped). Signature (live):

| param | type |
|---|---|
| TringerPlayer | ObjectProperty → **MMO_Native_Player*** (the player who pressed F) |

It is invoked **on the door actor**, so on the wire:
- the **door** is the RPC's target object — identified by its **NetGUID**, not an explicit param;
- **TringerPlayer** carries the triggering player as an object reference (NetGUID);
- the **lever is NOT on the wire** — the lever's F handler resolves to the door locally and calls
  the door's trigger; the lever is purely the client-side interaction prop.

The server validates (holder/authority, range) and flips the door's replicated `DoorStatus`
(RepNotify bool @offset 14169, see `[[re-cw-door-doorstatus-netcache]]`), which replicates back
and the client runs `OnRep_DoorStatus` → `DoorOpenAnim`/`DoorStateChange`/`DoorControlSet`.

## Server-side implication

The peer's server should implement **`ObjecTringerServer(TringerPlayer)` on EventActionInterface_C
-derived actors generically** (the castle door is one such actor; the door is the RPC target
NetGUID), toggling that actor's DoorStatus. There is no castle-door-specific trigger RPC and no
lever RPC — both `read_functions` on the door class (0 own UFunctions beyond the inherited set)
and the absence of any "Lever"/"ServerInteract"/castle-open RPC confirm this.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---

## CORRECTION (2026-12-29)

The claim above that ObjecTringerServer is a "Run-on-Server RPC (FUNC_NetServer)" is WRONG.
Live function_flags = 0x0C020000 = FUNC_BlueprintCallable|FUNC_BlueprintEvent|FUNC_Public; **FUNC_Net is NOT set**. ObjecTringerServer is a BlueprintImplementableEvent, not a wire RPC. The actual server transport for the door toggle is native (TBD). See [[re-r-proto-1-objectringerserver-not-rpc]].
