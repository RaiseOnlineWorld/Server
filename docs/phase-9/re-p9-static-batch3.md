# P9 static loop — batch 3 (2026-12-24): clan building/shop widgets (b2)

Kismet-decompiled the clan building/shop widgets (build-17 PAK: `ClanBuildings`, `ClanBluildingShop`,
`ClanBluildingBuy`, `ClanUseSpeedBuy`). These enrich the clan socket model already in
`re-clan.md` (P6-R2) and `re-daily.md` (7-28); the fine-grained socket **reply** payloads route
through `ClanGenericEvent` and stay capture-gated (K93), as the peer's P6-R2 already states.

## P9-046 — clan shop goods, price, status; store-history `field`  [partial]
- **`ClanBluildingShop`** reads the goods with the keys **`price`** and **`status`** per item ("Please
  select the item you want to buy" is its empty-state text). So a shop good carries at least
  `{price, status}`; `status` is the buyable/locked state.
- **`ClanBluildingBuy`** emits a purchase as **`{action, building, quantity, store, value}`** and also
  references `buy`/`deposit` — so a buy is a `store`-action socket emit carrying the building id, the
  quantity, and a value; the currency is the clan resource/NP pool (the `deposit`/`store` economy of
  7-28, not personal gold).
- The **store-history `field` texts** are not in these buy widgets — they live in `ClanResourcesLog`
  / the `store` history handler (ClanGenericEvent). **Cite `re-daily.md` 7-28; the exact history
  field labels need the clan `store` socket reply (capture).**

## P9-044 — `building-upgrade` with `action_type` refund: what comes back  [blocked → capture]
No `refund` literal appears in the buy/building widgets. The building-upgrade verbs are
`building-upgrade{id, type: cancel/repair}` (documented in `re-daily.md` 7-28); the **refund/cancel
reply** is parsed by `ClanGenericEvent` (the clan socket `message` router), whose per-action payload
fields are **capture-gated (K93)**. *What settles it:* a recording of a clan building-upgrade
cancel/refund on the clan socket. The client side only emits the cancel and re-renders from the next
`get-building-levels` push.

## New concrete clan-building socket keys (enriches 7-28)
`ClanBuildings` reads/emits these keys (useful for implementing the clan-building server):
```
building, building_id, action, store, speed, upgrade_time,
current_speed_up, max_speed_up, repair_items, repair_required,
current_status, total_price
```
So a building entry carries its id, current/max speed-up counters (ties to P9-045 the speed-up
items), repair requirement + repair items, upgrade time, current status, and total_price. The
speed-up purchase is `ClanUseSpeedBuy` → `{action, building_id, store}` (confirms P9-045: the
Kind-191 speed-up items are consumed through the clan `UseSpeed`/`store` socket path, reduction
amount server-side).

## Cited (clan rows already answered — no redo)
- **P9-038 / P9-039 / P9-040 / P9-041 / P9-043 / P9-049 / P9-050** → `re-clan.md` (P6-R1..R7, P6-R2
  the clan socket events/keys), `re-p6-clan-structs-rights.md`, `re-daily.md` 7-28. The residual
  fine socket-reply fields across these are the same K93 capture gap.

Evidence: kismet decompile of the four clan widgets (build-17 PAK). Socket key strings are game
data; no network addresses / player data / keys.
