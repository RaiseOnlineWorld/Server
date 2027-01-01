# P11-060 / P11-062 — anvil c2s↔s2c timing correlation + ServerPlayerRocoItem opcode (2026-12-31)

**Method:** decoded the designated zone-TCP captures with a timestamped copy of
`scripts/decode-official-session.js` (the shared script was **not** modified). The copy
(`<scratchpad>/decode_with_ts.js`) adds a second `tshark` field (`frame.time_relative`
alongside `tcp.payload`) and maps every reassembled zone-TCP frame's byte offset back to
the pcap packet that carried that byte, so each decoded `{dir,op,sub,len,hex,ascii}` row
gains a real `t` (seconds, capture-relative). Per-stream nonce auto-derived from each
stream's s2c `0x78`; `session-keys-*` never opened. Read-only; no ue5cedumper/x64dbg.
IPs redacted (`<ip>`); opcodes/hex/offsets shown.

---

## P11-060 — anvil: **0x82/0xf6 is a periodic anti-cheat heartbeat, NOT the anvil request** (overturns the earlier candidate)

Capture `phase3-anvil-20261212-203244…`, zone-TCP `<ip>:22000` **stream 3** (Lunaskar,
nonce8 `CB11J9DV`; s2c 37 433 frames / c2s 849 frames). c2s hist still shows
`0x82/0xf6 ×41` and s2c `0x19 ×155`, exactly as re-p11-060 reported — but with timestamps
the two are **uncorrelated**, and the 0x82/0xf6 payload is an anti-cheat status report.

### Verdict: 0x82/0xf6 = EAC_CLEAN (periodic integrity heartbeat)
The server's own opcode table names it: **`EAC_CLEAN = 0x82` ("CharCreateRequest /
anti-cheat marker")** (`server/components/zone-tcp-server.js` OP map). The decoded payload
is a constant anti-cheat status string, not an upgrade record:

```
t=326.603  82f6 ae01 00 0100 0100 0000 0500 "CLEAN"           01 00 ... 46852745 46852745 46852745   (len 38)
t=385.594  82f6 ae01 00 0100 0100 0000 0500 "CLEAN"           01 01 ... 47852745 46852745 46852745   (len 38)
t=695.354  82f6 ae01 00 0100 0100 0000 2b00 "RiseOnline-Is-Not-Running-As-Administrator!" 01 ...     (len 76)
```

- Fires on a **strict ~59.0 s metronome** (gaps: 58.99, 59.00, 59.02, 59.00 … s), with an
  occasional interleaved `…Not-Running-As-Administrator!` variant. A per-anvil-try packet
  would never be clock-locked like this.
- Payload is **constant** across all 41 frames: ASCII `"CLEAN"` + a repeated 4-byte tag
  `46852745`. The one change is cosmetic — the tag's first word flips `46→47` **once**
  (frame 1→2) and then is frozen for all 39 remaining frames; byte off-19 flips `00→01`
  the same once. (The earlier re-p11-060 reading of off-19 as an "upgrade level ticking up"
  and the trailing words as "stats growing per try" was an over-read: nothing increments
  per try — it changes exactly once at session start, then holds.)

### Timing evidence that 0x82/0xf6 does NOT drive the 0x19 results
For each of the 155 s2c `0x19` INVENTORY_EVENT results, the nearest **preceding
interactive** c2s op (excluding `0x02` move / `0x80` keepalive) is:

| nearest preceding c2s op | count (of 155 s2c 0x19) |
|---|---|
| `0x03/0x05` (inventory full-sync block) | **111** |
| `0x82/0xf6` (whatever EAC beat last fired) | 38 |
| `0x19/0x01` (c2s inventory event) | 5 |
| `0x18/0x01` (skill) | 1 |

And the gap from each `0x82/0xf6` to the next `0x19` is random and large — nothing like a
request→reply latency:

```
82@326.60 -> 0x19@332.73  gap 6.13s
82@385.59 -> 0x19@404.56  gap 18.97s
82@503.58 -> 0x19@506.26  gap 2.68s
82@562.60 -> 0x19@713.95  gap 151.35s   <- next 0x19 is 2½ min later
82@621.61 -> 0x19@713.95  gap 92.35s
82@751.42 -> 0x19@799.73  gap 48.31s
```

**Conclusion:** `0x82/0xf6` is the **EAC_CLEAN anti-cheat heartbeat** (~59 s cadence,
constant "CLEAN" status), independent of the anvil results. The count coincidence
("41 ≈ ~45 tries") is spurious — 41 beats over the ~1845 s session = one per ~45 s, i.e.
the heartbeat rate, not the try rate.

### What the anvil upgrade request actually is on zone-TCP: still unidentified
The s2c `0x19` results (inventory writebacks: `19 00 01 <8-byte itemkey LE> <value…>`) and
`0x34`/`0x14` slot/HP deltas are present, but **no distinct c2s opcode pairs 1:1 with them**.
Their most common interactive precursor is `0x03/0x05`, which is a periodic *full-inventory
resync* (166/134-byte blocks of 8-byte LE slot entries), not a per-upgrade request
(only 13/102 of the `0x03/0x05` frames have a `0x19` within 2 s). Consistent with the
capture README / inventory-sweep note that the anvil upgrade click is largely client-side /
not a dedicated zone-TCP c2s opcode. So P11-060's "which opcode carries the upgrade
request" remains open — but it is **not** `0x82/0xf6`, and no more UDP chasing is warranted
(re-p11-060 already showed `#306`/`#75` are 0× on UDP).

---

## P11-062 — ServerPlayerRocoItem #175: **not present in the captures → needs a recording**

#175 `MMOPlayerController_C.ServerPlayerRocoItem` = `{itemslot: ByteProperty, ItemNum:
IntProperty}` (kind-114 "use coin"), declared `NetServer|NetReliable`
(`data/c2s-rpc-registry.json` fieldIndex 175). Per re-p11-060 / sweep-anvil-roco it is
0× on zone-UDP in every capture, so it must ride zone-TCP.

### Search: no zone-TCP frame matches the `{Byte, Int32}` item-action shape
Decoded **all four** zone-TCP streams of the designated capture
`phase3-official-20261212-173003…` — `<ip>:23000` Haddar (stream 12, 5 965 c2s +
stream 6), `<ip>:22000` Lunaskar (streams 3, 9), `<ip>:27000` Dorion (stream 0). A
`{itemslot:Byte, ItemNum:Int32}` request would appear as a short c2s body = opcode +
1 byte + a small int. Scanning every c2s frame of body length 5–8 across all streams:

- **No 6-byte `[op][byte][int32]` frame exists at all** in any stream.
- The only `{Byte, Int32}`-shaped short frame is **`0x06/0x01`** (11-byte body:
  `06 01 | 01 | 7b01000000000000` = op/sub + Byte + an 8-byte LE field whose low 32 bits
  hold the int). It is **ruled out** — `0x06` is `TARGET_LINK_PAIR` (combat targeting),
  proven on the wire:
  - c2s `0601 01 7b01000000000000` value `0x17b=379` **equals the target field (B)** of the
    matching s2c `0x06` a→b relation `06 01 6f09…(A=0x096f) 01 7b01…(B=0x17b) 01 01`.
  - Frames come in combat bursts of ~7 identical frames ~1.3 s apart, then the id switches
    to the next monster (`0x17b→0x340→0x3a8→0x3a7`), tracking the grind in Haddar/Lunaskar.
  - So the leading `01` is a link on/off flag (not an item slot) and the int is a target
    **actor id** (not an ItemNum). The `{Byte,Int32}` match is coincidental.
- Other short c2s opcodes present (`0x16/*` mode-flag + 4-byte itemkey, `0x22/*` 3-byte,
  `0x29/*` TIME_EVENT buff = int32+0x69 tag, `0x19/0x01` inventory event = 8-byte itemkey,
  31/40 B) are each accounted for and none is a slot-byte + item-number pair.

### Disposition
The kind-114 **coin-use action was simply not performed** in `173003` (a combat / exp /
death-penalty / loot-box session) nor in the anvil capture — there is no coin-use frame to
find, not a decode failure. The zone-TCP opcode for `ServerPlayerRocoItem` **cannot be
pinned from the current capture set → needs a recording** of a session where a kind-114
coin item is actually used (watch `<ip>:22000/23000/27000` c2s for a new short opcode that
carries one slot byte + one small int, correlating with an s2c `0x19`/`0x34` inventory
writeback). Static shape `{itemslot:Byte, ItemNum:Int32}` is the client declaration only.

---

## Artifacts (scratchpad, not repo)
- `<scratchpad>/decode_with_ts.js` — timestamped decoder copy (shared script untouched).
- `<scratchpad>/decoded/ts-<ip>-22000-s3-{c2s,s2c}.jsonl` — anvil stream 3 (timestamped).
- `<scratchpad>/dec173003/ts-<ip>-{23000,22000,27000}-s*-{c2s,s2c}.jsonl` — roco capture.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
