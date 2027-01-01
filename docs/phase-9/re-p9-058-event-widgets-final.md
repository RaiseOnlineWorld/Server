# Phase-9 P9-058 — event widgets (TeamNotifier, status map, event records) — final (2026-12-24)

Resolved offline from the peer catalog (udp/rpcs, tcp/opcodes) + the build-17 SDK — no live game needed.
Supersedes the P9-058 "residual" in re-p9-051-058-registration-events.md. No player data.

## TeamNotifierWithWidget — the style names it knows
`MMOPlayerState_C.TeamNotifierWithWidget` is an **s2c reliable Client RPC** on `NativePlayerState`
(verified in both the 2026-12-04 and 2026-12-17 net layers; flags 0x1020CC0 = NetReliable|NetClient). Params:
- **`TeamNumber : i32`** — which team the notice is for,
- **`Message : FString`** — the notice text,
- **`MsgType : FString`** — the **style key**.
⇒ the "styles `TeamNotifierWithWidget` knows" are the **`MsgType` string values** — it is a **free-form
FString**, not an enum, that the receiving widget (`OnTeamNotifierWithWidget`) switches on to pick the
notifier style/colour. So the set of styles = whatever `MsgType` strings the server sends and the widget's
`OnTeamNotifierWithWidget` handles (a server-driven string key, not a fixed client enum). The RPC shape
(TeamNumber, Message, MsgType) is the answer; the specific style strings are the server's values.

## event_notify / event_score_update — the frame kind
Both are **TCP opcode 0x37 (the "event" opcode), s2c**, handler `0x14563CEB0`:
- **`event_notify` = 0x37 / sub 0x01** → `OnClientEventNotify(event_id:i32, finish_minutes:i32 (SECONDS
  until the start, despite the name; corrected 2026-12-31, `docs/phase-11/re-event-notify-unit.md`),
  event_name:string u16-len UTF-8)`.
- **`event_score_update` = 0x37 / sub 0x02** → `OnClientEventCounterUpdate(event_id:i32, team_a_score:i32,
  team_b_score:i32)` — **14 bytes**, recorded 215× on the official server (2026-12-17 build, 2026-12-22).
⇒ the frame kind of both is the **0x37 event TCP opcode** (sub 0x01 notify, sub 0x02 score). (Siblings in
0x37: `event_register`, `event_unregister`, `event_id`, `event_name`.)

## The status map for an event without an end
The client's event-status map is **`EventsArray : TArray<ClientEventsStatus>`** (on the player-controller/
HUD owner). `ClientEventsStatus` (SDK, P9-075) = **`EventId:i32, EventName:FString, EventEndSeconds:float`**.
⇒ for an event **without an end**, the entry still exists in the map with `EventEndSeconds` at a **sentinel
(0 / non-positive)** — the HUD then shows the event name with **no countdown** (an endless/open event). So the
status map holds every active event as `{id, name, end-seconds}`; a 0/empty `EventEndSeconds` is the "no end"
marker.

---
Row ticked: P9-058 (TeamNotifier styles = MsgType string; event_notify/score = TCP 0x37/01,02; status map =
ClientEventsStatus[] with EventEndSeconds sentinel for no-end). Evidence: peer catalog
`udp/rpcs/mmo_player_state_c.toml` + `tcp/opcodes/other.toml` (0x37) + SDK `ClientEventsStatus`. Game data
only; no player data, no network addresses, no keys.
