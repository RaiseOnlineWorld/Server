# G9 — chat & message RPCs (2026-12-27)

From the bulk bp-dump; plus the NMT set already in [[re-nmt-closereason]].

## Resolved
- **`MMOPlayerState_C.OnClinetSendUserStatusUpdate`** (BlueprintEvent, s2c): `Id`(int) = the target user/char
  id, `type` = **enum `UserStatus`**, `status` = **enum `UserStatusBehaviour`**. → updates a user's status:
  which status (`UserStatus`) and the behaviour applied (`UserStatusBehaviour`) for user `Id`.

## Routed
- `GlobalMessageClinet` (`MessageLog` FText — how carried), `ChatWhoResponse` (what triggers it / the
  request), `ClinetSendUserStatusUpdate` sender side, `ClientWasKicked` / `ClientReturnToMainMenuWithTextReason`
  (FText params, P9-504): native-base reflected UFunctions → **live reflection** (client up).
- `ChatArea_Base_C.ReloadZoneClinet` / `ChatAreaMaradon_C.ReloadZoneClinet` (`ZoneInfo` struct): on the
  ChatArea Blueprints (not in this dump) → a targeted **bp-dump** of the ChatArea BPs.
- `ClientMessage`, `ClientTeamMessage`: stock UE `APlayerController` messages — not seen as RiseOnline RPCs in
  the 12-22 capture (K385 A=0); Rise uses `GlobalMessageClinet` / `Client_ReceiveSystemMessage` / the chat
  socket instead. Treat as engine stock, unused by Rise unless a capture shows otherwise (**recording**).
- NMT `Failure/SecurityViolation/NetGUIDAssign/GameSpecific/DestructionInfo`: ids + "when" in
  [[re-nmt-closereason]] (not sent in clean play → recording-gated).
