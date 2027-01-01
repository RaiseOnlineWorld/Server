# P11-037 — Cape-slot s2c 0x29/0x02 (equip slot 22 / 0x16): the record shape

**Row (was P9-138, G-P2-29):** Cape-slot s2c 0x29/0x02 after a player arrives (observed, not
implemented): the official server sends a 0x29/0x02 for equipment slot 22 (0x16, the cape slot
whose `cape_skin_id` the client applies) with item 0, durability 0 and cape 0, a few seconds
after arrival and with no equip request. Settle the record shape from the equipment-update
consumer.

**Build:** 17.0.0/17.0.1. **Method:** static — verified TCP opcode catalog
(`tcp/opcodes/inventory.toml` 0x29 sub 0x02), `EquipmentType` enum (`enums/rise/item.toml`),
SDK, prior RE (`re-r1-p9-138-equip-visual-multicast.md`). Image-relative addresses only; no
captured values.

## The record — 0x29/0x02 `equip_item_visual_multicast` (s2c, verified byte-exact)

Handler `0x14563C680` (sub 2), body `OnClinetRecvEquipItemMultiCast` via `FUN_1454FE0B0`
ProcessEvent. Decoded byte-exactly from real frames (dorion 14, proxy-22000 4, proxy-26000 14).
**Five fields:**

| # | field | type | meaning |
|---|---|---|---|
| 1 | `actor_id` | u64 | network id of the actor whose equipment changed (realm key 0) |
| 2 | `item_id` | i32 | `OnClinetRecvEquipItemMultiCast.itemID` — equipped item ItemNum; **0 = slot emptied** |
| 3 | `duration` | i32 | item durability |
| 4 | `equip_slot_type` | u8 = `EquipmentType` | **which slot changed** |
| 5 | `cape_skin_id` | u8 | **only consumed when `equip_slot_type == 0x16`** → written to `NativePlayerState.PlayerCapeSkinID` (+0x38A) and `MMO_Native_Player.PlayerCapeSkinID` (+0x100D); ignored otherwise (closure `0x14562EFC0`: param+0x11 → PS+0x38A, pawn+0x100D) |

So the record is **not cape-specific** — `0x29/0x02` carries *any* slot's visual change to
observers; the slot is the `equip_slot_type` field, and the 5th byte `cape_skin_id` is the
cape-specific extension read only for slot 0x16. This corrects the research-group label that
read "sub 0x02 = cape slot".

## The "cape slot" = `equip_slot_type == 0x16` (22) — enum caveat

The record's `equip_slot_type` is the `EquipmentType` enum. In the published enum
(`enums/rise/item.toml`) **value 22 (0x16) is named `COSP_TATTOO`** and the cosmetic wings slot
is `COSP_WINGS = 14`. **But the native handler treats slot `0x16` as the cape slot**: it is
exactly for `equip_slot_type == 0x16` that the 5th byte is applied to `PlayerCapeSkinID`
(+0x38A / +0x100D). So on this build the cape/cloak skin rides `EquipmentType 0x16` (the enum's
`COSP_TATTOO` name is the cosmetic-slot label; the runtime reuse of 0x16 for the cape is what
`cape_skin_id` keys on). The row's "slot 22 (0x16), the cape slot whose `cape_skin_id` the
client applies" is correct as to the wire + consumer; the SDK enum *name* for 22 is
`COSP_TATTOO`, not "Cape".

The observed arrival push carries `item_id = 0`, `duration = 0`, `equip_slot_type = 0x16`,
`cape_skin_id = 0` — i.e. a **cape reset** (clear the cape skin) sent to the arriving player and
its observers.

## Trigger

`0x29/0x02` is an **equipment-change visual NetMulticast to observers**, not a request-reply:
its normal trigger is a Phase-3 equip/unequip (c2s `0x29/0x01` `send_equip_item` /
`0x29/0x00` `send_unequip_item`); the actor's own client gets `0x29/0x01` `equip_item_result`,
observers get `0x29/0x02` (`re-r1-p9-138`). The newly-spawned actor's already-worn gear arrives
in the 0x03 ActorSpawn `FullCharStruct`, not here. The specific G-P2-29 observation — a cape-0
`0x29/0x02` ~5–6 s **after arrival with no equip request** (own-player frames 2217/2342/2351
after self-spawn 1520 and long before the first c2s 0x29; arriving-player frames 7074/7214) —
is a push whose *cause* (an unsolicited post-arrival cape reset, or the answer to a client UDP
appearance RPC, K113 Q12) is **not decidable statically**.

## Verdict

**settled (record shape)** / **partly (trigger).** The 0x29/0x02 record is fully decoded,
byte-exact: `{actor_id:u64, item_id:i32(0=empty), duration:i32, equip_slot_type:u8
EquipmentType, cape_skin_id:u8}`, with `cape_skin_id` consumed only for `equip_slot_type ==
0x16` (→ `PlayerCapeSkinID` +0x38A/+0x100D). The writer and delivery to owner+observers are
implemented (`Effect::EquipmentChanged`). **needs recording:** *why* the official server sends
the specific cape-0 `0x29/0x02` a few seconds after an arrival with no equip request (the
unsolicited-push-vs-UDP-appearance-RPC trigger, G-P2-29 / K113 Q12) — under R-PROTO-1 that
post-arrival push stays uncoded until an observation pins its trigger.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
