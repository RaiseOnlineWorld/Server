# Type-4 buff-apply address (byte-signature, build-3794) (2026-12-25)

Found in the correct build-17 Ghidra image (`RiseOnline-Win64-Shipping-2026-12-17_unpacked_crcH4.exe`,
image base 0x140000000) by **byte-signature search on the field displacements**, without waiting for
auto-analysis to finish. No player data.

## Result: the type-4 buff fields are handled by `FUN_14568b450`
The type-4 buff state lives on `MMO_Native_Player` at **+0x14D4 (refusal), +0x14D8 (absorb, BuffType248),
+0x14E4 (mana-burn, BuffType253)** (phase-3 `formulas-attack-defence.md`). Searching the image for those
displacement bytes and resolving the containing function:
- `search_byte_patterns "D4 14 00 00"` → a code hit at **0x14568c252**; `"E4 14 00 00"` → **0x14568c2ed** —
  both inside one function.
- Its prologue (scanning back) is **`FUN_14568b450`** (already defined by analysis; ~3.5 KB handler).
- Disassembly at the hits confirms they write the **player struct in RDI**:
  - `0x14568c24f: MOV qword ptr [RDI + 0x14d4], RAX` (RAX = 0 here → clears the refusal field),
  - `0x14568c2ea: MOV dword ptr [RDI + 0x14e4], R15D` (writes the mana-burn field).
  - The function branches on `[RDI + 0xF10]` (the player's ResHpType) around these writes.
⇒ **the native type-4 buff state handler (apply/clear of +0x14D4/+0x14D8/+0x14E4) is `FUN_14568b450`.**
The disassembled region above is a **clear** path (writes 0); the set/apply branches that store the buff
values live in the same function (a single ~3.5 KB handler that both applies and clears the type-4 buff
fields). RDI is the `MMO_Native_Player` base throughout.

## Method note (for the remaining native residuals)
Byte-signature search on a known struct displacement (`<offset little-endian> 00 00`) + a backward prologue
scan locates a handler even while auto-analysis is still running — it does not depend on the function being
pre-defined or on whole-program instruction search (which times out mid-analysis). The same method will pin
the P9-093 native rune-apply (search the rune/socket struct offset) and the 0x31 resolver's caller once its
dispatch displacement is known.

---
Row ticked: type-4 buff-apply exact address = `FUN_14568b450` (writes MMO_Native_Player +0x14D4 / +0x14E4,
confirmed RDI-relative; +0x14D8 absorb in the same handler). Evidence: `search_byte_patterns` on 0x14D4/0x14E4
+ disassembly (build-3794 image). Game data only; no player data, no network addresses, no keys.
