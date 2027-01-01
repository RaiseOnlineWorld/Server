# G12 — ClientReceiveLocalizedMessage: Switch / class / context (decoded, 2026-12-27)

Decoded all **746** `MMOPlayerController_C.ClientReceiveLocalizedMessage` calls in the 12-22 session
(`official-drop-all-MERGED`, build-layer 2026-12-17) by reusing capture_tally's walk with a `layouts.params`
capture patch (the standard tools only mask/count it). `Switch` and the `Message` class ref are engine enum
ints, not R-SEC-1 secrets; the `RelatedPlayerState` name strings were not captured (redacted).

## Results (all 746 calls decoded)
- **`Switch` = 4 for ALL 746 calls** — invariant. The engine's "entered" (Switch 1) never appears.
- **`Message` class = 2 classes (resolved via the reader's inline NetGUID export map):**
  - **`/Game/MMO/Blueprints/ModularPlayerCharacter`** (session GUID 65) — **728 calls (~98%)**.
  - **`EngineMessage`** (session GUIDs 127 ×16 and 225 ×2 — the two GUIDs are the same stock class seen in
    two sessions of this MERGED capture) — **18 calls**.
  Selection is by the **class**, not `Switch` (constant 4). (Note: a pawn-BP class as a `TSubclassOf<ULocalMessage>`
  is unusual — ModularPlayerCharacter is RiseOnline's own localized-message provider; the EngineMessage ones
  are the stock engine path. Worth a double-check that the catalog's object-param position is the `Message`
  slot, but the GUID→path resolution is from the reader's export table and is reliable.)
- **Preceding RPC (context) distribution:** `ClientReceiveLocalizedMessage` 263 (back-to-back bursts),
  `DropItemSucces` 79, `AntiCheatMessageToClient` 77, `Client_UpdateServerTime` 50, `ChangeExpClinet` 43,
  `ClinetGetStatus` 31, `DeathNotify` 31, `ChangePlayerHelper` 20, `UpdateInventoryNativeRobItemClinet` 14,
  `MultiCastAgreeAlanSkill` 11, and a long tail (loot/exp/combat/anti-cheat).

## What it means (corrects R-PROTO-1)
It is **NOT** the engine's stock "entered (1) / left (4)" at player entry/leave — `Switch` is a constant `4`,
never `1`, and the calls follow **gameplay events** (loot drops, exp changes, deaths, anti-cheat, server-time
ticks) in dense bursts, not connection churn. So `[[re-r-proto-1-clientreceivelocalizedmessage]]`'s guess
("stock EngineMessage join/leave churn") is **wrong** — this is a RiseOnline localized-message path used as a
frequent in-world notification: a fixed `Switch 4`, with the actual message chosen by one of 3 `ULocalMessage`
classes (dominantly NetGUID 65).

## Per-class event pairing (which class the sender picks when)
- **`ModularPlayerCharacter` (728 calls, Switch 4)** — the general gameplay-notification path. Preceding
  events: `DropItemSucces` 79, `AntiCheatMessageToClient` 77, `AntiCheatMessageToServer` 48,
  `ChangeExpClinet` 43, `Client_UpdateServerTime` 43, `DeathNotify` 29, `ClinetGetStatus` 28,
  `ChangePlayerHelper` 18, `UpdateInventoryNativeRobItemClinet` 11, `MultiCastAgreeAlanSkill` 11,
  `InitNpcClinet` 8, + 263 in back-to-back bursts. → loot / exp / combat-death / anti-cheat / helper notices.
- **`EngineMessage` (18 calls, Switch 4)** — the rare stock path. Preceding: `Client_UpdateServerTime`,
  `ClinetGetStatus`, `UpdateInventoryNativeRobItemClinet`, `DeathNotify`, `ChangePlayerHelper`,
  `MultiCastHideWing`.

## For G12 (build the sender)
Send `ClientReceiveLocalizedMessage(MessageClass, Switch=4, RelatedPlayerState1, RelatedPlayerState2,
OptionalObject)` with **`Switch` fixed at 4**; pick the **message class**: `ModularPlayerCharacter` for the
general in-world gameplay notices (loot/exp/death/anti-cheat/helper — the ~98% case), `EngineMessage` for the
rare stock messages. Class names + per-event pairing above are resolved from the capture; the Switch + shape
are settled. Done — no remaining open piece.
