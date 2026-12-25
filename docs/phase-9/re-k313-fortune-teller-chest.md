# K313 — Fortune Teller chest opening on right-click (item 385152000) (2026-12-25)

Static (decrypted DB + catalog + SDK) and live reflection (pid 14232, build 3794, our dev server). The chest
is item **385152000 "Twitch Elite Chest"** ("obtain it by watching Rise Online World streams on Twitch").
No player data.

## The item (authoritative = ITEMEXT_22)
`385152000`: **Kind 95, Slot 15**, Countable 0, Weight 0, BuyPrice 1, **GiveItem 10**, Duration 0, Effect 0,
ItemType 0. (ITEMBASE calls it "Elite Chest"; ITEMEXT_22 "Twitch Elite Chest" — ITEMEXT_22 is authoritative.)
It is an **`ExchangeID` in `RATE_INFO_EXCHANGE`** — opening it draws one of the listed `ItemID` lots
(810410700, 810410800, … each with `Amount`/`Duration`), i.e. it is a Fortune-Teller wheel/exchange source.

## 1. What the client sends on right-click → `ServerEquipItem` (an EQUIP), not use/0x29
The inventory right-click dispatch is **Slot-driven**: `ModularPlayerCharacter_C.EquipItemInventory(ItemInfo,
**TargetSlot : EquipmentType**, IsNotDefaultMesh)` maps the item's **`Slot`** to an `EquipmentType` and, when
that slot is non-zero/equippable, the client sends **`ServerEquipItem`** (c2s, `MMO_Native_Player`
@0x7FE8DE518038). Because this chest's **`Slot = 15`** (= `EquipmentType::COSP_HELMET`), the client treats it
as equippable and sends `ServerEquipItem` to slot 15 — exactly the dev-log line **"equip refused, slot code
15."** It does **not** send `ServerUseItem` and does **not** send a 0x29 bag-use for this item; the right-click
never reaches the use/open path because the non-zero Slot captures it into the equip path first.
⇒ **the client's only right-click send is `ServerEquipItem` (slot 15).** The "committed exchange" in the same
log line is **server-side**: our server, receiving that equip for an item that is an `ExchangeID`, is
committing the exchange instead of cleanly refusing — the client did not ask to open the chest.

## 2. How the client identifies such a chest from item data
There is **no dedicated "Fortune Teller only" boolean**. The client routes purely on **`Slot`** (non-zero →
equip). The chest's true identity in the data is **`Kind == 95` AND `Num ∈ RATE_INFO_EXCHANGE.ExchangeID`**
(it is a wheel/exchange source). Its proper open path is the **exchange UI** `WBP_ExchangeItem_Overlay`
(the open is logged via `FPlayerLogExchangeItemOpen`), reached from the Fortune Teller, **not** the inventory
right-click. The field that makes the client mis-handle it is **`Slot = 15`**: a non-equippable exchange chest
should have **`Slot = 0`** so the right-click falls through to the use/open path instead of the equip path.
⇒ to detect these chests the way the client does: `Kind == 95` and the item Num appears as a
`RATE_INFO_EXCHANGE.ExchangeID`; and note the offending `Slot = 15`.

## 3. What the client expects on official
On official the right-click `ServerEquipItem` is **refused** (it is not real equipment — "equip refused, slot
code 15") and **no exchange is committed** — the exchange opens **only** through the Fortune Teller exchange
overlay (`WBP_ExchangeItem_Overlay` → the exchange RPC, logged by `FPlayerLogExchangeItemOpen`). There is **no
notice-text id** tied to the right-click itself; the client simply gets the equip refusal and the chest stays
closed. So the client **does** still send the equip (because of Slot 15), but expects it to be refused with
nothing opened.
⇒ **Fix is server-side (K313):** the equip/item handler must refuse the equip of a `Kind 95` / `RATE_INFO_
EXCHANGE` chest **without** committing the exchange; the exchange must fire only from the exchange-UI path.
(Equivalently/additionally the item data could set `Slot = 0` so the client never routes the right-click to
equip in the first place.)

---
Rows settled: K313 Q1 = client sends `ServerEquipItem` (slot 15), Slot-driven; Q2 = identity is Kind 95 +
RATE_INFO_EXCHANGE ExchangeID (no dedicated flag; the bad field is Slot 15, should be 0); Q3 = official refuses
the equip with no open and no notice text — the open is exchange-UI only; the committed exchange is our
server's bug. Evidence: DB (ITEMEXT_22, RATE_INFO_EXCHANGE), live EquipItemInventory/ServerEquipItem/
ServerUseItem + WBP_ExchangeItem_Overlay (pid 14232, our dev server). Game data only; no player data, no
network addresses, no keys.
