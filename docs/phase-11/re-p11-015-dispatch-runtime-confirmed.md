# P11-015 — zone-TCP opcode→handler dispatch: runtime-built (re-confirmed 2026-12-31, analysis 431,686)

Re-ran the static Ghidra scan after analysis advanced. The socket region is now defined enough to identify
the **mechanism**, which settles the long-open question: the opcode→handler map is **assembled at runtime**,
there is **no static opcode→handler table** in the image. (Confirms K385; corrects the stale anchor.)

## What's now pinned (image-relative, build 2026-12-23)
- `FMMOClinetSocket::HandleLogin` = **`FUN_14569efa0`** (prologue after INT3 padding at 0x14569ef9e;
  references the `"FMMOClinetSocket::HandleLogin %s"` string at 0x14a08b550). The old memory anchor
  `0x14562E2F0` was stale; the real socket handlers live in **0x14569xxxx**.
- HandleLogin is reached only via an **ILT jump-thunk** at `0x1456a5760` (`JMP 0x14569efa0`, one of a block of
  `JMP`+INT3 thunks for the socket handlers) and appears in `.pdata` (RUNTIME_FUNCTION BeginRVA 0x0569EFA0).
  It has **no direct code caller** and **no absolute function-pointer** anywhere in the image.

## The dispatch is a runtime-populated delegate map (not a static table)
`get_xrefs_to` the HandleLogin thunk points into **`FUN_1456b0699`**, a **registration** routine:
- it allocates a 0x28-byte delegate object (`FUN_141360e00(0x28,8)`), sets its vtable `DAT_149a4b588`, stores
  the handler thunk address `&LAB_1456a5760` (HandleLogin) into it, and
- inserts that delegate into a **map at `socket+0xf190`** via `FUN_1456a9210(<map>, <delegate>)`
  (the socket/dispatch object is reached through `RDI+0xb30 → +0x240 → +0x78 → +0x240`).
- The same routine registers a second handler (`&LAB_1456a54f0`) via `FUN_1456a60e0` just before.

So each opcode handler is wrapped in a delegate and **inserted into a runtime map at init**; the recv
dispatcher (`HandleReceiveInfo`, whose bad-opcode path throws via the exception thunks FUN_148c7fa10/90
registered in `.pdata`) looks the opcode up in that map. There is **no static array** that maps opcode →
handler — the association only exists after the registration code runs.

## Verdict — **not statically extractable; runtime-built (needs a live read)**
The handlers are real functions and are now located (0x14569xxxx), but the opcode→handler **map** is built at
runtime in the `socket+0xf190` delegate map. To get the actual opcode→handler associations you must read that
map at runtime — a read-only breakpoint on `HandleReceiveInfo` / the registration, or a dump of the live
socket object's `+0xf190` map. Static analysis (even fully complete) cannot produce the table because the
registration keys are resolved by executing init. This is the definitive answer for P11-015: it is a
breakpoint/live-dump item, not a static one. (HandleLogin `FUN_14569efa0` + the thunk `0x1456a5760` +
registration `FUN_1456b0699` + map offset `+0xf190` are pinned for that future live session.)

## Deep pass (2026-12-31, ran all 4 requested angles) — the opcode numbers are NOT static immediates
Pursued every angle to try to harvest a static (opcode, thunk, handler) table; the handler side is partly
recoverable, the **opcode side is genuinely runtime-bound**:
- **`FUN_1456a9210` (the map insert) takes no key** — it is a lock-free singly-linked-list *prepend*
  (`alloc 0x40 node; copy delegate fields; CAS onto the list head`), signature `(list_head, &delegate)`.
  So `socket+0xf190` is a **multicast/handler linked list**, not a keyed `TMap`; the opcode/filter lives
  *inside each delegate node* (node `+0x8`/`+0xc` dwords), compared by the dispatcher at recv time.
- **At each registration the handler thunk is a clean immediate** `LEA [0x1456aXXXX]`, but **the opcode
  bytes are computed/arg-supplied, not immediates** — e.g. the site at 0x1456b54c0 builds the delegate's
  opcode dword from `BL` / `byte [RSP+0x20]` / `R13B`, all set earlier from the registration function's
  parameters. The baked-in thunk makes each registration handler-specific, but the opcode comes from the
  (disconnected) init that calls it. The vtable xrefs (`0x149a4b588`, `0x14930c790`) are generic
  TDelegate/TFunction wrappers used program-wide, so they don't isolate the socket registrations either.
- **Thunk→handler resolution works** (ILT `JMP` targets): `0x1456a5760→0x14569efa0` (HandleLogin),
  `0x1456a5400→0x14569d390`, `0x1456a5580→0x14569e120` — all socket handlers in 0x14569xxxx. But **only 4
  socket methods carry log-string names** (`FMMOClinetSocket::HandleLogin/HandleReceiveInfo/HandleWalk/
  ConnectServer`); the rest (e.g. 0x14569d390, 0x14569e120) are **unnamed per-opcode packet parsers**
  (each reads a few bytes off the message and calls an apply fn), so even the handler set can't be fully
  *named* statically, only located.

**Conclusion:** the full opcode→handler table is **not statically extractable** — the handler thunks are
static but the opcode keys are assigned at runtime from a disconnected init, and the dispatch is a runtime
linked list. This holds after exhausting the construction-site, map-insert, create-function and thunk-scan
angles. The only complete source of the (opcode → handler) binding is the **live list** at `socket+0xf190`.

## No-debugger live-read recipe (for the next client session)
The dumper's raw `read_memory` can walk the map without a debugger once the socket pointer is known:
1. **Map:** at `socket + 0xf190` (the delegate container populated by the registration routines).
2. **Delegate object:** allocated 0x28 bytes, **vtable `0x149a4b588`** (`DAT_149a4b588`); it stores the
   handler **thunk** address (a `0x1456aXXXX` ILT thunk). A second delegate kind uses vtable
   `0x14930c790` / 0x20 bytes. Resolve a thunk by reading its `JMP` target → the image handler (e.g. thunk
   `0x1456a5760` → `FUN_14569efa0` HandleLogin). So: map entry → delegate → thunk addr → `JMP` target →
   handler name = one opcode's handler.
3. **Getting the socket pointer without a debugger:** the socket is a **native** `FMMOClinetSocket` (not a
   UObject, so not directly `read_find_instances`-able), owned by a UObject subsystem — most likely
   `UMMOClinetObjectMng` (RTTI name `MMOClinetObjectMng` in the image). Live steps: find that subsystem
   (`read_search_objects`/`read_find_instances "MMOClinetObjectMng"`), then read its fields for a pointer
   into a large heap allocation (the socket is a big object, >0xf190 bytes), then `read_memory(socket+0xf190)`
   and walk the container.
4. **Owner-field offset not pinned statically:** the registration routines (e.g. `FUN_1456b0699`) reach the
   socket through an indirect chain (`owner+0xb30 → +0x240 → +0x78 → +0x240`) and are lambda fragments with no
   clean caller the analyzer has connected, so the exact UObject field offset isn't resolvable from the
   static image yet. The live scan (step 3) finds the socket pointer directly; that's the pragmatic path.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
