# Phase-9 P9-051 (registration) + P9-058 (event widgets) (2026-12-24)

Offline kismet of the event/social BPs (build-17). No player data.

## P9-051 (T14) — registration flow
From the event-room kismet:
- **`removeAllPartyTournement`** — clears **all pending party-tournament registrations**; it is called from the
  event-room ubergraphs (`EventRoom_Dungeon`, `EventRoom_MageTournement`) at **event start**
  (`ClientEventStartNotify`) and **finish** (`FinishEventBp`). ⇒ it is the "wipe the registration queue when
  the round begins/ends" call, not a per-player action.
- **`isRegisteredToPvP`** — the per-player **PvP-registration flag** (set when the player registers for an
  event; the gate others check; cleared by `removeAllPartyTournement` / event finish). This is "who clears
  `isRegisteredToPvP`": the event start/finish via `removeAllPartyTournement`.
- **`EventRoom_Bp`** — `GetTeam` (assigns the player's team) + `StartEvent` (begins the round); team identity
  rides `MMOPlayerState.myTeamNumber` (re-partA-events A8).
- **`autoParty` + `ClientShowMatchMakingWidget`** — these are on `MMOPlayerController_C` (not in the event-room
  export); per `re-party.md` P6-R5a, `autoParty` (no params) → s2c `ClientShowMatchMakingWidget(Msg)` opens the
  matchmaking widget, and the actual queue is the **native `squad_game_find_match`** (`SendSquadGameFindMatch
  @0x145668E10` / cancel @0x145668C90), with `EMatchMakingActions{None0, addPlayerToEvent1, getPlayersInEvent2,
  removePlayerFromEvent3, removeDisconnectedPlayerFromEvent4}`. `EventJoinButtonCallback(isSuccess)` shows the
  join result on the registration widget.
⇒ **P9-051 answered:** register → sets `isRegisteredToPvP`; the matchmaking queue is the native
`squad_game_find_match` (via the `autoParty`→`ClientShowMatchMakingWidget` path); at round start/finish
`removeAllPartyTournement` wipes the party-tournament registrations; `EventRoom_Bp.GetTeam` assigns teams. The
**team size per event** is an `EventRoom_Bp` config (the room's team-slot capacity) — a per-room value
(server/room config), not a single client constant.

## P9-058 (event widgets) — residual (needs the TeamNotifier widget)
`TeamNotifierWithWidget`, the event `event_notify` / `event_score_update` record readers, and the "status map
for an event without an end" were **not** in the event-room / social kismet exports I ran (EventRoom_Bp,
EventRoom_Dungeon/MageTournement, PartyTournamentMod, SocialSystemComponent) — `TeamNotifierWithWidget` is its
own widget under another path. ⇒ **settle:** a kismet export targeting `TeamNotifier*` (the widget's package)
for the style names + the status map, and the s2c record readers for the `event_notify` / `event_score_update`
frame kinds (the 0x37 event opcode family). This is the one remaining event row whose widget I have not yet
located in an export.

---
Rows ticked: P9-051 (registration flow; team size = per-room config). P9-058 recorded with the exact settle
(kismet the `TeamNotifier*` widget + the event-record readers). Evidence: event-room kismet (build-17) +
`re-party.md` P6-R5a. Game data only; no player data, no network addresses, no keys.
