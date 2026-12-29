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

## For Phase 9
Add `tcp:0x8f/0xd0` and `tcp:0x3f/0x46` (s2c, 128 B) to the catalog as known opcodes. To infer their **fields**,
either: (a) get a capture with **multiple** occurrences (a singleton gives no field variance to reason from)
from a session with a full zone login (so walk-tcp decodes it), or (b) take them from the server-side record
definition. Field decode is **recording/catalog-work**; the framing (opcode/sub/size/direction) above is
settled.
