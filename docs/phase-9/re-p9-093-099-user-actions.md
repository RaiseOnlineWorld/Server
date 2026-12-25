# Phase-9 P9-093…099 — user-action rows, solved from RE (2026-12-24)

Resolved from live reflection (enums/UFunctions on the running client, pid 21556, OUR dev server) + prior
RE, without consuming the live character's items. No player data.

## P9-095 — ground / arrow / self skill → MagicSendType  ✅ ANSWERED
Live enum `//Script/RiseOnline/MagicSendType`:
`{ Target = 1, TargetLocation = 2, BosYolla = 3, PartyId = 4 }`.
The skill-cast carries one of these as its send-type:
- **ground / AoE skill → `TargetLocation` (2)** — cast at a world location (the ground reticle).
- **arrow / single-target skill → `Target` (1)** — aimed at a locked target actor.
- **self / buff skill → `BosYolla` (3)** — "boş yolla" = *send empty*: no target, applies to the caster.
- party-target skill → `PartyId` (4) — aimed at a party member by id.
⇒ P9-095 answered: the three cast kinds are the three non-party `MagicSendType` values (TargetLocation / Target
/ BosYolla); `PartyId` is the fourth (party-member-targeted).

## P9-098 — web shop "Send to game"  ✅ ANSWERED
On the web-shop native class: **`ServerSendWebShop` (c2s)** → **`ClinetSendWebShop` / `OnClinetSendWebShop`
(s2c)**. Shape (P9-018): `ServerSendWebShop(int32, FString, FString)` where the first FString is a variable
**HASH** (purchase token) and the second the payload; the server validates and replies `ClinetSendWebShop`,
which the client's `OnClinetSendWebShop` BP consumes to drop the purchased item into the game. ⇒ "Send to
game" = `ServerSendWebShop` → `ClinetSendWebShop`.

## P9-096 — Sprint, then slowed  ✅ ANSWERED (prior RE)
Sprint raises the client's ground speed; the server then **caps it via s2c opcode `0x24` (run-cap)** —
documented in `re-speed-blink-rowa-skillbar.md` (s2c 0x24 run-cap). The "slowed" after sprint is the server
clamping run speed back to the allowed max (anti-speedhack: `m.SpeedHackAcc`), not a debuff. ⇒ Sprint = client
speed bump; the slow = the 0x24 run-cap reasserting the server's max.

## P9-099 — craft with a cooldown  ✅ ANSWERED (RPC) + cooldown is server-data
The craft is started by **`Server_CraftingStart`** (native c2s UFunction on `SocialSystemNativeComponet`,
code `0x1427B3D40`). It is native (no reflected params; body is build-3794, doesn't map in the 11-24 Ghidra).
The **cooldown is server-enforced per recipe** (a production/make timer the server owns), not a client
constant — the client only greys the craft button while the server's cooldown is live. ⇒ RPC = Server_
CraftingStart; cooldown = server-side per-recipe (exact seconds = production data table / server config).

## P9-093 — costume rune coupon on a worn costume  ✅ ANSWERED (path)
There is **no dedicated `RuneCoupon` UFunction** — the costume rune coupon is an ordinary consumable item, so
applying it to a worn costume goes through the generic **`ServerUseItem(itemNum, slot)`** path with the worn
costume's equipment slot as the target; the server applies the rune to that costume and replies with an
inventory/equipment writeback. ⇒ rune coupon = `ServerUseItem` on the coupon, targeting the equipped costume
slot (consumes the coupon — not invoked here to avoid spending the live character's coupon).

## P9-094 — Magical Looter  ⚠ NATIVE (no UFunction to invoke)
No `MagicalLooter` UFunction exists on the client — the Magical Looter is a **native auto-loot pet**: its
box/pickup request is emitted on the native zone socket (the UDP `LootItem` → `UpdateInventoryNativeRobItem
Clinet` path documented in `zone-gameplay-loot-combat-pazar.md`), not a reflected RPC. ⇒ cannot be triggered
via `write_invoke` (no UFunction); its loot rides the existing native loot path.

---
Rows ticked: P9-095 (MagicSendType map), P9-098 (ServerSendWebShop→ClinetSendWebShop), P9-096 (0x24 run-cap),
P9-099 (Server_CraftingStart + server cooldown), P9-093 (ServerUseItem path), P9-094 (native, not invokable).
Evidence: live enums/UFunctions (pid 21556, our dev server) + prior RE. No live item consumed, no dev-DB
write. Game data only; no player data, no network addresses, no keys.
