# Phase-6 sweep — batch 16 (2026-12-24): remaining rows bucketed

The Phase-6 sweep rows left after batch 15 (#1/#2/#5 answered, #4/#7 cited) are **not static-kismet
answerable** — the functions are RPCs on the native classes (`MMOPlayerController_C` /
`MMOPlayerState_C` / the chat & clan sockets), not params defined in a BP widget, and they are not in
the SDK struct dump. They split into the two existing user-gated buckets.

## Native / live-read (one `read_class` on the running client, or the catalog)
- **(3) `Server_GmSummonParty`** — a GM native RPC; its effect (summon the target's whole party to the
  GM, by analogy with `Server_GmTeleport(isSummon)`) needs the thunk→impl (live addr) or a GM-session
  capture. Name-only otherwise.
- **(6) `ServerPartyListTarget` / `ClientPartyListTarget`** — the FText + object params are the RPC's
  own params on the controller; a live `read_function_props`/`read_class` gives their types (the
  object is the targeted member's pawn/state, the FText a display name). Not in a widget.
- **(8) `Client_ClanNameChangeResult`** — the result RPC's params (a result-code + the new name);
  live `read_function_props`, or the catalog, gives the exact types. Pairs with P6-R5
  `Server_ClanNameChangeRequest` (`re-clan.md`).
- **(9) `ChatWhoResponse`** — triggered by the `/who` chat request; the request/response pair is in
  the chat system (socket `chatMessage` MessageType or a TCP 0x27 chat sub-op). The exact trigger
  request needs the chat-widget kismet or a capture; the name indicates a `/who`-style online-query
  reply.
- **(10) `Client_GetServerList`** — the server-list the login/character-select flow fills; the
  `get_server` / `server_info` **sockets** are login-flow HTTP/socket payloads.

## Capture (socket JSON bodies, K93 — never statically present)
- **(11)** the sockets `nation_change`, `clan_name_change`, `item_failed_pool`,
  `character_shortcuts`, `shout_item`, `shout_monster` — payload fields need a recording of each
  service (the same socket-capture gap as the rest of Phase 6).

## Live-width reads (added to the live batch)
- `PlayerLvl` of `Client_UpdateAcceptedListTarget`, `TeamID` of `ClinetSendGameMasterParty`,
  `errCode` of `Client_UpdateClanNoticeError` — one `read_class`/`read_function_props` pass on the
  running client.

**Net:** the Phase-6 sweep's static-tractable rows are done (batch 15: #1/#2/#5 + cites #4/#7). The
remaining #3/#6/#8/#9/#10 are RPC params best read live (one `read_function_props` pass), #11 is a
capture, and the three widths join the live batch. All join the existing native-live + capture
buckets — none is a static gap.

No network addresses / player data / keys.
