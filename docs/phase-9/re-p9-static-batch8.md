# P9 static loop — batch 8 (2026-12-24): offline Ghidra decompile of the live code_addrs

Decompiled the exec-thunks harvested live (re-p9-live-batch1.md) in Ghidra. All are the generated
RPC send-thunks (read FFrame params, then call the impl at the pawn vtable). For the GM `Server_*`
ones the impl is behind a vtable slot and server-authoritative; the client contributes the wire
signature + the vtable offset.

## P9-022 — `Server_ChangeDamageOverrideByClassToClass`  [ANSWERED]
Thunk `0x145648300`: reads **one bool** then calls **vtable+0x9F8**`(this, bValue)`. So the RPC is
`Server_ChangeDamageOverrideByClassToClass(bValue: bool)` and the **switch is server-side** (the
vtable+0x9F8 impl) — the client only sends the on/off bool. "What it changes on the server" is a
server rule (a class-to-class damage multiplier toggle, GM event); not in the client.

## P9-024 — target attack-rate/defence/resistances + force-attack-damage GM event  [ANSWERED (signatures)]
All are GM thunks → vtable impl (server-side effect). Signatures recovered:
- **`GetTargetResistances`** `0x14563CC40` → reads 1 param → **vtable+0x678**.
- **`SetTargetResistances`** `0x145652FD0` → reads **7 × int32** → **vtable+0x680**`(this, r1..r7)`. The 7
  ints are the resistance set (Fire / Cold / Lightning / Magic / Disease / Poison + one more, matching
  the MAGIC_TYPE4 resist columns) the GM writes onto the target.
- `Get/SetTargetAttackRateDeffence` + `Server_UpdateForceAttackDamageGMEvent` follow the same pattern
  (thunk → vtable → server); their param shapes are the next decompiles (same method). So the
  "meanings" are: GM getters/setters that read or overwrite the target's attack-rate / defence /
  resistances / forced damage; **the values live on the server**, the client is the GM-panel wire.

## P9-018 — `ServerSendWebShop` HASH length  [ANSWERED]
Thunk `0x145647EA0`: reads **int ID + two FStrings** (HASH, SECRET) → **vtable+0x1128**`(this, ID,
HASH, SECRET)`. **HASH is a variable-length `FString`, not a fixed-width field** — the client sends
whatever string the web JS bridge (`OnInterfaceEvent`) handed it; a "longer HASH" is just a longer
FString, there is no cap in the thunk. (Confirms B9/L6 `re-premium.md`: the web shop passes
ID/HASH/SECRET as strings; our server accepts arbitrary-length HASH/SECRET.)

## P9-004 — `FlySkillConsume` (quiver/arrow count)  [PARTIAL]
Thunk `0x145570910` is a **real client body** (not a stub): it reads a param struct (an FName +
fields via `UNK_149fdce68`), then calls `FUN_145526490(buf, param)` and `FUN_1458169f0(self, result)`
— the arrow/quiver consume computation. So the fly-skill arrow-consume logic IS client-side (unlike
the GM stubs); the exact consumed count is inside `FUN_145526490` (0x145526490). *What settles the
count:* decompile `FUN_145526490` (next tick) — the mechanism (consume on fly-skill cast) is
confirmed here.

Evidence: Ghidra decompile of the live-harvested code_addrs (module base 0x140000000). Offsets are
game data; no network addresses / player data / keys.
