# G-P6-08 — chat "token" field + socket.io-client-cpp version (2026-12-25)

Consolidated from the dev17 socketio catalog (`catalog/socketio/{facts,events}.toml`) + the Node
`server/components/social-model.js`; no new live read needed.

## Chat "token" field — there is NO token in the Socket.IO handshake
- The client generates a **`generateToken`** value — a per-connect **nonce**, `GenerateHash(time,
  random)` → **32 hex digits** — but it is **NOT placed in the Socket.IO handshake**
  (catalog `socketio` events.toml: *"generateToken is not in the socket handshake"*; per the official-
  session live read + the SIO-UPGRADE verdict). So there is no chat auth-token query field.
- What the chat handshake actually carries is session identity: the handshake **query** = the
  character id + session key (Node resolves a socket by `socket.handshake.query` character_id /
  session_key in `social-model.js`). Auth is the session key, not a bearer token.

## socket.io-client-cpp version / stack
- The chat/auction/clan Socket.IO connections use the stack **socket.io-client-cpp + websocketpp
  0.8.1 + OpenSSL** (catalog facts.toml, K94/P11).
- Engine.IO protocol **v4**: the client requests `GET /socket.io/?EIO=4&transport=websocket&t=<unix_ts>
  [&sid=<sid>]`, built by `UE_WebSocket_BuildSocketIOUrl` (image-relative `0x1453a7e40`), transport =
  `websocket` only. EIO=4 ⇒ the socket.io-client-cpp 3.x line (Socket.IO v4). No explicit
  socket.io-client-cpp semver string is embedded beyond that.

## Answer
G-P6-08: **no dedicated chat token field** — the 32-hex `generateToken` nonce exists client-side but
is not sent in the handshake; chat auth rides the session key (+ character id) in the handshake query.
Client socket stack = socket.io-client-cpp (EIO=4 / Socket.IO v4) + websocketpp 0.8.1 + OpenSSL.
