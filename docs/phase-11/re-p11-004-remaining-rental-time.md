# P11-004 — RemainingRentalTime after a rental ends

**Build:** 2026-12-23 / live client 3794 (local dev server). **Method:** live dumper
(read_search_properties deep + read_property_xrefs). Read-only.

## Finding

`RemainingRentalTime` is an `IntProperty` **member of the inventory-slot struct** (member offset
16 within the `InventorySlotInfo`-style struct), present on every inventory container on the player
and its mirrors: `MMO_Native_Player` `InventoryArray[]`, `EquipmentArray[]`, `BankaArray[]`,
`BagsArray[]`, `TradeItemler[]`, `ClanBankaArrayClient[]`, `PazarItemler[].Items`;
`PlayerControllerNative` `InventoryListDb[]` / `EquipListDb[]` / `BagsListDb[]` /
`BankaInventoryListDb[]` / `PazarBackupDb[]`; `MMOPlayerState_C` `DbLoad*[]`; plus UI/box/merchant
copies. It is the rental countdown carried on each rented item.

**Who touches it (read_property_xrefs on the struct member):** every xref is a **reader**
(`write_count = 0`) — UI fills and item-add paths: `Trade_C.TradeItemAddSlot`/`InvtYenile`,
`WBP_TargetEquipmentViewer_C.TEV_FillEquip`/`TEV_FillInventory`/`CreateItemWidget`,
`SellingPazar_C.PazarUpdateUserInventory`/`SlotInventoryBackItem`,
`NpcSellTablo_C.InventryYenile`/`ShowNpcShop`, `Inventoryv2_C.loadBagsItems`,
`MMOPlayerCharacter_C.ServerLootItemGet` / `Add To Suitable Inventory Slot`,
`ModularPlayerCharacter_C` (`OnLoadSucces`), etc.

**No BP writer anywhere**, and no reader branches on it to remove/disable a slot — the client uses
`RemainingRentalTime` only to **display** the remaining rental on the item and to carry it when
items are added/moved.

## Answer

`RemainingRentalTime` is a display/passthrough field. The client does **not** decrement it or remove
the item when it reaches 0 — there is no client-side rental-expiry logic (no BP writer, no at-0
branch). So **"after a rental ends" is server-driven**: the server decrements/expires the rental and
removes or updates the item, then pushes the refreshed inventory (DbLoad* / InventoryListDb), which
the client renders. The client-side behaviour at expiry is simply "show whatever the server sends"
(the expired item is gone from the pushed list, or its time shows 0 until the server update arrives).

**Open (server):** the decrement cadence and the exact expiry action (remove vs convert) are
server-side, outside the client — the peer implements them in the rental lifecycle; the client
needs no change beyond rendering the pushed inventory.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
