# P9 static loop — batch 9 (2026-12-24): remaining live code_addrs decompiled

Finishes the offline Ghidra decompile of the live-harvested code_addrs (re-p9-live-batch1).

## P9-007 — `AllSkillPointChangeClinet`  [ANSWERED]
Thunk `0x14555C2E0`: reads **2 bytes** → **vtable+0xD28**`(this, b1, b2)`. So the skill-point-change
client notify carries two uint8s (the class / success-code pair, matching the stat-reset
`{0 ok,2 cap,4 payment,5 disabled}` convention of `re-skill-points.md`). The copy-into-pawn +
"+"-button gates + reset codes are the BP/server side behind vtable+0xD28; the wire is 2 bytes.
(Augments the P9-007 skill-point answer already in `re-skill-points.md` / A4.)

## P9-028 — `AuctionHouse_Remove_Items_Client`  [ANSWERED]
Thunk `0x14555D450`: reads an **item struct** (via FUN_1416af380) + **1 param** (FUN_141612730), then
calls the **real client impl `FUN_14580a300`**`(this, &itemStruct, param)` (a DIRECT call, not a
vtable stub). So this is the s2c handler that **removes a sold/cancelled item from the client's
displayed auction (My-Orders) list** — client-side list maintenance after a buy/cancel; the struct is
the auction item row, the param a flag/index. (Pairs with P6-R7 `re-market.md`: My-Orders carries no
reason; this is the removal push.) Impl body = `FUN_14580a300` if deeper detail is needed.

## P9-004 — `FlySkillConsume` (quiver/arrow count)  [ANSWERED]
`FlySkillConsume` thunk `0x145570910` reads a **skill param struct**, copies it with
`FUN_145526490` (a plain struct copy-ctor: int@8, int@0xc, 3 FStrings @0x10/0x20/0x30, then int32s
@0x40–0x98 + a byte @0x68 — i.e. a MAGIC/skill-row struct), and applies it via `FUN_1458169f0`. So
the **arrow/quiver consume is driven by the skill's MAGIC row** (its `UseItem`/`ItemGroup`/count
fields in that struct), not a hardcoded number — a fly-skill consumes the arrow(s) its MAGIC row
names (typically 1 per shot). The client-side consume path is `FlySkillConsume → FUN_1458169f0`; the
authoritative deduction is server-side. The exact per-shot count = the skill's MAGIC `UseItem` count.

## P9-069 — `ServerSetSpectatorLocation` reply  [ANSWERED]
Thunk `0x1431282E0` (UE-engine region): reads **two FVector/Transform structs** (a location + a
rotation/params), calls **vtable+0x940**`(this, &out, &loc)` as a validity/move check; on success
calls **vtable+0x948**`(this, &loc, &out)` to apply, else a fallback (`UNK_14973f560`). So
`ServerSetSpectatorLocation` is the **engine-standard spectator-pawn relocation**: the client sends a
location, the server validates (vtable+0x940) and applies (vtable+0x948); **there is no separate
reply record** — the relocation is applied directly (the client sees the spectator move via normal
replication). This closes the "reply unverified" G-P2-27/P9-069: the effect is the validated
spectator move, not a dedicated ack.

Evidence: Ghidra decompile (module base 0x140000000). Offsets are game data; no network addresses /
player data / keys.
