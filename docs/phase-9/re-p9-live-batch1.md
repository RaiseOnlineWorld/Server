# P9 live batch 1 (2026-12-24, in-world pid 10384, OUR server)

Live reads harvested while the client was in-world. The native **code_addr**s are module-relative
(base 0x140000000 → 1:1 with the Ghidra program), so the blocked native rows can now be Ghidra-
decompiled **offline** after the game closes.

## Native code_addrs (unblocks the static native rows → offline Ghidra)
| P9 | Function | func_addr (live) | **code_addr (Ghidra)** |
|---|---|---|---|
| P9-004 | `FlySkillConsume` (quiver/arrow count) | 0x7FE8DE4FCF18 | **0x145570910** |
| P9-007 | `AllSkillPointChangeClinet` | 0x7FE8DE4F5F18 | **0x14555C2E0** |
| P9-018 | `ServerSendWebShop` (HASH length) | 0x7FE8DE536A38 | **0x145647EA0** |
| P9-022 | `Server_ChangeDamageOverrideByClassToClass` | 0x7FE8DE54BBF8 | **0x145648300** |
| P9-024 | `GetTargetResistances` | 0x7FE8DE547F98 | **0x14563CC40** |
| P9-024 | `SetTargetResistances` | 0x7FE8DE550D58 | **0x145652FD0** |
| P9-028 | `AuctionHouse_Remove_Items_Client` | 0x7FE8DE4F67D8 | **0x14555D450** |
| P9-069 | `ServerSetSpectatorLocation` | 0x7FE8DE39A918 | **0x1431282E0** (UE engine region) |

These are the UFunction exec-thunk entries; decompile each in Ghidra and follow the call to the impl
(as with CanAttack). That resolves P9-004/007/018/022/024/028/069 offline — no further live needed.

## P9-092 — EquipmentArray slot→item (current char, partial)
`ModularPlayerCharacter_C.EquipmentArray` @ offset 4352, 40 × `InventorySlotInfo` (stride 104). The
slot **index == the EquipmentType enum** (confirms L2). Occupied on this char:
```
0  = 310110034   1 = 241003001   3 = 320110024   5 = 800751000 (Magical Looter)
7  = 340110036   9 = 330150034  12 = 241004512  14 = 810638130  15 = 808270000
```
Slots 2/4/6/8/10/11/13 and 16–39 empty (SlotNumber = -1). To map the costume/bag/bangle/gorget slots
(14–23/31–39) to kinds needs "wear one of each" — the peer sends those items (B3). Slot 14 already
= 810638130, 15 = 808270000.

## P9-013 — L_CastleDefenceWar placed actors (static, from the `.umap` export)
```
BP_CastleDefenseWarCrystal_C          x1   the crystal (monument hold target)
BP_CastleDefenseWarInteractableDoor_C x4   doors
BP_CastleDefenseWarInteractableDoorLever_C x4  the levers that open the doors
GateActor_Child2_C / Child3_C / Child5_C      gates (entry ways)
RegionAreaEvent_C                     x19  the skill-area / region events (the special-skill-area volumes)
NPC_C                                 x11
```
So the castle crystal = `BP_CastleDefenseWarCrystal_C` (1); the doors are lever-opened
(`...InteractableDoor_C` ×4 + `...DoorLever_C` ×4, paired); `RegionAreaEvent_C` ×19 carry the skill
areas (the "skill area check" — G-P3-34 area). HP/hold-timer are server-side (`BP_...Crystal_C`
holds the 30-min monument-hold per 7-18; NPC/crystal HP from NpcTable). Answers P9-013's crystal /
doors / levers / ways-in / skill-area actors; the exact open-logic + HP = server (and the lever→door
wiring is the door BP bytecode, a follow-up kismet).

Evidence: ue5cedumper live reads (pid 10384, our server) + `L_CastleDefenceWar.umap` export. Game
data; no network addresses / player data / keys.
