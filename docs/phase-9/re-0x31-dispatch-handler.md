# 0x31 TCP opcode — handler logic + why the caller can't be pinned (2026-12-25)

Ghidra (static) on build-3794. The 0x31 handler region is `0x1456432a0` (scan-loop top) → `0x1456432c0`
(match test). This resolves the handler's logic and the `+0x198` / `+0x110` field semantics, and settles the
"find the 0x31 caller" sub-task as a structural blocker. No player data.

## The caller is not statically pinnable (confirmed)
0x31 is reached through the **indirect TCP-opcode jump table** (a RIP-relative switch, not an absolute
function-pointer array): `get_xrefs_to 0x1456432c0` returns **none**, and a byte-pattern search for the handler
address (8-byte and 4-byte) finds **no table entry** — the table stores *offsets relative to a table base*, not
the absolute handler address. So there is no call site that names 0x31; the dispatch is the generic opcode
switch computing the jump from the opcode byte. ⇒ "the 0x31 caller" is the shared TCP dispatcher, and it cannot
be bound to 0x31 specifically by any static reference. (Established blocker, re-verified, not a gap in effort.)

## What the handler does (scan-and-match)
It **iterates a UObject list** (RAX steps by 8 to R9 — 8-byte entries), UE-validity-checking each against the
object array (`[0x14c31bbd0]` = GUObjectArray base, `[0x14c31bbd8]` = count — the same globals Ghidra labels and
the type-4 / GiftVerCpp handlers use; `SAR 0x20; TEST 0x10200000` = the standard not-garbage/not-pending-kill
flag test). For each live entry `obj = [RAX]` it matches when:
- **`*(int*)(obj + 0x198) == 0`** (the match key), **or**
- it follows **`*(void**)(obj + 0x110)`** (a pointer to another object **of the same class** — the deref is
  then re-checked for validity and its own `+0x198 == 0`).
On the first match it calls **`FUN_145627fe0(target, payload[0], payload+8, …)`** (RCX=R14 context, EDX = first
int of the packet buffer R10, R8 = R10+8 = the rest) — the apply/dispatch of the 0x31 message to the matched
object. No match → the loop falls through and the frame unwinds (two `FUN_1456126b0` calls on globals
`0x14c658900/0x14c658908`, a 0x138-byte frame).

## `+0x198` and `+0x110` — semantics (SDK name needs the list class)
- **`+0x198`** = an **int status / match-key**; the handler selects the entry whose value is **0** (an
  "eligible/selected/alive-slot == 0" style flag).
- **`+0x110`** = a **pointer to another object of the same class** (a link: owner / target / paired record) —
  the handler checks the linked object's `+0x198` too, so both ends share the layout.
These offsets occur in many engine classes (SDK header: 0x198 and 0x110 are each used by dozens of structs), so
they **cannot be bound to one SDK field by offset alone**. Binding them needs the **class of the scanned list**,
which the dispatcher supplies via R10/RSI/R14 from the caller — and the caller is the indirect dispatch above,
so the class is not reachable statically from here. The resolvable facts are the **semantics** (status-int
match-key at +0x198; same-class link pointer at +0x110) and the **match→apply** shape (`FUN_145627fe0`).

---
Row: 0x31 — handler = scan a UObject list for the first entry with `int@+0x198 == 0` (optionally via the
same-class link `ptr@+0x110`), then `FUN_145627fe0(target, packet)`. Caller unpinnable: indirect RIP-relative
opcode jump table (no xref, no absolute pointer-table entry). `+0x198` = status/match-key int, `+0x110` =
same-class link ptr; exact SDK field names need the list's element class (supplied by the indirect caller).
Evidence: Ghidra disassembly of 0x1456432a0–0x1456432c0 (+ GUObjectArray globals, build-3794). Game data only; no
player data, no network addresses, no keys.
