# Phase 3 official session B: items and economy (facts)

The facts of the recorded official session (2026-12-12, the observation Priest class 112 Paladin,
level 82, official server, Dorion start) for **session B (items and economy)** of
`observation-protocol.md` §6. The capture, the streams and the full mining are in
[official-sessions.md](official-sessions.md) and [official-session-mining.md](official-session-mining.md);
this file is the session-B reading of them (the session was recorded as one sitting with session A).

R-SEC (K125 / R-SEC-1): no key material, no account identity, no server IPs, no other players.

## What was done (protocol §6)

Shop buy/sell, equip/unequip with character-window reads, durability and repair, consumables,
inventory operations, shop distance, loot pickup.

## Facts (sample counts and verdicts, from the mining)

| Item | Samples | Verdict |
|---|---|---|
| Shop buy / sell | 2 buys, 3 sells | buy = `BuyPrice` × n exact; sell = `BuyPrice` / 5 exact (also for a worn item); the shop's wire answers rest on one session's order, refusals never captured (G-P3-56) |
| Equip / unequip | 1 unequip/equip, 5 moves | unarmed attack 113 = D 3, c 0 exact ("Damage 1" refuted); the 0x29 answers have no byte golden (G-P3-64) |
| Repair | 0 repairs | no repair in this sitting (repair cost form open, OP `#b7c`) |
| Loot | 25 own boxes, 18 gold drops, 3 items, 0 drop-info RPCs | `GetItemDropInfoOnServer` 0 in both directions; box life 30 s (`boxLife` 0); gold consistent with mode 3; `OpenLootContainer` parameters and `LootItem` / `DropItemSucces` fields open (G-P3-35, G-P3-120) |
| Other players' casts | 42 s2c 0x21 | one s2c 0x21 per cast; one s2c 0x14 per landed arrow (≤ `NeedArrow`), settling "phase 3 per arrow" |
| Potion refusals | re-examined 2026-12-15 | all 10 official refusals explained by one shared health/mana potion cooldown (2.01–2.15 s), not by full HP/MP; full-HP/MP refusal has no evidence and was removed (K164, K168, K170) |

## Sample status and open points

K2 drop kills 0 (session C not done). Open after the session (the session-B entries of
`official-session-mining.md` §"Still open after this session"): repair cost form; shop distance,
weight limit, potion use from the bag and bar; max-MP formula with a max-MP item and a non-club
weapon coefficient; `OpenLootContainer` parameters, `LootItem` / `DropItemSucces` fields and
`DropBox_C.BoxType`; the drop chances (P-DROP) and the gold drop rate (session C). Its register
rows are in [guessed-values.md](guessed-values.md); the RE side is in [RE.md](RE.md).
