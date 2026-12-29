# K368 (2)(3) — ReporterId + ClientSpyMod, native (live reflection + Ghidra, 2026-12-26)

Via the live ue5cedumper (game pid, UE 5.08, build 3794) bridged to Ghidra by address. Image-relative
(0x14…) addresses are the live build-3794 module (base 0x140000000); the Ghidra static binary is the
2026-12-23 build, so only functions that did not shift between the two decompile there (see the mismatch
note).

## (2) ReporterId — the client never consumes it
`ModularPlayerCharacter_C.ClientReceiveMacroReporting(ReporterId : int32, IsGMReporter : bool)` is a **thin
Blueprint event stub** (54 bytes of bytecode): it only copies the two incoming locals into the custom-event
frame vars (`K2Node_CustomEvent_ReporterId`, `K2Node_CustomEvent_IsGMReporter`) and raises the event; the
locals are read, never stored or looked up. The event opens the kind-2 MacroProtection captcha, which (per
re-k363f) has no reporter/name field. So the client **never resolves `ReporterId` to a name and never
displays or stores it** — the reported player cannot see who reported them. `ReporterId` is a server-set
int32; its kind (user/character/session) is defined server-side and cannot be determined from the client,
which treats it as an opaque passthrough. (Given the login URL distinguishes `MyUserId` vs `MyCharacterId`
and the field is named `ReporterId`, a user/account id is the most likely, but the client does not prove it.)

## (3) ClientSpyMod — exec dispatches GMID to the native _Implementation
`ModularPlayerCharacter_C.ClientSpyMod(GMID : int32)` is **native**. Its UFunction exec
(**0x1455667D0**, decompiled) is the standard UE thunk: it reads `GMID` off the FFrame and calls the pawn's
**virtual `_Implementation` at vtable+0xA20**:
```
(**(code **)(*this + 0xA20))(this, GMID);   // ClientSpyMod_Implementation(GMID)
```
So the real spy handler is the ModularPlayerCharacter/MMO_Native_Player virtual method at **vtable offset
0xA20**. In the live build-3794 process that resolves to **0x14581F5B0** (the pawn vtable at 0x149FF42A0,
+0xA20). The handler takes only `GMID` (the asking GM's id, for routing the result back); the exec passes
nothing else.

**Body not yet read** — 0x14581F5B0 is a build-3794 address and the loaded Ghidra binary is the 2026-12-23
build, so it is not a defined function there (the exec aligned between builds; this deeper address did not).
To read the `_Implementation` body (whether it starts a macro/key-press check like the captcha and which
c2s it answers to the GM), load the live build-3794 `RiseOnline-Win64-Shipping.exe` into Ghidra (then
vtable+0xA20 → the handler), or disassemble 0x14581F5B0 live. The dispatch (GMID → vtable+0xA20) is the
settled part.

## Build-mismatch note (method)
ue5cedumper reads the **live build 3794**; Ghidra holds the **2026-12-23** build. Live→Ghidra bridging by
address works only where the function did not move between builds. For deep native bodies (this
`_Implementation`, the kick `ConnectResult` handler, the 0x84 gate) the reliable path is to point Ghidra at
the live build-3794 binary, or to disassemble the live addresses through ue5cedumper. UFunction exec thunks
(like 0x1455667D0) tend to align; their `_Implementation`s do not.
