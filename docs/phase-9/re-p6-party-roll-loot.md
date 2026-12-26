# Phase-6 — party roll, party command, and loot notices (live, build 3794, 2026-12-25)

Live ue5cedumper read of the RPC signatures (names + param types verified; addresses omitted per
no-live-addrs rule). Related: P9-163 (loot multicast audience = relevancy set) already committed
`9b0c16efa`.

## Party loot roll (leader-initiated /roll)

- **c2s** `SocialSystemNativeComponet.Server_PartyLeaderGetRoll(MinValue:int32, MaxValue:int32)` —
  the party leader starts a roll over the range [MinValue, MaxValue].
- **s2c** `SocialSystemNativeComponet.OnClient_ResultPartyRoll(RollerName:FString, minRollValue:int32,
  maxRollValue:int32, resultValue:int32)` — every party member receives the result: who rolled, the
  range, and the rolled value. (`RollerName` is a param name, not a value.)

## Party command (kick / leader / leave / …)

- **c2s** `SocialSystemComponent_C.Server_ExecutePartyCommand(Command:FName, Message:FString)` — one
  generic command RPC; `Command` is the FName verb and `Message` the argument (e.g. a target player
  name). (BP class, super `SocialSystemNativeComponet`.)

## Loot delivered to the looter

- **s2c** `MMO_Native_Player.ClientReceiveLoot(NewItem:InventorySlotInfo, Picket:bool)` → routed to
  `OnClientReceiveLoot` → `ClientReceiveLootTask` (same 105-byte signature). `Picket` flags a pickup.
- `InventorySlotInfo` = `{ItemNum:int32, Amount:int32, SlotNumber:int32, Duration:int32,
  RemainingRentalTime:int32, ExpirationTime:int32, Ruin:<64B struct>, SerialNum:int64, bFlag:uint8}`.

## Party loot notice (who looted what — the "PartyLootNotification")

The party-loot notice is the UI game-log call
`AutomaticAttack_C.GameLogsLogLootPartyItem(ItemId:int32, Cout:int32, PickUserName:FString)` —
"PickUserName looted ItemId ×Cout", shown to the whole party. Siblings on the same widget:
`GameLogsLogLootItemMultiCast(ItemId, Count, Name)`, `GameLogsLogReceiveLoot(...)`,
`GameLogsLogLootError(code)`. (`PickUserName` is a param name, not a value.)

## Not in this row
Auto-loot options (`Server_SetAutoLootingOptions` / `OnSetAutoLootingOptionsResult`,
`AutoLootSettings{ItemKindList, ItemClassList, IsCounteableLoot, MinSellPrice}`) are a separate
feature; noted here only as the adjacent loot RPCs.
