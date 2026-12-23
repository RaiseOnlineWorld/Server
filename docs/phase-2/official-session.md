# Task 13 — official proxied session (facts)

Session: ~19:41–19:47 local (2026-12-10), the GM test account, Dorion. Full-proxy to the official
server (original EOS/EAC active). EAC kicked shortly after the channel-2 login (short session). Setup:
HTTP via local proxy (hosts→127.0.0.1), zone passthrough to the real zone IP; raw pcap on all interfaces
+ the proxy's plaintext Socket.IO records.

**R-SEC:** no key material (token/token2/token3/sessionkey/ticket/JWT, per-session cipher nonces), no
account identity (char name/id/userid), no personal/public IPs, and no other players' names/ids appear below
— all shown as `<placeholders>`. The session-key file was never opened; zone TCP was decrypted from the pcap
(fixed md5 key + the per-stream 0x78 nonce), key values withheld.

## 1. Official HTTP route shapes (T13-1 / G-P2-26) — field shapes, values placeheld
- `GET /check` → Cloudflare/OK challenge.
- `POST /pre-login` → `{ "ticket": "<JWT>", "version": 0.1 }`. (ticket JWT claims: username, ip, exp, iat; TTL ≈ 50 s.)
- `POST /login` → `{ "type":"success", "redirect":"authorized", "message":"Giriş başarılı.",
  "token":"<JWT>", "token2":"<32hex>", "token3":"<32hex>", "sessionkey":"<20hex>", "userid":<int>,
  "nation":0, "accountName":"<name>", "ip":"<pubip:port>", "lastVersion":6 }`. (token2/token3 = zone cipher key material.)
- `POST /servers` → `{ "type":"success", "results":[ {"ID":1,"High":3,"Name":"Aarvad"}, {"ID":4,"High":3,"Name":"Galantis"} ] }`.
  **FLAT server list — NO `KanalList` / per-kanal IP:port.** Two official worlds: Aarvad (ID 1), Galantis (ID 4); `High` = population tier (3).
- `POST /characters` → `{ "type":"success", "nation":1, "results":[ { "id":<int>, "user_id":<int>, "name":"<name>",
  "class":<int>, "nation":<int>, "Race":<int>, "level":<int>, "SkinColorIndex", "EyeIndex", "Loyalty":<int>,
  "HairIndex", "HairRgb", "LipKenar", "LipOrta", "EyeShadow", "EyeLashRgb", "MorfArray":"<hex 256ch>",
  "TattoImageIdxHead", "TattoColor", "EyeRgb", "MaskScalar", "FadeDistance":100, "Clan":-1,
  "Zone":7000, "ZoneName":"Dorion 1", "items":[ {"itemNum":<int>,"slotNumber":<int>}, … ], "token":"<JWT>" } ] }`.
  (full official character record shape; `Clan:-1` = no clan; `items[]` = equipped slots.)
- `POST /select-character` → `{ "type":"success", "character_id":<int>, "message":"Lütfen bekleyiniz, Dorion 1 giriş yapılıyor..",
  "m_nZoneNumber":7000, "ZoneName":"Dorion 1", "ZoneIP":"198.51.100.41", "ZonePort":7000, "ZoneNamePacket":"L_Dorion" }`.
  **FLAT — no KanalIP/KanalPort.** So the channel (Dorion 1/2) is NOT selected at `/select-character`; it is in-zone (SocialGameState.zoneChannelInfo / the change RPC). Client dials **ZonePort + 20000 = 198.51.100.41:27000** for the zone TCP.

## 2. Channels (K113 Q1 b) — VERIFIED live
- **Channel 1** = zone number **7000**, zone TCP **198.51.100.41:27000**; s2c 0x35 ZONE_INFO name = **"Dorion 1"** (decoded).
- **Channel 2** = zone number **7001**, zone TCP **198.51.100.41:27001** (= 7001 + 20000). Changing to channel 2 opened a
  **NEW zone-TCP connection to :27001** and ran a fresh **0x01 LOGIN** handshake there (s2c 0x78 LOGIN_ACK + s2c 0x01 self-spawn;
  c2s 0x01 login). So a **channel change = reconnect to the channel's own zone-number port with a 0x01 LOGIN** — the same handoff
  shape as a zone change (not an in-place swap). [verified: zone number 7001 + port 27001 + 0x01 reconnect]
- The channel-2 0x35 "Dorion 2" card + NMT_Welcome did NOT fully arrive — EAC kicked right after the ch2 login (only 2 s2c frames
  on :27001). The **number + port + reconnect model are confirmed**; the ch2 0x35 body/NMT level remain for a longer session.
- The channel-change REQUEST itself: on the ch1 stream c2s before the switch there were `0x05/0x04` and `0x03/0x0a` frames;
  the net-cache channel RPC is `MMO_Native_Player.ServerChangeChannel(ChannelNumber:int)` over UDP, which is not in the TCP decode —
  so the request likely rode the UDP netconn; the OBSERVED effect is the :27001 reconnect. [request-carrier open; effect verified]

## 3. Relevancy (K113 Q1 c) — MEASURED offline
Channel-1 zone TCP (:27000, decoded → `logs/decoded/official-198.51.100.41-27000-{s2c,c2s}.jsonl`, in the POC repo):
- s2c **0x02/0x02 ×879** (movement broadcast), **0x03/0x06 ×25** (remote-player spawns), 0x18/0x01 ×37, 0x29 ×9 (equip multicast), 0x27/0x15 ×14.
- c2s **0x02 ×113** own SmoothSync (no sub-opcode, byte[1]=blob_len — per C-12; "0x22/0x1f" were blob lengths), **0x03/0x05 ×38** (actor-list requests).

**Open/close distance — derived offline** (per C-13: the viewer's own position IS in the c2s 0x02 SmoothSync blob).
Method (`scripts/relevancy-distance-official.js`, POC repo): viewer anchor = c2s 0x02 position, subjects = s2c 0x02/0x02 position per
actor, aligned across directions by pcap capture time (TCP desegment off; viewer sample within 2 s). 125 viewer position samples;
**13 of 14 s2c-0x02 subjects had a viewer anchor for ≥2 samples** (the 14th too sparse). Distances in metres (positions are cm /100):
- **ENTER distance** (first anchored sample per subject, n=13): min 3.5, median 40.5, p90 79.9, **max 80.6**.
- **EXIT / last-still-updated distance**: median 53.6, p90 82.4, **max 84.0**; overall max distance any subject was still being updated = **84.0 m**.

Reading:
- **Enter radius ≈ 80 m, confirmed on production** — the farthest enter is 80.6 m, i.e. right at √`NetCullDistanceSquared` (8000 cm) from Task 3.
- **Exit shows hysteresis**: subjects stay updated out to 84 m, so the close radius is **≥ 84 m** (measured ×1.05 of enter). This is a LOWER BOUND — TCP carries no despawn (removal is the UDP channel close, R-02 #3), so a subject that merely stops moving stops emitting 0x02 before it truly leaves. The registered exit = enter×1.10 (88 m) is **not contradicted**.
- Sample caveat (R-TEST-5): n=13 subjects, one short session; spread given above. A fuller edge measurement still wants the UDP open/close of a deliberate walk-away/back (T13 (c), a later session).
No other-player names/ids reproduced (R-SEC); subjects anonymised A1..A13 in the tool output.

## 4. Chat IP leak — CONFIRMED on production
The official server's s2c Socket.IO `chatMessage` carries the sender's real public IP:port in `address` to all recipients
(a real residential IP observed; value withheld). Fields: `{PlayerId, PlayerName, PlayerNation, channelId, isGM, MessageType, Message, address}`.
→ ro-social MUST strip `address`. (Matches the earlier capture finding; now confirmed live on production.)

## 5. Still open (need a longer/again session)
- Channel-2 0x35 "Dorion 2" body + NMT_Welcome level (EAC kicked before they arrived).
- Channel-change request carrier confirmation (UDP ServerChangeChannel vs a TCP 0x05/0x03a) — UDP netconn not decoded here.
- Relevancy: enter radius measured (§3); the exact close-edge still wants a deliberate walk-away/back over UDP (T13 (c), later session).
- Refused channel / gate / refused town return (not reached before the kick). → **mostly closed by Session 2 below.**

---

# SESSION 2 — richer capture (2026-12-10 ~20:37, ~6 min)

Same full-proxy setup, longer session. Exercised: relevancy walk (deliberate out-of-range + back), daily-reward
refusal, lucky draw, **Dorion channel 2**, **full zone change to Lunaskar**, in-zone teleports, a **level-refused gate**,
NPC shop buy+sell, bank deposit, pazar stall setup, equip/unequip, ROW auto-assist. R-SEC: no key material / identity /
gate-GUID text / IPs below — placeholders only. Decoded with the fixed md5 key + per-stream 0x78 nonce (no session-key file).
Pcap trimmed to game traffic only (`ip.addr==198.51.100.0/24`): `captures/session2-game.pcapng` (4.8 MB, lossless for zone data — the loopback HTTP/socket bulk is redundantly in the proxy log + `logs/pcap/*.jsonl`); decoded frames `logs/decoded/official-*.jsonl` (POC repo).

Three zone-TCP streams decoded:
| Zone | Server:TCP | 0x35 ZONE_INFO name | zone number (byte-exact) |
|---|---|---|---|
| Dorion ch1 | 198.51.100.41:27000 | "Dorion 1" | 7000 |
| **Dorion ch2** | 198.51.100.41:27001 | **"Dorion 2"** | **7001** (0x1b59 LE) |
| **Lunaskar** | **198.51.100.42:22000** | "Lunaskar Kingdom 1" | 2000 (0x07d0 LE) |

## S2.1 Channel 2 — byte-exact (closes R-06 / R-07 open points)
- **0x35 "Dorion 2"** body: `35 01 …00 0a 01 55  59 1b 00 00  59 1b 00 00  59 1b 00 00  08 00 "Dorion 2" …` — three u32 zone-number
  fields all **7001**, name length 8. So **Dorion channel 2 = zone number 7001, byte-exact** (was guessed; R-07 #2). The
  0x35 layout matches R-07 "`<Zone> n`" naming, now for n=2.
- **Channel-change REQUEST = c2s `05 04 59 1b 00 00`** = opcode 0x05, selector **0x04**, + u32 **destination zone number 7001**.
  Seen on the ch1 stream just before the ch2 reconnect. **This is a TCP carrier, NOT the UDP `ServerChangeChannel(ChannelNumber)`
  the catalog expected (R-06 #4), and its argument is the destination ZONE NUMBER (7001), not a 1-based channel id.** Please
  reconcile the catalog. [verified byte-exact]
- **Handoff = reconnect to :27001 + c2s 0x01 LoginType=2** (login query string carries `LoginType=2 … MyUserId … MyCharacterId …
  SessionKey … TeleportHash` — values withheld). s2c 0x78 LOGIN_ACK + 0x01/0x01 self-spawn + 0x35 + 127 movement frames all
  captured → ch2 fully entered this time. Confirms a channel change uses the SAME 0x01 LoginType=2 reconnect as a zone change (R-06 #5).

## S2.2 Full zone change — Lunaskar
- A gate click handed off to a **different zone server IP**: 198.51.100.42:22000 (zone 2000 = TCP 2000+20000; TCP = UDP+20000 per C-7).
  0x35 "Lunaskar Kingdom 1", zone number 2000 byte-exact. So different zones live on different server IPs (.41 Dorion, .42 Lunaskar).
- **Gate request = c2s 0x05/0x03**: `05 03 [strFlag] [u16 len=0x0023=35] [35-char ASCII GUID]` — matches R-05 #1. The "byte after
  selector" (R-05 #1 open) was observed as **both 0x02 and 0x03**; GUID text withheld (R-SEC). 3 gate requests captured.
- **In-zone teleport = c2s 0x05/0x01** (len 2, empty body) around the in-zone teleports (R-05 #7 / R-04 self-transform family).

## S2.3 Level-refused gate
**Corrected (2026-12-11, Phase 2 gate level text; blockers R-05 #6):** the request to the level-59 destination was sent and the
server answered it. The client sent c2s 0x05/0x03 with destination index 3 (Haddar, MinLevel 59, MaxLevel 85) at frame 20901, and
17 ms later the server sent s2c 0x27/0x15 `write_log_from_server` (frame 20903): message type 16 `ErrorMsg`, the text
"You are not allowed to enter this gate at your current level Min=59 / Max=85" (rendered by the server; the literal is not in
the client), system message type 2 `Error`, no PvP reset, log window group 1 `Status`. No teleport followed.

The earlier reading below is superseded: "The attempt to a level-59+ destination was refused **client-side** — no distinct server
reject packet isolated, consistent with R-05 #11/#6 (the client gates on level range / cost before sending). The 0x05/0x03
requests that WERE sent reached the server; the refused one produced no visible server reply."

The peer's parallel note (same day) gave the layout as `[0x27][0x15][u8 kind=0x10][u16 LE text_length][ASCII text]`; the decoded frame is 84 bytes and has three more bytes after the text (system message type, PvP reset, log window group), so the record is the catalog's `write_log_from_server`. A second 0x27/0x15 sample: "You cannot use the Auction House System at this map. please go to any of the Dorion channels" (log window group `Item`).

## S2.4 Relevancy — re-measured (deliberate walk; `scripts/relevancy-distance-official.js`)
n=15 subjects on the ch1 stream. ENTER median 40.8 m, p90 65.9 m (one 255.6 m "enter" is a zone-transition alignment artefact —
the viewer's last ch1 c2s 0x02 is stale after the Lunaskar handoff — and is discarded). **EXIT / last-still-updated max = 85.2 m.**
Combined with Session 1 (enter max 80.6 m at the cull edge; exit max 84.0 m): **enter radius ≈ 80 m confirmed; close radius ≥ ~85 m
across two independent sessions** (hysteresis ≈ ×1.06, so the registered enter×1.10 = 88 m is not contradicted). The true edge still
wants the UDP open/close, but the TCP lower bound is now firm.

## S2.5 New / notable opcodes to map (full hex+ascii per frame in logs/decoded/official-*.jsonl)
Shop / bank / pazar / equip / ROWA produced frames for the peer to map against the catalog:
- **Equip/unequip**: c2s **0x29/0x01** (equip), **0x29/0x00** (unequip); s2c **0x29/0x02** multicast (22+ on Lunaskar).
- c2s **0x06/0x01** (Lunaskar, new — bank/shop candidate), c2s **0x02/0x13** (new sub), c2s **0x4a** (ch1) / **0x4d** (ch2), c2s **0x27**, c2s **0x82/0xf6**.
- s2c **0x23/**… many subs (0xe6..0xee, 0x1c, 0xe9) — transaction/shop results?; s2c 0x18/0x01+0x02+0x03, 0x12/0xa9+0x99+0xee, 0x20/0x01, 0x11/0x04, 0x09/0x38+0x39 (ACTOR_STATE_DELTA on ch2).
- Daily-reward refusal + lucky draw: in the Socket.IO records `logs/pcap/*1796924*.jsonl` (subevent/luckydraw) — cross-check there.
These need catalog mapping (shop-array / bank / pazar ArrayProperty gaps) — the decoded jsonl has every frame.

## S2.6 Remaining open
- Exact map each new shop/bank/pazar/ROWA opcode to catalog fields (decoded jsonl ready).
- Relevancy true close edge (UDP open/close).
- The strFlag 0x02 vs 0x03 meaning in c2s 0x05/0x03 (both now observed — compare their contexts).
- Refused channel change (not clearly triggered) and refused town-return 0x38 (no combat damage taken).

---

# SESSION 3 — social / whisper / reconnect (2026-12-10 ~21:40, official proxy)

Login succeeded once the proxy ran with `FORCE_PROXY=1` (the earlier "EAC token problem" was a stale proxy login-cache replay; FORCE_PROXY forwards every `/login` fresh → EAC token OK, not a MAC ban, not the DLL). Plaintext Socket.IO records: `logs/pcap/{chat,clan,auction}-17969[23]*.jsonl` (POC repo). R-SEC: no names / char-ids / session_key / clan id / recipient values below — shapes only.

## S3.1 Chat addressing model — FULLY RESOLVED live (every MessageType sent once)
c2s `chatMessage`, one send per channel (own labels), byte-exact field shapes:

| MessageType | Channel | Recipient field | shape |
|---|---|---|---|
| 1 | Say (local) | **IRP** (array of nearby char-ids, self-inclusive; len varied 1–2) | `{IRP[], Message, MessageType}` |
| 2 | Yell (zone) | **IRP** (array) | `{IRP[], Message, MessageType}` |
| 6 | **Whisper** | **RMP = recipient NUMERIC player id (digits, NOT a name)** | `{Message, MessageType, RMP}` |
| 4 | Party | none | `{Message, MessageType}` |
| 5 | Guild/Clan | none | `{Message, MessageType}` |
| 8 | Global | none | `{Message, MessageType}` |
| 12 | Alliance | none | `{Message, MessageType}` |

- **Whisper uses `RMP`, NOT `IRP`** — and `RMP` is the recipient's **numeric player id** (observed: a pure-digit 6-char value, no name/prefix/suffix), NOT a character name. The client resolves the clicked/auto-filled target name → its id and sends `RMP=<id>`. So the server must look RMP up as a numeric player id, not resolve it as a name (this is why a name-based whisper lookup returns "unknown name"). (R-08 / Task 8a whisper.)
- Proximity types (1 Say, 2 Yell) carry `IRP` = the list of in-range recipient char-ids (server could also recompute; the client sends its view).
- Group types (4 Party, 5 Clan, 8 Global, 12 Alliance) carry NO recipient field — the server routes by the sender's party/clan/alliance membership.
- Confirms the `EMessageType` wire values live: 1/2/4/5/6/8/12 all observed c2s. MessageType is an integer here (the G-P2-13 float-encoding bug was our decoder's, not the wire).
- **s2c whisper (reply) NOT captured** — no whisper came back; that direction stays open (needs a 2nd character to reply). s2c seen: MT=2 (Yell ×309 from others), MT=1, MT=8.

## S3.2 System / top notice — the live "top notice"
s2c clan-socket `notice-message` — the top-of-screen banner. Exact shape (key order): `{ "type":"notice", "message":<text>, "event":"notice", "position":<int> }`. `type` and `event` are both the literal string `"notice"`; `position` is an INTEGER (1 in ~all samples = top banner; 0 seen once = other placement); `message` is the banner text. Delivered as a clan-SOCKET broadcast → EVERY connected client receives+renders it (not per-connection / relevancy-gated). So a GM/system broadcast notice that must show on all clients should use this socket `notice-message` event — NOT a per-connection zone 0x27 (no evidence the official uses 0x27/0x27 for a broadcast notice; the only official 0x27 captured is 0x27/0x15, a per-connection error-text line, see S2.3).

## S3.3 Clan socket events — management set captured (clan-DB gap)
c2s: `get-members {}`, `update-member {character_id, role}`, `quit-clan {character_id, type}`, `friends {action, name}`, `buy-market-blacklist {}`, `buffs {}`, `lucky {action, status}`, `get-server {}`, `teleport-event {action, self}` (the gate PvP server-list request, R-05 #2).
s2c: `message {event, server}`, `lucky-message {notify_type, notify_value, event, action, server, lucky_status}`, `shout-iteminfo {base_zoneid, item_num, player_name, proc_idx, room_type, shout_type, target_name, zone_id, zone_name}` (item shout/announce), `notice-message` (S3.2).

## S3.4 Auction / pazar socket events (auction gap)
c2s: `pazarMessage {MessageType, PazarType, RightClickedPlayerId, ZoneId}`, `pazarItems {character_id, hash, session_key}` (item-list request; session_key is key material). s2c: `pazarMessage {data, opType, PazarType}` (the reply; `data` carries the item array → decode target for the pazar ArrayProperty gap).

## S3.5 Reconnect handshake + ClientRegistration
- Bouncing the proxy mid-game dropped the Socket.IO connections; the client auto-reconnected → fresh engine.io handshake (new `EIO=/GUID=` query, proxy log lines ~199/204/323/328/343). The sid/GUID differs per (re)connection → the reconnect uses a NEW handshake, not a resumed sid.
- **Handshake query GUID/RND/TKN vs login tokens (R-08 #1, offline verdict):** TKN (32h) and the GUID's stable 24h tail are NOT equal to, and NOT an md5/sha1/sha256 (full or truncated) of, any of {token, token2, token3, sessionkey, /characters ticket, userid, char_id, jwt.sub} alone or paired with the per-connect nonce {RND, t, GUID-seg1} (both orders, separators, incl. the known client salt "Getlasterror() = 1042019"). So the chat auth does NOT echo/hash the login tokens in any simple way. Structure: TKN per-connect (32h), GUID = per-connect 8h nonce + stable 24h per-login tail, RND ~random per connect. The exact TKN derivation needs the chat-connect bytecode or a live chat-connect trace. Until then, bind the socket via the plaintext `ClientRegistration {clanID, zoneID}` (S3.5) + the issued session. Tools: scripts/verify-socket-tokens.js, scripts/probe-tkn-hash.js (POC repo).

## S3.8 Chat RE from the Blueprints (zendecoded CUE4Parse PAK) — mechanism found
Static read of the UMG/instance BPs (`zendecoded/...`), no bytecode deserialization (names/flow only):
- **pmBlock is CLIENT-SIDE** (confirms the user's read). `ChatWidget` holds a local `BlockList` with `BlockListAddInfoBlock`, `BlockListDeletePlayerName` (unblock), `BlockListInitializeNested`, `BlockWrite` (persist), `Blocked`. The widget hides whispers from blocked names locally; the c2s `pmBlock {}` / `{action:"unblock"}` is a notify/persist to the service, NOT a server-enforced block (matches the capture: c2s-only, no s2c). → ro-social can accept pmBlock as opaque (store for cross-session), no enforcement needed.
- **GUID/RND/TKN are built in `MMOInstance` (BP), not native.** Native side is only sioclient-cpp / WebSocket++ 0.8.1 + the base `?EIO=4&transport=websocket` (exe 0x149d50160); the query keys "GUID/RND/TKN" are not in the exe. The three sockets are `SocialSystemComponent.SocketIOClient_GEN_VARIABLE` (chat) / `_Clan_` / `_auction_`.
- Derivation functions (names + flow, from MMOInstance.uasset): **`generateToken` → TKN**, **`generateHash` → GUID**, both = **`GetMD5Sum(Concat_StrStr(...))`** (UE FMD5 over a string concat → 32 hex; GUID is that 32-hex shown as 8-8-8-8). **`ProtectionHashRand` → RND** (client random, per connect — matches "RND ~random per connect"). Inputs seen in the flow: `MySessionKey`, `TokenCacheSelectCharacter` (the /select-character token), `HeaderToken`/`TokenHeader`/`SetHeader`, `RegGuidGate`. The server verifies via **`ServerHashCheck`** (so TKN/GUID ARE validated server-side → Task 18 must reproduce the same MD5(concat)).
- **SOLVED live (UE5CEDumper BP bytecode + Ghidra native decompile, pid 32648 build 3794):**
  - **`GetMD5Sum`** (`//Script/RiseOnline/MMOUtility`, native `0x14552D5C0`→`FUN_141320290`) = **standard MD5, lowercase 32-hex** (FMD5 Init/Update/Final + `"%02x"`); no internal salt.
  - **`generateToken(UserName, UserId, CharacterId)`** [DETERMINISTIC, the server-verifiable credential / ServerHashCheck target]:
    - UserName non-empty & CharacterId>0 → `md5( str(UserId) + str(CharacterId) + SecretKey )`
    - UserName non-empty & CharacterId≤0 → `md5( UserName + SecretKey )`
    - UserName empty → `md5( str(UserId) + SecretKey )`
    - `str()` = decimal Conv_IntToString; concat has NO separator. **`SecretKey` = a hardcoded 28-byte client constant** (value NOT committed here per K125 — it's in the POC repo `docs/chat-token-derivation.md` and was sent to you out-of-band).
  - **`GenerateHash(Input)`** folds in `UtcNow`+`GetUnixTimeStamp`+`LocalMyrand`+`ProtectionHashRand` → **time+random, varies per call.** The Socket.IO query GUID/RND/TKN are GenerateHash outputs → per-connect nonces, NOT a deterministic function of login values (that's why every offline md5/sha probe failed). Treat socket GUID/RND/TKN as opaque anti-replay nonces; do the identity check with `generateToken` (server recomputes the same md5 and compares).
  - Full write-up + the SecretKey value + addresses: POC repo `docs/chat-token-derivation.md`.
- **Socket auth / "where the token travels" — RESOLVED via SIO-UPGRADE header logging (peer build, wire.log 00:16):** the WebSocket upgrades carry ONLY standard handshake headers (no custom HeaderToken/Authorization) — so nothing deterministic travels in a header. Auth is the QUERY:
  - **chat_auction**: `EIO, transport, t, GUID(32hex), RND(plain integer, e.g. 249305 — raw, not a hash), TKN(32hex)`. GUID/TKN = GenerateHash (time+random) nonces; not generateToken.
  - **clan**: `character_id=<n>, isGlobal=0, lang=tr, session_key=<20hex>, zone_number=<zone>` — DETERMINISTIC and directly bindable.
  - → **Task 18 bind:** clan socket = match its query `session_key` (the /login sessionkey) + `character_id`/`zone_number`; chat/auction = the `ClientRegistration` event + the established session (GUID/RND/TKN stay opaque nonces). generateToken is NOT in the socket handshake (it's a deterministic HTTP/internal token, not socket auth).
- `ClientRegistration {clanID, zoneID}` is re-sent on every (re)connect AND every zone/channel change: observed with zoneID 7000 (Dorion ch1), 7001 (ch2), 2000 (Lunaskar), and both clanID "-1" (no clan) and a real clan id (value withheld) → so it announces the current clan + zone to the social service.

## S3.6 Zone gameplay captured (pcap `captures/proxy-20261210-214036_*.pcapng`, zone TCP decryptable)
The user also did, in-zone (in the raw pcap for the ro-pcap walkers / zone decoder): 2 quest accepts + 1 abandon, NPC shop + player-market (pazar) buy, bank deposit, equip/unequip, ROWA, gathering/collect + crafting, item use/move. These exercise the quest / shop / bank / pazar-array / gathering opcodes — available for field mapping.

## S3.9 LOCAL session on the peer server (2026-12-10 ~23:21, shim/EAC-off, UE5CEDumper + peer wire log)
- **Gate request c2s 0x05/0x03 confirmed on the peer build** (logged raw/refused): `[0x05][0x03][u8 strFlag][u16 LE len=0x23=35][35-ASCII gate GUID]`. **strFlag is NOT a static string-kind** — the SAME gate GUID was sent with strFlag 0x00/0x01/0x03 (and 0x02 in the official session) → model it as a variable u8 (candidate: an EDoTeleportType-like selector or a per-click attempt counter), not a fixed 0x02. R-05 #1's "u8 0x02" is superseded. Each gate click also emits clan SIO `teleport-event{action:"servers",self:"gate"}` (R-05 #2, live).
- **GM reply struct layouts decoded (UE5CEDumper read_class on the UFunction params → inner structs) — closes Task 29/16b "reply structs open":**
  - `ClientGetUserInfo(FindOwnerSesId:int, FindOwnerId:int, UserInfo: BeaconRegisterUser)` where **`BeaconRegisterUser` = { ZoneID:i32, UserName:FString, PlayerID:i32, SessionId:i32, ClanID:i32 }** (40 B). On `MMOOnlineBeaconClientServer`.
  - `Client_GetActiveZoneList(ZoneList: TArray<ZoneNetWorkOnlineServer>, ProcessIndex:i32)` where **`ZoneNetWorkOnlineServer` = { m_nZoneNumber:i32, MainZoneNumber:i32, MaxUser:i32, MaxLogin:i32, TotalUser:i32, PremUsersPercent:i32, ZoneIP:FString, ZonePort:i32, ZoneName:FString, ZoneSpesificParameters: ChannelSpesificRulesData }** (80 B). On `SocialSystemNativeComponet`. NOTE: this carries **MaxUser/MaxLogin/TotalUser/PremUsersPercent = the per-zone/channel load+population** (answers R-06 #2 "channel list + load": the load fields live on this GM/zone-list struct, not on the replicated `zoneChannelInfo`).
- `Server_GmTeleport` (SocialSystemComponent_C sub_object idx=125, bits=130) + `E106F975E` GM heartbeat (MMOPlayerController_C idx=185, bits=1) decode cleanly on the peer build.
- Still pending on this build: teleport-block at entry (`Client_TeleportBlockStatusRep` not seen — not sent or not triggered), named pmBlock c2s (user to do), chat-area CDO relevancy + net-driver RelevantTimeout (reading in progress), FClassNetCache numeric indices 12/216 + zoneChannelInfo handle 27 vs 73 (needs a net-cache index walk).

## S3.7 Still open
- s2c whisper (reply) direction — needs a 2nd character.
- GUID/RND/TKN handshake-key meanings (bytecode).
- pazar `data` item-array decode (s2c pazarMessage.data).
- Zone gameplay opcode field-mapping (quest/bank/gathering/crafting) — pcap ready.
