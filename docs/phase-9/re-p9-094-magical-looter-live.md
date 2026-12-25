# Phase-9 P9-094 — how often the Magical Looter asks (live, 2026-12-25)

Live read on the running client (pid 14232, build 3794, our dev server) with the Magical Looter equipped.
No player data.

## Answer: event-driven, not timed — one ask per qualifying drop
The Magical Looter is the **auto-loot** system. Its entire config is the struct **`AutoLootSettings`**
(`//Script/RiseOnline/AutoLootSettings`, props_size 0x28):
- `ItemKindList : TArray<int>` — which item **Kinds** to auto-loot,
- `ItemClassList : TArray<int>` — which item **Classes** to auto-loot,
- `IsCounteableLoot : bool` — whether to grab stackable/countable items,
- `MinSellPrice : int` — only loot items worth at least this.

There is **no interval, cooldown, radius or timer field** in the struct. ⇒ the looter does **not poll on a
cadence**; it is **event-driven** — when a drop appears that passes the `AutoLootSettings` filter
(Kind ∈ ItemKindList, Class ∈ ItemClassList, countable per `IsCounteableLoot`, sell-price ≥ `MinSellPrice`),
the looter sends a loot request for that drop. So "how often it asks" = **once per qualifying drop**, as drops
occur — the rate is just the rate of matching drops, not a fixed frequency.

The options are set with **`Server_SetAutoLootingOptions`** (c2s, native, carries the `AutoLootSettings`
struct) and acknowledged by **`Client_SetAutoLootingOptionsResult`** / `OnSetAutoLootingOptionsResult` (s2c);
loot errors use `ELootErrorCodes`. The pickup itself rides the native loot path (the UDP `LootItem` →
`UpdateInventoryNativeRobItemClinet` chain, `zone-gameplay-loot-combat-pazar.md`).

**Residual (micro):** whether the native loot-request path applies a small anti-spam throttle between back-to-
back drops is not a reflected field — it would be in the native looter tick (pending the Ghidra analysis pass).
The reflected config proves there is no configured interval; the cadence is the drop rate.

---
Row ticked: P9-094 — the Magical Looter is event-driven (one ask per drop matching AutoLootSettings'
Kind/Class/IsCounteableLoot/MinSellPrice filter), no fixed interval; config via Server_SetAutoLootingOptions.
Evidence: live AutoLootSettings struct + auto-loot RPCs (pid 14232, our dev server). Game data only; no player
data, no network addresses, no keys.
