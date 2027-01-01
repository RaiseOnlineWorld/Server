# RE-2.5 + RE-3.5 — both server-side: no client gate (routing findings)

**Build:** 2026-12-23 (live client 3794). **Method:** offline reflected class dump
(`dump-20261204-105205.jsonl`), catalog, + BP kismet of `InventorySlot` / `InventoryBags`. No
client. Both are **negative/routing** results: the client carries no gate, so the rule is
server-side.

## RE-2.5 — limit on simultaneous clan building bonuses (F 17332 "2 or 3")

The clan buff/bonus data the client reads (catalog `socketio` clan object) is per-buff:
`buffs {building_id, level, type (EExternalBonusTypes), value, time (10800s), couldown (86400s),
max_buff_use (3), used_buff_count, repair_required}`, `active_buffs {type, end_time}`.

- `max_buff_use (3)` is the **uses per buff** (how many times one building's buff can be triggered),
  **not** a cap on how many different bonuses run at once.
- There is **no "max concurrent active bonuses" field** anywhere in the reflected clan data, and no
  such cap enum (the only `*Concurrent*` enums in the catalog are UE audio, irrelevant). The client
  renders whatever `active_buffs[]` the server sends and marks each type active.

**Answer:** the "only 2 or 3 bonuses active at once" rule is **not in the client** — it is a
**server-side** gate on how many `active_buffs` the server lets a clan run. WP (clan building bonus
limit) must enforce it server-side; the client just displays the active set.

## RE-3.5 — Crafted Bag (`CospBag4`): is any path refusing non-stackable items?

The bag items are `ITEMEXT_22`: **Crafted Bag `700013001`**, Material Bag `700012001`, Bag Expansion
`700011001` (all `Countable=0`, `Kind=255` — bag-expansion consumables). The "CospBag4" is the
Crafted-Bag inventory tab.

Checked the client inventory BPs for a "refuse non-stackable into this bag" gate:

- **`InventorySlot`** (`Blueprints/Inventory/InventorySlot`) — its drop handler `GameSlotDragDrop`
  and ubergraph carry **no** `Countable`/`Stackable`/bag-type accept check (only a generic
  `SlotType`); the slot delegates upward.
- **`InventoryBags`** (`UI_Kit/Widgets/Window/InventoryBags`) — tab switches (`Bag1/2/3`),
  `BagsGetTransferInfo`/`BagsGetInventories`, but **no** stackable/bag-content accept gate on the
  move path.

**Answer:** there is **no client-side path** that refuses non-stackable items from the Crafted Bag —
the inventory slot/container BPs don't gate on `Countable`/bag-content. So the refusal (if any) is
enforced **server-side** in the item-move validation (or the native inventory move), not by the
client. The peer should look at the server move handler, not the client, for the
Crafted/Material-bag content rule.

**Open (native/server):** the exact server move-validation rule for which item types each special
bag accepts — server-side, outside the client binary.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
