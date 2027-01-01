# P9-465 — Server_ChangeDamageOverrideByClassToClass: c2s Server RPC, server-authoritative (2026-12-27)

**Row verdict: NOT OFFERED (server-only).** `Server_ChangeDamageOverrideByClassToClass(bValue)` is a
**c2s Server RPC** on `SocialSystemComponent` (native base `SocialSystemNativeComponet`). The client
side only **sends/marshals** the single `bool bValue`; the damage-override behavior is
**server-authoritative**. Follows up `[[re-g7-combat-rpcs]]`.

## What is confirmed
- The RPC name string `Server_ChangeDamageOverrideByClassToClass` is present in the 12-23 image
  (reflection data at `0x14a056480` / `0x14a056f70`), and it is a `Server_`-prefixed UFunction, i.e.
  a **client→server** replicated call carrying one `bValue`.
- By UE replication semantics, the client-side body of a `Server_` RPC is the generated **send path**
  (pack `bValue` into the parameter frame → `ProcessEvent` / `UNetDriver` to the owning server); the
  actual logic runs in the server's `_Implementation`. There is **no client-local damage-override
  application** for `bValue` to drive.
- This is consistent with the rest of the combat picture: the skill-damage applicator is a server-side
  stub in this client build (`[[re-p9-029-executeskill-12-23-anchor]]`: `FUN_1412b8ab0` = `XOR AL,AL;
  RET`), and the damage formulas are server-computed (`[[combat-formulas-re]]`). A "damage override by
  class-to-class" toggle is exactly the kind of server-side combat modifier the client never computes.

## What could NOT be verified (and why) — honest note
The forward-pointer in `[[re-g7-combat-rpcs]]` ("the native switch is at **vtable+0x9F8**, index 0x13F")
**could not be confirmed** in the 12-23 Ghidra DB, so it is **not asserted here**:
- The UFunction/class name strings (`Server_ChangeDamageOverrideByClassToClass`,
  `SocialSystemNativeComponet`) have **no code xrefs** — they live in the UE reflection blob, referenced
  by FName index / data pointers the analysis doesn't resolve as xrefs (the same limitation that hides
  most gameplay name strings in this DB).
- The class has **no MSVC RTTI type descriptor** (`.?AVUSocialSystemNativeComponet@@` absent — RTTI is
  stripped in this shipping build), so the C++ vftable cannot be located via RTTI, and thus slot
  `+0x9F8` cannot be read and decompiled.
- The `+0x9F8` figure's provenance in the g7 note is unconfirmed; I therefore **retract it as an
  unverified pointer** rather than repeat it. The verdict above rests on the RPC's established
  c2s-`Server_` nature, not on that offset.

## To fully close (client-up)
When the client is running with the UE5Dumper DLL: `read_functions_by_class` on
`SocialSystemNativeComponet` → the `Server_ChangeDamageOverrideByClassToClass` UFunction's `Func`
(exec-thunk) pointer → decompile it to confirm it is the send-only marshal of `bValue`. Queued on
`[[re-live-reflection-worklist]]`. The row stays **not offered** regardless (server-authoritative).
