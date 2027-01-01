# The two uncatalogued TCP records from K385 (2026-12-27)

K385's section A (not in catalog) surfaced two records, both only in `official-20261225-180854` (12-25,
build 2026-12-17). Framing from `capture_tally` (which decodes the zone-TCP opcode/sub after decrypt):

- **`tcp:0x8f/0xd0` s2c** — 1×, **128 B fixed**, at 18:33:53 (walk-tcp frame ~126219).
- **`tcp:0x3f/0x46` s2c** — 1×, **128 B fixed**, at 18:45:22 (walk-tcp frame ~172601).

## What's settled vs open
Settled: opcode + sub-opcode + direction (s2c) + exact size (both **exactly 128 bytes**) + single occurrence
mid-session. The matching 128-byte fixed size, singleton nature and s2c direction suggest a **fixed-struct /
token-style record** (not a variable-length gameplay stream).

**Fields NOT decodable from the current tools:**
- No catalog layout exists (that is why they are section A), so neither tool emits fields.
- `walk-tcp` on `official-20261225-180854` reports **0 zone-TCP streams** — this capture is a no-fresh-login
  reconnect, so walk-tcp counts it by first byte and cannot show the decrypted record bytes (`capture_tally`
  decrypted enough to read the opcode/sub framing, but it masks content by design, R-SEC-1/K125).

## ⚠ RETRACTION — the earlier opcode→handler mapping was wrong (.pdata, not the jump table)
An earlier version of this doc mapped 0x8f→`FUN_1456308f0` and 0x3f→`FUN_14562ef80` via a "jump table" at
`0x153777268`. **That is withdrawn.** `0x153777xxx` is the binary's **`.pdata` exception table** —
12-byte `RUNTIME_FUNCTION` entries `{BeginAddress, EndAddress, UnwindData}` as image-relative RVAs, not a
switch jump table. Tells: (1) no code xref LEAs the "base"; (2) my 4-byte "slots" alternated code RVAs with
`.xdata` RVAs (the Unwind field); (3) read "targets" landed in INT3 padding *before* 16-aligned function
starts — those were `EndAddress` RVAs (function ends), and the Ghidra xref `0x1537774a0→FUN_1456308f0` was
simply that function's `.pdata` `BeginAddress`. So the handlers I decompiled were just functions adjacent in
`.pdata`, **not** confirmed to be the 0x8f/0x3f/0x81 handlers. The 128 B-vs-10 B size mismatch was the symptom.

## What IS solid (keep)
- **`FUN_14168b370` = `FByteProperty`** (`L"FByteProperty"`) → a **1-byte** field reader (often an enum);
  **`FUN_14168b8f0` = `FIntProperty`** (`L"FIntProperty"`) → an **int32** field reader. These are the shared
  zone-TCP field deserializers; any correctly-identified handler's field types read off these calls (+ the
  deserialize helpers `FUN_1416ce8e0`/`FUN_1416ce910` using the reader context `param_2`: `+0x20` counter,
  `+0x88` buffer, `+0x18`). This generalises once the right handlers are found.
- Framing (opcode/sub/size/direction) from `capture_tally` (top of this doc) stands.

## Still open — needs the REAL ZoneDispatcher on 12-23
The peer's old `MMOClient_ZoneDispatcher @0x14563E780` (switch(payload[0]-1)) shifted; `0x14563E780` is a
tiny unrelated function on 12-23. The dispatcher must be relocated by finding the actual switch function
(not via `.pdata`): e.g. the socket recv path (old `FMMOClinetSocket::HandleLogin @0x14562E2F0` region) that
reads `payload[0]`, or the live client. Until then the 0x8f/0x3f field layouts are **unknown** (the earlier
`[u8,i32,u8,i32]` / `[i32,i32[]]` guesses are withdrawn). Framing + the reader identities above are the
reliable parts.
