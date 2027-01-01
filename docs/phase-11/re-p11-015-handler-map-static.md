# P11-015 — full static handler map of the `socket+0xf190` dispatch list

Follows `re-p11-015-dispatch-runtime-confirmed.md`. The opcode→handler map is a runtime delegate list at
`FMMOClinetSocket+0xf190`; the opcode **numbers** are the runtime list key (init-supplied, not static). This
doc gives the **complete static handler inventory** of that list — every handler registered into `+0xf190`,
with its decoded payload layout and inferred semantics — harvested exhaustively from the binary.

**Build:** 2026-12-23 image (`...notrunnable.exe`, base 0x140000000). **Method:** Ghidra inline-script
harvest of every call site of the two list-prepend inserters `FUN_1456a9210` and `FUN_1456a60e0`; for each
`+0xf190` site, the baked-in handler thunk (`LEA`/`ADD` into the ILT range 0x1456a0000-0x1456affff) was
resolved through its `JMP` to the handler function, then each handler decompiled. Image-relative only.

## How each handler is reached
Recv → the socket looks the opcode up in the `+0xf190` delegate list → calls the matching handler with
`param_1` = the decoded message payload. Every handler opens with the same gate:
`tgt = resolveHandle(param_1)` (`func_141701570`), then a UObject-handle validity/relevancy check
(`*(tgt+0x5d) & 2 == 0` and the `_DAT_14c3382d0`-indexed weak-ptr table lookup) — i.e. resolve + validate
the target actor, then apply the payload. So each handler is already opcode-specific; it reads fixed offsets
off `param_1`.

## The registered handlers (12 resolved; payload offsets are relative to the message `param_1`)
| handler (img) | thunk | payload read | apply → | inferred role |
|---|---|---|---|---|
| `0x14569efa0` | 0x1456a5760 | (login fields) | login path (`"HandleLogin %s"`) | **HandleLogin** — login reply |
| `0x14569d780` | 0x1456a54f0 | net-driver list @+0x1228..0x1234 | builds `RiseTcpNetDriver`/`IpNetDriver` entry | **connect / net-driver setup** (connect-time) |
| `0x14569cd80` | 0x1456a5380 | none | chains `tgt+0x240→+0x78→+0x240→+0x68`, `vtable[0x50]` | target **refresh/notify** (parameterless) |
| `0x14569d2f0` | 0x1456a53f0 | dword@+8, bool@+0xc, byte@+0xd | set-state `_DAT_14c522bc8` via `vtable[0x250]` | **state toggle** (id + flag) |
| `0x14569d390` | 0x1456a5400 | byte@+8, byte@+9, byte@+0xa | `FUN_1455561b0(tgt,b8,b9,b10)` | **3-byte state** apply |
| `0x14569d420` | 0x1456a5410 | block@+8 | `FUN_1412df080(_,+8)` | apply a `+8` block |
| `0x14569d4d0` | 0x1456a5420 | sub-type byte@+8 (3/4), dword@+0xc, byte@+0x10 (when 4) | set-state `_DAT_14c522980` (3) / `_DAT_14c5229a0` (4) | **two-case state** (id, optional byte) |
| `0x14569d580` | 0x1456a5430 | 2nd target `tgt+0x768`; byte@+8, +0x10, byte@+0x20, rich block @+0x30..0x65 (vtable `DAT_149eec790`) | `FUN_145753c20(tgt2,b8,+0x10,b20,&payload)` | **spawn/update with sub-struct** (two actors) |
| `0x14569d700` | 0x1456a5420? | dword@+8, byte@+0xc | validates `pawn+0x168==3`; `FUN_1413602b0`+`FUN_145554bd0`; **QuitGame on fail** | **validated apply** (anti-cheat-gated) |
| `0x14569e120` | 0x1456a5580 | 2nd target@+8; sub-type byte@+0x11 (1/2); @+0x10/+0x12 | `FUN_145556bc0`(1) / `FUN_145556b80`(2) | **two-case two-actor** apply |
| `0x14569e240` | 0x1456a5590 | float@+8 | build transform from `pawn+0x1b8+0x210`; `FUN_1427e82a0`+`FUN_1457f23c0` | **single-float movement/rotation** |
| `0x14569eb30` | 0x1456a5750 | vector@+0x10; sub-type byte@+0x70 (2/3); transform @+0x10..0x40 | `FUN_1455575f0`; `FUN_1457f23c0`; `vtable[0x808/0x738/0x4f8]` | **movement/walk** (+ sub-type, possession-ish) |

(One more `+0xf190` registration site, `0x14585274b`, is in a region Ghidra left undefined, so its thunk
isn't statically resolvable — ≤1 handler unaccounted. `0x1456a6107` is inside the inserter `FUN_1456a60e0`
itself, not a distinct registration.)

## What this is and isn't
- **Is:** the complete static inventory of the `+0xf190` handler list — 12 handlers, each with its payload
  layout + apply-fn + role. This is the "full handler map" to the extent the static image allows, and far
  beyond the 4 name-stringed methods (`HandleLogin/HandleReceiveInfo/HandleWalk/ConnectServer`).
- **Isn't the whole opcode table:** these 12 are overwhelmingly **actor/movement/state + login + net-driver**
  handlers. The combat/item opcodes (0x18/0x19/0x23/0x25/0x30/0x81 …) are **not** among them, so `+0xf190`
  is one handler **category**, not the entire protocol dispatch — the rest is in sibling container(s) and/or
  resolved only at run time. And the **opcode number** keyed to each handler is still the runtime list key
  (see the dispatch-runtime doc), so the number↔handler binding needs the **live `+0xf190` walk** (recipe in
  that doc): for each live list node, read its handler-thunk field → resolve the `JMP` target → match to the
  table above → read the node's opcode key.

## Verdict — **partly (static handler bodies settled; opcode keys + non-movement categories need the live walk)**
The 12 `+0xf190` handler bodies and payload layouts are settled statically. The opcode→handler *numbers*, the
≤1 undefined-region handler, and the combat/item handler container remain for the live `+0xf190` read on the
dev-server client (Section A).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
