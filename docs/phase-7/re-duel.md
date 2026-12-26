# Phase 7 — the duel ("command mode") and the anger gauge: what the client's own scripts and records say

Static read of 2026-12-22 for Tasks 19 and 20: the cooked Blueprints `PvpDuel`, `MMOPlayerController`, `MMOPlayerCharacter`, `SagMenu`, `dialog`, `DualFxActor` (kismet), and the property parameters of the native functions in the unpacked image. No capture holds a duel. **It corrects 7-14 of `re-events.md` in three points** (marked).

## Who sends what

| Step | Record | Read from |
|---|---|---|
| ask | c2s `ServerCommandModeIsAgree(TargetPlayer)` | `SagMenu` (target menu), after the native `canUse1v1Request`. **Correction: this is the request, not the agreement** |
| question | s2c `ClinetCommandModeIsAgree(TargetPlayer, PlayerName)` | controller: dialog "{name} sending you a war offer, do you accept it?". A player with the duel block option, or with the asker on its block list, sees only the chat line "Duel request has been blocked."; the server is not told |
| accept | c2s `ServerCommandModeAccept(TargetPlayer)` | `dialog`, `DuelAcceptButton`, with the pawn of the question. **Correction: this is the agreement.** The dialog's Cancel sends nothing |
| window | s2c `ClinetPvPCommandModeStartBeginUI(TargetPlayer)` | opens `PvpDuel_C` (`DuelShowTrade(own, target)`) |
| stake | c2s `ServerCommandModePvpTradeOkey(slot, TradeGold)` | confirm dialog of the window; `slot` is −1 while no item lies in it (`ShowTrade`: `SetSlotIndex(-1)`), an empty gold text is 0 |
| partner's stake | s2c `ClinetCommandModePvpTradeOkey(ItemId, TradeGold)` | `DuelTargetPlayerInfo`: one item and gold |
| ready | c2s `ServerCommandModePvpTradeReady()` | the Ready button |
| steps | s2c `ClinetPvPCommandModeStartUI(State)` | `DuelTradeDecideUI`: see below |
| close | c2s `ServerCommandModeCancel()`; s2c `ClinetCommandModeCancel()` | `TradeCancel` of the window; the s2c hides window and overlay |
| start | s2c `ClinetCommandModeStart(TargetPlayer, CombatLocation)` | sets the own pawn's `ComBatPlayer`, spawns the ring there. It does not close the window |
| end | s2c `ClinetCommandStop()` | clears `ComBatPlayer` and the target, fades the ring |
| result | s2c `MulticatCommandModeStop(Winner, Lost, Mode)` on a pawn | controller `RecvDualWin`: `P_Win` over the winner, `P_Lose` over the loser; a null pawn is skipped |
| refusal | s2c `ClinetSendMessageType(TypeMessage 0, MessageClass)` | the only carrier of `PVPDuelError` |

`ServerTradeReady`, `ReadyActivateClinetSend` and `ReadyDecideClinetSend` are **not** part of the duel: `PvpDuel` never calls or reads them. They belong to the "1vs1" of the same menu (`SendServerTradeTarget(target, PvP)`, window `PvpTrade`), which leads into a room.

## `State` of `ClinetPvPCommandModeStartUI`

**Correction: not `DualWinnerMode`.** `PvpDuel_C`, `Trade Decide UI`: 1 own stake confirmed, 2 partner's stake confirmed, 3 own Ready checked, 4 partner's Ready checked, 5 both confirm buttons hidden and both Ready buttons shown, unchecked. Other values do nothing.

## Width of the byte parameters (also for the stop list and G-X-02)

The dump leaves out the enum of a `TEnumAsByte` parameter, but the image holds it: `FFunctionParams { name, property list, counts, flags }` in `.data` points to one `FBytePropertyParams` per parameter, whose last member `EnumFunc` is 0 for a plain `uint8`. Control: `ClientTravelInternal.TravelType` names `ETravelType`.

| Parameter | `EnumFunc` | Wire |
|---|---|---|
| `ClinetPvPCommandModeStartUI.State` | 0 | 8 bits |
| `ClinetSendMessageType.TypeMessage`, `.MessageClass` | 0, 0 | 8 bits each; the handler casts them to `PlayerContorllerMessage` and `PVPDuelError` |
| `ClinetUpdateAngerGauge.byAngerGauge` | 0 | 8 bits |
| `ReadyDecideClinetSend.Type`, `ExchangeDecideClinetSend.Type` | 0, 0 | 8 bits |
| `Client_KingTitleChange.nTitleID` | 0 | 8 bits |

## The nine refusals

| Value | Client text |
|---|---|
| 0 `PvpDualShopOrDeadError` | The user is dead or in a different interaction, please try again. |
| 1 `PvpDualHPLimit` | You need to have at least 100 hp to duel. |
| 2 `PvpDualDisabledZone` | You cannot Duel in this zone. |
| 3 `PvpDualFar` | You are far away, you cannot click from here |
| 4 `PvpDualalready` | You are ready to duel. |
| 5 `PvpDualItemError` | You cannot use this item here. |
| 6 `PvpDualGoldError` | You entered the wrong gold unit. |
| 7 `PvpDualStateError` | Please start duel mode again. |
| 8 `PvpDualEventMapError` | none: the handler has no case for it, the client shows nothing (its menu says "You can't use 1v1 at this map." before it asks) |

The health limit is therefore **100 HP**, not a guess.

## The ring

`DualFxActor_C` scales the engine's sphere (radius 50 cm) from 15 to `Radius` = 52: a ring of **2600 cm** around `CombatLocation`. The mesh import itself is stripped in the unpacked asset (the name table holds `/Engine/BasicShapes/Sphere`), so the 50 cm and with it the 2600 cm are inferred, as is that the server's limit is the drawn ring. No countdown is in the client; the ring's timeline is 3 s long.

## Anger gauge

No row of the client's skill tables has a type 3 effect with `DirectType` 18 or 25 (665 rows; values 0, 1, 2, 5, 8, 9, 26, 35, 51, 111 to 115, 201), the two that spend and refill the gauge in HDKO. So no skill of this build is known to use it.

## Open

- The countdown, the time outside the ring, the longest duel: only on the official server.
- Which zones the official server refuses (`canUse1v1Request` is native).
