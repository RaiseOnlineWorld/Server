# P11 — 0x37 event_notify: client field handling + what closes the panel

## Flow
`0x37 event_notify` → **`MMOPlayerState_C.OnClientEventNotify(EventId:int, FinisMinutes:int, EventName:str)`**
→ `CreateEventWidget(EventId, FinisMinutes, EventName)`.

`OnClientEventNotify` is a BP event on MMOPlayerState_C; it only forwards the three params into the ubergraph,
which calls `CreateEventWidget`.

## Field-by-field use (in CreateEventWidget)
- **EventId** (int): identity key. `GetEventWidgetById(EventId)` looks up an already-open widget for this
  event; `EqualEqual_IntInt`/`NotEqual_IntInt` gate on it; `EventRegisterInGame` registers the event. So
  EventId both de-dupes the panel and is the register handle.
- **FinisMinutes** (int): the finish/countdown minutes shown on the panel (`Conv_IntToDouble` → the timer
  display / remaining time).
- **EventName** (str): the event's display name shown on the join panel.

## The widget + the HUD mount
- Widget class created = **`EventJoin_C`** (`WidgetBlueprintLibrary:Create`), added under the HUD root:
  `MMOUIManager:Get` → `GetHUDRoot` → `PanelWidget:AddChild`. (This EventJoin panel is the "deathmatch
  notice" the user saw — the event-join/registration prompt.)
- `ClientEventsStatus` (enum/class) carries the event's status.

## What closes the panel
CreateEventWidget first does `GetEventWidgetById(EventId)` + `IsValid` → if a panel for that EventId is
already up, **`RemoveFromParent`** removes it, then (int gate) it re-creates `EventJoin_C` only when the
notify represents an active event. So:
- The panel is closed/replaced by a **subsequent `0x37 event_notify` carrying the same EventId**: the client
  removes the existing EventJoin_C (RemoveFromParent) and, if the notify is terminal (event ended/cancelled),
  the int gate skips re-creating it → the panel just disappears.
- This explains the **~1 s deathmatch notice at 10:57**: the event-open notify created EventJoin_C, then a
  cancel/close notify for the same EventId ~1 s later removed it without recreating (same pattern as the
  Inferno cancel at 11:18). There is no separate "close" opcode — it's a re-notify of 0x37 for that EventId.

(Offline BP kismet of MMOPlayerState_C — ExecuteUbergraph + CreateEventWidget. The exact terminal int value
in the re-create gate wasn't isolated from the bytecode; behaviourally it is "re-notify same EventId →
remove, recreate only if active".)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## CORRECTION (peer live-read via dumper, phase-11/notice-fix)
My field/close inference above is superseded by the peer's live read:
- **`FinisMinutes` is actually SECONDS** (the wire field `FinishTime` in seconds) → stored straight into
  `EventEndSeconds` (NOT minutes). The panel's countdown uses seconds.
- **`-1` closes the window** (a FinishTime/EventEndSeconds of -1 is the close sentinel), not a generic
  "re-notify same EventId".
- **An already-open window IGNORES later notices** (so it is NOT remove-and-recreate while open; the first
  notice wins until a -1 closes it). This is the opposite of my "re-notify replaces" guess above — trust the
  live read.
The flow (OnClientEventNotify → CreateEventWidget → EventJoin_C on the HUD root) and the field identities
(EventId, EventName) stand; only the FinisMinutes-unit and the close mechanism are corrected here.
