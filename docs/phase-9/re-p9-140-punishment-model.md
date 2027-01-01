# RE: P9-140 — Punishment / penalty model (PunishmentDetails + GetPunishmentMessage)

Live build 3794 (== 2026-12-23 Ghidra image). UFunction native addrs via
ue5cedumper read_function_code; structs/enums via dumper reflection; bodies
decompiled in Ghidra. Image-relative addresses only.

## Struct `PunishmentDetails` (//Script/RiseOnline, props_size 32)

| off | field | type | note |
|---|---|---|---|
| 0  | PunishmentGroup | EnumProperty<EPunishmentGroups> (byte) | None/Account/Character |
| 1  | PunishmentType  | EnumProperty<EPunishmentTypes> (byte) | selects the message |
| 4  | PunishmentStartAt | int32 | **unix-epoch seconds** |
| 8  | PunishmentEndAt   | int32 | **unix-epoch seconds** |
| 12 | AffectIP        | bool | ban also keyed on IP |
| 13 | AffectHardware  | bool | ban also keyed on HWID |
| 16 | PunishmentParameters | StrProperty (FString, 16B) | server-set; **not read client-side** |

### enum EPunishmentGroups
`None=0, Account=1, Character=2, PunishmentGroupsMax=3 (_MAX=4)`

### enum EPunishmentTypes (0..31)
`None=0, LoginPunishment=1, ChatPunishment=2, ChatWhisperPunishment=3,
ChatWithoutWhisperPunishment=4, AttackAndSkillPunishment=5,
TradeAndMerchantPunishment=6, TradePunishment=7, MerchantPunishment=8,
TeleportPunishment=9, GatheringPunishment=10, FishingPunishment=11,
DropPunishment=12, CraftingExchangePunishment=13, UpgradePunishment=14,
NPCItemSellPunishment=15, NPCItemBuyPunishment=16, ItemExchangePunishment=17,
EarnXPPunishment=18, EarnBPPunishment=19, EarnEventGiftPunishment=20,
JoinOrCreatePartyPunishment=21, DismantlePunishment=22, SpinPunishment=23,
PunishmentAll=24, PunishmentSoloDungeon=25, PunishmentGroupDungeon=26,
PunishmentCastleDefenseWar=27, PunishmentTitanWar=28, PunishmentSevenFold=29,
PunishmentWarehouseBlock=30, PunishmentMax=31 (_MAX=32)`

## GetPunishmentMessage(out FString, PunishmentDetails, bool bActive)

Thunk FUN_1455853d0 -> builder **FUN_14554d2e0(out, details*, bActive)**.
- Switches on `PunishmentType` (details+1). Each handled type has TWO hardcoded
  English strings: `bActive!=0` -> the "...disabled. You can't X" text;
  `bActive==0` -> the "...currently enabled again." text.
- Types with NO message (default -> empty string): LoginPunishment(1), PunishmentAll(24),
  SoloDungeon(25), GroupDungeon(26), CastleDefenseWar(27), TitanWar(28), SevenFold(29).
- If `bActive` and the message is non-empty, appends a suffix formatted `L"%sUntil %s"`
  where the 2nd `%s` is `PunishmentEndAt` rendered as a date: base FDateTime(year 0x7b2=1970)
  + PunishmentEndAt * 10,000,000 (100ns ticks/sec) => **PunishmentEndAt is unix seconds**.
- `PunishmentParameters` (details+0x10) is only destructed at the end; it is **never read**
  by the message builder. It is pass-through server metadata (reason/param), not shown here.

### Message table (PunishmentType -> active text; all share "...currently enabled again." when lifted)

| type | active message (bActive!=0) |
|---|---|
| 2 ChatPunishment | Your chatting functions are disabled. You can't chatting |
| 3 ChatWhisperPunishment | Your private chatting functions are disabled. You can't send private message any player |
| 4 ChatWithoutWhisperPunishment | Your chatting functions other than private messaging are disabled. You can't chatting without private messages |
| 5 AttackAndSkillPunishment | Your attack/ability functions are disabled. You can't attack and use any skill |
| 6 TradeAndMerchantPunishment | Your trade/merchant functions are disabled. You can't swap item any player or create merchant |
| 7 TradePunishment | Your trade functions is disabled. You can't swap item any player |
| 8 MerchantPunishment | Your merchant functions is disabled. You can't create merchant |
| 9 TeleportPunishment | Your some teleport functions is disabled. You can't teleport |
| 10 GatheringPunishment | Your gathering functions is disabled. You can't gathering |
| 11 FishingPunishment | Your fishing functions is disabled. You can't fishing |
| 12 DropPunishment | Your loots are disabled. You can't earn any loot |
| 13 CraftingExchangePunishment | Your crafting functions are disabled. You can't craft any item |
| 14 UpgradePunishment | Your upgrade functions are disabled. You can't upgrade any item |
| 15 NPCItemSellPunishment | Your NPC selling functions are disabled. You can't sell any item on NPC |
| 16 NPCItemBuyPunishment | Your NPC buying functions are disabled. You can't buy any item on NPC |
| 17 ItemExchangePunishment | Your exchange item functions are disabled. You can't exchange any item on Master |
| 18 EarnXPPunishment | Your XP gains are disabled. You can't gain with XP on any Monster |
| 19 EarnBPPunishment | Your BP gain are disabled. You can't reward with BP on any Monster or Player |
| 20 EarnEventGiftPunishment | Your Event Gift gain functions are disabled. You can't take gift on any Event |
| 21 JoinOrCreatePartyPunishment | Your party functions are disabled. You can't join or create party |
| 22 DismantlePunishment | Your dismantle functions are disabled. You can't dismantle any item |
| 23 SpinPunishment | Your spin functions are disabled. You can't spin |
| 30 PunishmentWarehouseBlock | Your warehouse functions are disabled. You can't use warehouse |

Related UFunctions on MMO_Native_Player: Client_UpdatePunishment (server->client push),
hasPunishment / hasAnyPunishment (local checks), OnUpdatePunishment (BP event).
GetPunishments / UserPunishment live on the MMOInstance-side classes.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
