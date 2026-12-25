# Phase-9 live batch 1 (2026-12-24): native RPC bodies from the in-world client

Live sitting on OUR dev server (client 17.0.0, DLL build 3794, pid 22396, zone 7000 Dorion, test
char authority 0). Passive reads only — no writes to the game, no dev-DB writes. No player/character
names, ids, or addresses.

**Method / validity:** the UE5Dumper bridge gives each UFunction's live native `code_addr`
(`read_function_code`); the local Ghidra image (2026-11-24 unpacked exe, base 0x140000000) decompiles
that address coherently and name-consistently — e.g. `0x1431282E0` is a textbook
`ServerSetSpectatorLocation` exec thunk — so this address region is stable between the 2026-11-24
binary and live build 3794, and the decompiles below are build-accurate. Blueprint functions return an
empty `code_addr`; their params are read from bytecode via `read_function_props`. Exec-thunk shape:
each param is deserialized from the FFrame (`FUN_1416af380`/`FUN_14168b2f0`/… readers +
`func_0x1416ce310/2e0`), then the impl is called through the component vtable.

## P9-069 — `ServerSetSpectatorLocation` (code 0x1431282E0)
Deserializes **two FVectors** (location + a second vec), calls **`vtable+0x940`** (a validate/can-set
predicate); on true calls **`vtable+0x948`** (apply), on false logs (`func_0x1415d1050(&UNK_14973f560)`)
and does nothing. **No reply/ack is sent** from the thunk. ⇒ confirms G-P2-27: the client decodes it,
the server validates+applies, and emits no verified reply — Phase 1 sending nothing back is correct.

## P9-022 — `Server_ChangeDamageOverrideByClassToClass` (code 0x145648300)
Deserializes **one bool** (`aiStackX_8[0] != 0`), calls **`vtable+0x9f8(this, bValue)`**. ⇒ it is a
plain on/off toggle dispatched to the component vtable slot 0x9f8; the switch enables/disables the GM
class-vs-class damage override. The flag's consumption is inside the 0x9f8 impl (server-authoritative,
behind the vtable).

## P9-024 — GM target-stat setters (all on the same component, outer 0x7FE8DDFCC330)
- `SetTargetResistances` (code 0x145652FD0): **7 ints** → `vtable+0x680`.
- `SetTargetAttackRateDeffence` (code 0x145652D70): **8 ints** → `vtable+0x698`.
- `Server_UpdateForceAttackDamageGMEvent` (code 0x14564CE40): **(FString, int32)** → `vtable+0x818`.
The first reader of each setter (`FUN_14168b9d0`) differs from the trailing `FUN_14168b2f0` int readers,
so the leading field may be a wider/handle value and the rest are the per-channel stat values. ⇒ their
meanings now rest on the decoded param counts + vtable dispatch, not names only: resistance set = 7
values, attack-rate/defence set = 8 values, force-damage event = a name/label string + one value. The
`Get*` siblings are the read-back getters of the same slots.

## P9-018 — `ServerSendWebShop` (code 0x145647EA0)
Deserializes **(int32, FString, FString)** → `vtable+0x1128(this, int, str1, str2)`. The HASH is a
**variable-length FString** (standard length-prefixed string in the thunk) — there is **no fixed HASH
width** on the wire, so a longer HASH simply carries more bytes (the kept cart/contents); nothing in
the send path caps it. (A11/B9 established the call exists with no BP body; this is the native shape.)

## P9-002 — `CreateNftCharter` (code 0x145634800)
Deserializes **(int32, FString, FString)** → `vtable+0x1100(this, int, str1, str2)`. This maps 1:1 to the
row's three fields: **int32 = PlayerID, FString #1 = WalletAddress, FString #2 = ProtectionPassword**
(thunk order = declaration order). The native only forwards them; **what fills them is the Export
Character Scroll (item 810412000) right-click NFT window** on the UI/BP side (the wallet/password the
player enters + the own PlayerID), not the native thunk.

## P9-004 — `FlySkillConsume` (code 0x145570910)
Not a simple scalar RPC: it deserializes a **struct** (reader `FUN_1416af380` into a local with three
FString members pre-inited via `FUN_1412dec90`), builds a working copy with **`FUN_145526490`**, then
applies via **`FUN_1458169f0(this, result)`**. ⇒ the quiver/arrow-count check and the consume live in
`FUN_145526490` (compute) → `FUN_1458169f0` (apply); the RPC carries the skill/consume struct, not a
bare count. (Deeper field split is a follow-up decompile of `FUN_145526490`.)

## P9-006 — `MultiCastAlanEmiter` (Blueprint; empty native code_addr)
BP NetMulticast. Params (from bytecode): **`ArenaLocation` : ArrayProperty** (the area/"Alan" points)
and **`Tringer Notityf Fx` : ObjectProperty** (the trigger-notify FX object). ⇒ it broadcasts an
area-emitter FX at an array of locations; the Blueprint side holds only the effect (as expected), the
authority is native. `MultiCastAlanNiagra` is the Niagara-variant sibling. (UserStatus 4 "BLACK" is a
separate enum item, not part of this multicast.)

## P9-007 — `SendSkillPoint` (Blueprint; empty native code_addr) — partial
BP function. Params (from bytecode): **`Class` : ByteProperty** (the job/class enum) and
**`SkillPoint` : ArrayProperty** (the per-skill point array). ⇒ the skill-point sync carries the class
byte + the point array. (The "+" gates / reset codes / redistribution cost of P9-007 are separate BP
nodes — next kismet pass.)

## P9-116 — `InitNpcClinet` (code 0x14563DFD0) — G-P3-19 closed
Params `(int32, FString, u8, int32, int32, int32, u8)` → `vtable+0x1240`. The two byte fields (one of
which is `BoxDropType`) are read with the **generic uint8 reader (`FUN_14168ad70`)**, and
`read_function_props` reports **no reflected enum property** (empty, only FFrame param stores). ⇒ the
`BoxDropType` Enum pointer is effectively **null/unused at the wire level** — it is a raw uint8, exactly
the "expected null" prediction. Phase 1 sending only town NPCs with `BoxDropType = 0` is safe; any
non-zero value is still just a byte.

## batch-17 follow-up — c2s 0x27/0x31 `party_set_target` native send
`SendPartyTargetId` (code 0x1455AD6E0) is the exec thunk: deserializes **one int32** → send body
**`FUN_1456dbf20(this, target_id)`**. `FUN_1456dbf20` writes, when the socket (`this+0x68`) exists:
byte **0x27**, byte **0x31**, then the **int32 `target_id` appended verbatim (4 bytes, no transform)**,
and flushes via the socket object (`+0xd8` → `vtable+0x30`). ⇒ confirms batch-17: the wire is
`[0x27][0x31][i32]` and the i32 is exactly what the BP passes as the current-target id (the native does
not convert it), so the id-kind (the selected pawn's IRep-as-i32) is set entirely by the BP caller. The
party-frame **receiver registry** (which `ReplicationType` the echo resolves with) is still the one open
bit — the s2c 0x31 receiver, next pass.

---
Rows ticked: P9-069, P9-022, P9-024, P9-018, P9-002, P9-004 (partial), P9-006, P9-007 (partial), P9-116,
batch-17 0x31. Evidence: live `read_function_code`/`read_function_props` on pid 22396 (build 3794) +
Ghidra decompile at the returned addresses. Binary code addresses only; no network addresses, no player
or character data, no keys.
