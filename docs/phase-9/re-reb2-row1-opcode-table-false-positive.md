# RE-BATCH-2026-12-27b row 1 — the static "opcode table" lead is a movement VTABLE (not the dispatch) (2026-12-27)

Pursued the peer's row-1 static suggestion (find where a known zone handler is stored into a dispatch
table). **Result: the lead is a false positive — the table found is a C++ movement-component vtable, not
the zone-TCP s2c opcode→handler dispatch. The opcode map + 0x8f/0xd0/0x3f/0x46/0x81 layouts remain
UNRESOLVED.** Caught by verifying (decompiling) before claiming — same discipline as the earlier `.pdata`
retraction. Read-only Ghidra + ue5cedumper only; **no debugger was attached** (no AC risk incurred).

## What looked promising, and why it's wrong
- `search_byte_patterns` for the pointer to `FUN_145756720` (the function the old worklist called "the 0x24
  speed chain") found it at `0x14a01a928`, inside an 8-byte-pointer array at base `0x14a01a808`. The entry
  sat at `base + 0x24*8`, undefined slots repeated a common stub `0x1412B8B10` — it **looked** like an
  opcode-indexed dispatch table.
- **Decompiling the entries disproves it** — they are `UCharacterMovementComponent`-style **physics
  virtuals**, not packet parsers (none read a byte/int field stream):
  - slot 0x3f → `FUN_142A57650`: velocity / step-move math (calls movement vtable +0x558/0x578/0x790).
  - slot 0x46 → `FUN_142A3EB50`: **`CheckWaterJump`** (the literal string is in the function) — water-jump physics.
  - slot 0x81 → `FUN_142A6B190`: thin forwarder to a movement vtable slot (+0xab8).
  - slot 0x8f → `FUN_142A64180`: velocity/accel clamp over movement-struct floats (+0xb4/0xc0/0xc4/0xd0).
  - slot 0xd0 → `FUN_142A4FEA0`: returns a vector or `FLT_MAX` defaults (a bounds getter).
- So `0x14a01a808` is the **vtable of a movement component**; "entry[0x24] = FUN_145756720" is **vtable slot
  0x24** (a movement virtual), not opcode 0x24. (Live check: `ue5cedumper read_memory 0x14a01a928` =
  `FUN_145756720` at runtime too — i.e. a genuine, un-rebuilt vtable, which only confirms it is a vtable,
  not the dispatch.)

## Corrections
- **`FUN_145756720` is a movement-component virtual** (invoked via the vtable → explains its "no direct
  callers / only `.pdata` xref"). It is **not** "the 0x24 speed handler" nor a zone-dispatch entry — correct
  the earlier `[[re-live-reflection-worklist]]` attribution.
- The zone-TCP s2c **opcode→handler map** and the **0x8f/0xd0, 0x3f/0x46, 0x81** parse layouts are **still
  open**. The dispatch remains not-statically-pinnable (virtualized/runtime). The remaining route is a
  **read-only HW breakpoint on the actual recv dispatch** on a live client — user-approved "if necessary",
  but free RAM hit 0.2 GB and the client had to be closed before a debug session; deferred to a future
  window. No debugger was attached this session.
