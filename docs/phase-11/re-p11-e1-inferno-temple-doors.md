# E1 — Inferno Temple (`L_InfernoTemple`) iron doors: actor and open mechanism

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet
(cue4parse-export, usmap Ingame_1701) of `EventRoom_Bp_COM_C` and `Maps/Inferno/BP/BP_Door`.
No client.

## Question

Which actor are the Inferno iron doors, and how do they open (`EventRoom_Bp_COM_C`
functions/ubergraph)?

## Finding

### The door actor — `BP_Door_C` (`Maps/Inferno/BP/BP_Door`)

Each iron door is a `BP_Door_C` placed in `L_InfernoTemple`. Relevant members:
`Juraid_Nation` (the nation the door belongs to, byte; 1/2 are the two nations),
`Juraid_DoorNum` (the door/room number), and a door value (12/8/4 seen for rooms). Functions:

- `OpenTheDoor` → runs `ExecuteUbergraph_BP_Door[764]` — the local open entry.
- `OpenDoorMultiCast` → runs `ExecuteUbergraph_BP_Door[779]` — a **multicast RPC** (server → all
  clients) so every client plays the open.
- `Timeline_0__UpdateFunc` / `Timeline_0__FinishedFunc` — the door-open animation timeline.
- `ModifyTown` — finds the door whose `Juraid_Nation == Nation` **AND** `Juraid_DoorNum == RoomId`,
  takes its `RoomActor` location, and calls `MMOEventRoom:UpdatePlayersTownRuntime(Nation)` — i.e.
  repoints the nation's town/respawn to the newly-opened room (RoomId ≠ 1/2/3 and door values
  12/8/4 branch the first vs later rooms).

### The driver — `EventRoom_Bp_COM_C` (`MMO/Blueprints/EventActor/EventRoom_Bp_COM`)

The event-room controller tracks score and opens the doors as the event progresses:

- `CheckDoors` — tests the event score against thresholds with `EqualEqual_IntInt`:
  **(4 → room 1), (8 → room 2), (12 → room 3)**, evaluated per nation (byte `1` and byte `2`).
  So each nation's three doors unlock as its score reaches 4, 8, 12.
- `OpenDoorEvent` — `GetAllActorsOfClass(BP_Door)`, loops them, and opens the one matching
  `RoomId == Index` **AND** `Nation == NationTarget` (BooleanAND). That fires the door's
  `OpenTheDoor` → `OpenDoorMultiCast`.
- Supporting: `StartEvent`, `CloseEventTeleport`, `OnPointChange`/`ClientOnScoreChanged`
  (score updates that feed `CheckDoors`), `FinisEvent`/`ForceCloseEvent`, `loadlevel` (sublevel
  load), `GetTeam`/`GetGift`/`InitializeEventRewards`.

### Flow

event score rises → `OnPointChange`/`CheckDoors` sees a nation's score hit 4/8/12 →
`OpenDoorEvent` finds that nation's room-N `BP_Door` → `OpenTheDoor` →
`OpenDoorMultiCast` (multicast) → every client runs `Timeline_0` to swing the door →
`ModifyTown` repoints that nation's respawn to the opened room via
`MMOEventRoom:UpdatePlayersTownRuntime`.

## Answer

- **Actor:** `BP_Door_C` (`Maps/Inferno/BP/BP_Door`), keyed by `Juraid_Nation` + `Juraid_DoorNum`.
- **Open mechanism:** the `EventRoom_Bp_COM_C` controller unlocks doors by event score —
  `CheckDoors` thresholds 4/8/12 → rooms 1/2/3 per nation — then `OpenDoorEvent` triggers the
  matching door's `OpenTheDoor`→`OpenDoorMultiCast` (multicast RPC)→`Timeline_0` animation, and
  `ModifyTown` moves the nation's town/respawn into the opened room.

**Open (not needed for the answer):** the exact sublevel streaming for each room (handled by
`EventRoom_Bp_COM_C.loadlevel`) was not enumerated; the door-open logic above is independent of it.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
