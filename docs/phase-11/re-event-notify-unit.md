# s2c 0x37/0x01 `event_notify`: the unit of the time field (live read, 2026-12-31)

How we found it: a read-only UE5CEDumper read of the running client (build 2026-12-23), done for the user reports of
2026-12-31: "the Deathmatch notice showed for 1 second" and "the Inferno countdown shows 3 seconds with 234 s left".
No player data. The bytecode offsets are from this client build.

## What the client does with the record

The native handler `0x14563CEB0` reads `event_id:i32, finish_minutes:i32, event_name:string`, then calls the BP event
`MMOPlayerState_C.OnClientEventNotify(EventId, FinisMinutes, EventName)`. The event stub (72 bytes) jumps into
`ExecuteUbergraph_MMOPlayerState` at entry 12822:

1. `GetPlayerController(self, 0)` cast to `MMOPlayerController_C`; if the cast fails, nothing happens.
2. The controller is asked something (a function with four parameters; the name index is not resolved here). If it
   answers true, nothing happens.
3. Otherwise `self.CreateEventWidget(EventId, FinisMinutes, EventName)`.

`MMOPlayerState_C.CreateEventWidget(EventId:int, FinishTime:int, EventName:str)` (782 bytes of bytecode):

- `FinishTime == -1`: `GetEventWidgetById(EventId)`, and if that window is valid, `RemoveFromParent()` on it. The
  bytecode's `EX_VirtualFunction` names FName index `0x0006C63E`, and the name of the engine's
  `/Script/UMG.Widget.RemoveFromParent` UFunction read live is the same index. Then the function ends.
- otherwise, if a window for `EventId` is already open: nothing. A second notice does not update the countdown.
- otherwise, if `EventId == 0`: nothing.
- otherwise a new `EventJoin_C` goes into the HUD's `EventsList_VerticalBox`, and
  `ClientEventsStatus{EventId, EventName, EventEndSeconds}` is passed to its `EventRegisterInGame`. Here
  `EventEndSeconds = float(Conv_IntToDouble(FinishTime))`. There is **no multiplication**: the function's locals hold no
  Multiply node, and the bytecode goes `Let Conv_IntToDouble_ReturnValue = Conv_IntToDouble(FinishTime)` ->
  `EventEndSeconds_ImplicitCast = Cast(Conv_IntToDouble_ReturnValue)` -> `MakeStruct.EventEndSeconds = ImplicitCast`.

`EventJoin_C` copies `EventEndSeconds` into its `EventRegEndSeconds` (double). Its ubergraph has the locals
`Subtract_DoubleDouble`, `Greater_DoubleDouble` and `FlooadToConvertTıme(Seconds:double) -> Time(MM:SS)`, so it counts
the number down **as seconds** and shows it as MM:SS.

## So

The field carries **seconds until the start**, although the client names it `FinisMinutes`. Our server sent whole minutes,
so the window counted 4 s at the opening of a registration and 1 s at the one-minute notice. That matches both reports:
1 minute left showed for 1 s, and 234 s left (sent as 3 minutes) showed 3 s.
`-1` closes the window for the event.

Fixed on `phase-11/notice-fix`. The catalog field keeps the client's name `finish_minutes`; its meaning now says seconds.

## How the server uses it (K419, user 2026-12-31)

- The join window (`event_notify` with the seconds until the start) is sent only at the registration's opening, to a
  player that comes into the game or another zone while it is open (`announce_open_to`), and to a player whose level
  up lets it enter while it is open.
- The notices before the opening (10 and 5 minutes) and the later ones (1 minute) are a system line
  (`WriteLogFromServer`, "<event> starts in N minutes.", our words), sent only to players that may enter.
- When the registration closes at the start, every player outside a room gets `event_notify` with -1, except the
  registered, who go into the rooms. Once the rooms stand, a registered player that went into none (not ready at the
  start, no place in a team, or kept outside while its room opened) gets the -1 too (review world-2); the close goes
  to every instance, so it is sent only when such a player exists. A cancelled
  event (no room) or a call-off before the start closes every window.
  A client without the window does nothing with the -1 (`IsValid` fails).
