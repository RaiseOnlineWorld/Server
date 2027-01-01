# Guessed values of BATCH18-G (event notices, refused registrations, the Sevenfold gate travel)

Branch `phase-11/b18-notices` (2026-12-31). What no source gives is ours and listed here (R-PROTO-10).

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| A refused registration asked again unchanged is dropped without an answer for `REFUSAL_HOLD` (5 s) | `ro_game::instance::event::registration` | the user's report of 2026-12-31: 8 refused requests in about 3 s, each answer bringing the next; no source gives the official rule | an official refused registration in a recording |
| A registration request within `REQUEST_INTERVAL` (500 ms, as before) is dropped without an answer (it was answered "Please wait") | same | the answer to every repeat fed the client's loop | the same recording |
| A notice for a player that came while a registration is open waits `NOTICE_WAIT` (30 s) in its instance for the player to arrive | `ro_game::instance::event::registration::WaitingNotices` | World tells of the arrival before the zone login brings the player into the instance | none needed: an internal wait |
| A player that comes into the game or another zone while a registration is open is sent the event's notice with the minutes left | `EventService::announce_open_to` | the user asked for it (2026-12-31); whether the official server repeats the notice is not known | an official login during an open registration |
| The notice goes only to players the event's lasting registration rules admit; occupation and the database's bars are not looked at | `ro_game::world::event::registration::admits` | the user's ruling (2026-12-31) names the level, gear score and the config's rules; nations are no registration rule here | the user |
| The Sevenfold gate travel is taken wherever the player stands | `ro_game::instance::event::sevenfold_travel` | where the gate actor (`BP_SevenFoldGate`) stands needs a live read; the client checks no distance (RE 9ec40555f) | a live read of the gate's place, or a recording |
| The gate window's colour tags: `<Red>` for Lunaskar, `<Blue>` for Protean | `ro_game::event::sevenfold::gate_info` | RE 9ec40555f: a rich-text tag such as `<Red>`, but not which style the official server names per nation | a recording of the official window |
| The gate window's doors as "0-5 min", "5-10 min", "10-120 min" (minutes after the fall, from the definition; "10 min-" without an end) | same | RE 9ec40555f: the window shows any text; the official form is not known | a recording of the official window |
| The travel goes to the town (arrival) points of the player's nation in the Sevenfold zone's default level, as a gate into another zone lands | same | RE 15cb255dc: the server picks the player's faction gate; the level's own arrival points of the nation are that place | a recording of an official travel |
| The travel's refusal lines ("Sevenfold is closed now." etc.) | `ro_game::event::sevenfold::EntryRefusal::text` | RE 15cb255dc: a refusal comes on the system channel; the official texts are not known | a recording of a refused travel |
| One travel request per second per player | `sevenfold_travel::TRAVEL_INTERVAL` | the window's own limit (RE: at most once a second) | none needed |

## Follow-up 2026-12-31 (`phase-11/notice-fix`, the 1-second notice)

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| A player that may enter an event only after a level up (exp, awakening, GM level) is sent that event's notice then, with the seconds left until the start, once per instance stay | `ro_game::instance::event::registration::HeardNotices`, called from `Instance::level_up` | the user's report of 2026-12-31 (a character raised to the Deathmatch's level saw no notice until the one-minute notice); whether the official server re-sends is not known | an official level up during an open registration |
| A director notice whose run is no longer awaited falls back to its minutes × 60 as seconds | `EventService::carry_out_one` (`DirectorAction::Notice`) | the notice is cut from the same waiting run, so the fallback is never expected to happen | none needed |
| The words of the line of a notice: "<event> starts in N minutes." (N whole minutes, at least 1; "1 minute") | `ro_game::event::message::Announcement::line` | K419 (user 2026-12-31) asks for a system line; no recording shows the official words | a recording of an official notice |
| The registered keep their join window when the registration closes; every other player outside a room is sent the -1 that closes it | `EventService::matched_rooms`, `Instance::close_windows` | K419; the same window shows the score once the event runs (`EventJoin_C.EventStartWidget`, `WidgetEventCounterUpdateFunction`), so the registered keep it | a recording of an official start |
