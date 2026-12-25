# Phase-9 — 0x31 dual-registry byte proof (Ghidra, build-3794 image) (2026-12-24)

Decompiled in the build-3794 Ghidra image (the loaded program's filename "2026-11-24" is stale; the bytes are
build-3794 and decompile coherently — confirmed below). Auto-analysis was still running at write time, so
signatures/xrefs are partial; the control-flow logic is complete. No player data.

## Image confirmed usable
`FUN_1456410d0` (the `0x03` self-full reader region) was already defined by analysis, and
`FUN_1456432a0` (created at the prologue 0x20 before the catalog's 0x31 handler label `0x1456432C0`) decompiles
into a clean UE actor-iteration loop using the real GObjects globals (`_DAT_14c31bbd0` = GObjects base,
`_DAT_14c31bbd8` = count). ⇒ the image maps the catalog addresses correctly; the earlier "build mismatch"
reading was wrong (it was unanalyzed functions, not wrong bytes).

## The 0x31 resolver is a DUAL-field actor-by-id lookup
`FUN_1456432a0` resolves a target id (passed in `EBX`) by scanning the actor collection and, for each actor
object, testing **two** fields:
1. the actor's own **`+0x198`** id field: `*(int*)(*actor + 0x198) == EBX`, and
2. the id field of its **`+0x110`-linked object** (the actor's owner/controller): it follows
   `*(longlong*)(*actor + 0x110)` and tests that object's `+0x198` against `EBX`.
Each candidate is first validated through GObjects (index `*(uint*)(obj+0xc)` → `_DAT_14c31bbd0[...]`) and an
object-flags gate (`(*plVar >> 0x20 & 0x10200000) == 0`, i.e. not Garbage/PendingKill/unreachable). The loop
walks both a flat array (`in_RAX..in_R9`) and a chunked/bucketed structure (the `lVar6 + 0x18 / +0x20` arrays),
so it sweeps the whole actor registry.

⇒ **the 0x31 receiver resolves the target against TWO registries/fields** — the actor's own id (`+0x198`) and
its owner/controller's id (via `+0x110`). This is the "dual-registry" behaviour: a target id matches either a
pawn directly or through its controller/owner link. This matches the earlier reasoned conclusion (resolve via
the pawn and its AI/controller representation) and now has the byte-level control flow behind it.

## Residual (pending analysis completion)
- Exact SDK member names for `+0x198` (the matched network/actor id) and `+0x110` (the owner/controller link)
  on the specific `AActor` subclass this iterates — needs the recovered call signature (which class the
  `in_RAX` array holds), available once analysis finishes and the caller (the 0x31 dispatch case) is defined.
- The **type-4 buff-apply exact address** is the same kind of task (define the writer function once analysis
  reaches it, then decompile); the semantics are already in phase-3 `formulas-attack-defence.md`.
⇒ Settle: re-run after `analysis_status.analyzing == false`, decompile the caller of `FUN_1456432a0` to confirm
it is the 0x31 dispatch case, and read the SDK offsets for +0x198/+0x110.

---
Result: 0x31 receiver = dual-field actor-by-id resolver (own +0x198 OR owner-via-+0x110 +0x198); image
confirmed build-3794-usable. Exact field names + caller confirmation pend analysis completion. Evidence:
`FUN_1456432a0` decompilation (build-3794 Ghidra). Game data only; no player data, no network addresses, no
keys.
