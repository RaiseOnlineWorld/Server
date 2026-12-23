# R-08 + R-09 — Chat (Socket.IO) binding, chatMessage, types, pmBlock, reconnect

Evidence: poc emulator RE of the live social sockets (`docs/auxiliary-sockets.md`,
`server/components/social-model.js`) decoded from the captured session
`captures/social-records-20261206` (read for shape only; no message bytes copied,
no session keys). pcap-derived + implemented in the poc's offline social server.

## R-08 — chat events (VERIFIED from the capture)
Transport = **Socket.IO** (not TCP 0x27 for the captured chat). Events:

| dir | event | payload | reply |
|---|---|---|---|
| c2s | `ClientRegistration` | `{clanID, zoneID}` | binds the socket's clan/zone channel; **no s2c reply** |
| c2s | `chatMessage` | `{IRP?:[ids], Message, MessageType}` | enriched → s2c `chatMessage`, routed by type |
| c2s | `pmBlock` | `{action?}` (`"unblock"` / `{}`) | updates whisper block-list; **no s2c reply** |
| s2c | `chatMessage` | `{PlayerId, PlayerName, PlayerNation, channelId, isGM, MessageType, Message, address}` | broadcast / echo |

- **MessageType** (verified from payloads): **1 = whisper** (c2s `IRP` = target
  character-id list; `channelId "0"`), **2 = general/shout** (global; `channelId
  "0"`; 351/354 of the capture), **5 = clan** (`channelId` = clan id), **8 =
  party**. status: **verified** for 1/2/5/8.
- **Value sources**: `PlayerId/PlayerName/PlayerNation/isGM` from the acting
  character + account (server-side, from the store — NOT trusted from the client);
  `channelId` = clan id for type 5, else `"0"`; `MessageType/Message` echoed from
  the c2s; `address` = sender socket ip:port (session-scoped). `isGM` =
  (account.authority == 0). status: **verified**.
- **IRP** = the whisper's **target character-id list** (recipients). For non-whisper
  it is absent. status: **verified** (the socketio-spike "9 strings" IRP note = the
  recipient-id list). Routing: whisper → IRP targets + echo to sender; clan →
  same-clan sockets; general/party → broadcast.
- **General scope**: in the capture general (type 2) is **server-wide**
  (`channelId "0"`, global trade channel) — not zone- or channel-scoped. status:
  **observed** (one server in the capture; whether it's truly cross-zone or just
  this instance is **open** — needs a 2-zone capture).

## R-08 — open points
- **Handshake `GUID` / `RND` / `TKN` and socket→character binding**: the captured
  binding is `ClientRegistration{clanID, zoneID}` + the HTTP/Socket.IO handshake
  query; the exact meaning of the handshake `GUID`/`RND`/`TKN` query keys and how
  the official server maps a socket to a character (via World/login token) is
  **not fully decoded** (socketio-spike.md:34). The poc binds by the login
  identity it already holds. status: **open** — decode the client's Socket.IO
  connect URL query (it carries these) + how World resolves them.
- **Types 3/4/6/7**: not present in the capture → **unknown** (candidates: system/
  notice/trade/GM variants). Decode-and-log; do not guess delivery.
- **E2E2-2 payload shape**: the poc hit a decode mismatch on one chat payload
  variant (ledger). The exact byte/JSON shape of that variant is **open** — needs
  the raw frame re-examined (shape only).
- **TCP 0x27 chat subs**: catalogued (`other.toml:478-542`) but **never captured**;
  the captured chat is all Socket.IO → the client most likely does NOT send TCP
  0x27 for normal chat. status: **guessed (not used)** — decode+log only until a
  capture shows otherwise.

## R-09 — Socket.IO reconnect "invalid URI" after a server restart
- Symptom (poc ledger:253, socketio-spike.md:48): after the social server
  restarts, the client's reconnect fails with "invalid URI". Cause is the
  **reconnect URL the client rebuilds** — it likely drops/!re-sends the handshake
  query keys (the `GUID/RND/TKN`/sid) that the first connect carried, so the
  server rejects the URI. status: **open** — capture the client's reconnect URL
  (query string) vs the first connect URL and diff the keys; then the server must
  accept the reconnect form (fresh EIO handshake) instead of 400/invalid-URI.
  Needs a live repro (restart the social server with the client connected).

## For the Rust server (ro-social)
- Implement `ClientRegistration` (bind socket → clan/zone from World identity, not
  client-supplied), `chatMessage` (enrich PlayerId/Name/Nation/isGM from World +
  account; echo MessageType/Message; set channelId per type; address from the
  socket), `pmBlock` (whisper block-list). Route 1/2/5/8 as above; accept 3/4/6/7
  and **log** (no delivery). Rate-limit + typed violations per socket.
- Bind identity via World (R-ARCH-3), never shared state; resolve the handshake
  `GUID/RND/TKN` through World once R-08 open point is settled.
- Make reconnect answer a fresh EIO handshake so a server restart does not yield
  "invalid URI" (R-09).

## Open → questions
1. `GUID`/`RND`/`TKN` handshake keys + socket→character binding (client connect URL).
2. MessageType 3/4/6/7 meanings.
3. E2E2-2 variant payload shape.
4. General-chat true scope (server-wide vs per-zone) — 2-zone capture.
5. The reconnect URL diff that causes "invalid URI" (R-09) — live restart repro.

## UPDATE 2026-12-10 (static, Ghidra) — chat enums + reconnect
- The client has two native chat enums (strings):
  **`EChatChannelType`** = Say, Yell, Emote, Party, Guild, Whisper, Reply,
  General, Trade, Notice, GMMessage; **`EChatMessageType`** = System, Say, Yell,
  Emote, Party, Guild, Whisper, Reply, Global, MOTD, GMMessage, Notice. These are
  the in-client chat UI channels. The Socket.IO wire `MessageType` (1 whisper /
  2 general / 5 clan / 8 party, verified from the capture) is a SEPARATE
  social-service numbering, NOT these enum ordinals. So **types 3/4/6/7** are
  social-service values not present in our capture; by the enum set the likely
  candidates are Say/Yell/Trade/Notice-class messages, but the exact 3/4/6/7 →
  meaning mapping lives in the social/WebUI code, not the native enum. status:
  enums **verified**; 3/4/6/7 wire mapping **open**.
- R-09 reconnect URL: the native exe chat strings are the in-game throttle knobs
  (`PrivateChatQueueSendLimit`, `FPlayerPlayerPrivateChatSendOpen`), not the
  Socket.IO connect URL. The Socket.IO client that builds the reconnect URI is in
  the WebUI/JS layer (VaRest/WebBrowser), not the native binary — so the "invalid
  URI" query-key diff can't be read from Ghidra. status: **open** — needs the
  WebUI/JS sio code or a live reconnect capture (query string of connect vs
  reconnect).
