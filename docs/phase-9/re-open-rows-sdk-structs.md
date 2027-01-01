# Open RE rows resolved from the build-17 SDK header (structs & enums)

Static, from `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h` (the authoritative build-17
offsets/enums). Struct layouts and member offsets only; no runtime/secret values.

## P9-562 — `CollectionRacePlusKillProgress` (RESOLVED)
The struct carried by `SendClinetCollectionRacePlusPartyCountChange.KillProgress`:

```
struct CollectionRacePlusKillProgress {   // Size 0x10
    int32  Ssid;          // +0x00  the party/collection-race session id
    int32  RequiredKills; // +0x04  kills needed for this stage
    int32  CurrentKills;  // +0x08  kills so far
    bool   BowlOnly;      // +0x0C  (collection-race "bowl"-only flag)
}
```

So the s2c party-count-change for the collection race reports, per update: the race ssid, the
required kill count, the current kill count, and a BowlOnly flag. Record fully specified.

## P9-556 — `ExchangeRewardItemInfo` fields (struct RESOLVED; sender/semantics still open)
The element type of `MMO_Native_Player.Client_GiveResultEventCompeteMatchReward`'s reward
array:

```
struct ExchangeRewardItemInfo {            // Size 0x5C
    int32 ItemNum;             // +0x00
    int32 Amount;              // +0x04
    int32 Duration;            // +0x08
    int32 RemainingRentalTime; // +0x0C
    int32 ExpirationTime;      // +0x10
    uint8 bFlag;               // +0x14
    struct ItemRuinSlot RuneDetails; // +0x18 (0x40) = 4x RuinSlotDetails (rune sockets)
    int32 Droprate;            // +0x58
}
struct ItemRuinSlot { RuinSlotDetails Slot1..Slot4; } // each 0x10
struct RuinSlotDetails { bool isSlotEmpty; bool isSlotOpen; ... }
```

So each compete-match reward item carries a full item descriptor: item id, amount, rental
duration + remaining + expiry, a flag byte, four rune sockets, and a drop rate. **Still open**
(needs the native reader/sender, Ghidra or a live compete-match): who sends it at match end and
whether the accompanying `PlayerName` is the single winner or is sent to each participant. The
struct itself is now fully typed.

## P9-554 — are 0x81's `trigger_clear_type` / `trigger_exec_type` `EMagicTriggerExecutionTypes`? (EVIDENCE; reader binding still open)
Build-17 fact: **there is no `EMagicTriggerExecutionTypes` enum in the SDK**. The magic-trigger
domain enum is `EMagicTriggerBaseType` (a `uint8` EnumProperty). The relevant table/struct
fields are plain ints:

- `MAGIC_TRIGGER` table row: `BaseType` int32 (+0x04), `ExecuteType` int32 (+0x1C) — both plain
  `int32`, not an enum.
- `MAGIC_CHARGEINFO` struct: `BaseType` is `EMagicTriggerBaseType` (byte, +0x04).

The s2c 0x81 record fields — `magic_trigger_clear.trigger_clear_type` (byte) and
`magic_trigger_execute.trigger_exec_type` (int) — most plausibly correspond to the
`EMagicTriggerBaseType` byte (clear) and the `ExecuteType` int32 (execute) respectively, i.e.
**not** a single `EMagicTriggerExecutionTypes`. Definitively binding each protocol field to its
struct field still needs the client's 0x81 reader in Ghidra (the FByteProperty / FIntProperty
readers), which is the remaining work for this row; the enum-landscape question is answered: the
guessed `EMagicTriggerExecutionTypes` does not exist, so the exec type is a plain int32 and the
clear type is the `EMagicTriggerBaseType` byte.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
