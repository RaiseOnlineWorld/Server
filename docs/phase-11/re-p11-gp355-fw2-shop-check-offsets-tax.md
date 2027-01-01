# G-P3-55 + fw2 — shop-check busy/blocked bytes (offsets validated) and no kingdom tax in the buy check

**Build:** 2026-12-23 / live client 3794 (local dev server). **Method:** dumper UFunction lookup +
Ghidra decompile of the current body. Read-only.

## Re-anchoring (the old 17.0.x addresses/offsets were stale)

`IsBuyingSucces` (UFunction on `MMO_Native_Player`) → native exec thunk **0x1455944F0** → real body
**`FUN_14583bd30`** on the 2026-12-23 binary. (The Phase-3 doc's `0x145798D70` is a tiny stub in
this build — confirmed stale.) Decompiled; error-code logic verified.

## G-P3-55 — the two unnamed shop-check input bytes: offsets corrected

The buy check's busy/blocked gate (both `IsBuyingSucces` body `FUN_14583bd30`):

- **Code 112** (busy/dead buyer) gate: `(char)param_1[0x3b0]==0 && *(char*)(param_1+0xF51)==0 &&
  FUN_145759320()==0` + merchant-object-state (`param_1[0x3a8]` flags) + a vcall
  `(*(*param_1+0x10b0))(param_1)==0`. → **the player busy byte is `+0xF51`** (was documented `+0xF41`
  on 17.0.x; **shifted +0x10 on build 2026-12-23**).
- **Code 111** (owner controller blocked): `param_1[0x1ab] != 0 && *(char*)(param_1[0x1ab]+0x13F2)
  != 0`. → the owner controller is `param_1[0x1ab]` (player+0xD58); **its OPEN byte is `+0x13F2`**
  (was `+0x13B2` on 17.0.x; **shifted +0x40**).

Other confirmed codes in this body: 4 = `maxweight(+0x12AC) < curWeight(param_1[0x256]) + Σbuy`;
5 = running price > 2,100,000,000; 6 = gold (`param_1[0x24b]`, +0x1258) < price; 7 = inventory
slots; 1 = bad item row; 3 = multiple of an uncountable item.

**Writers of +0xF51 / +0x13F2:** still native and unreflected. A byte-displacement search for +0xF51
(`510F0000`) returns ~76 cross-class hits; isolating the exact setter needs many decompiles and
"no behaviour hangs on" these (G-P3-55 is a completeness item). The player byte is the generic
busy state (merchant stall / gathering / pending exchange) — wire it from the existing
`Player::is_busy` setters; the controller byte is the shop-window OPEN flag. **The actionable fix is
the corrected offsets above**; the live resting values are 0/false (not in a shop).

## fw2 — does the client add kingdom tax to the NPC price in the buy check?

**No.** `FUN_14583bd30` computes the gold gate as `uVar13 += BuyPrice(iStack_ec) × count(iStack_144)`
and compares that raw sum against 2.1 B (code 5) and the player's gold (code 6). There is **no
`KingSystemInfo.TaxValue` / `GameShopTax` term** added anywhere in the buy check — the client's
purchase gate uses the **raw item price**, untaxed.

So the kingdom tax is **not** applied in `IsBuyingSucces`. Any tax shown in the shop window must come
from the display path (`GetShopGold` / the UI price formatter), not the buy-success check. (K412 (7)
charging price+tax is a server/display concern; the client's buy gate does not enforce a taxed
total.)

**Open:** `GetShopGold` (the window's displayed total) wasn't decompiled this pass — if the window
shows a taxed figure it's computed there; the buy *check* is untaxed as shown above.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
