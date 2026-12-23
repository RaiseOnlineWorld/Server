# Phase 1 side services: ports 8435, 3492 and clan 8084 (G-P1-10)

Status: decided without a recording (K93). Every fact comes from the peer research (Ghidra static, binary strings) and the Node prototype `C:/riseonlinepoc` (read-only). Catalog facts: `catalog/socketio/facts.toml` (`socketio.subevent.*`, `socketio.game_events.*`, `socketio.clan_http.*`). Guessed payloads: `docs/phase-1/guessed-values.md`. Consumers: Task 15 (Socket.IO catalog), Task 27 (`ro-social` stubs). Decisions: K22 (minimal stubs, no client error), K93, K94 P11.

## Summary

| Service | Host : port | Transport | TLS | Client connects | Payloads |
|---|---|---|---|---|---|
| subevent / lucky draw | `subevent.riseonlineworld.com:8435` | Socket.IO v4 (EIO=4) over WSS | yes | not seen in any capture; Node serves it from login on; bound regardless | event names verified, JSON shapes guessed |
| game events | `game-events.riseonlineworld.com:3492` | Socket.IO v4 over plaintext WS | **no** (K94 P11) | unconfirmed | none cataloged |
| clan HTTP | `clan.riseonlineworld.com:8084` | HTTPS JSON (REST), not Socket.IO | yes | unconfirmed | prototype routes, guessed |

All three ports are bound in Phase 1 (K94 P11), so a client connection is answered and logs no error (K22). No port is left unbound: none is provably unused by the client (the URLs are in the client binary, `docs/client-login-response-shape.md` "All URL Paths Found").

## 8435 subevent (5A)

- Handshake: `GET /socket.io/?EIO=4&transport=websocket&t=<unix_ts>[&sid=<sid>]`, `Host: subevent.riseonlineworld.com:8435`, `User-Agent: WebSocket++/0.8.1`; then Engine.IO OPEN `0{...}`, Socket.IO CONNECT `40{...}`, events `42["<Event>",{json}]`, ping/pong `2`/`3`. Evidence: peer research Item 5A, Ghidra `UE_WebSocket_BuildSocketIOUrl` @ `0x1453a7e40`, `docs/auxiliary-sockets.md` 1, 3.4. Query keys: `EIO`, `transport`, `t`, optional `sid`; no auth key in the query (authentication is the `Server_SubEventAuth` event).
- Client to server: `Server_SubEventAuth`, `Server_LuckyDrawOpen`, `Server_LuckyDrawClose`, `Server_LuckyDrawSession`, `Server_LuckyDrawCleanSession` (verified, binary strings @ `0x149eefc70`+).
- Server to client: `Client_SubEventAuthResult`, `Client_SubEventList`, `Client_LuckyDrawInterplayResult`, `Client_LuckyDrawResult`, `Client_LuckyDrawRollingResult` (verified).
- What the server answers (guessed, Node `luckydraw-socket-server.js:59-60, 82-105`): on connect and on `Server_SubEventAuth` emit `Client_SubEventAuthResult {success:true}` and `Client_SubEventList {events:[]}`; `Server_LuckyDrawOpen` -> `Client_LuckyDrawInterplayResult {success:true, sessionId}`; `Server_LuckyDrawClose` -> `Client_LuckyDrawRollingResult {ended:true}`; `Server_LuckyDrawSession` -> `Client_LuckyDrawResult {success:true, rewards:[]}`; `Server_LuckyDrawCleanSession` -> `Client_LuckyDrawResult {cleaned:true}`. Other events are logged and ignored (Node `onAny`). The Node `SOCKET_PROXY_MODE` record/passthrough modes are not carried over (K93).
- Node: `server/index.js:214-222` (`SUBEVENT_PORT=8435`), plus `GET /` -> `{server:'RiseOnline SubEvent (LuckyDraw)', status:'online'}`.

## 3492 game events (5B)

- Plaintext (`http://` in the client URL; the only side service without TLS). Node: `server/index.js:148-158` (`forcePlaintext`, `transports:['websocket']`), dev fallback 127.0.0.1:3001 (client dev override list; not bound by us). Whether the client speaks Socket.IO v4 here is inherited from the Node prototype and the shared client stack (guessed).
- Not in any capture (`docs/pcap-all-ports-inventory.md` row 27, B.4.6, D.9); the event set is undocumented. The Node `GameServer` events (`server/components/game-server.js`) are speculative KO-lineage names and are not cataloged.
- Stub behaviour: accept the Socket.IO connection, emit nothing, ignore every event; `GET /` -> `{server:'RiseOnline Game Events', status:'online'}`. No priming event is known.

## Clan 8084 (what listens, does the client connect)

- Client URL `https://clan.riseonlineworld.com:8084/` is listed next to `:2096/` and `:2097/` (the clan Socket.IO ports announced in TCP 0x35, see the other facts). Port 8084 is a JSON REST supplement for list queries (`docs/pcap-all-ports-inventory.md` B.4.5); endpoints are undocumented (D.8, `docs/pcap-c2s-parser-spec.md:1271`: "routes TBD, not hit in session logs"). Whether the client connects in Phase 1 flows is unconfirmed; the only possible trace is the one-shot short TLS connection to `160.79.104.10:443` (B.5, medium confidence).
- Stub behaviour (guessed, Node `server/index.js:253-257`): TLS listener, `GET /` -> `{server:'RiseOnline Clan API', status:'online'}`, `GET /api/clan/list` -> `{clans:[]}`, `GET /api/clan/:id` -> `{id, name:'Unknown', members:[]}`; any other route 404.

## Open (not blocking, no user question)

Nothing needs a user decision now. Three unknowns are in the guessed register with "how to observe: a later capture": the 8435 payload shapes and whether the client connects, whether 3492 is used in game, and the clan 8084 endpoints. Peer note: the Node peer was not asked anything further; the peer research already answers 8435 and 3492, and clan 8084 is only the prototype's stub.
