# P11-068 (C26) — `Client_LuckyDrawInterplayResult` and `Client_LuckyDrawRollingResult`

Row: when the server sends them — find the BP consumers + the enum/result shape (the LuckyDraw
enum/struct is in the SDK header).

## Transport and consumer (static)
Both are **Socket.IO server→client events** on the **`subevent`** service
(`subevent.riseonlineworld.com:8435`, Socket.IO v4 over WSS;
`catalog/socketio/events.toml` socketio_service `subevent`). Its `server_events` set is
`Client_SubEventAuthResult`, `Client_SubEventList`, **`Client_LuckyDrawInterplayResult`**,
`Client_LuckyDrawResult`, **`Client_LuckyDrawRollingResult`**.

The same names are also native UFunctions on **`SocialSystemComponent_C`** (super
`SocialSystemNativeComponet`) — i.e. the component dispatches the socket event to a BlueprintEvent.

**BP consumers = the lucky-draw UMG widgets** (`/Game/MMO/Blueprints/UserInterface/Emre/LuckyDraw/`).
Kismet of the widgets confirms they parse the socket payload directly (`SIOJsonObject` from `/Script/
SIOJson`): `WBP_LuckyDraw_Wnd_RollResult` (85 `SIOJsonObject` refs across the lucky widgets) and
`WBP_LuckyDraw_WndMinimize`/`WBP_Lucky_Draw_Statement` carry `LuckyDrawSettings` (19 refs). The
RollResult widget has an event with a `Status` **IntProperty** parameter + a `RewardList` — the roll-
result consumer. (Function names in the kismet dump are scrambled by the export tool; the class/property/
struct evidence is reliable, the method names are not, so individual handlers aren't named.)

Widget roster (SDK header / filelist): `WBP_LuckyDraw_Wnd_Maximize`, `WBP_LuckyDraw_Wnd_Details`,
`WBP_LuckyDraw_Wnd_RollResult`, `WBP_LuckyDraw_WndMinimize` (holds `Ld_Settings: LuckyDrawSettings`),
`WBP_Lucky_Draw_Statement` (holds `LDWidgetVar: LuckyDrawSettings`), `WBP_LuckyDraw_SubWnd_RewardItemGroup`,
`WBP_Lucky_Draw_SubWnd_ParticipantsInfo`.

## Result shapes (build-17 SDK header)
`Client_LuckyDrawRollingResult` carries **`LuckyDrawRollResult`** (size 0x28):
```
struct LuckyDrawRollResult {
    int32 Status;                                        // 0x00
    TArray<LuckyDrawParticipantInfo>           winnerList;  // 0x08
    TArray<LuckyDrawParticipateItemGroupInfo>  rewardList;  // 0x18
}
```
- `LuckyDrawParticipantInfo` (0x30): `UserId:i32`, `AccountID:i32`, `UserName:FString`, `TicketCount:i32`,
  `PlayerWalletAddress:FString`.
- `LuckyDrawParticipateItemGroupInfo` (0x18): `RewardID:i32`, `procItemArray:TArray<LuckyDrawParticipateItemInfo>`.
- `LuckyDrawParticipateItemInfo` (0x1C): `ItemNum, ItemCount, ItemDuration, ItemExpiration, ItemRental,
  ItemFlag` (all i32), `IsNFTItem:bool`.

`Client_LuckyDrawInterplayResult` / `Client_LuckyDrawResult` carry the **`LuckyDrawSettings`**-based
details payload (the widgets hold `LuckyDrawSettings` vars; the register/start twins in the SDK are
`LuckyDrawRegisterResult`/`LuckyDrawStartResult`, each `{int32 Status; LuckyDrawSettings …}`, size 0x70):
```
struct LuckyDrawSettings {                               // size 0x68
    int32 MaxParticipants, ActiveParticipants, PerPlayerMaxTicket, MaxWinnerCount;
    int32 EventStartTime, EventEndTime, DurationTime;    // Unix UTC seconds
    TArray<LuckyDrawParticipantInfo> Participants;
    LuckyDrawParticipateItemGroupInfo RequiredItems;     // the ticket cost (entry item/count)
    TArray<LuckyDrawParticipateItemGroupInfo> WinnerRewardsArray; // the prize pool
    FString EventSerial;
}
```
So `Interplay`/`Result` deliver the event **state/details** (participants, ticket cost, prize pool, start/
end/duration, serial), and `RollingResult` delivers the **draw outcome** (winners + their rewards + a
Status).

## The `Status` enum — values deferred
`LuckyDrawRollResult.Status` is an `int32` on the wire (SDK header). The live client backs it with a
**UserDefined/native enum `LuckyDrawResultType`** (the BP dump shows a 1-byte `EnumProperty` on the
result path), **but its member values are not in the SDK header and there is no `LuckyDrawResultType`
UserDefinedEnum asset in the build-17 paks** (it is a native C++ enum). With the client closed, the
concrete `Status` values are not recoverable offline (`docs/phase-9/re-reb2-collectionrace-luckystatus.md`
row 7; `re-g3-g4-luckydraw-spinboard-gifts.md`).

## When the server sends them
Server-authoritative over the `subevent` socket, so nothing in the client decides the timing:
- `Client_LuckyDrawInterplayResult` — the engagement/participation step (after a client joins / buys a
  ticket, updating participants + state).
- `Client_LuckyDrawRollingResult` — the draw/rolling step (the winner reveal / rolling animation),
  carrying winners + rewards.

Our server (`subevent` model, K219/P9-499) treats the lucky-draw service as a **frame only** and refuses
its requests, so these are only emitted by the official server. Every lucky-draw sweep of the 26 held
captures (`re-k359-luckydraw-capture-sweep.md`) found **zero** lucky-draw traffic on the zone UDP; the
transaction is Socket.IO/TLS and the proxy `luckydraw-*.jsonl` logs are all 0 bytes — so the send-timing
and the live values were never captured.

## Verdict — **partly** (consumers + struct shapes settled; `Status` enum values + send-timing need recording)
Settled statically: the transport (`subevent` Socket.IO service), the BP consumers (the `Emre/LuckyDraw`
UMG widgets parsing `SIOJsonObject`), and the full result/details struct shapes from the SDK header
(`LuckyDrawRollResult`, `LuckyDrawSettings`, participant/item sub-structs). Open (recording / live read):
the concrete `LuckyDrawResultType` `Status` values (native enum, not in paks) and the exact server
send-timing — both ride Socket.IO/TLS and appear in no held capture.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
