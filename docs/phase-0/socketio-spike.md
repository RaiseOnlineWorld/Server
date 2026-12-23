# Socket.IO spike result (Task 20, spec 0.9d)

Question: can the real RiseOnline client talk to a Rust Socket.IO server built on `socketioxide =0.19.1` (axum, rustls, websocket only)?

## Test setup

- Throwaway server `tmp/spike-socketio` (not in git): socketioxide 0.19.1, axum 0.8, rustls (ring), websocket transport only, Engine.IO v4 / Socket.IO v5, ping 25000/20000 ms, maxPayload 1000000. Certificate and key read at run time from the prototype's `certs` folder by path.
- The Node server was restarted by its owner with its auxiliary listeners off (login and zone kept running). The spike listened on 127.0.0.1 only: chat+auction on 8443 and 8444, clan on 2096 and 2097. The hosts file was unchanged.
- The user entered the game with the real client and stayed about 15 minutes (log span 912 s).
- The log holds names, types and lengths only (no values, `--log-payloads` off).

## Result

Connection successful: yes.

| Service | Host / SNI | Port used by the client | Notes |
|---|---|---|---|
| clan | clan.riseonlineworld.com | 2096 | TLS ok, connect ok |
| chat | chat.riseonlineworld.com | 8443 | TLS ok, connect ok |
| auction | auction.riseonlineworld.com | 8443 | TLS ok, connect ok (same listener as chat, told apart by Host) |

- Client stack: User-Agent `WebSocket++/0.8.1`, transport websocket, Socket.IO protocol V5 (Engine.IO 4), namespace `/`, empty connect auth object, no ack id on any event.
- The ports (8443/2096 here) match what Node's own zone announces in 0x35; the real server's zone announces 8444/2097 (see `catalog/socketio/facts.toml`). The client connects to exactly the announced ports. 8444/2097 were therefore not exercised by the client in this run.
- Handshake query keys: clan `EIO, character_id, isGlobal, lang, session_key, t, transport, zone_number`; chat and auction `EIO, GUID, RND, TKN, t, transport`.
- Server emits: `handshake_login` on the clan connect, and the `get-server` reply. The client accepted both without a disconnect.
- Errors: none. No `tls_error`, no `disconnect`, no decode error during the run. The immediate first Engine.IO ping that socketioxide sends after OPEN (Node pings later) caused no problem.

## Events the client sent (shapes, no values)

| Service | Event | Count | Payload shape |
|---|---|---|---|
| clan | `get-server` | 1 | `{}` |
| chat+auction | `ClientRegistration` | 1 | `{clanID: string(len 2), zoneID: string(len 4)}` |
| chat+auction | `chatMessage` | 2 | `{IRP: array of 9 strings (len 6), Message: string(len 6), MessageType: number}` |
| chat+auction | `pazarItems` | 1 | `{character_id: string(len 6), session_key: string(len 20), hash: string(len 32)}` |
| chat+auction | `pazarMessage` | 4 | three shapes: `{MessageType}`; `{MessageType, PazarType, ZoneId}`; `{MessageType, PazarType, RightClickedPlayerId, ZoneId}` (all numbers) |

All were known events (as in `docs/auxiliary-sockets.md` section 6). No unknown event arrived.

Note: `ClientRegistration` ids are strings and `character_id` is a string here; the prototype notes treat them loosely, so the Rust types must accept strings (R-PROTO-7: never trust the client).

## Open points

- Payload contents were not logged: value formats (for example what `IRP` entries and `hash` mean) are not confirmed by this run.
- Not exercised: clan events `get-members`, `buffs`, `teleport-event`, `lucky`, clan `message`; chat events `pmBlock`; auction buy/sell flows. Only `get-server` was seen on the clan socket.
- Ports 8444/2097 were not used by the client (zone dependent); the same listener code serves them, and the JS-client tests passed on them.
- The `pazarMessage` replies and chat broadcast replies were not part of this run's emits (the spike answered per `docs/auxiliary-sockets.md` section 6, `MessageType 1` only); the client's reaction to non-empty data is untested.
- Reconnect by the real client was not observed (no disconnect happened); the JS client reconnect passed in the prep tests.
- sioclient-cpp version is still unknown; it works with Socket.IO v5 / EIO4 as served.

## Decision

Continue with socketioxide `=0.19.1`; Plan B (hand-written EIO4) is not needed.

Evidence: the real client completed TLS, the websocket upgrade and the Socket.IO connect on three services against socketioxide, stayed connected about 15 minutes (including at least one ping cycle at 25 s) with no error or disconnect, accepted the pushed `handshake_login` and the `get-server` reply, and sent its normal events, all of which socketioxide delivered to the fallback handler with names and payloads intact. Remaining unknowns are payload semantics, which are independent of the library choice.
