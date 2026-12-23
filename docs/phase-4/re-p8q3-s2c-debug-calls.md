# P8-Q3 — nine server→client calls (send-one-and-see), 2026-12-23

Goal: the user sends each call once from our own server to the 17.0.0 client in game.
Needed per call: parameter list (name/type/bit width/enum), reliability & multicast flags,
and what the client body does. Static pass (no live session). Evidence = 17.0.0 live
reflection dump (`build17-live/classes*.jsonl`, flags decoded from EFunctionFlags) + Ghidra
(2026-11-24 image) for a native body. Classes: the peer listed all under
`ModularPlayerCharacter_C`; in reflection they are defined on its parents
`MMO_Native_Player` (native) and the BP base `MyCharacter_C`, and inherited.

## ⚠️ Reliability — all nine are UNRELIABLE
None of the resolved functions carries `FUNC_NetReliable` (0x80). Every one is an unreliable
RPC, so a single send can be dropped (especially a multicast to a distant/!relevant actor).
To "send once and see", send to the owning client of a nearby/relevant actor, and resend if
nothing happens — a drop is not evidence of a no-op.

## Resolved from reflection (**verified** params + flags)

| # | call (class) | net kind | params (type · bits) |
|---|---|---|---|
| 1 | `PlayerMultiSetRotation` (MyCharacter_C) | **NetMulticast**, unreliable, BPEvent | `Value`: uint8 ByteProperty · 8; `Yaw`: double · 64 |
| 5 | `SkillRangeDebugClient` (MMO_Native_Player) | **NetClient** (owner only), unreliable, Native | `SkillId`: int32 · 32; `Range`: float · 32; `Damage`: int32 · 32 |
| 6 | `ahmedtest` (MMO_Native_Player) | **NetClient**, unreliable, Native+BPCallable | `Type`: uint8 ByteProperty · 8 (plain byte, no enum — C2/B9) |
| 7 | `bpf__MultiCast__pf` (MMO_Native_Player) | **NetMulticast**, unreliable, Native | (no params) |
| 8 | `bpf__runOnOwnerClinet__pf` (MMO_Native_Player) | **NetClient**, unreliable, Native | (no params) |

No parameter of 1/5/6/7/8 is an enum (all plain int/float/byte/double) — so the server sends
them with no enum-width concern.

## Client body

* **#6 `ahmedtest`** — **verified** (Ghidra `RO_ahmedtest` @ 0x1455c61a0, renamed in C2). The
  function is the UFunction exec thunk: it reads the single `Type` byte off the FFrame and
  calls a virtual at `vtable+0xD38` with it, i.e. it dispatches to the class's `ahmedtest`
  event impl. The thunk itself draws/prints nothing; the effect (if any) is whatever the
  vtable+0xD38 body does — a dev/test hook. No visible UI from the thunk. **inferred:** a
  left-in developer test RPC; sending it runs the dev handler, probably a no-op or a log in
  shipping.
* **#1 `PlayerMultiSetRotation`** — BPEvent (Blueprint body, not native). **inferred** from
  name + params: multicasts a rotation update to all clients — sets the character's yaw
  (`Yaw`) with `Value` selecting the axis/mode (1 byte). Visible effect: the pawn snaps/sets
  its facing on every client. Confirm the exact field by the BP graph or a live send.
* **#5 `SkillRangeDebugClient`** / **#3 `DebugDrawCinet`** / **#4
  `RootMotionDebugClientPrintOnScreen`** — **inferred** (names + UE convention): client-side
  debug visualizers (draw a skill-range circle; draw debug primitives; `AddOnScreenDebugMessage`
  root-motion text). In a **Shipping** build UE's debug-draw / on-screen-message paths are
  typically compiled out or gated by `ENABLE_DRAW_DEBUG` / `!UE_BUILD_SHIPPING`, so these are
  very likely **no-ops** on the retail client. Needs the native body to confirm (see below).
* **#7 `bpf__MultiCast__pf`** / **#8 `bpf__runOnOwnerClinet__pf`** — **inferred**: generic
  Blueprint RPC carriers (`bpf_…__pf` = BP-generated multicast / run-on-owning-client wrapper)
  with no parameters; sending one just fires its bound BP event graph. Effect = whatever that
  graph does (often empty in a cleaned build).
* **#9 `OnServerStartedVisualLogger`** (MMOPlayerController_C) — **inferred (strong, UE
  standard):** starts the UE **Visual Logger**, which is entirely compiled out in Shipping
  (`ENABLE_VISUAL_LOG = 0`). On the retail client this is a **no-op**.

## Not found statically → live read_class (params) / Part B (bodies)

* **#2 `multiCastSetMovementMode`**, **#3 `DebugDrawCinet`**, **#4
  `RootMotionDebugClientPrintOnScreen`**, **#9 `OnServerStartedVisualLogger`** are **absent
  from the partial 17.0.0 reflection dump** — their parameter lists need one live `read_class`
  on our own server. (#2 by name: multicasts a UE EMovementMode change — Walking/Falling/
  Flying/Swimming; width to be read live.)
* **Bodies of the native debug calls (#3/#4/#5) and the vtable target of #6**: the reflection
  live addresses are runtime VAs; a reliable native decompile needs the matching Ghidra
  `code_addr` (the 2026-11-24 image's raw addresses do not align with the 2026-12-17 VAs — see
  the C4 note). Anchor each by its FName string → native-registration pointer, or via one live
  `read_function_code`, then decompile to confirm the shipping no-op reads above. Batched with
  the live session.

Evidence: `build17-live/classes-full-1.jsonl` + `class-details.jsonl` (flags/params); Ghidra
`RO_ahmedtest` @ 0x1455c61a0. No network addresses / player data / keys in this doc.
