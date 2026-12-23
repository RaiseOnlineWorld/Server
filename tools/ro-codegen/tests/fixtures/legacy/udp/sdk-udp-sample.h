// //Script/CoreUObject/Guid
struct Guid
{
    int32_t A; // 0x0000 (0x0004) IntProperty
    int32_t B; // 0x0004 (0x0004) IntProperty
    int32_t C; // 0x0008 (0x0004) IntProperty
    int32_t D; // 0x000C (0x0004) IntProperty
}; // Size: 0x0010

// //Script/RiseOnline/InventorySlotInfo
struct InventorySlotInfo
{
    int32_t ItemNum; // 0x0000 (0x0004) IntProperty
    int32_t Amount; // 0x0004 (0x0004) IntProperty
    int32_t SlotNumber; // 0x0008 (0x0004) IntProperty
    int32_t Duration; // 0x000C (0x0004) IntProperty
    int32_t RemainingRentalTime; // 0x0010 (0x0004) IntProperty
    int32_t ExpirationTime; // 0x0014 (0x0004) IntProperty
    struct ItemRuinSlot Ruin; // 0x0018 (0x0040) StructProperty
    int64_t SerialNum; // 0x0058 (0x0008) Int64Property
    uint8_t bFlag; // 0x0060 (0x0001) ByteProperty
    uint8_t Pad_0061[0x0007]; // 0x0061 (0x0007) PADDING
}; // Size: 0x0068

// //Script/RiseOnline/ItemRuinSlot
struct ItemRuinSlot
{
    struct RuinSlotDetails Slot1; // 0x0000 (0x0010) StructProperty
    struct RuinSlotDetails Slot2; // 0x0010 (0x0010) StructProperty
    struct RuinSlotDetails Slot3; // 0x0020 (0x0010) StructProperty
    struct RuinSlotDetails Slot4; // 0x0030 (0x0010) StructProperty
}; // Size: 0x0040

// //Script/RiseOnline/RuinSlotDetails
struct RuinSlotDetails
{
    bool isSlotEmpty; // 0x0000 (0x0001) BoolProperty
    bool isSlotOpen; // 0x0001 (0x0001) BoolProperty
    ERuinType SlotType; // 0x0002 (0x0001) EnumProperty
    uint8_t Pad_0003[0x0001]; // 0x0003 (0x0001) PADDING
    int32_t SlotValue; // 0x0004 (0x0004) IntProperty
    ERuinLimitedSlotType LimitedSlot; // 0x0008 (0x0001) EnumProperty
    ERuinFlagType RuinFlag; // 0x0009 (0x0001) EnumProperty
    uint8_t Pad_000A[0x0002]; // 0x000A (0x0002) PADDING
    int32_t RuinExpirationTime; // 0x000C (0x0004) IntProperty
}; // Size: 0x0010

// //Script/RiseOnline/PazarPreview
struct PazarPreview
{
    int32_t ItemId; // 0x0000 (0x0004) IntProperty
    int32_t Duration; // 0x0004 (0x0004) IntProperty
    struct ItemRuinSlot Ruin; // 0x0008 (0x0040) StructProperty
    int32_t Gold; // 0x0048 (0x0004) IntProperty
}; // Size: 0x004C

// //Script/RiseOnline/BingoEventRowData
struct BingoEventRowData
{
    TArray<struct BingoEventRowNumberInfo> Numbers; // 0x0000 (0x0010) ArrayProperty
    int32_t RewardTime; // 0x0010 (0x0004) IntProperty
    uint8_t Pad_0014[0x0004]; // 0x0014 (0x0004) PADDING
}; // Size: 0x0018
