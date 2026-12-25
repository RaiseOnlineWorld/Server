# G-P2-14 — Socket.IO reconnect sends a 12-byte path with a byte < 0x20 (2026-12-25)

Static attempt on the build-3794 image (`RiseOnline-Win64-Shipping-2026-12-17_unpacked_crcH4.exe`) while
auto-analysis is still running. **The exact stray byte is NOT yet proven — this records the findings and the
two routes that will prove it, without guessing** (per "we write no code on a guess"). No player data.

## What static established
- The old-build addresses have **shifted** in the 12-17 image. The old `UE_WebSocket_BuildSocketIOUrl`
  @`0x1453a7e40` is now inside `FUN_1453a7de0`, which decompiles to **Blueprint-VM code** (it dispatches to
  `FUN_1416ce2e0`, the UE "Encountered an undefined opcode …" / `ScriptCore::UndefinedOpcode` handler), **not**
  a URL builder. So 0x1453a7e40 / 0x1453d8330 / 0x1453d3e00 from the old build do **not** map to the socket.io
  code here — they must be relocated via the string, not reused by address.
- The literal **`/socket.io/`** is present at **`0x149e9d640`** (11 bytes: `2f 73 6f 63 6b 65 74 2e 69 6f 2f`).
  Its code xrefs are **not indexed yet** (auto-analysis `analyzed:false`), so `get_xrefs_to 0x149e9d640`
  currently returns none — the real URL builder (the function that loads this string) can't be pinned until
  analysis finishes or the reference analyzer runs.

## Mechanism hypothesis (UNPROVEN — do not code against it)
The first connect sends the clean 11-byte `/socket.io/`; the reconnect of a stale instance sends 12 bytes =
`/socket.io/` + one byte < 0x20, then `?EIO=4&transport=websocket&t=…`. The shape is consistent with a
**length byte leaking into the path** on the reconnect build: the stored base path FString (kept for reuse) is
converted TCHAR→UTF-8, and a **length prefix** (`0x0B` = 11, or `0x0C` = 12 if the null terminator is counted)
is written into the buffer instead of staying metadata. That matches the controller's 0x09/0x0C guess (0x0C =
12). But this is an inference from the symptom, not from the builder's code — **not to be used as the fix
input.**

## The two routes that prove it (pick one)
1. **Static, once analysis finishes (preferred, no game needed):** run the reference analyzer / wait for
   `analysis_status.analyzed == true`, then `get_xrefs_to 0x149e9d640` → the real builder → decompile it and
   read the exact byte written after `/socket.io/` (and whether it is the stored FString's length). I will do
   this the moment analysis completes.
2. **Live breakpoint (direct, needs the game + x64dbg):** with the client on our server, break on the
   reconnect URL builder (found via the `/socket.io/` xref above once analysis is up, or by the stored-base-URL
   pointer at the reconnect state object `+0x18`/`+0x20`), trigger a reconnect, and read the 12 path bytes from
   the built buffer. The controller said the user can open the game for this.

⇒ **Settle:** G-P2-14 is blocked only on the builder's location, which needs analysis to finish (then I give
the exact hex by decompiling the string's xref) or a live breakpoint. The 0x0C-length-leak hypothesis is the
lead but is explicitly unverified.

---
Row status: G-P2-14 — static narrowed (old addrs shifted = BP VM, not the builder; `/socket.io/` at
0x149e9d640, xrefs pending analysis); exact stray byte UNPROVEN. Next: `get_xrefs_to 0x149e9d640` after
analysis → decompile the builder, or a live reconnect breakpoint. Evidence: FUN_1453a7de0/FUN_1416ce2e0
decompilation + the `/socket.io/` string locate (build-3794 image). Game data only; no player data, no
network addresses, no keys.
