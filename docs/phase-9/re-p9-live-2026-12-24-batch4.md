# Phase-9 live batch 4 (2026-12-24): passive native reads (FlySkillConsume, auction remove, nation change)

Second in-world sitting (our dev server, client 17.0.0, DLL build 3794, pid 28300, in-world). Passive
reads only — no game writes, no dev-DB writes, no player/character data. Code addrs are module-stable
(same build) so the Ghidra decompiles hold across the pid change.

## P9-004 — `FlySkillConsume` quiver/arrow consume path
Exec thunk (code 0x145570910, batch 1) reads the consume struct → copy `FUN_145526490` (a plain ~0x98-byte
struct copy, 3 FStrings) → apply **`FUN_1458169f0`**. The apply:
- gates on the pawn state (`param_1+0x5d & 2 == 0`, `param_1+0xf10 == 0`),
- when the consume type `param_2[0x10] == 2`, looks up the item by id `param_2[1]`
  (`func_0x145717a00`) and reads its **usable flag at item `+0x1c`** (if 0 it still proceeds with a
  default),
- applies the effect `FUN_145842230(self, param_2+0x6c, …)`,
- **decrements the quiver/arrow count by `param_2[0xc]`** via `func_0x14580b5a0(self, -(int)param_2[0xc])`
  (negative add = subtract the required arrow count),
- then (if `DAT_14c0b7674` set and `self+0x1591 == 0` and `param_2[0xf] > 0`) computes a cooldown/rate
  (`param_2[0xf] × 1e7`, rounded, added to the timer `DAT_14c65f698`).
⇒ P9-004 quiver/arrow check answered: the skill carries the arrow **item id (`param_2[1]`)** and the
**count (`param_2[0xc]`)**; the native verifies the item's usable flag (`+0x1c`) and subtracts the count
from the quiver. (The item-window **ReqLevel** test — P9-004's other half — is the item-equip check path,
separate from this consume.)

## P9-028 — `AuctionHouse_Remove_Items_Client` [confirmed]
Exec thunk (code 0x14555D450) deserializes an **item-info struct** (several int fields + bytes, via the
struct reader `FUN_1416af380`) **+ one byte** (`FUN_141612730`, an enum/count byte) → calls
**`FUN_14580a300(self, &struct, byte)`**. ⇒ confirms the earlier finding: the s2c auction-remove carries
the item(s) to remove (the struct) + a byte (count/reason); `FUN_14580a300` applies the removal to the
client's auction list. Body = the item-struct remover.

## P9-071 — nation-transfer appearance (G-P4-24)
`Server_CharacterNationChangeRequest` (code 0x1456484F0) deserializes **one byte** (`FUN_141612730` = the
target `Nation` enum) → `vtable+0x708(self, nation)`. ⇒ the client's nation-change **request carries only
the target nation byte** — it does **not** send or choose any appearance values. So **which race-appearance
values a nation transfer keeps or resets is decided server-side** (the server rebuilds the character's
appearance for the new nation); the client neither selects nor is told the keep/reset set in the request.
This confirms G-P4-24's residual: appearance handling on a nation transfer is server-authoritative (a
capture of `Client_CharacterNationChangeResult` would show the post-change appearance, but the client does
not drive it). Answered: request = nation-only; appearance keep/reset = server-side.

---
Rows ticked: P9-004 (consume path; ReqLevel half separate), P9-028 (confirmed FUN_14580a300), P9-071
(request nation-only, appearance server-side). Evidence: live `read_function_code` on pid 28300 (build
3794) + Ghidra decompile. Binary addresses only; no network addresses, no player/character data, no keys.
