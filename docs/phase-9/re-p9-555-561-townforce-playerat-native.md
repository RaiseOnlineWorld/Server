# P9-555 (TownForce) & P9-561 (playerAt) — both are native-triggered, no Blueprint caller

Static, from cue4parse kismet dumps of the owning Blueprints (build 2026-12-23). This settles
the "does a native caller exist" half of both rows; the exact native call site is the remaining
Ghidra step (noted at the end).

## P9-561 — `ModularPlayerCharacter_C.playerAt()`
- `playerAt` is a parameterless BP **custom event** whose whole body is the stub
  `ExecuteUbergraph_ModularPlayerCharacter(192114)` — i.e. it routes into the class ubergraph at
  code offset 192114. It is an event, not a plain function.
- **No Blueprint caller exists.** A full scan of all 1042 BP functions of
  `ModularPlayerCharacter_C` finds `playerAt` referenced only by its own stub — nothing in the
  BP calls it. So it is invoked only from **native code** (ProcessEvent / a native delegate
  bind), confirming the row's premise.
- What it does: its logic lives in the ubergraph at offset 192114; the current kismet export
  emitted null per-token offsets for this asset, so the exact slice could not be read here. Read
  it via Ghidra on the ubergraph, or by the live client once a native caller fires it.

## P9-555 — `CharacterHelperComponent_C.TownForce`
- `TownForce` is **not a Blueprint-scripted function** of `CharacterHelperComponent_C` at all:
  the BP has 28 scripted functions (ChangeNormalAtack, GetCurremtTarget, GetIsAnim, MoveBegin,
  OnClinetGetStatus, OnStartHelper, SendAtackSkill, SendPartSkill, SendSelfSkill, SetTarget,
  StartHelperBP, the UI delegate signatures, ExecuteUbergraph, …) and none of them is `TownForce`
  or references it.
- Therefore `TownForce` is a **native function on the component** (the native parent / helper
  system), sent from native code — consistent with the row: "which state of the native
  CharacterHelperSystem sends `CharacterHelperComponent_C.TownForce`". The server already answers
  it with the town return since a29fb8d21.
- The helper component is the auto-combat / "ROWA" helper; its BP senders of the combat RPCs are
  `SendAtackSkill` / `SendPartSkill` / `SendSelfSkill` (useful cross-reference for the auto-attack
  flow), but the town-force decision is native, not among these.

## Remaining step (both rows)
The exact native caller/trigger needs a Ghidra pass: locate the `UFunction` objects `playerAt`
and `TownForce` (by their FName in the name pool) and find the native code that invokes them
(ProcessEvent/CallFunction or a delegate bind), plus — for playerAt — read the ubergraph at
offset 192114 for its behaviour. Alternatively a live read-only breakpoint on each UFunction
entry once the client is in the world will capture the caller stack directly. Method note: the
"no BP caller" conclusion here is from a complete scan of the owning class's scripted functions,
which is authoritative for the Blueprint side.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
