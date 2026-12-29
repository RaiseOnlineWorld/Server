# K368 — ClientSpyMod body + build identity (live == 12-23) (2026-12-26)

## Build identity: no new patch — live build 3794 IS the 12-23 build
Checked whether the installed live client (ue5cedumper build 3794) differs from the 2026-12-23 binary
Ghidra loaded:
- On-disk `RiseOnline-Win64-Shipping.exe` = 96,463,264 B; the Ghidra copy
  `…-2026-12-23_notrunnable.exe` = 330,284,544 B; sha256 differ; both version resources are blanked
  (`UE5-CL-0`). **The hash/size difference is packed-vs-unpacked, not a patch** — the on-disk exe is the
  Themida-packed shipping binary and the Ghidra copy is the unpacked in-memory dump.
- Decisive test: the bytes at **0x14581F5B0** are **byte-identical** between the live process (read via
  ue5cedumper) and the Ghidra DB:
  `44 0F B6 81 50 2D 00 00  45 84 C0  0F 94 C0  88 81 50 2D 00 00  33 C0  45 84 C0  0F 44 C2  89 81 54 2D 00 00  C3`.

So **the live client is the same build as the 2026-12-23 binary we serve — no new official patch**, and
**ue5cedumper live addresses map 1:1 into the 12-23 Ghidra DB**. The earlier "No function found at
0x14581F5B0" was only because the cancelled auto-analysis never *defined* a function there; the bytes are
present and can be read/disassembled directly. This is the working bridge for the remaining native bodies:
get the live address from ue5cedumper → `read_memory`/`disassemble_bytes` at that address in Ghidra.

## (3) ClientSpyMod — the real handler (verified)
`ClientSpyMod(GMID : int32)` (native). Exec 0x1455667D0 reads GMID and calls the pawn virtual
`_Implementation` at vtable+0xA20 = **0x14581F5B0**. Disassembled (9 instructions, verified):
```
MOVZX R8D, byte [RCX+0x2D50]      ; r8 = current "spied" flag
TEST  R8B, R8B
SETZ  AL
MOV   byte [RCX+0x2D50], AL        ; this.byte[0x2D50] = !flag   (toggle spy on/off)
XOR   EAX, EAX
TEST  R8B, R8B
CMOVZ EAX, EDX                     ; if flag was 0 -> EAX = GMID
MOV   dword [RCX+0x2D54], EAX      ; this.int[0x2D54] = (enabling) ? GMID : 0
RET
```
So `ClientSpyMod` is a **pure toggle on the player pawn**: it flips the "being spied" flag at
`pawn+0x2D50` and, when **enabling**, stores the watching GM's id at `pawn+0x2D54` (clears it to 0 when
disabling). It does **not** itself run a macro check, open a captcha, or send any c2s answer — it only
**arms the spy state**. The actual detection/report happens elsewhere (the client's macro-detection path
reads `pawn+0x2D50`/`+0x2D54` and, when it fires, reports to the stored GMID). So the GM `spy` command's
immediate client effect is just these two field writes; the "answer to the GM" is whatever the
macro-detector sends later, keyed by `pawn+0x2D54`.

## Next (now unblocked by the 1:1 bridge)
With live==12-23 confirmed, the remaining K368 native bodies are reachable the same way (ue5cedumper live
address → disassemble in the 12-23 Ghidra DB), keeping reads small per the RAM budget: (1) the
`ConnectResult`/OnKickSuccess path and (4) the 0x84 writer's gate byte + its setter. The 12-04 doc anchors
(FUN_1457B2B00, 0x14C48F1EA) are a different build and do not apply; the live (=12-23) addresses do.
