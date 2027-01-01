# R-PROTO-1 — ClientReceiveLocalizedMessage: what it carries (2026-12-27)

Phase 9 had this RPC's params as "unresolved object references." Resolved by deduction from the client +
confirmed against the 12-22 official recording (walk-zone via capture-lock; output kept local).

> **CORRECTION (2026-12-27):** the "stock EngineMessage, connection join/leave churn" reading below is WRONG.
> Decoding all 746 calls ([[re-clientreceivelocalizedmessage-switch]]) shows **`Switch` = 4 for every call**
> (never `1`/entered), the message chosen by **2 classes — `ModularPlayerCharacter` (728×, RiseOnline's own
> localized-message carrier) and stock `EngineMessage` (18×)** — and the calls follow **gameplay events**
> (loot/exp/death/anti-cheat) in bursts, not player enter/leave. Treat the
> rest of this doc only as the UE API shape `(TSubclassOf<ULocalMessage> Message, int32 Switch,
> PlayerState*×2, UObject*)`; the "engine churn" interpretation is superseded.

## It is the STOCK UE localized-message RPC
`MMOPlayerController_C.ClientReceiveLocalizedMessage` is the engine's
`APlayerController::ClientReceiveLocalizedMessage`, params:
`(TSubclassOf<ULocalMessage> Message, int32 Switch, APlayerState* RelatedPlayerState_1,
APlayerState* RelatedPlayerState_2, UObject* OptionalObject)`.
- **"message table" = the `Message` class.** The only `LocalMessage` classes in build 17 are the stock
  `LocalMessage` (base) and **`EngineMessage`** (SDK @ `LocalMessage:11385`, `EngineMessage:11390`), and the
  build-17 PAK filelist has **no custom `*LocalMessage*` Blueprint or asset**. So `Message` can only be the
  engine's `EngineMessage` — RiseOnline does **not** define its own localized-message table here.
- **"key" = `Switch`** — the `AEngineMessage::GetString` selector (the stock engine set: player entered /
  left, global name change, new player, spectator entered/left, server-at-capacity, game-ended, etc.). The
  exact int→string map is UE's `AEngineMessage` default, not a RiseOnline table.
- **Format args:** `RelatedPlayerState_1` / `_2` fill the player-name placeholders of the chosen template
  (e.g. the entering/leaving player); `OptionalObject` is the stock optional context (normally null for the
  engine messages).

## Capture confirmation (official-drop-all-MERGED, 12-22, build-layer 2026-12-17)
walk-zone counts `ClientReceiveLocalizedMessage` **746** times across the 3 zone sessions (728 + 2 + 16) —
exactly the peer's 746 — i.e. it fires continuously during play. walk-zone does **not** decode its params
(they are the class/PlayerState object refs), consistent with it being engine plumbing. The frequency fits
connection/presence churn on a busy official zone (players entering/leaving, name changes, capacity notices),
NOT game content.

## For Phase 9
Implement `ClientReceiveLocalizedMessage` as the **stock engine message path**: send `(EngineMessage class,
Switch, RPS1, RPS2, null)`; the client renders the standard `AEngineMessage` string for that `Switch` with
the two player names. It is NOT a carrier of RiseOnline's own chat/system text — those ride
`GlobalMessageClinet`, `SocialSystemComponent_C.Client_ReceiveSystemMessage`, and the chat socket (separate
rows). The precise `Switch` integers used by the official server are the UE `AEngineMessage` indices; a
decode of the raw `Switch` int is **recording**-only (the inventory tools mask param values), but the string
set is the engine default, so no RiseOnline message table is needed.
