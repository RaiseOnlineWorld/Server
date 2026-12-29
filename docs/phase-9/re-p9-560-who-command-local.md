# RE: P9-560 — /who is a client-local System command (no c2s); ChatWhoResponse trigger is not /who

Offline: DT_ChatCommands datatable (cue4parse export) + ChatWidget BP kismet + the existing
protocol catalog. No live client. No PII.

## Finding

`DT_ChatCommands` (`/Game/MMO/DataTables/Chatting/DT_ChatCommands`, row struct `ChatCommandDT`)
defines the **Who** command: Shortcut `/who`, Description "Lists all players in area",
**Type = `ECommandType::System`**.

`ECommandType::System` is the client-local class of chat commands (same as `/?` Help, `/quit`,
`/ping`, `/emotelist`, `/moviemode`, `/automove`, `/cutoff`). System commands are handled inside
the chat widget and **do not send a c2s**. Confirmed: `ExecuteUbergraph_ChatWidget` (the only BP
that references the System command path) makes **no** player-count call, no `GetAllActorsOfClass`,
and **no `Server_*` RPC** for `/who` — there is no who-request emitter anywhere in the chat BPs.

(Command-type routing, for reference: System = local; Chat/Party/Guild/Emote = chat-socket / party
/ guild routes; Server = the GM/server command channel. `/who` is in the **System** group.)

## Consequence for ChatWhoResponse (P9-560)

`ModularPlayerCharacter_C.ChatWhoResponse(NumberOfPlayers)` is an **s2c** RPC (NetClient, flags
0xD000040, switch 6). The row asked "what triggers it (a /who command, and which c2s)". Answer:
**/who does NOT trigger it and sends no c2s** — /who is local and lists the area's players from the
client's own replicated player pawns. `ChatWhoResponse`'s server-side trigger is therefore **not a
/who request**; it has never been observed on the wire (catalog: "the request that triggers this
player-count answer is unknown — no capture, no RE; the chat service has no who command"), and
nothing in the client sends a c2s that would elicit it.

Server implication: do not wire `ChatWhoResponse` to any client /who request — none exists. If our
server ever wants to push an area player count it may send `ChatWhoResponse(NumberOfPlayers)`
unsolicited, but no client command asks for it; `/who` is satisfied entirely client-side. Leave it
`none`/unsent unless a future capture shows the official server emitting it in some other context.

## Offline-complete

This row is fully settled from offline sources (datatable + BP + catalog); it needed no live client.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
