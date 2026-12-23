# Item uses on the official server: evidence from the recordings of 2026-12-22

Official client build 2026-12-17, one character (rogue, level 7 to 26). Zone TCP 19:08 to 20:01 and 20:11 to 20:57; zone UDP only from 20:11. Read with `tools/drop-tables` (branch `phase-8/t28a-evidence`). Times are clock times. No player name, id, address, session or shop hash is in this file.

**Limit:** between 19:08 and 20:01 no usable UDP was recorded. Item calls of that time (shop delivery, premium, mounts, puppet) show only by their TCP side effects. There was one login in each file and no relog after the bag was opened.

"Ours" = the code of this branch (base 4f0ef725), read, not run.

## 1. Every use

| Time | Item | How | Result |
|---|---|---|---|
| 19:48:35, :56, 19:49:19, :55, 19:50:21, 19:51:05, 20:23:57 | 810410700 Mega health potion | cast 30075584 | +800 HP, charge -1 (slot 7: 993 left) |
| 19:53:46 | 379129000 Movement Speed Boost ("Dash Scroll") | cast 30028284 | buff kind 6, speed 150, 3,600 s; 11 tries before it refused |
| 20:12 to 20:52 | 391010000 Arrow | casts of arrow skills | no piece was taken: 391010101 Quiver of Eternity was in the bag (section 8) |
| 20:22:46 | 508149190 Kitty (Grey), slot 3 | c2s `ServerPlayerAnimalExchange(itemslot 3, ItemNum)` | pet registered for 24 h |
| 20:23:41 | 810413000 Magic Puppet, slot 11 | c2s `ServerPlayerHelperUpdate(itemslot 11)` | assistant time +420 min |
| 20:32:59, 20:42:00 | 389011000 Small health potion | cast 30075588 | +100 HP |
| 20:33:02 to 20:37:19 (6) | 389017000 Small mana potion | cast 30075646 | MP full each time |
| 20:38:09 to 20:50:10 (13) | 889018000 Medium mana potion | cast 30019896 | MP full each time |
| 20:42:58, 20:48:13, :24 | 889012000 Medium health potion | cast 30019899 | +200 HP |
| 20:27:33, 20:31:11, 20:33:49, 20:37:05, 20:41:14, 20:52:12 | 910352000 Monster Tracker Scroll, slot 24 | c2s `Server_TeleportQuestSlot(quest, MonsterId)` | 1 piece each (495 to 489), then s2c 0x05 |
| 20:48:31 | 379121000 75 Physical Defense Increase Scroll | cast 30028285 | buff kind 2, 3,600 s |
| 20:48:34 | 800051000 Experience Increase Scroll | cast 30028691 ("Exp Scroll %20") | buff kind 11, 3,600 s |
| 20:48:39 | 379127000 200 HP Increase Scroll | cast 30028286 | buff kind 1, 3,600 s |
| 20:53:26 | web shop order | c2s `ServerSendWebShop` | 700011001 Bag Expansion delivered |
| 20:54:37 | 700011001 Bag Expansion, slot 6 | c2s `ServerBagProcess(Opr 3, SourceSlotIndex 6)` | first bag area open |

Side note: the order of 20:53 delivered the Bag Expansion, not an HP Scroll. An HP scroll was in the bag already at the login of 20:11.

## 2. An item used by a cast

c2s 0x19: phase 1, cast_mode 2, the skill id, position 0,0,0. The item's id is NOT in it; the server finds the item by the skill's `UseItem`.

Answers, 0.02 to 0.15 s later, always in this order on TCP:
1. s2c 0x19 (the cast shown)
2. the effect: health potion 0x15 (+amount) then 0x08/0x00; mana potion 0x08/0x01; scroll 0x13 then 0x23 (skill, kind, speed, duration in ms); the HP scroll before its 0x13 also 0x08/0x00 with the new maximum, 0x15 +200, 0x08/0x00
3. s2c 0x12 (weight after the use)
4. s2c 0x20 success

On UDP, about the same moment: `UpdateInventoryNativeRobItemClinet(slot, Amount, IsRemove false)` with what is LEFT, or `(slot, IsRemove true)` for the last piece. For the charge potion `Amount` is the charges left (994 at login, 993 after one use).

The amount in 0x15 is the nominal one (+800 with 161 HP at most).

**Refused:** the running speed buff again: s2c 0x27/0x15 "The skill is already in the active.", then 0x20 failure with `failed_type` 0; no 0x19, nothing taken. 11 of 11 the same.

## 3. The bag expansion

1. c2s `ServerBagProcess(Opr 3 = BagItemInit, SourceSlotIndex 6)`; tab, target and amount not sent (0).
2. s2c 0x12: weight 1099, maximum still 5005.
3. s2c `ClinetBagProcess(Opr 3, SourceSlotIndex 6, TargetSlotIndex 19, SourceSlotInfo empty, TargetSlotInfo)` 0.15 s after the request. `TargetSlotInfo` = item 700011001, amount 1, `SlotNumber` 19, `Duration` 720, `ExpirationTime` 1800564871.
4. s2c 0x13 1.4 s after the request, after the client's next call (`ChangeCapeSkinBonusType`): maximum weight **5005 -> 5725, +720**.

Answers to the questions:
- **Which of the four:** the first one, tab 0. The item was moved out of the bag (slot 6 empty) and WORN in equipment slot **19** (`COSP_BAG1`). It is not used up: it lies there as an item.
- **The others:** nothing at all is sent for closed areas; at both logins the bag list was empty (0 entries). What the client draws for them is not on the wire. By our reading of the client they are equipment slots 20, 23 and 36.
- **End date:** only in that item record, `ExpirationTime` = 2027-01-21 20:54:31, 720 hours after the use, written by the server's local clock as if it were unix time. No buff, no other record.
- **Length:** `Duration` 720 = hours = 30 days. It began with the opening: before it the item had `ExpirationTime` 0.
- **A second one, the end of the 30 days, a relog:** not in the recording.

## 4. Moves into the new area

14 moves, 20:56:19 to 20:56:32, all accepted:
- c2s `ServerBagProcess(Opr 2 = InvToBag, SourceBagTab 0, SourceSlotIndex = bag slot, TargetSlotIndex = 0 to 13, Amount 1)`
- s2c 0x12, then s2c `ClinetBagProcess(Opr 2, same tab and slots, SourceSlotInfo empty with SlotNumber -1, TargetSlotInfo = the item with SlotNumber = the new slot)`, 0.11 to 0.21 s after the request

- **Numbering:** a container of its own: tab 0, slots from 0. It does not continue the normal bag's numbers.
- **Weight:** what lies in the area does NOT count. It fell from 1128 to 806 over the 14 moves (bow -42, each blade -22, armour -48 to -84).
- Items with an expiry and an item with flag 10 (no trade) were accepted.
- Not tried: equipping or using from the area, stacking, taking out, a full area.

## 5. Web shop delivery (20:53:26)

1. c2s `ServerSendWebShop(ID, WebShop, CrcWebShop)`: ID a positive number of 8 digits; the two texts 32 hexadecimal characters each.
2. s2c `ClientReceiveLoot(item, Picket false)` 0.21 s later: 700011001, slot 6, amount 1, flag 0, no expiry.
3. s2c `ClinetSendWebShop(ID, WebShop, code)`: the request's ID, the request's first text unchanged, `code` 0 (not sent).
4. s2c 0x12.
No chat line, no `ServerPremiumReloadShop` in any recording.

**The premium package of 19:15:** the calls were not recorded. Visible: eight s2c 0x12 from 19:15:06 to 19:15:09, one per piece. At the next login (20:11) the character has `premium_type` 4, `premium_time` and one `premium_infos` entry, end 2027-01-21 19:14:15 (30 days), `active_server` 0. Pieces from it in the bag, all flag 5 (bound): Mega mana potion 1000, Mega health potion, Repair Hammer 10, Magic Puppet; and with an `ExpirationTime` of 30 days: Quiver of Eternity, Mega mana potion 500. Which pieces were free and which bought cannot be told.

**`RemainingRentalTime` (open question 3 of `item_instance.md`, G-P4-07):** the four flag-5 pieces have 1798571705, 1798571706, 1798571706 and 1798571708. As a date in the server's local clock that is 2026-12-29 19:15:05 to :08, exactly 7 days after the delivery second of each piece. So it is an END TIME in seconds, not a remaining span. That also explains the "consecutive integers" of the older records. What happens at that time (the item goes, or only its binding) is not known.

## 6. The two other calls

- **Pet or mount registration:** c2s `ServerPlayerAnimalExchange(itemslot, ItemNum)`; answers 0x12, `UpdateInventoryNativeRobItemClinet(slot, IsRemove true)`, `ClientUpdateAnimal(isfind false, Info)` with item, skill 30076603, level 0, `TypeValue` 221 (= the item's `Kind`), end 2026-12-23 20:22:41, `ItemFlag` 10. The item's own `Duration` was 24 = hours (the item row says 720).
- **Magic Puppet (G-P4-132):** c2s `ServerPlayerHelperUpdate(itemslot)`; answers 0x12 and `UpdateInventoryNativeRobItemClinet(slot, IsRemove true)`. NO text and no status push. The next status record shows `helper_total_minutes` 749 -> 1169 (+420 = the row's `Duration` 7 in hours) and `helper_premium_current_minutes` 912 -> 1234.
- **Bank deposit refused:** `ServerBankaIslem(deposit, target 128)` answered by s2c 0x27/0x15 "Item Bad slot!", 15 times from 20:51:49 to 20:52:03. The refused items include the quest's 7-day items (slots 5, 25, 26, 27), flag 0 but with an expiry.

## 7. Compared with ours

| Use | Official | Ours | Verdict |
|---|---|---|---|
| Bag Expansion | worn in slot 19, 720 h from now, `ClinetBagProcess` | `crates/ro-game/src/item/bag/wear.rs:28` (slot 19, then 20; `Duration` x 3600) | equal |
| Weight of a bag area | not counted | `item/weight.rs:30` | equal |
| +720 maximum weight | comes with the next stat record, not with the opening | the amount is in `docs/phase-4/re-bags.md` QB-3; when ours sends it was not checked | amount equal, moment open |
| Pet or mount registration | end `Duration` hours from now | `animal/register.rs:211` | time equal |
| The same, answer | `ClientUpdateAnimal` with `TypeValue` 221 (the item's `Kind`) and flag 10 | `animal/mod.rs:22`: `ClientUpdateAnimal` is not sent; `Type` and `Flag` of an entry are sent as 0 | **different** |
| Magic Puppet | +7 h, no text | `helper/item.rs:28` sends "Time was added to your R.O.W. Assistant." | time equal, **text different** |
| Web shop send | item, then `ClinetSendWebShop(ID, text, 0)`, no text | `instance/web_shop.rs:59` sends a chat line; `ClinetSendWebShop` is not sent (`guessed-values.md:645`, `docs/phase-4/web-shop.md:73`) | **different** |
| Buff already running | "The skill is already in the active." + 0x20 failure | refused in `buff/set.rs:160`; I did not find this text in our code | refusal equal, **text missing** as far as I found |
| Monster Tracker Scroll | 1 piece per teleport | no handler (Phase 5, `2026-12-22-phase-5-quest.md:909`) | not implemented |
| Bank deposit of an item with an expiry | refused, "Item Bad slot!" | refused with the same text (`item/bank/moves.rs:21`, `may_not_be_banked`) | equal |
| `ExpirationTime` on the wire | server's local time (UTC+3) as unix seconds | `as_second()` = real UTC (`player/derived.rs:53`, `item/instance.rs:220`) | **different by 3 h**; what the client then shows must be checked first |
| `RemainingRentalTime` | end time, delivery + 7 days, on bound shop pieces | 0 (`item/instance.rs:53`) | **different** |
| Potions and scrolls | order in section 2 | not compared line by line | open |

## 8. Arrows beside the Quiver of Eternity (counted later, for K241)

The recording of 20:11 to 20:57, both zone connections, read again with the readers of `tools/drop-tables`:

| What | Count |
|---|---|
| c2s 0x21, arrow releases of the character | 1,419 (1,411 of them `Quick Shot` 30325852: `UseItem` 391010000, `NeedArrow` 1) |
| s2c 0x21, releases the server accepted (one caster only: the character) | 1,036 |
| `UpdateInventoryNativeRobItemClinet` in the same time | 76 calls over all slots, at most 24 on one slot: no slot counts down with the shots |

So a shot with the quiver in the bag takes no arrow and sends no record about arrows. Not seen: a shot without the quiver, and one with fewer than 5 arrows (the item's text names 5).
