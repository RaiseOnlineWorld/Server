# Phase-9 P9-075 (G-X-08) — the 18 K85-lifted structs, member meanings (2026-12-24)

Offline SDK read (build-17 header) + the two live-read structs. Closes G-X-08: every member of the 18
structs K85 sent empty in Phase 1 now has a meaning. No player data.

## The 18 structs
1. **AutoLootSettings** (0x28): `ItemKindList:TArray<i32>`@0, `ItemClassList:TArray<i32>`@0x10,
   `IsCounteableLoot:bool`@0x20, `MinSellPrice:i32`@0x24 — the auto-loot filter: which item Kinds/Classes to
   pick up, whether to count stacks, and a minimum sell-price floor.
2. **ChannelSpesificRulesData** (0xC): `ChannelId:i32`, `IsRowEnable:bool` (ROW-Assistant allowed on the
   channel), `IsCraftingDisabled`, `IsFishingDisabled`, `IsAllDropDisabled`, `IsItemDropDisabled`,
   `IsGoldDropDisabled` — per-channel feature toggles.
3. **CharacterAnimals** (0x18, live-read batch1): `ItemId`, `SkillId`, `Level`(0 unused), `Type:u8`(kind),
   `UnixExprationTime:i32`, `Flag:u8` (=ItemFlag; bind/seal) — a registered mount/pet.
4. **ClientEventsStatus** (0x20): `EventId:i32`, `EventName:FString`, `EventEndSeconds:float` — an active
   event's id/name/remaining-seconds (the event HUD row).
5. **ExternalTitleBonuses** (large): `TitleTag:EExternalTitleTag` + a list of `ExtraBonusInfo` stat bonuses
   (`Stat_Str/Dex/Hp/Int/Mp`, `MaxHp`, `MaxMP`, `WeightBonus`, `PhysicalAP`, `PhysicalDefense`,
   `AgainstWarriorPhyAP`, `AgainstRoguePhyAP`, … per class) — the stat bonuses a king/achievement title grants.
6. **ExtraBonusInfo** (0xC): `Tag:EExternalBonusTypes`, `Value:i32`, `IsPercent:bool` — a generic bonus unit
   (type + value + flat-vs-percent); the element of title/external bonus lists.
7. **GameNftInfo** (0x20): `CollectionId:i32`, `TokenId:i64`, `Grup:u8`, `Expired:i64` — a character's NFT
   token (collection, token id, group, expiry); the wallet/mint source for `CreateNftCharter` (P9-002).
8. **InventorySlotInfo** (0x68, live-read batch5): `ItemNum,Amount,SlotNumber,Duration,RemainingRentalTime,
   ExpirationTime,Ruin:ItemRuinSlot,SerialNum:i64,bFlag:u8` — one inventory/equipment slot.
9. **ItemRuinSlot** (0x40): `Slot1..Slot4 : RuinSlotDetails` — an item's **four rune/ruin sockets** (answers
   B4/P9-093's "which of the four sockets": they are Slot1–4 of ItemRuinSlot).
10. **RuinSlotDetails** (0x10): `isSlotEmpty:bool`, `isSlotOpen:bool`, `SlotType:ERuinType`, `SlotValue:i32`,
    `LimitedSlot:ERuinLimitedSlotType`, `RuinFlag:ERuinFlagType` — one socket's state (open/empty, its rune
    type, rolled value, limited-slot kind, flag).
11. **PazarPreview** (0x4C): `ItemId:i32`, `Duration:i32`, `Ruin:ItemRuinSlot`, `Gold:i32` — a player-market
    listing preview (item, duration, its sockets, asking gold).
12. **PlayerCraftInfo** (0x18): `cType:CraftSytemType`, `cXP:i64`, `TimeDuration:i64` — per-craft-type XP and
    accumulated craft time (one per craft profession).
13. **PlayerSequentialRewards** (0x28): `TransactionCode:i32`, `DailyRewardIndex:i32`,
    `LastDailyRewardTime:i64`, `EventHash:i32`, `RewardDetails:TArray<SequentialRewardData>` — the daily/
    sequential login-reward progress.
14. **SequentialRewardData** (0x80): `RewardItem:InventorySlotInfo`, `StatusFlag:SequentialFlag`,
    `ObtainTime:i64`, `ObtainableTime:i64` — one daily-reward entry (the item, claimed/claimable flag, when).
15. **QuestStatusCPP** (0xA8): `Quest:Quest*`, `TaskProgress:QuestTaskStatus` — a quest's live status.
16. **QuestTaskStatus** (TableRowBase): `completed:i32`, `task1..task5:i32`, `task1..5_mg_sh:i32`,
    `task1..5_mg_st:i32`, … — per-quest task counters: the five task slots plus the mg_sh / mg_st variant
    counters (multi-goal shared / staged counters).
17. **ViewTargetTransitionParams** — **engine-stock** camera blend params (used by
    `ViewTargetTransitionParamsBlendCameraNode : SimpleBlendCameraNode`): blend time/function for a camera
    view-target switch. Not a gameplay struct (UE camera system); no game meaning to resolve.
18. **ZoneNetworkChannel** (0x28): `m_nZoneNumber:i32`, `ZoneName:FString`,
    `ZoneSpesificParameters:ChannelSpesificRulesData` — a zone's network-channel record (zone number, name,
    per-channel rules). This is the element of `MMOGameState.ZoneInfoNetWork` (P9-090).

⇒ G-X-08 closed: all 18 structs' members are meaningful (17 gameplay structs resolved; ViewTargetTransitionParams
is engine camera). Several cross-link other rows: ItemRuinSlot→B4 sockets, GameNftInfo→P9-002, ZoneNetworkChannel→P9-090,
ClientEventsStatus→event HUD.

---
Evidence: SDK header build-17 + live `read_instance` (CharacterAnimals, InventorySlotInfo). Game data only;
no player/character data, no network addresses, no keys.
