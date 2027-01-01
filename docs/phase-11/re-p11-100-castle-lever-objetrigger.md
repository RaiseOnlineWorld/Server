# P11-100 Q1 — castle lever F → `MMOPlayerController_C.ServerRecvObjeTrigger(TriggerActor=door)`: YES

**Answer: yes** — the castle-war lever's F ends in `ServerRecvObjeTrigger(TriggerActor = the door/lever)`,
the **same generic world-object interact path** as the Dragon's Lair gate. It is **not** a per-object RPC and
**not** routed through the door Blueprint.

**Build:** 2026-12-23. **Method:** cue4parse `kismet`+`export` of `BP_CastleDefenseWarInteractableDoor(Lever)`
and `MMOPlayerController.uasset`; catalog `mmo_player_controller_c.toml`. Offline, image-relative only.

## The path
1. The player focuses the lever and presses F. The **controller** (`MMOPlayerController_C`) handles it: its
   `ObjectTringerLocal(TriggerActor)` (a local BP event; param `K2Node_Event_TriggerActor_1`) runs the
   controller ubergraph, which calls the RPC
2. `MMOPlayerController_C.ServerRecvObjeTrigger(TriggerActor:object)` — the confirmed **c2s NetServer** RPC
   (catalog: flags 0xC200040, NetServer; "the client reports that the player triggered a world object";
   param `TriggerActor` = "the world object the player used"). `TriggerActor` is the focused interactable —
   here the castle door/lever; for Dragon's Lair it's the gate. One shared RPC for every world-object
   interaction.

## The door Blueprint's own functions are NOT the c2s path
`BP_CastleDefenseWarInteractableDoor` has `ObjectTringerLocal`, `ObjecTringerServer`, `MMOTriggerStop`,
`FixTrigger`, `TringerMonsterArea` — but these are **plain BlueprintEvents**
(`FUNC_Public | FUNC_BlueprintCallable | FUNC_BlueprintEvent`, **no `FUNC_Net`/`FUNC_NetServer`**), despite
the "Server"/"Local" in the names. The door's ubergraph branches on `IsDedicatedServer` and references only
its own functions + `AICharacter_C:OnDeathServer` (the door is a destructible `AICharacter`); it never calls
`ServerRecvObjeTrigger`. So those door functions are the door's **local server→client response** to the
replicated door state the server sets after it validates the controller's `ServerRecvObjeTrigger`, not the
client's trigger report.

## Consequence (matches the Dragon's Lair verdict)
Because the trigger is the generic `ServerRecvObjeTrigger`, the castle lever is gated exactly like the gate:
the server refuses it unless it recognises the `TriggerActor` in the open level (catalog: "never trusted; no
open level has one the server knows, so every use is refused"; 0 calls across 15 sessions). So to make the
lever work, the server must register the lever/door actor for the castle-war level and accept its
`ServerRecvObjeTrigger` — same requirement as the Dragon's Lair gate.

**Verdict: settled** (static) — castle lever F = `MMOPlayerController_C.ObjectTringerLocal(door)` →
`ServerRecvObjeTrigger(TriggerActor=door)`, the shared interact RPC; the door BP's `ObjecTringerServer`/
`ObjectTringerLocal` are non-net local responses.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
