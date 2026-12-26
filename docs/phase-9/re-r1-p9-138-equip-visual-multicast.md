# R1 / P9-138 — is the 0x29/0x02 "cape slot" push a reply to a request, or unsolicited? (2026-12-25)

**Question:** does any client request after spawn get answered by the cape-slot `0x29/0x02`
push? Is it an unsolicited post-spawn push, or a reply to a request? **Answer: `0x29/0x02`
is the equipment-change *visual multicast to observers*, not cape-specific and not a
request-reply. It is triggered by an actor's equip/unequip action, delivered via
NetMulticast; no post-spawn c2s request is answered by it.** No player data.

## 0x29/0x02 is `equip_item_visual_multicast` (any slot, not just cape)

Catalog `tcp/opcodes/inventory.toml`, opcode 0x29 (`equip_item`), sub `0x02`
(`EQUIP_ITEM_VISUAL_MULTICAST`, s2c, status **verified**, handler `0x14563C680`, body
`OnClinetRecvEquipItemMultiCast` via `FUN_1454FE0B0 ProcessEvent`). Fields:

| field | type | meaning |
|---|---|---|
| `actor_id` | u64 | network id of the actor whose equipment changed |
| `item_id` | i32 | the equipped item's ItemNum (0 = slot emptied) |
| `duration` | i32 | the item's durability |
| `equip_slot_type` | u8 = `EquipmentType` | **which slot changed** — any of the 0..108 EquipmentType values |

So **the slot is a field** (`equip_slot_type`), not the sub-opcode. A cape/cloak is just one
`EquipmentType` value (the COSP_* costume / wing slots, e.g. `COSP_WINGS` 14); `0x29/0x02`
carries *any* slot's change, not a dedicated cape push. The research-group label "sub 0x02 =
cape/cloak slot" conflates the sub-opcode with the slot field.

## It is a multicast triggered by equip/unequip — not a spawn reply

The catalog source is explicit: `0x29/0x02` is the **multicast to observers**, and its
**trigger is a Phase-3 equip action — the c2s `0x29/0x01` `send_equip_item` (handler
`0x1456675E0`) or `0x29/0x00` `send_unequip_item` (handler `0x1456691B0`)** (K102; writer =
`Effect::EquipmentChanged`). The flow is:

- The **actor who equips** sends c2s `0x29/0x01` (or `0x29/0x00`); their **own** client gets
  the result on **`0x29/0x01` s2c `equip_item_result`** (handler `0x14563C680`, body
  `FUN_145780A40` — writes the inventory/equip slot).
- **Observers** (every client that has that actor relevant) get **`0x29/0x02`
  `equip_item_visual_multicast`** to update the actor's visible gear.

So `0x29/0x02` is a **relevancy NetMulticast driven by someone's equip event**, not a reply
to a request the receiving client sent, and not an unsolicited "after spawn" push. A client
receives it whenever a nearby actor changes equipment — including moments after spawning in
if a nearby actor equips something then — but it is never answering a c2s request of the
*receiver's*.

## Where a newly-spawned actor's current gear actually comes from

The initial, already-worn equipment of an actor you just spawned arrives in the **0x03
ActorSpawn** `FullCharStruct` (the spawn record), not via `0x29/0x02`. `0x29/0x02` only
carries *changes* after the fact. So nothing in the spawn handshake is "answered by" the
`0x29/0x02` push.

**Method:** verified catalog `tcp/opcodes/inventory.toml` (0x29 sub-opcodes, handler
addresses, trigger note) cross-checked against the 0x03 spawn finding
(`re-p9-068-CORRECTION.md`). No player data, no addresses (image-relative only), no keys.
