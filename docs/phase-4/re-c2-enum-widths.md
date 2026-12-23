# C2 / B9 — byte-parameter enum widths, resolved from the 17.0.0 client (2026-12-23)

Question (RE-MASTER-QUEUE C2 / enum-widths.md "Still open"): for every still-open byte parameter, is it a plain `uint8` (8 bits on the wire) or a `TEnumAsByte<Enum>` (narrower, enum-dependent)? "No guessed values" — resolved from ground truth, not assumed.

## Method (ground truth, no guessing)
Live UE5CEDumper on the running 17.0.0 client (the 2026-12-17 build, pid 18556, module_base 0x140000000). For each UFunction, `read_class` on the UFunction object lists its parameters; a byte parameter backed by an enum shows `enum_name`, a plain `uint8` does not.

**Calibration (so "no enum_name" provably means plain byte, not a tool blind spot):**
- `Server_JoinChannelID.ChannelType` (a byte param WITH a known enum) → `read_class` reports `enum_name: "EChannelTypes"`. Reading its `FByteProperty` raw: the `Enum` pointer sits at **offset +0x70** and holds a heap `UEnum*` (0x7F…).
- `PointChangeServer.Type` (reported with NO `enum_name`) → raw read of its `FByteProperty+0x70` = **null**. 
So the dumper resolves param enums when present (the earlier enum-widths.md claim that it never does is outdated for live `read_class`), and "no `enum_name`" == `FByteProperty.Enum` null == **plain uint8, 8 bits**.

## Result — EVERY still-open byte parameter is a plain uint8 (8 bits), NO enum
All 14 UFunctions read cleanly; not one byte parameter carries an enum. The "guessed 8 bits" is now **confirmed, not guessed**. MPC/NPC/All* variants of a call share the one UFunction, so they share the answer.

| Declaring class | UFunction | byte parameter(s) | width | enum | native code_addr (Ghidra) |
|---|---|---|---|---|---|
| MMO_Native_Player | PointChangeServer | Type | 8 bits | none | 0x1455A6BC0 |
| MMO_Native_Player | PointChangeClinet | Type, newTypeValue | 8 bits each | none | 0x1455A6AB0 |
| MMO_Native_Player | ChangePlayerLevelMulticast | NewValue, NewAwakeValue | 8 bits each | none | 0x14555FD80 |
| MMO_Native_Player | ClinetUpdateAngerGauge | byAngerGauge | 8 bits | none | 0x14556B1B0 |
| MMO_Native_Player | ahmedtest | Type | 8 bits | none | 0x1455C61A0 |
| NativePlayerState | ServerChangeSeekParty | seekPartyState | 8 bits | none | 0x1455B0050 |
| PlayerControllerNative | ServerPlayerAnimalExchange | itemslot | 8 bits | none | 0x145647AA0 |
| PlayerControllerNative | ServerPlayerAnFx | BaseType, Type | 8 bits each | none | 0x1456479D0 |
| PlayerControllerNative | ServerPlayerRocoItem | itemslot | 8 bits | none | 0x145647BF0 |
| PlayerControllerNative | NativeServerPlayerSkillQuest | ItemGroup | 8 bits | none | 0x145642240 |
| PlayerControllerNative | NativeServerNftEquip | Type | 8 bits | none | 0x145642060 |
| SocialSystemNativeComponet | Server_ExchangeItemRun | RequiredSlot | 8 bits | none | 0x145648B00 |
| SocialSystemNativeComponet | Server_GmChangeLevel | NewLevel, NewAwakeLevel | 8 bits each | none | 0x1456496D0 |
| SocialSystemNativeComponet | Server_GmGiveRewardEx | iRewardType | 8 bits | none | 0x145649D90 |

Notes:
- The catalog's `TypeValue` is the dumper's param name `Type` (same field); `newTypeValue` matches.
- Non-byte params alongside (for context): PointChangeClinet.NewPoint int32; ServerPlayerAnimalExchange.ItemNum int32; Server_ExchangeItemRun.pTargetNpc objptr + RequiredItemID int32; Server_GmChangeLevel.strPlayerName FString; Server_GmGiveRewardEx.strPlayerName FString + iRewardCount int64; NativeServerPlayerSkillQuest.OpenGuest objptr(SkillQuest); NativeServerNftEquip.NftTokenID int64; ServerPlayerRocoItem.ItemNum int32.

## Ghidra
All 14 native entries renamed `RO_<Func>` at the code_addrs above, each with a C2 plate comment. The code_addrs are build-17 module-relative (stable) and mapped 1:1 onto defined functions in the loaded exe.

## Still to do for C2 (if the 23-row list has more)
The enum-widths.md "Still open" table's 23 rows are all covered by the 14 UFunctions above (MPC/NPC duplicates collapse). The peer also mentioned "the 4 parameters of the new calls" — if those are UFunctions not in the table above, name them and I'll read them the same way (one live session, same method). Already-settled (prior): InitNpcClinet bytes, Server_SwitchPremiumType.PremiumIndex.
