# Phase-9 P9-084 (G-P3-104) — the client usable-flag test is a stub; the reset's check is server-side (2026-12-24)

Live read on the running client (build 3794, pid 16084) + Ghidra. No player data.

## Finding
`MMO_Native_Player.CanUseItem` (the native item-use eligibility check) is the exec thunk at code
**0x14555F080**: it deserializes **two int32** (itemNum, slot) and calls the impl
**`func_0x140f30870(self, itemNum, slot)`**, returning its bool to the out-param.

Reading the impl's live bytes at **0x140f30870** gives **`B0 01 C3`** = **`mov al, 1 ; ret`** — i.e. the impl
**returns `true` unconditionally** (a stub; it ignores its args). (My 2026-11-24 Ghidra image maps 0x140f30870
to an unrelated TLS function, confirming the build-3794 impl differs; the live bytes are authoritative.)

⇒ **P9-084 answered:** the client's usable-flag test (`CanUseItem` → 0x140f30870) is a **no-op stub that
always says "yes"**, so the client never blocks an item use on its usable flag. The actual "the reset looks
for item 810410600 (Reset Scroll) **with a usable flag** before charging gold" check is therefore **enforced
server-side**, not in the client body — which is exactly the G-P3-104 observation that "the reset's item
payment skips the body's usable-flag test". The client sends the use/reset request; the server validates the
Reset Scroll's usable flag and the gold. Our server should replicate that server-side check (Reset Scroll
present + usable → consume it; else charge gold), since the client does not gate it.

---
Row ticked: P9-084. Evidence: live `read_function_code` (CanUseItem → 0x14555F080) + Ghidra decompile of the
thunk + live `read_memory(0x140f30870)` = `mov al,1; ret`. Binary addresses/bytes are game data; no player
data, no network addresses, no keys.
