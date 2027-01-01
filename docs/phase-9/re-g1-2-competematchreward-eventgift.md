# G1-2 — Client_GiveResultEventCompeteMatchReward.rewardList (2026-12-27)

> **CORRECTION (2026-12-27, live reflection, build 3794):** the `TArray<EventGift>` candidate below is
> **WRONG**. Resolved live via ue5cedumper (`[[re-live-reflection-rpc-params-20261227]]`):
> `Client_GiveResultEventCompeteMatchReward` is on **`MMO_Native_Player`** (not an event BP — that's why
> the event-BP dump missed it), and **`rewardList` = `TArray<EventCompleteMatchReward>`**, where
> `EventCompleteMatchReward = { PlayerName: FText, rewardList: TArray<ExchangeRewardItemInfo> }` — i.e. a
> per-winner list (each winner's name + their reward items as `ExchangeRewardItemInfo`), not `EventGift`.
> The inference below is superseded; keep it only as a record of the (incorrect) offline guess.
>
> `ExchangeRewardItemInfo` (live struct, 92 B): `ItemNum: int32, Amount: int32, Duration: int32,
> RemainingRentalTime: int32, ExpirationTime: int32, bFlag: u8, RuneDetails: ItemRuinSlot (struct, 64 B),
> Droprate: int32`. So each winner's reward entry carries item number + amount + rental/expiry timing +
> a rune-slot detail + a drop rate.

## Sender / display (row 5 follow-up)
Sent by the server **at compete-match end** as the s2c `Client_GiveResultEventCompeteMatchReward` (on
`MMO_Native_Player`). Displayed by the catch-all event UI **`WBP_Event_Reward`**
(`/Game/MMO/Blueprints/UserInterface/Event_Reward/WBP_Event_Reward`), which threads the
`EventCompleteMatchReward` struct through its reward-display graph (28 `EventCompleteMatchReward` pins).
The exact display function name isn't isolated (the struct flows through the shared reward panel), but the
owning widget is `WBP_Event_Reward`.

Follow-up to `[[re-g1-events-rooms-rpcs]]` (the `rewardList` of `Client_GiveResultEventCompeteMatchReward`
was routed to "a targeted bp-dump of the compete-match event BP"). **Strong candidate: `rewardList` is
`TArray<EventGift>`** — but this is inferred from the event-room reward system, not a direct read of the
RPC (see caveat). No player data.

## What the bp-dumps show
bp-dumped the event/arena BPs (`EventRoom_Bp`, `EventRoom_Bp_CFW`, `EventRoom_Bp_COM`, `ArenaNormal`,
`FiveClansTownArena`). **None contains `Client_GiveResultEventCompeteMatchReward`, `CompeteMatch`, or
`rewardList`** — nor does the asset list have any file with "Compete" in its name. So the RPC is defined
on a **differently-named or native** class (consistent with G1: not on ModularPlayerCharacter /
MMOPlayerController / MMOPlayerState / BP_NPC_Base either).

What the event-room reward system **does** use (the basis for the candidate):
- `EventRoom_Bp.DumpRewardArrayData` has `RewardArray : ArrayProperty` whose **inner element is
  `EventGift`** (`Class'EventGift'`, `/Script/RiseOnline`).
- `EventRoom_Bp` has a **`MatchCompleteGiftRewardCount`** field — "match-complete gift reward" ties the
  compete-**match** reward to this same event-reward system.
- `EventGift` is the shared event-reward item struct: `{ItemId, ItemName, Count, Duration,
  ExpirationTime, bFlag}` (`[[re-g3-g4-luckydraw-spinboard-gifts]]`; also the `GiftWidget.Gift` element).

## Conclusion + caveat
`Client_GiveResultEventCompeteMatchReward(rewardList)` almost certainly delivers the compete-match result
as **`TArray<EventGift>`** — the event-room reward system's own array type, reinforced by EventRoom's
`MatchCompleteGiftRewardCount`. **Caveat:** the RPC's own function was not found in the dumped BPs, so
this is a cross-referenced inference (EventRoom RewardArray + GiftWidget both use `EventGift`), not a
direct read of its `ChildProperties`. To confirm the element type and whether it's `EventGift` vs a
compete-specific wrapper: find the owning BP (name unknown — not "Compete*"; try the competitive
game-mode / tournament BP) or read it via live reflection when the client is up. Queued on
`[[re-live-reflection-worklist]]`.
