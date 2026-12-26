# U4-U7 — UE-RPC answer sides (autoParty / GameEventEnter / EquipVisible / DailySignIn) (2026-12-25)

LIVE-UNSERVED U4-U7, the UE (UDP) RPCs. Resolved from the catalog `udp/rpcs/*.toml` (class-net-field-tables +
official 2026-12-22 recording). Each is a c2s request whose "answer side" is below. No player data.

## U4 — `autoParty`  (c2s, PlayerControllerNative, **0 bits / no params**)
A parameterless reliable server RPC — "client toggles/requests automatic party matching" (recorded 3× official).
No direct `Client_autoParty` reply RPC exists. ⇒ the **answer rides the party socket.io** (`party-seek`, U12):
the client toggles auto-match over UDP, and the match/party state comes back on the social socket's `party-seek`
/ generic `message` reply. So U4 = fire-and-forget toggle; its result is the party-seek list/state.

## U5 — `ClinetGameEventEnter`  (c2s, PlayerControllerNative, **0 bits / no params**)
[sic "Clinet"] Parameterless reliable server RPC — "client entered the game world and asks for the game-event
state of the zone" (recorded 3× official, fired right after login/zone-enter). No param. ⇒ the **answer side is
on `MMOPlayerState_C`** (not the controller — there is **no** `ClinetGameEvent*` s2c RPC; corrected after a
Phase 7 cross-check). After the client sends `ClinetGameEventEnter`, the server replies with the zone's event
state:
- **`ClientRecvEventStatusMap { ClientEventsStatus: array<struct ClientEventsStatus> }`** (s2c) — "running zone
  events": the map of the zone's currently-running events. **This is the primary answer** to the enter request.
- **`ClientEventStartNotify { EventDurationSec:i32, TeamAScore:i32, TeamBScore:i32 }`** (+ `…NotifyMount`) — sent
  when an event *starts* (duration + the two team scores for PvP-style events).
- **`ClinetEventPause { newPauseEvent:bool, PlayerName:fstring }`** / **`ClinetEventResumeWaitStatus
  { NewSecond:i32 }`** — pause / resume-countdown updates while an event runs.
So U5 = "I'm in, send me this zone's events"; the server answers with `ClientRecvEventStatusMap` (the running-
event map) on entry, then the Start/Pause/Resume notifies as events change — all on `MMOPlayerState_C`.

## U6 — `Server_StatusChangePlayerEquipmentEnabled`  ✅ pair resolved
**c2s** `Server_StatusChangePlayerEquipmentEnabled { bVal: bool }` — bVal = "whether others may look at the own
equipment" (recorded once per login, always true). **Answer: s2c** `Client_StatusChangePlayerEquipmentEnabled
{ bVal: bool }` (8 bits on the wire) — the server echoes/broadcasts the equipment-inspect toggle so the owner
(and lookers) learn the new state. ⇒ U6 = equipment-visibility toggle; request and reply both carry the one
`bVal` bool.

## U7 — `Server_GetDailySignInRewardData` + the sign-in claim flow
Daily sign-in (attendance) is a 3-RPC flow on `SocialSystemComponent_C` (sub-object RPCs):
- **c2s** `Server_GetDailySignInRewardData { }` (no params) — request the sign-in calendar/state.
- **c2s** `Server_GetDailySignInRewardItem { RewardID: i32 }` — claim a specific day's reward.
- **s2c** `Client_GetDailySignInRewardItemResult { ResultCode: enum ESequentialRetCodeFromNodeServer (7 bits) }`
  — the claim outcome (recorded 2× official, 8 bits).
⇒ U7 answer: `Server_GetDailySignInRewardData` asks for the attendance data; the per-claim result comes back on
`Client_GetDailySignInRewardItemResult` as a `ResultCode` (the shared node-server return-code enum). The reward
catalog itself (which day gives what) is client-side data (the sign-in DataTable) + the server's claimed-state;
the data-reply is a sub-object push — if a byte-exact calendar payload is needed, capture the
`Server_GetDailySignInRewardData` reply (not in the 2026-12-22 recording). Request params + the result RPC are
resolved.

---
Rows: U4 autoParty (0-param toggle → party-seek socket answer). U5 ClinetGameEventEnter (0-param zone-enter →
answer on MMOPlayerState_C: ClientRecvEventStatusMap {array<ClientEventsStatus>} + ClientEventStartNotify
{EventDurationSec,TeamAScore,TeamBScore} + ClinetEventPause/ResumeWaitStatus). U6 Server_StatusChangePlayerEquipmentEnabled {bVal:bool} → Client_* {bVal:bool}.
U7 Server_GetDailySignInRewardData {} + Server_GetDailySignInRewardItem {RewardID:i32} →
Client_GetDailySignInRewardItemResult {ResultCode:ESequentialRetCodeFromNodeServer}. Evidence: catalog
udp/rpcs/{mmo_player_controller_c,social_system_component_c}.toml + official 2026-12-22 recording. Game data
only; no player data, no network addresses, no keys.
