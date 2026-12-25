# K313 follow-up — wheel pTargetNpc and Kind 97/102 chests (2026-12-25)

Static: build-17 BP kismet (`WBP_ExchangeItem`, `WBP_ExchangeTotems`) + decrypted DB (ITEMEXT) + the
`EquipmentType` enum + the catalog `Server_ExchangeItemRun` entry. No player data.

## Q1 — does the 17.0.0 client ever send Server_ExchangeItemRun with pTargetNpc = 0 (null)?  ✅ YES — ALWAYS
`SocialSystemNativeComponet.Server_ExchangeItemRun` (c2s, NetReliable|NetServer) params = **`pTargetNpc`
(object)**, `RequiredItemID`, slot. In the **actual client bytecode**, the first argument (`pTargetNpc`) is a
literal **`EX_NoObject` (null)** in **both** widgets that call it:
- `WBP_ExchangeItem` → `ExecuteUbergraph_WBP_ExchangeItem` → `Server_ExchangeItemRun(EX_NoObject,
  CanExchangeItem_ItemID, Conv_IntToByte(slot))`.
- `WBP_ExchangeTotems` → same: `Server_ExchangeItemRun(EX_NoObject, …)`.
These are the **only** two callers of `Server_ExchangeItemRun` in the build (plus `OnExchangeItemRunResult` the
reply handler). So **the client never passes a target NPC** — `pTargetNpc` is always 0.

⇒ **The catalog's assumption is corrected:** the note "the request names a target NPC … through the NPC
interaction gate (study S16)" was an inference (never captured). The real bytecode shows `pTargetNpc` is
hard-null from both exchange widgets. ⇒ **the server must NOT refuse a wheel request just because pTargetNpc is
0** — every legitimate exchange (from `WBP_ExchangeItem` / `WBP_ExchangeTotems`) sends null. Using null-NPC as
the gate would break all wheel exchanges. (Which widget opens the window is the gate, not an NPC object on the
wire; `WBP_ExchangeItem` is the item-exchange UI, `WBP_ExchangeTotems` the totem-exchange UI — both legit.)

## Q2 — do Kind 97 / Kind 102 chests open on right-click? (Slot = equip or use routing)  ✅ EQUIP routing (same bug)
All of these RATE_INFO_EXCHANGE chests have a **non-zero Slot**, so the Slot-driven right-click dispatch (K313:
`EquipItemInventory(ItemInfo, TargetSlot: EquipmentType, …)`) routes them to **equip**, exactly like the
Kind-95 Twitch chest (Slot 15 = COSP_HELMET):
- **Kind 102** `650004320` "Captains Red Box" — **Slot 17**.
- **Kind 97** `617110008` "Ramazan Feast", `617210001/2/3` "Bronze/Silver/Gold Chest", and the Ramazan letter
  items `617110001‑007` — all **Slot 17**.
- **Slot 17 = `EquipmentType::COSP_GLOVE2`** (16 = COSP_GLOVE, 17 = COSP_GLOVE2) — a valid non-zero equip slot.
⇒ on right-click the client sends **`ServerEquipItem` to slot 17** (COSP_GLOVE2), **not** `ServerUseItem` and
not a 0x29 bag-use — the non-zero Slot captures the right-click into the equip path before any use/open path.
So Kind 97 and Kind 102 chests behave **the same as the Kind 95 chest**: right-click = equip (refused), and on
our server the exchange then wrongly commits (the K313 server bug). Their intended open is **only the wheel**
(`Server_ExchangeItemRun` from `WBP_ExchangeItem`/`WBP_ExchangeTotems`).

## Consequence for the K313 fix
- The exchange chests (Kind 95 Slot 15, Kind 97 Slot 17, Kind 102 Slot 17) all right-click-route to **equip**;
  the fix is on the **equip path**: the server must **refuse `ServerEquipItem` for a RATE_INFO_EXCHANGE chest
  (Kind 95/97/102) without committing the exchange** (or set these items' `Slot = 0` so the client routes
  right-click to use/open instead). 
- The **wheel path cannot be gated on pTargetNpc** (always null); gate it on the exchange-UI request shape
  (`Server_ExchangeItemRun` with RequiredItemID + slot) vs the equip path, not on the NPC object.

---
Rows settled: Q1 — YES, the client always sends `Server_ExchangeItemRun` with `pTargetNpc = EX_NoObject (0)`
from both `WBP_ExchangeItem` and `WBP_ExchangeTotems`; the server cannot refuse null-NPC wheel requests. Q2 —
Kind 97 (617110008/617210001-3/617110001-7) and Kind 102 (650004320) chests have Slot 17 (COSP_GLOVE2) →
right-click = `ServerEquipItem` (equip routing), same bug as Kind 95; wheel-only is the intended open.
Evidence: `WBP_ExchangeItem`/`WBP_ExchangeTotems` kismet + DB ITEMEXT + EquipmentType enum + catalog
`Server_ExchangeItemRun`. Game data only; no player data, no network addresses, no keys.
