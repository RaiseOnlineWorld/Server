# G3 / G4 — lucky draw, spin board, gifts (2026-12-27)

Sources used (zero-RAM, RAM is constrained): the existing bp-dump of `SocialSystemComponent_C`
(`scratchpad/bp-social/...SocialSystemComponent.uasset.json`) and the build-17 SDK header. Rows needing the
native component, a fresh bp-dump, or a capture are routed below.

## RESOLVED
### Spin board groups (`Client_GetSpinboardGroups` / `Server_GetSpinboardGroups`): `GroupDetails` type
**`GroupDetails` is `TArray<SpinBoardSpinGroupInfo>` — YES, the batch's guess is correct.** Confirmed two
ways: the BP dump's `GetSpinboardGroups` param `GroupDetails` is an `ArrayProperty` whose inner
`StructProperty` is `Class'SpinBoardSpinGroupInfo'` (ElementSize 32), and the SDK struct:
```
struct SpinBoardSpinGroupInfo {            // size 0x20
    int32  GroupType;                       // 0x00
    FString GroupName;                      // 0x08
    SpinBoardPriceType ReqPriceType;        // 0x18  (enum: which currency)
    int32  ReqPrice;                        // 0x1C  (cost to spin this group)
};
```
The s2c carrier is `SpinBoardSpinBoardEventInfo { TArray<SpinBoardSpinGroupInfo> GroupDetails; int64
CanCacheTicks; }` — so `GetSpinboardGroups` returns each spin group with its required currency type
(`SpinBoardPriceType`) and price, plus a cache-until tick. Phase 9 builds `GroupDetails` from that struct.

## PENDING — routed to source (do when RAM frees / client up / capture)
- **`Server_LuckyDrawClose.IsRollAndClose`**, **`Server_LuckyDrawSession.LuckySessionID` type + `LuckyDrawID`
  meaning**: these `Server_*` c2s are NOT in the `SocialSystemComponent_C` BP dump — they live on the native
  `SocialSystemNativeComponet` (the BP's SuperStruct). → resolve by Ghidra decompile of the native component
  (low-RAM, program already analyzed) or live reflection.
- **Which c2s starts a spin** (`Client_SpinBoardSuccessResult`/`FailResult` are the s2c results; RE 7-32 found
  no c2s): likely a native `Server_*` spin call on the social component → same native route.
- **`Client_LuckyDrawRollingResult.Status`**: the BP dump shows a `Status` `EnumProperty` (1 byte) on the
  lucky-draw result path; its exact enum + *when* it is sent (the rolling animation step) → confirm the enum
  natively; the send-timing is **recording**.
- **`Client_LuckyDrawInterplayResult` over UDP**: when it is sent → **recording**.
- **`GiftWidget` — RESOLVED** (it is an RPC on `MMOPlayerState_C`, `FUNC_NetClient | NetReliable`, s2c; seen
  live in the 12-26 capture at 775 B per K385). Params: `WinnerText`(str), `Description`(str),
  **`Gift` = `TArray<EventGift>`** (out), **`RoomType` = enum `RoomType`**. So the **array element type is
  `EventGift`** = `{ int32 ItemId; FString ItemName; int32 Count; int32 Duration; int32 ExpirationTime;
  uint8 bFlag }` (SDK), and the **enum behind `RoomType` is `RoomType`** (the enum values are in the catalog
  enums / read live — not defined in the build-17 SDK header I have). `ClientGiftsWidget` is the UMG widget
  that renders this payload; it consumes the same `EventGift` list + `RoomType`, so its array element type is
  also `EventGift` (confirm its own members from a gifts-widget bp-dump only if the widget adds fields).
