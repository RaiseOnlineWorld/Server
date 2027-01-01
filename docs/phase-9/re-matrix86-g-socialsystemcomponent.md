# Matrix-86 group — SocialSystemComponent_C (s2c results)

Build 3794. Static RE from the `SocialSystemComponent_C` BP Kismet (CUE4Parse), the catalog UDP RPC
registry (`catalog/udp/rpcs/social_system_component_c.toml`, build 2026-12-23), the build-17 SDK
header structs, and `catalog/enums`. Covers the matrix rows #65–#71 (the two spin results #69/#70 are
in `re-p9-520-spinboard-results.md`; invite #72 in `re-reb2-group-b-status.md`). Each record: handler,
params (name/type/meaning/range), direction, when sent, never_sent assessment, evidence.

All of these are **s2c `NetClient` RPCs** owned by the native `SocialSystemNativeComponet` and handled
in the `SocialSystemComponent_C` BP by an `On<Name>` event that routes into
`ExecuteUbergraph_SocialSystemComponent` (thin stubs → ubergraph), i.e. the client reacts by updating
the matching social/clan/event widget. The exact widget function per handler + the live enum values
are the one **live follow-up** (the test client dropped before I could read them; I'll confirm the widget
reactions + `LuckyDrawResultType` values on the next in-world pass). Param layouts below are complete.

## #65 `Client_ClanNameChangeResult` (s2c)
- Handler: `OnClanNameChangeResult`. Params: **`iResultCode` i32** (success/fail code of a clan-name
  change), **`NewClanName` FString** (the applied new name), **`UsedCouponSlot` i32** (the inventory
  slot of the rename coupon consumed). Client updates the clan UI with the new name / shows the result.
- When sent: after the server processes a clan-name-change request (rename coupon). Reached whenever a
  clan rename is attempted → **not** never_sent.

## #66 `Client_LuckyDrawInterplayResult` (s2c)
- Handler: `OnLuckyDrawInterplayResult`. Param: **`InterplayResult` enum `LuckyDrawResultType`** (5 bits).
  The result of joining/participating in a lucky-draw interplay round. Client shows the lucky-draw
  result state.
- `LuckyDrawResultType` is a user-defined BP enum; its member values are **not in the SDK header** and
  need a bp-dump / live enum read (flagged). 5 bits ⇒ up to ~32 members.
- When sent: on a lucky-draw interplay outcome. never_sent: candidate only if the lucky-draw event is
  disabled; the handler exists and is wired, so receivable.

## #67 `Client_LuckyDrawRollingResult` (s2c)
- Handler: `OnLuckyDrawRollingResult`. Param: **`rollingResult` struct `LuckyDrawRollResult`**:
  - `Status` i32 — the roll status/result code.
  - `winnerList` array&lt;`LuckyDrawParticipantInfo`&gt; — each: `UserId` i32, `AccountID` i32,
    `UserName` FString, `TicketCount` i32, `PlayerWalletAddress` FString (web3 wallet).
  - `rewardList` array&lt;`LuckyDrawParticipateItemGroupInfo`&gt; — each: `RewardID` i32 +
    `procItemArray` array&lt;`LuckyDrawParticipateItemInfo`&gt;.
- Client shows the lucky-draw rolling/winner result (winner list + rewards) in the event widget.
- When sent: at a lucky-draw draw/roll. Catalog note (structs.toml:3216): currently treated as
  **not sent** pending a recording — but the user's directive is no-recording, so the trigger is the
  server's lucky-draw roll; the client handler is present → receivable, **not** structurally never_sent.

## #68 `Client_PossesRiverMessage` (s2c)
- Handler: `OnPossesRiverMessage`. Param: **`MessageRiver` FString/FText** — "the river fishing message
  the player reads" (a river/fishing event broadcast message). Client displays it as a message.
  New in 17.0.1 (object-dump sourced).
- When sent: during the river/fishing (Posses River) event. Reached when that event runs.

## #71 `Client_UpdateClanNoticeError` (s2c)
- Handler: `OnUpdateClanNoticeError`. Param: **`errCode` u8 (ByteProperty)** — the error code when a
  clan-notice update fails (pairs with `Client_UpdateClanNotice(NewNotice: fstring)`, #? implemented).
  Client shows the clan-notice error by code.
- When sent: after a failed clan-notice set (e.g. permission / length). Reached on that failure path.

## Cross-references (already resolved)
- #69 `Client_SpinBoardFailResult` / #70 `Client_SpinBoardSuccessResult` → `re-p9-520-spinboard-results.md`
  (FailResult `ResultCode: ESpinBoardFailTypes`; SuccessResult `DroppedItemInfo: InventorySlotInfo`;
  socket-served spin; UDP results are never_sent candidates).
- #72 `ClinetGuiInviteUI(LeaderName, ClanName)` → `re-reb2-group-b-status.md`.

## Status
- #65, #66, #67, #68, #71: params + types + structs fully resolved (static) — **done** for the
  implementers' wire layout. Live follow-up (next in-world pass): the exact widget each `On<Name>`
  drives + `LuckyDrawResultType` enum member values.
- None of #65/#67/#68/#71 is structurally never_sent (handlers wired to normal server flows); #66 only
  if the lucky-draw event is disabled.

---

## Branch values, receiver, trigger (per R-PROTO-1) — static pass

Decompiled each handler's ubergraph branch (persistent-frame var → switch cases). Receiver for all
five is the **owning connection** (NetClient on the player's own SocialSystemComponent) = the player
who made the request / the participant, not a broadcast.

- **#65 `Client_ClanNameChangeResult`** — `OnClanNameChangeResult` switches `iResultCode` over
  **{0,1,2,3,4}** (a 5-case switch). 0 is the success branch; 1–4 are refusal reasons (name taken /
  invalid / no coupon / cooldown-type reasons — exact per-case text is the locres/live follow-up).
  Receiver: the requesting player (owner). Trigger: server finished processing a clan-rename
  (rename-coupon) request.
- **#66 `Client_LuckyDrawInterplayResult`** — `OnLuckyDrawInterplayResult` branches `InterplayResult`
  (`LuckyDrawResultType`, byte) over the values **{0,1,2,3,10,14,15,16}** (10 = Success per catalog).
  Interplay is the *join/participate* acknowledgement; `Client_LuckyDrawResult` (sibling) is the final
  outcome — the native server sends Interplay on a participate action and Result on the draw outcome
  (the client distinguishes by which handler runs). Receiver: the participating player (owner).
  `LuckyDrawResultType` member **names** need a bp-dump/live enum read (not in the SDK header).
- **#67 `Client_LuckyDrawRollingResult`** — `OnLuckyDrawRollingResult` branches on
  `rollingResult.Status` (int). Struct: `Status` i32, `winnerList[LuckyDrawParticipantInfo]`,
  `rewardList[LuckyDrawParticipateItemGroupInfo]`. In `LuckyDrawParticipantInfo`: **`UserId` = the
  character id, `AccountID` = the account id** (distinct fields; names are explicit), plus `UserName`,
  `TicketCount`, `PlayerWalletAddress` (web3). `rewardList.RewardID` is the reward-group id (the
  LuckyDrawSettings reward group). Sent to **every participant** (NetClient per owner) carrying the
  full winner + reward lists so each client shows the draw. Trigger: the lucky-draw roll/draw executes.
  (The exact `Status` case meanings are the live follow-up.)
- **#68 `Client_PossesRiverMessage`** — `OnPossesRiverMessage` has **no branch**; it just displays
  `MessageRiver` (FString/FText) as a message. Trigger: the river/fishing (Posses River) event, paired
  with the `Server_PossesRiver*` c2s slot request. Receiver: the owning player. The message texts are
  server-supplied (localized strings) — a locres pass can enumerate them.
- **#71 `Client_UpdateClanNoticeError`** — `OnUpdateClanNoticeError` branches `errCode` (byte) over
  **{0,1}** (two cases: e.g. 0 = permission/authority denied, 1 = content invalid/too long — exact
  meaning is the locres/live follow-up). Receiver: the requesting player (owner). Trigger: a failed
  clan-notice set (pairs with the implemented `Client_UpdateClanNotice(NewNotice)` success path).

**Remaining live/locres follow-ups** (client was down during this pass): the human-readable per-case
message for #65 (0–4) and #71 (0,1); the `LuckyDrawResultType` member names for #66/#67; the
`rollingResult.Status` case meanings for #67. All branch value SETS + receiver + trigger above are
from static decompilation and are enough to wire the records.
