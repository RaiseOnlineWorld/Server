# P9-592 / K397(1) — chat socket identity: what proves it, and where the client gets it

Resolved by static BP trace of `MMOPlayerController_C` (cue4parse kismet of
`MMO/Blueprints/MMOPlayerController.uasset`, build 2026-12-23) plus a read-only live read of
`MMOInstance_C` and the live `SocketIOClient` component on the in-world client. No secret
values are reproduced here (login JWT, session_key, LAN IP, email, motherboard/sub GUIDs are
all PII/secret and were only read, never written).

## The question
"Prove the chat socket's identity token: what the client puts in ClientRegistration's key, and
where it gets it, so the server can bind the chat socket by token instead of by address."

## Answer (short)
**The chat socket's `ClientRegistration` emit carries NO identity token.** It sends only two
routing strings. The chat socket therefore cannot be bound by anything in `ClientRegistration`
— it must be bound by the connection **handshake query** (the per-connect nonces the live read
calls GUID / RND / TKN). The identity material those nonces derive from is the **login JWT**,
cached in the GameInstance (`MMOInstance_C`) from the HTTP login answer.

## Chat socket: `MMOPlayerController_C::SocketConnected Chat` (fires on the chat socket's OnConnected)
Builds one JSON object and emits it:

```
ConstructJsonObject -> LocalJson
SetStringField("zoneID", Conv_IntToString( MMOInstance.CurrentZoneNumber ))
SetStringField("clanID", Conv_IntToString( ModularPlayerCharacter.<clanId> ))
Emit("ClientRegistration", Conv_JsonObjectToJsonValue(LocalJson), "/")
# also binds the "chatMessage" generic event on the same socket, namespace "/"
```

So `ClientRegistration` = `{ "zoneID": "<current zone>", "clanID": "<clan id>" }`. Both are
plain routing data (which zone room / which clan room to join); neither authenticates the
connection. A spoofed client could send any zoneID/clanID — which is exactly why address-based
binding is in use today and why the server needs a token path.

## Where the identity actually lives — `MMOInstance_C` (the GameInstance)
Populated from the HTTP login answer and kept for the session:

| Field | Offset | Content |
|---|---|---|
| `TokenHeader` | +0x5E48 (24136) | the login **JWT** (full `header.payload.signature`) |
| `TokenCacheSelectCharacter` | +0x5E80 (24192) | same JWT, cached across char-select |
| `MySessionKey` | +0x5860 (22624) | the `session_key` value (also a claim inside the JWT) |

The JWT is **HS256** (`alg: HS256`, `typ: JWT`). Its payload claims (names only; values are
secret/PII) are: `user_id`, `username`, `email`, `ip`, `security`, `motherboard`, `is_login`,
`mobile_login`, **`session_key`**, `sub`, `preferred_username`, `exp`, `iat`. The `session_key`
claim equals `MMOInstance.MySessionKey`.

## How the authenticated side-sockets (clan / auction) prove identity — the pattern to reuse
The chat socket is the odd one out. `MMOPlayerController_C::Socket Connected Auction_contller`
(and, by the same shape, the clan socket) builds an authenticated registration:

```
SetStringField("character_id", Conv_IntToString( <character id> ))
SetStringField("session_key",  MMOInstance.MySessionKey )
# auth hash:
Text.Format("<RO_CHAT_SALT (in .env, K417)>{1}{2}", <args: session_key / character_id as text>)
   -> Conv_TextToString -> MMOUtility::GetMD5Sum   # MD5 of (hardcoded salt + session fields)
```

- `"<RO_CHAT_SALT (in .env, K417)>"` is a **hardcoded client salt** prefixed to the format; the hash is an
  `MD5` over `salt + {session_key}{character_id}` (exact arg order below is the one point still
  to pin precisely — see caveat). This is the same class of hardcoded client constant as the
  zone cipher keys already documented; the server needs it to recompute/verify the hash.
- So the clan/auction sockets already send `session_key` + `character_id` + an MD5 proof. The
  live handshake-query read (binding.rs) shows the clan socket's query carries `session_key`
  and `character_id`; the chat socket's query carries only the per-connect nonces.

## What the server should do (for Phase 9 to build; not RE)
- Bind the **chat** socket by the **handshake-query token** (TKN/the session_key in the query),
  verifying it against the login JWT's `session_key` (HS256-verifiable with the shared secret),
  **not** by `ClientRegistration`. `ClientRegistration`'s zoneID/clanID stay as room routing.
- This replaces the address rule (K305 (4)) for the chat socket. P9-572 is thereby answered:
  `session_key` + `character_id` ride the **clan** socket's query (and the auction socket), the
  **chat** query carries only GUID/RND/TKN — the Phase-6 note that read `session_key` on the
  chat handshake was reading the wrong socket.

## Follow-up (R-PROTO-1) — exact MD5 recipe + where the Connect query is built

**Q3 — the clan/auction socket hash, byte-for-byte (RESOLVED).** From `MMOPlayerController_C::
Socket Connected Auction_contller` (the clan socket mirrors it), the authenticated registration
emit (`"pazarItems"` for auction, the clan equivalent for clan) sets three JSON string fields:

```
"character_id" = Conv_IntToString(<character id>)
"session_key"  = MMOInstance.MySessionKey
"hash"         = MMOUtility::GetMD5Sum( Text.Format(TEMPLATE, {1}=character_id, {2}=session_key) )
```

The Format `TEMPLATE` is an FText whose **SourceString** = `"<RO_CHAT_SALT (in .env, K417)>{1}{2}"`. (Its
KeyString `"1B01AF0241FC6A49FC56A58F2E3D126F"` and empty Namespace are just the FText
localization key/namespace — **not** hash input; the runtime format output uses only the
SourceString.) `{1}` and `{2}` are adjacent with no separator, so:

> **hash = MD5( "<RO_CHAT_SALT (in .env, K417)>" + character_id + session_key )**  (ASCII concat, no separator,
> character_id as its decimal string, session_key verbatim)

`"<RO_CHAT_SALT (in .env, K417)>"` is a hardcoded client salt (same class as the documented zone cipher keys).
So the server recomputes the hash as `md5(salt + str(character_id) + session_key)` and checks it
against the `hash` field; the order is salt, then character_id, then session_key. The chat socket
does **not** send this hash (its ClientRegistration is zoneID+clanID only).

**Q1 — where the chat socket's Connect query (GUID/RND/TKN) is built: NATIVE (not in BP).** The
`SocketIOClientComponent::Connect` call with the query is not in `MMOPlayerController_C`,
`MMOInstance_C`, or `LobbyController_C` (all three dumped; `AddressAndPort` is just
`http://<host>:<port>` with `bShouldAutoConnect=false`). The query-key literals `GUID`/`RND`/
`TKN` are **not** present as strings in the client binary either (Ghidra string scan). So the
chat Connect and its query string are assembled in native code (the native caller of the
SocketIO plugin's Connect). Settling it needs a Ghidra pass on that native caller, or the
breakpoint-on-the-query-builder right after entering the world that the peer proposed. Open,
deprioritized behind the 2500 / castle-war net-cache reads.

**Q2 — is TKN derived from session_key / the JWT, or a per-connect random?** Best current
evidence says **per-connect nonce (random/time), not session-derived**: (a) the peer's live read
classes GUID/RND/TKN as per-connect nonces; (b) the earlier S3.8 live read saw time+random; (c)
the one place the client provably binds identity by the session (clan/auction `hash`) uses the
explicit `session_key` + the MD5 recipe above — if the chat query reused the session it would
most likely reuse that same stable material, not a per-connect value. A session-derived TKN would
be stable across reconnects; a per-connect one changes. Confirming definitively still needs the
native Connect-query builder (Q1). For the server: bind chat by verifying the handshake token
against the JWT `session_key` only if TKN turns out to carry it; if TKN is a pure nonce, chat
identity must instead be asserted by requiring the authenticated clan/auction binding for the
same connection/account, or by adding a `session_key` to the chat handshake server-side.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
